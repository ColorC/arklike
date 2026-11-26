//! C5 component runtime: runs the [`crate::component::CAbility`] entries of
//! an enemy template on the existing BuffStore and event bus (no second
//! buff or event representation).
//!
//! | class | hook | effect |
//! |---|---|---|
//! | PassiveBuffAbility | spawn | `_buffs` -> owner (source owner) |
//! | AuraAbility / GlobalAuraAbility | update slot, owner death | units in range passing the validator carry `_buffs` (source owner) |
//! | PassiveAttachmentAbility | normal-attack hit | `_additiveActiveBuffs` -> target (source owner) |
//! | Empty* / NeverTrigger / dormant mode | -- | nothing |

use crate::battle::Battle;
use crate::buff::{BuffSpec, Effect, OverrideType, SourceKind, SpecId};
use crate::component::{CAbility, CBuff, CKind, CRange, Checker, TargetFilter};
use crate::event::Sink;
use crate::fp::Fp;
use crate::world::Uid;

/// Buff specs of one compiled ability: main list and (toggles) the
/// unmanaged list.
#[derive(Clone, Debug, Default)]
pub struct CSpecs {
    pub main: Vec<SpecId>,
    pub unmanaged: Vec<SpecId>,
    /// C11 BlockedToggleChecker `_buffsToBlockee`.
    pub blockee: Vec<SpecId>,
}

/// Per-unit component state, parallel to the template's abilities.
#[derive(Clone, Debug, Default)]
pub struct CompState {
    /// SkillSubTalents OnSkillStart/OnSkillEnd attachment producer.
    pub skill_subtalents_attached: bool,
    /// AppearSkill is once per actual unit, independently of skill updates.
    pub appear_summoned: bool,
    /// Original AppearSkill begin and PassiveBuffAbility fixed pre/post yields.
    pub appear_cast: Option<crate::predefined_summon::AppearCast>,
    /// Presentation height requested by AdjustEnemyHeightToRootTile.
    pub root_graphic_height: Option<(i64, bool)>,
    /// [STUB PassiveAttachmentAbility] Detach disables future hit attachments.
    pub detached_hit_attachments: std::collections::BTreeSet<usize>,
    /// Actual instances of the translated CommonAnimated contract. Fresh
    /// Ability.isAttached is false; only the Attach/Detach producers change it.
    pub standard_lifecycle: std::collections::BTreeMap<usize, crate::common_ability::Lifecycle>,
    /// Group-owned explicit Attach state, separate from the parent's toggled bit.
    pub toggle_attached: Vec<bool>,
    /// Common unconditional passives with an authored OwnerBorn listener
    /// must be installed before that event, once per real birth.
    pub born_passive_attached: Vec<bool>,
    /// Native AdvancedSelector temporary exclusions, retained after fail-if-empty.
    pub selector_excludes: Vec<(String, Uid)>,
    /// Current `Enemy._modes` index.
    pub mode: u8,
    /// Distinguish an absent Unit.currentMode from mode zero.
    pub mode_present: bool,
    /// Unknown producer is distinct from a known null Unit.currentMode.
    pub mode_known: bool,
    /// The actual native defaultModeIndex, not the literal zero mode.
    pub default_mode: Option<u8>,
    pub on: Vec<bool>,
    pub latched: Vec<bool>,
    /// HpRatioToggleChecker LoadData-owned latch and ability nextActiveTime.
    /// Slot identity survives mode detach/attach; only real SetData clears it.
    pub native_hp: Vec<Option<crate::g3d_hp_checker::HpCheckerState>>,
    /// FilterBuffToggleChecker owns one PeriodicTicker per attached instance.
    pub filter_ticks: std::collections::BTreeMap<usize, crate::filter_buff_checker::Ticker>,
    /// Passive / toggle buffs held: (ability, buff uid).
    pub held: Vec<(u16, u32)>,
    /// Aura buffs granted: (ability, target, buff uid).
    pub aura: Vec<(u16, Uid, u32)>,
    /// Native GlobalAura target dictionary, independent of buff lifetime.
    pub aura_targets: Vec<(u16, Uid)>,
    pub aura_seen: Vec<(u16, Uid)>,
    pub aura_push:Option<(i32,i32)>,
    pub physics_attached: Vec<bool>,
    /// GlobalAuraAbility.PeriodicTimer (+0x178), per attached ability.
    /// None means forceTick=false (only attach/birth callbacks refresh).
    pub aura_timers: Vec<Option<crate::world::PeriodicTimer>>,
    /// C6 compound toggles: play time from which the ability may turn back
    /// on (None: no disabling condition since the last restore; MAX: the
    /// condition still holds).
    pub restore_at: Vec<Option<Fp>>,
    /// C7 RebornTalent: fake deaths so far (Entity.respawnCnt) and the
    /// RebornState remaining time (Some while reborning) of ability
    /// `reborn_ab`.
    pub reborn_cnt: u32,
    pub reborn_left: Option<Fp>,
    pub reborn_ab: u16,
    /// A refused handle/phase transition cannot silently finish as a revival.
    pub reborn_failed: bool,
    /// C11 BlockedToggleChecker m_blockeeBuffList: (ability, entity, buff
    /// uids) in insertion order.
    pub blockee: Vec<(u16, Uid, Vec<u32>)>,
    /// C18 BuffToOwner m_run (per ability; cleared at its cast start).
    pub cast_run: Vec<bool>,
    /// C26 HostLink links held: (ability, host, time to the next re-hit,
    /// buff uids added on the host).
    pub link: Vec<(u16, Uid, Fp, Vec<u32>)>,
}

/// One prefab buff -> spec. Group key: overrideKey, else buffKey;
/// disableOverride -> no group (BuffOverride).
pub fn spec_of(b: &CBuff, kind: SourceKind, programs: &mut Vec<crate::template::Program>) -> BuffSpec {
    let mut s = BuffSpec::simple(b.key.clone(), kind, b.life, b.mods.clone());
    match b.on_event_priority.clone() {
        Ok(priority) => s.on_event_priority = priority,
        Err(error) => s.event_priority_error = Some(error),
    }
    //  L340-381 (rule engine): retain the bound count proof.
    s.trigger_count = b.trigger_count.clone();
    s.trigger_actions_known_empty = b.trigger_actions_known_empty;
    s.priority = b.priority;
    s.override_type = OverrideType::from_native(b.override_type);
    s.override_key = if b.disable_override {
        String::new()
    } else if b.override_key.is_empty() {
        b.key.clone()
    } else {
        b.override_key.clone()
    };
    s.max_stack = b.max_stack as i32;
    s.max_valid_stack = b.max_valid_stack as i32;
    s.refresh_when_stack_max = b.refresh_when_max;
    s.clear_all_when_time_up = b.clear_all_when_time_up;
    s.independent_source = b.independent_source;
    s.abnormal = b.abnormal;
    s.abnormal_immune = b.abnormal_immune;
    s.native_abnormal_immune = b.native_abnormal_immune.clone();
    s.native_abnormal_flags = b.native_abnormal_flags.clone();
    s.native_abnormal_combos = b.native_abnormal_combos.clone();
    s.combo_immune = b.combo_immune.clone();

    // [STUB BuffData.statusResistable] Carry the bound explicit/automatic rule.
    s.status_resistable = b.status_resistable;
    s.graph = b.graph.clone();
    s.native_ability_events_empty = b.native_ability_events_empty;
    s.limited_zero = b.limited_zero;
    s.finish_immediately = b.life == Some(Fp::ZERO) && !b.limited_zero;
    if !b.program.is_empty() {
        programs.push(b.program.clone());
        s.effect = Effect::Template((programs.len() - 1) as u32);
    }
    s
}

/// Fp -> JSON number rounded to 1e-6 (as `heal`).
fn fpj(v: Fp) -> serde_json::Value {
    serde_json::json!((v.to_f64() * 1_000_000.0).round() / 1_000_000.0)
}

impl<S: Sink> Battle<S> {
    pub(crate) fn register_comp_specs(&mut self) {
        // C11-O: one ability table for every owner -- enemy templates
        // (`level.enemies[t].comp`) first, then operator templates (prefab
        // talent objects, opcomp.rs) at `level.enemies.len + ti`.
        let n_enemy = self.level.enemies.len();
        self.comp_abs = self.ops.iter().map(|o| std::sync::Arc::new(o.comp_talents.clone())).collect();
        let mut all = Vec::with_capacity(n_enemy + self.comp_abs.len());
        for t in 0..n_enemy + self.comp_abs.len() {
            let mut per = Vec::new();
            for a in (0..self.comp_n(t)).map(|i| self.comp_ability(t, i).clone()).collect::<Vec<_>>() {
                let kind = if t >= n_enemy { SourceKind::Talent } else { SourceKind::EnemyTalent };
                let mut cs = CSpecs::default();
                let (main, unmanaged): (&[CBuff], &[CBuff]) = match &a.kind {
                    CKind::Passive { buffs } | CKind::AttachOnHit { buffs, .. } | CKind::Reborn { buffs, .. } | CKind::CastBuff { buffs, .. } => (buffs, &[]),
                    CKind::Aura { buffs, passive, .. } => (buffs, passive),
                    CKind::DeathBurst { buffs,owner_buffs,.. } => (buffs,owner_buffs),
                    CKind::Toggle { buffs, unmanaged, .. } => (buffs, unmanaged),
                    // C16: the BuffAfterAffecting `_buffs` (added at the cast).
                    CKind::ActionToTarget { after, .. } => (after, &[]),
                    // C26: the lasso's `_activeBuffs` (added on each hit).
                    CKind::HostLink { buffs, .. } => (buffs, &[]),
                    CKind::Bounce { plan } => (std::slice::from_ref(&plan.buff), &[]),
                    CKind::Energy { plan } => (std::slice::from_ref(&plan.buff), &[]),
                    CKind::CommonAnimated { plan } => (&plan.buffs, &[]),
                    // A6 g9j: the selector cast's `_activeBuffs` (each hit).
                    CKind::SelectorCast { plan } => (&plan.buffs, &[]),
                    CKind::Dormant | CKind::SkillCast { .. } | CKind::Transport | CKind::CastingComponent { .. } => (&[], &[]),
                };
                for b in main {
                    let s = spec_of(b, kind, &mut self.programs);
                    let id = self.buffs.register(s);
                    if !b.peek.is_empty() {
                        self.spec_peek.insert(id, b.peek.clone());
                    }
                    cs.main.push(id);
                }
                for b in unmanaged {
                    let s = spec_of(b, kind, &mut self.programs);
                    let id = self.buffs.register(s);
                    if !b.peek.is_empty() { self.spec_peek.insert(id, b.peek.clone()); }
                    cs.unmanaged.push(id);
                }
                if let CKind::Toggle { blockee, .. } = &a.kind {
                    for b in blockee {
                        let s = spec_of(b, kind, &mut self.programs);
                        cs.blockee.push(self.buffs.register(s));
                    }
                }
                per.push(cs);
            }
            all.push(per);
        }
        self.comp_specs = all;
        self.has_programs = !self.programs.is_empty();
    }

    pub(crate) fn comp_tpl(&self, uid: Uid) -> Option<usize> {
        let u = uid as usize;
        let t = match (self.world.enemy[u], self.world.op[u].as_ref()) {
            (Some(e), _) => e.template as usize,
            (None, Some(o)) => self.level.enemies.len() + o.template as usize,
            _ => return None,
        };
        // C12-O: an operator whose skill switches modes carries a mode state
        // even without talent objects.
        let switches = t >= self.level.enemies.len() && self.ops.get(t - self.level.enemies.len()).is_some_and(|o| o.skill_switch.is_some());
        (t < self.level.enemies.len() + self.comp_abs.len()).then_some(t)
    }

    /// Historical slot-rank transport, ONLY under ds4 UNIT_MODE_INITIALIZATION
        /// source appends children, combat+38, attack+40, then shared uniqueness.
    /// The old 16777216 rank behavior is kept explicitly here.
    pub(crate) fn cached_comp_order(&self, t: usize) -> Vec<usize> {
        let n = self.comp_n(t);
        let mut ix: Vec<usize> = (0..n).collect();
        {
            if let Some(e) = self.level.enemies.get(t) {
                let slots = &e.comp.mode_slot;
                if slots.len() == n {
                    ix.sort_by_key(|&i| (slots[i], i));
                }
            }
        }
        ix
    }

    /// All 3 live order consumers require the same actual-instance contract.
    /// No empty-vector or guessed rank fallback on an unproduced native list.
    pub(crate) fn comp_order_for_owner(&mut self, uid: Uid, t: usize) -> Result<Vec<usize>,String> {
        {}
        Ok(self.cached_comp_order(t))
    }

    pub(crate) fn comp_ability(&self, t: usize, i: usize) -> &CAbility {
        match self.level.enemies.get(t) {
            Some(e) => &e.comp.abilities[i],
            None => &self.comp_abs[t - self.level.enemies.len()][i],
        }
    }

    /// Abilities of owner table `t` (enemy template, then operator template).
    pub(crate) fn comp_n(&self, t: usize) -> usize {
        match self.level.enemies.get(t) {
            Some(e) => e.comp.abilities.len(),
            None => self.comp_abs[t - self.level.enemies.len()].len(),
        }
    }

    /// The ability belongs to no mode or to the unit's current mode.
    pub(crate) fn comp_active(&self, uid: Uid, t: usize, i: usize) -> bool {
        if self.literal_cc_silences_component(uid,t,i){return false;}
        if self.comp_ability(t,i).skill_inactive && self.skill_state(uid).is_some_and(|s|s.active.is_some()){return false;}
        if matches!(self.comp_ability(t,i).toggle_group,Some(crate::toggle_group::Binding::Child {..}))
            && !self.world.comp[uid as usize].as_ref().is_some_and(|s|s.toggle_attached.get(i) == Some(&true)) { return false; }
        if !self.wrapped_comp_active(uid,i) {return false;}
        if let Some(op)=self.world.op[uid as usize].as_ref(){
            if self.ops[op.template as usize].skill.as_ref().and_then(|s|s.prefab.as_ref()).is_some_and(|p|p.sub_talent_indices.contains(&i))
                && !self.world.comp[uid as usize].as_ref().is_some_and(|s|s.skill_subtalents_attached){return false;}
        }
        match self.comp_ability(t, i).mode {
            None => true,
            Some(m) => self.world.comp[uid as usize].as_ref().is_some_and(|s| s.mode == m && ((s.mode_present && s.mode_known))),
        }
    }

    /// [STUB SkillInactiveTalent] Skill lifetime attaches/detaches only the
    /// source talent; independent recovery buffs remain in the ordinary store.
    pub(crate) fn comp_skill_changed(&mut self, uid: Uid) {
        let Some(t)=self.comp_tpl(uid) else{return;};
        for i in 0..self.comp_n(t) {
            if !self.comp_ability(t,i).skill_inactive {continue;}
            if self.comp_active(uid,t,i) {self.comp_attach(uid,t,i);} else {self.comp_detach(uid,i);}
        }
    }

    pub(crate) fn skill_subtalents_changed(&mut self,uid:Uid,on:bool){
        let Some(t)=self.comp_tpl(uid)else{return;};
        let Some(op)=self.world.op[uid as usize].as_ref()else{return;};
        let indices=self.ops[op.template as usize].skill.as_ref().and_then(|s|s.prefab.as_ref()).map(|p|p.sub_talent_indices.clone()).unwrap_or_default();
        if let Some(state)=self.world.comp[uid as usize].as_mut(){state.skill_subtalents_attached=on;}
        for i in indices {if on {self.comp_attach(uid,t,i);}else{self.comp_detach(uid,i);}}
    }

    pub(crate) fn comp_attach(&mut self, uid: Uid, t: usize, i: usize) {
        if self.comp_ability(t,i).class=="HoldOutWorldMeshAnimAbility" {self.hold_body_attach(uid,t,i);}
        if let Some(st)=self.world.comp[uid as usize].as_mut(){st.detached_hit_attachments.remove(&i);}
        if (0..self.comp_n(t)).any(|j|self.comp_ability(t,j).toggle_group.is_some()) {
            let n=self.comp_n(t);
            let Some(s)=self.world.comp[uid as usize].as_mut() else { return };
            s.toggle_attached.resize(n,false);
            if s.toggle_attached[i] { return; } // Ability.Attach.
            s.toggle_attached[i]=true;
            if matches!(self.comp_ability(t,i).toggle_group,Some(crate::toggle_group::Binding::Group(_))) {
                self.world.comp[uid as usize].as_mut().unwrap().on[i]=false; // .
            }
        }
        if matches!(self.comp_ability(t, i).kind, CKind::CommonAnimated { .. }) {
            match self.common_attach(uid, i) {
                Ok(true) => {}
                Ok(false) => return,
                Err(why) => { self.refuse(crate::backend::Mech::CastEventPath, why); return; }
            }
        }
        match self.comp_ability(t, i).kind {
            CKind::Energy { .. } => {if let Err(why)=self.enemy_energy_attach(uid,t,i){self.refuse(crate::backend::Mech::Component,why);}},
            CKind::Aura { lifecycle: Some(life), range, filter, exclude_self, prof_mask, rarity_mask, .. } => {
                // [STUB GlobalAuraAbility] The same attached ability cannot
                // add its passive or recipient effects twice.
                let count=self.comp_n(t);
                if let Some(st)=self.world.comp[uid as usize].as_mut(){
                    st.physics_attached.resize(count,false);
                    if st.physics_attached[i] {return;}
                    st.physics_attached[i]=true;
                }
                // Ability.DoAttach adds own passive buffs before the
                // GlobalAura override enumerates all registered units.
                for spec in self.comp_specs[t][i].unmanaged.clone() {
                    if let Some(b) = self.add_buff(spec, uid, Some(uid)) {
                        if let Some(st) = self.world.comp[uid as usize].as_mut() { st.held.push((i as u16, b)); }
                    }
                }
                let count = self.comp_n(t);
                if let Some(st) = self.world.comp[uid as usize].as_mut() {
                    st.aura_timers.resize(count, None);
                    if st.aura_timers[i].is_none() { st.aura_timers[i] = life.refresh.map(crate::world::PeriodicTimer::new_ready); }
                }
                self.comp_aura(uid, t, i, range, filter, exclude_self, (prof_mask, rarity_mask));
            }
            // [STUB AuraAbility] Own passive Buffs attach to the owner, separately
            // from recipient Buffs. Both use ordinary spec registration/cleanup.
            CKind::Aura { lifecycle: None, .. } => {
                let n=self.comp_n(t);
                if let Some(st)=self.world.comp[uid as usize].as_mut(){
                    st.physics_attached.resize(n,false);
                    if st.physics_attached[i]{return;}
                    st.physics_attached[i]=true;
                }
                for spec in self.comp_specs[t][i].unmanaged.clone() {
                    if let Some(b) = self.add_buff(spec, uid, Some(uid)) {
                        let attached=self.world.comp[uid as usize].as_ref().is_some_and(|st|st.physics_attached.get(i)==Some(&true));
                        if !attached{self.remove_buff(b,"aura_detached_during_attach");break;}
                        if let Some(st)=self.world.comp[uid as usize].as_mut(){st.held.push((i as u16,b));}
                    }
                }
            }
            CKind::DeathBurst { .. } => {
                for spec in self.comp_specs[t][i].unmanaged.clone() {
                    if let Some(b)=self.add_buff(spec,uid,Some(uid)){
                        if let Some(st)=self.world.comp[uid as usize].as_mut(){st.held.push((i as u16,b));}
                    }
                }
            }
            CKind::CastingComponent { .. } => {
                if let CKind::CastingComponent{plan}=self.comp_ability(t,i).kind.clone() {
                    if let Err(why)=self.native_sequence_attach(uid,&plan){self.refuse(crate::backend::Mech::Component,why);return;}
                    if let Some(unique)=&plan.unique_buff {
                        if let Err(why)=self.unique_spell(uid,&plan.path,unique){self.refuse(crate::backend::Mech::Component,why);}
                    }
                }
                self.passive_appearance_attach_cast(uid,t,i);
            }
            CKind::Passive { .. } => {
                // [STUB Ability.Attach] Repeated attach must not leak held Buffs.
                if self.world.comp[uid as usize].as_ref().is_some_and(|s|s.held.iter().any(|(a,b)|*a as usize==i&&!self.buffs.insts[*b as usize].finished)){return;}
                for spec in self.comp_specs[t][i].main.clone() {
                    if let Some(b) = self.add_buff(spec, uid, Some(uid)) {
                        if let Some(st) = self.world.comp[uid as usize].as_mut() {
                            st.held.push((i as u16, b));
                        }
                    }
                }
            }
            CKind::Toggle { checker: Checker::NativeHpRatio { .. }, .. } => {
                if let Err(e) = self.comp_attach_native_hp_checker(uid, i) {
                    self.refuse(crate::backend::Mech::Component, e);
                }
            }
            CKind::Toggle { checker: Checker::BuffPresence, .. } => {
                self.comp_buff_filter_sync(uid, t, i, true);
                // CheckInitialToggled precedes OnAttached.Reset(false).
                self.world.comp[uid as usize].as_mut().unwrap().filter_ticks.entry(i).or_default().reset();
            }
            CKind::Toggle { checker, .. } => {
                if let Checker::Compound { delay, checks: Some(c), .. } = checker {
                    // OnAttached forces the initial toggle before
                    // OnTick evaluates any disabling condition.
                    self.comp_toggle_set(uid, t, i, c.initial, false);
                    self.world.comp[uid as usize].as_mut().unwrap().restore_at[i] = Some(self.play_time + delay);
                } else {
                    self.comp_toggle(uid, t, i, checker);
                }
                // C11 BlockedToggleChecker.OnAttached -> _UpdateBlockeeBuffs.
                self.comp_blockee_update(uid, t, i);
            }
            _ => {}
        }
    }

    /// C11 BlockedToggleChecker._UpdateEnemyBlockeeBuffs (rule-spec
    /// spec; component.rs CLASSES BlockedToggleChecker).
    fn comp_blockee_update(&mut self, uid: Uid, t: usize, i: usize) {
        if self.comp_specs[t][i].blockee.is_empty() || self.world.enemy[uid as usize].is_none() {
            return;
        }
        let Some(st) = self.world.comp[uid as usize].as_mut() else { return };
        let blocker = self.world.blocked_by[uid as usize];
        let mut drop = Vec::new();
        for k in (0..st.blockee.len()).rev() {
            if st.blockee[k].0 as usize == i {
                drop.push(st.blockee.remove(k));
            }
        }
        for (_, e, bs) in drop {
            if self.world.alive[e as usize] && blocker != Some(e) {
                for b in bs {
                    if !self.buffs.insts[b as usize].finished {
                        self.remove_buff(b, "blockee_buff");
                    }
                }
            }
        }
        let Some(b) = blocker else { return };
        let mut got = Vec::new();
        for spec in self.comp_specs[t][i].blockee.clone() {
            if let Some(x) = self.add_buff(spec, b, Some(uid)) {
                got.push(x);
            }
        }
        if let Some(st) = self.world.comp[uid as usize].as_mut() {
            st.blockee.push((i as u16, b, got));
        }
    }

    /// C11 BlockedToggleChecker._OnBlockeeChanged (owner event 0x18): the
    /// enemy `uid`'s blocker changed.
    pub(crate) fn comp_on_blockee_changed(&mut self, uid: Uid) {
        let Some(t) = self.comp_tpl(uid) else { return };
        for i in 0..self.comp_n(t) {
            if self.comp_active(uid, t, i) && !self.comp_specs[t][i].blockee.is_empty() {
                self.comp_blockee_update(uid, t, i);
            }
        }
    }

    /// Detach: remove the ability's held and aura buffs, toggle off.
    pub(crate) fn comp_detach(&mut self, uid: Uid, i: usize) {
        self.enemy_energy_detach(uid,Some(i));
        if let Some(t)=self.comp_tpl(uid) {
            if (0..self.comp_n(t)).any(|j|self.comp_ability(t,j).toggle_group.is_some()) {
                let config=self.comp_ability(t,i).toggle_group.clone();
                let Some(s)=self.world.comp[uid as usize].as_mut() else { return };
                if s.toggle_attached.get(i) != Some(&true) { return; }
                s.toggle_attached[i]=false;
                if let Some(crate::toggle_group::Binding::Group(config))=config {
                    //  only forces off when the serialized flag is true.
                    // False deliberately leaves the children and toggle bit alone.
                    if config.detach_false { self.comp_toggle_set(uid,t,i,false,false); }
                    return;
                }
            }
        }
        if let Some(t)=self.comp_tpl(uid) {
            if matches!(self.comp_ability(t,i).kind,CKind::AttachOnHit{..}) {
                if let Some(st)=self.world.comp[uid as usize].as_mut(){st.detached_hit_attachments.insert(i);}
            }
        }
        if let Some(t) = self.comp_tpl(uid) {
            let path = self.comp_ability(t,i).path.clone();
            let alias=self.comp_ability(t,i).alias.clone();
            if let Err(why)=self.enemy_transport_detach(uid,&alias) {self.refuse(crate::backend::Mech::Component,why);}
            self.enemy_casting_interrupt(uid,Some(&path));
            self.native_sequence_detach(uid,&path);
            self.unique_detach(uid,Some(&path));
            self.enemy_during_clear(uid,Some(&path));
        }
        self.common_detach(uid, i);
        if self.comp_tpl(uid).is_some_and(|t| matches!(self.comp_ability(t, i).kind, CKind::Toggle { checker: Checker::NativeHpRatio { .. }, .. })) {
            if let Err(e) = self.comp_detach_native_hp_checker(uid, i) {
                self.refuse(crate::backend::Mech::Component, e);
            }
            return;
        }
        let physics = self.comp_tpl(uid).and_then(|t|match &self.comp_ability(t,i).kind{CKind::Aura{physics,..}=>physics.clone(),_=>None});
        let global = self.comp_tpl(uid).and_then(|t| match self.comp_ability(t, i).kind { CKind::Aura { lifecycle: Some(g), .. } => Some(g), _ => None });
        let Some(st) = self.world.comp[uid as usize].as_mut() else { return };
        if let Some(attached)=st.physics_attached.get_mut(i){*attached=false;}
        st.on[i] = false;
        st.latched[i] = false;
        let (mine, rest): (Vec<_>, Vec<_>) = st.held.iter().copied().partition(|(a, _)| *a as usize == i);
        st.held = rest;
        let (aura, keep): (Vec<_>, Vec<_>) = st.aura.iter().copied().partition(|(a, _, _)| *a as usize == i);
        st.aura = keep;
        st.aura_targets.retain(|(a, _)| *a as usize != i);
        // DoDetach clears target records, not either native timer.
        if global.is_none() { if let Some(timer) = st.aura_timers.get_mut(i) { *timer = None; } }
        for (_, b) in mine {
            if !self.enemy_reborn_retains(uid,b) {self.remove_buff(b, "mode_detach");}
        }
        for (_, target, b) in aura {
            let remove = match global {
                // Physics AuraAbility: DealTargetLeft removed its contact
                // buffs already; nothing else records them.
                None => physics.as_ref().is_none_or(|p|p.remove_detach),
                Some(g) => {
                    //  L120: _removeBuffWhenAbilityDetached (+0x134).
                    if !g.remove_on_detach {
                        false
                    } else {
                        //  L184-193: _removeBuffIncludeReborning
                        // (+0x135) 0 removes every target's buffs, a
                        // reborning one included. L195-211: 1 only when
                        // BObject.get_isValid and
                        // Entity.get_isStateRunning both hold.
                        // A fake-dead (reborning) unit is in the registered
                        // REBORN 8 state, i.e. its state machine still runs,
                        // so it is cleared too (A-6401, A-6806).
                        {
                            !g.include_reborning || (self.unit_is_state_running(target) && self.unit_is_valid_or_refuse(target))
                        }
                    }
                }
            };
            if !remove {
                continue;
            }
            self.remove_buff(b, "mode_detach");
        }
        // C11 BlockedToggleChecker.OnDetached -> _ClearBlockeeBuffs.
        let Some(st) = self.world.comp[uid as usize].as_mut() else { return };
        let (gone, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut st.blockee).into_iter().partition(|(a, _, _)| *a as usize == i);
        st.blockee = keep;
        for (_, e, bs) in gone {
            if self.world.alive[e as usize] {
                for b in bs {
                    if !self.buffs.insts[b as usize].finished {
                        self.remove_buff(b, "blockee_clear");
                    }
                }
            }
        }
    }

    /// C16 Nodes.TriggerAbility (castDirectly) on `uid`: the attached
    /// (current-mode) ActionToTarget named `name` casts -- every live unit
    /// inside its PhysicsRange circle around the owner that passes the
    /// selector (side / motion / category, holds `buff_key`, not the owner
    /// when `exclude_owner`) switches to `switch_to` (the `_actions`
    /// SwitchMode, TARGET = it), then the BuffAfterAffecting buffs go to
    /// the owner (source owner). All in this frame 假设：
    ///. false: no such
    /// ability attached (TryFindFirstAttachedAbility failed).
    pub(crate) fn comp_trigger_ability(&mut self, uid: Uid, name: &str) -> bool {
        if let Some(result)=self.hold_body_trigger_named(uid,name){return result;}
        if let Some(result) = self.enemy_transport_trigger(uid, name) {
            return match result { Ok(v)=>v, Err(why)=>{self.refuse(crate::backend::Mech::Component,why);false} };
        }
        if let Some(result) = self.enemy_component_cast_named(uid, name) { return result; }
        let Some(t) = self.comp_tpl(uid) else { return false };
        {
            if let Some(i) = (0..self.comp_n(t)).find(|&i| self.comp_active(uid,t,i) && self.comp_ability(t,i).alias == name && matches!(self.comp_ability(t,i).kind, CKind::CommonAnimated { .. })) {
                return match self.common_cast_direct(uid,i) { Ok(v) => v, Err(why) => { self.refuse(crate::backend::Mech::CastEventPath,why); false } };
            }
        }
        if !self.world.alive[uid as usize] {
            return false;
        }
        // T10b: a TriggerAbility `_castDirectly` of an infinite
        // ActiveAbilityWrapper -- ActiveAbilityWrapper.OnSpellStart
        // attaches every `_wrappedAbilities` entry and emits ON_SPELL_ON (4).
        if let Some(i) = self.comp_wrapper(uid, name) {
            if self.world.comp[uid as usize].as_ref().is_some_and(|s| s.on[i]) { return false; }
            self.comp_toggle_set(uid, t, i, true, false);
            return true;
        }
        let Some(i) = (0..self.comp_n(t)).find(|&i| self.comp_active(uid, t, i) && matches!(&self.comp_ability(t, i).kind, CKind::ActionToTarget { alias, .. } if alias == name)) else { return false };
        {}
        let CKind::ActionToTarget { radius, filter, buff_key, exclude_owner, switch_to, .. } = self.comp_ability(t, i).kind.clone() else { return false };
        let me = self.world.pos[uid as usize];
        let has = |b: &Self, x: Uid| buff_key.is_empty() || b.buffs.by_owner.get(x as usize).is_some_and(|l| l.iter().any(|&k| !b.buffs.insts[k as usize].finished && b.buffs.specs[b.buffs.insts[k as usize].spec as usize].key == buff_key));
        let mut targets: Vec<Uid> = Vec::new();
        for &x in self.live_enemies.iter().chain(self.live_ops.iter()) {
            if (exclude_owner && x == uid) || !self.passes(uid, x, filter) || crate::route::distance(me, self.world.pos[x as usize]) > radius || !has(self, x) {
                continue;
            }
            targets.push(x);
        }
        for x in targets {
            self.comp_switch_mode(x, switch_to, "action_to_target");
        }
        if self.world.alive[uid as usize] {
            for spec in self.comp_specs[t][i].main.clone() {
                self.add_buff(spec, uid, Some(uid));
            }
        }
        true
    }

    /// T10b: the infinite `ActiveAbilityWrapper` ability of `uid` named `name`
    /// (a TriggerAbility `_castDirectly` / InterruptAbility target).
    pub(crate) fn comp_wrapper(&self, uid: Uid, name: &str) -> Option<usize> {
        let t = self.comp_tpl(uid)?;
        (0..self.comp_n(t)).find(|&i| {
            let a = self.comp_ability(t, i);
            a.alias == name && matches!(&a.toggle_group, Some(crate::toggle_group::Binding::Group(cfg)) if cfg.wrapper)
        })
    }

    /// T10b Nodes.InterruptAbility.Execute (plain form): the named
    /// ability's Interrupt. For the hosted infinite `ActiveAbilityWrapper`
    /// that is ActiveAbilityWrapper.OnCastEnd / StopAffect
    ///  -- detach every wrapped ability. Any other ability shape
    /// cannot be interrupted faithfully here and refuses.
    pub(crate) fn comp_interrupt_ability(&mut self, uid: Uid, name: &str) -> bool {
        if let Some(result)=self.enemy_component_interrupt_named(uid,name) {return result;}
        {
            if let Some(result) = self.common_named_control(uid, name, false) {
                return match result { Ok(v) => v, Err(why) => { self.refuse(crate::backend::Mech::CastEventPath, why); false } };
            }
        }
        let Some(t) = self.comp_tpl(uid) else { return false };
        match self.comp_wrapper(uid, name) {
            Some(i) => {
                if !self.comp_active(uid, t, i) { return false; }
                // Ability.Interrupt (virtual hook) stops the running cast; an
                // idle wrapper has nothing to interrupt.
                if !self.world.comp[uid as usize].as_ref().is_some_and(|s| s.on[i]) { return false; }
                self.comp_toggle_set(uid, t, i, false, false);
                true
            }
            None => {
                let known = (0..self.comp_n(t)).any(|i| self.comp_ability(t, i).alias == name);
                if known {
                    self.refuse(crate::backend::Mech::Component, format!("InterruptAbility {name}: not an ActiveAbilityWrapper"));
                }
                false
            }
        }
    }

    /// SwitchMode: the owner's current mode becomes `m`.
    pub(crate) fn comp_switch_mode(&mut self,uid:Uid,m:u8,reason:&'static str){self.comp_switch_mode_force(uid,m,false,reason);}
    pub(crate) fn comp_switch_mode_force(&mut self, uid: Uid, m: u8, force:bool, reason: &'static str) {        let Some(t) = self.comp_tpl(uid) else { return };
        if let Some(why)=self.world.op[uid as usize].as_ref().and_then(|o|self.ops[o.template as usize].unhosted_modes.get(&m)) {
            self.refuse(crate::backend::Mech::ModeAttack,format!("mode {m} not installed: {}",why.join("; ")));return;
        }
        let order = match self.comp_order_for_owner(uid,t) {
            Ok(order)=>order,
            Err(reason)=>{self.refuse(crate::backend::Mech::ModeAttack,reason);return;}
        };
        let Some(from) = self.world.comp[uid as usize].as_ref().map(|s| s.mode) else { return };
        if (!force && from == m && (self.world.comp[uid as usize].as_ref().is_some_and(|s| s.mode_present && s.mode_known))) || !self.world.alive[uid as usize] {
            return;
        }
        {
            let count = if let Some(e) = self.level.enemies.get(t) {
                crate::prefab::get().enemy(&e.prefab).and_then(crate::mode_data::mode_count)
            } else {
                crate::mode_data::operator_mode_count(&self.ops[t - self.level.enemies.len()].char_id).or_else(||self.mode_aura_token_mode_count(uid))
            };
            let Some(count) = count else {
                self.refuse(crate::backend::Mech::ModeAttack, "SwitchMode requires native _modes".into());
                return;
            };
            if m as usize >= count { return; }
        }
        // C12-E (P1 report §4): Unit.SwitchMode(int) switches only
        // when 0 <= index < `_modes`.Count; out of range is ignored (enemies:
        // the prefab `_modes` count, data/enemy_attack_cast.json).
        if let Some(e) = self.level.enemies.get(t) {
            let am = e.comp.attack_modes.len();
            let count = if am > 0 { am } else { crate::enemy_sm::modes_of(&e.prefab).len() };
            if count > 0 && m as usize >= count {
                return;
            }
        }
        // rule engine Ability.FinishIfNot C52-64: an
        // unavailable old-child OnCastEnd aborts before mode publication.
        // Unit.SwitchMode C86-89 inactivates before +0x200 store.
        let detach_epoch = self.node_refusal_epoch;
        self.enemy_group_detach(uid);
        if self.node_refusal_epoch != detach_epoch { return; }
        // UnitMode.OnActivate -> Attach -> Reset L58-59:
        // newly attached operator groups restart +170, including a return
        // to a previously visited mode. Cast completion does not reset it.
        self.attack_group_pick.retain(|(owner, _), _| *owner != uid);
        for &i in &order {
            if self.comp_ability(t, i).mode == Some(from) {
                self.comp_detach(uid, i);
            }
        }
        if let Some(st) = self.world.comp[uid as usize].as_mut() {
            st.mode = m;
            st.mode_present = true;
            st.mode_known = true;
        }
        // [STUB RangedHeal] Mode activation changes the normal attack's
        // target faction as well as its packet type; leaving restores it.
        if let Some(op) = self.world.op[uid as usize].as_ref() {
            let tpl = &self.ops[op.template as usize];
            let dtype = if tpl.skill_switch.as_ref().is_some_and(|(mode, _)|*mode == m) {
                tpl.skill_mode.dtype.unwrap_or(tpl.damage_type)
            } else { tpl.damage_type };
            if let Some(attack) = self.world.attack[uid as usize].as_mut() { attack.damage_type = dtype; }
        }
        // C10 (backend ModeAttack): the new mode's attack ability attaches
        // and its cooldown restarts ready. C13 read: UnitMode.OnActivate
        //  -> Ability.Attach (not yet attached) ->
        // DoAttach -> vslot 42 Ability.Reset ->
        // PeriodicTimer.Reset(cooldown, waitFirstPeriod false) = ready
        // (AbilityStandard.OnAttached itself does not touch it).
        let am = self.level.enemies.get(t).map(|e| e.comp.attack_modes.as_slice()).unwrap_or(&[]);
        // C12-O: an operator's modes all have a normal attack (opprefab.rs
        // ModeAttack; opskill.rs refuses a skill mode without one); the
        // regression switch keeps the timer (BattleOpts).
        let op_attack = t >= self.level.enemies.len();
        if op_attack || am.get(m as usize).copied().flatten().is_some() {
            if let Some(a) = self.world.attack[uid as usize].as_mut() {
                a.timer.remaining = Fp::ZERO;
            }
            // C13: the enemy `_combat` cooldown follows the same rule.
            self.world.esm[uid as usize].combat_cd = Fp::ZERO;
        }
        // C17 (`1`): the old mode's attack ability detaches
        // (UnitMode.OnInactivate), an unfinished operator cast with it (its
        // spell does not run).
        if op_attack {
            self.world.op_cast[uid as usize] = None;
        }
        let me = self.world.uref(uid);
        self.emit(crate::event::Kind::ModeChange, Some(me), None, || {
            let mut logic = serde_json::Map::new();
            logic.insert("from".into(), serde_json::json!(from));
            logic.insert("to".into(), serde_json::json!(m));
            logic.insert("reason".into(), serde_json::json!(reason));
            crate::event::Payload::Raw { logic, pre: Default::default(), post: Default::default() }
        });
        for i in order {
            if self.comp_ability(t, i).mode == Some(m) {
                self.comp_attach(uid, t, i);
            }
        }
        if self.world.op[uid as usize].as_ref().and_then(|o|self.ops[o.template as usize].skill.as_ref()).and_then(|s|s.prefab.as_ref()).is_some_and(|p|!p.ready_abilities.is_empty()) {
            self.rebuild_range(uid);
        }
        self.hold_body_mode_changed(uid);
    }

    /// Unit.OnInit -> UnitMode.OnInit -> Ability.SetData. Resolve the
    /// serialized `$ref` graph and apply familyGroup in native write order.
    /// Repeated refs intentionally overwrite the same path entry.
    pub(crate) fn native_init_mode_families(&mut self, uid: Uid, t: usize) {
        let Some(enemy) = self.level.enemies.get(t) else { return; };
        if self.custom_profiles.enemy(&enemy.prefab).is_some() { return; }
        let Some(prefab) = crate::prefab::get().enemy(&enemy.prefab) else { self.refuse(crate::backend::Mech::ModeAttack,format!("{}: original mode Ability source missing",enemy.prefab)); return; };
        let Some(unit) = prefab.comps.iter().find(|c| c.kind == "unit") else { return; };
        let Some(modes) = unit.opts.get("_modes").and_then(serde_json::Value::as_array) else { return; };
        let mut rows=Vec::<(String,u32)>::new();
        fn walk(p:&crate::prefab::EnemyPrefab,path:&str,family:u32,out:&mut Vec<(String,u32)>,seen:&mut Vec<String>)->Result<(),String>{
            if seen.iter().any(|x|x==path){return Err(format!("native Ability family graph cycle: {path}"));}
            let Some(a)=p.at(path).find(|c|matches!(c.kind.as_str(),"ability"|"attack")) else{return Err(format!("native Ability source missing: {path}"));};
            out.push((path.to_owned(),family));seen.push(path.to_owned());
            if let Some(refs)=a.opts.get("_abilities").and_then(serde_json::Value::as_array){for r in refs{let (cp,_)=r["$ref"].as_str().and_then(|x|x.rsplit_once('#')).ok_or("native child Ability reference invalid")?;walk(p,cp,family,out,seen)?;}}
            seen.pop();Ok(())
        }
        for m in modes {
            let Some((mp,_))=m["$ref"].as_str().and_then(|x|x.rsplit_once('#')) else{self.refuse(crate::backend::Mech::ModeAttack,"UnitMode original reference missing".into());continue;};
            let Some(mode)=prefab.at(mp).find(|c|c.kind=="mode") else{self.refuse(crate::backend::Mech::ModeAttack,format!("{mp}: UnitMode source missing"));continue;};
            for (field,family) in [("_combat",1u32),("_attack",0u32)] {
                if let Some((path,_))=mode.opts.get(field).and_then(|v|v["$ref"].as_str()).and_then(|x|x.rsplit_once('#')) {
                    if let Err(e)=walk(prefab,path,family,&mut rows,&mut Vec::new()){self.refuse(crate::backend::Mech::ModeAttack,e);}
                }
            }
            if let Some(refs)=mode.opts.get("_generalAbilities").and_then(serde_json::Value::as_array){for r in refs{if let Some((path,_))=r["$ref"].as_str().and_then(|x|x.rsplit_once('#')){if let Err(e)=walk(prefab,path,4,&mut rows,&mut Vec::new()){self.refuse(crate::backend::Mech::ModeAttack,e);}}}}
        }
        for (path,family) in rows {self.native_ability_families.insert((uid,path),family);}
    }

    /// Existing non-birth attachment callers initialize both phases together.
    pub(crate) fn comp_on_spawn(&mut self, uid: Uid) {
        self.comp_init_before_born(uid);
        self.comp_attach_common_born(uid);
    }

    /// [STUB Unit.OnInit ] Initial mode and unconditional birth
    /// listeners attach before Entity.OnBorn; other common/root abilities
    /// attach after registration.
    pub(crate) fn comp_init_before_born(&mut self, uid: Uid) {
        self.equipment_token_host_spawn(uid);
        // [STUB AttributesData] Literal innate combat-disarm immunity uses
        // the same native flag counter and gameplay projection as Buffs.
        // No operator/enemy ID dispatch; the source DB attribute decides.
        if let Some(e) = self.world.enemy[uid as usize] {
            if self.level.enemies[e.template as usize].combat_disarm_immune {
                let mut s = BuffSpec::simple("base:disarmedCombatImmune", SourceKind::Abnormal, None, vec![]);
                s.abnormal_immune = crate::buff::ABN_DISARMED_COMBAT;
                s.native_abnormal_immune = Ok(1i64 << 31);
                s.native_ability_events_empty = true;
                s.trigger_actions_known_empty = true;
                let spec = self.buffs.register(s);
                self.add_buff(spec, uid, None);
            }
        }
        let Some(t) = self.comp_tpl(uid) else { return };
        let order = match self.comp_order_for_owner(uid,t) {
            Ok(order)=>order,
            Err(reason)=>{self.refuse(crate::backend::Mech::ModeAttack,reason);return;}
        };
        let n = self.comp_n(t);
        let default_mode = if let Some(e) = self.level.enemies.get(t) {
            if self.custom_profiles.enemy(&e.prefab).is_some() {
                Some(0)
            } else {
                match crate::prefab::get().enemy(&e.prefab).ok_or_else(|| format!("{}: mode prefab not extracted", e.prefab))
                    .and_then(crate::mode_data::enemy_default) {
                    Ok(m) => Some(m),
                    Err(reason) => { self.refuse(crate::backend::Mech::ModeAttack, reason); None }
                }
            }
        } else { self.ops[t - self.level.enemies.len()].default_mode_index };
        self.world.comp[uid as usize] = Some(CompState { mode: default_mode.unwrap_or(0), mode_present: default_mode.is_some(), mode_known: default_mode.is_some(), default_mode, on: vec![false; n], latched: vec![false; n], restore_at: vec![None; n], cast_run: vec![false; n], ..Default::default() });
        self.native_init_mode_families(uid,t);
        //  L87-94 / L130-133: Character attack control
        // now supplies actual cast/spell/end callbacks as the enemy FSM does.
        if (0..n).any(|i| matches!(self.comp_ability(t, i).kind, CKind::CastBuff { .. })) && !(self.sm_enabled(uid))
            && !(self.world.op[uid as usize].is_some()) {
            let d = format!("{}: BuffToOwner without the C13 enemy cast", self.level.enemies.get(t).map(|e| e.key.as_str()).unwrap_or("?"));
            self.refuse(crate::backend::Mech::CastEventPath, d);
        }
        self.bounce_on_spawn(uid);
        for i in order {
            if self.comp_trait_ability(uid, t, i) { continue; }
            // PC Character.OnInit aa3660 / Enemy.OnInit abf*: root and
            // current-mode talents attach during initialization. Their Buffs
            // exist for OwnerBorn, but NewBuff defers OnStart until OnTick.
            if (self.comp_ability(t, i).mode.is_some() || self.comp_ability(t, i).talent) && self.comp_active(uid, t, i) {
                self.comp_attach(uid, t, i);
            } else if self.comp_ability(t,i).mode.is_none()
                && matches!(self.comp_ability(t,i).kind,CKind::Passive{..}) && self.comp_active(uid,t,i)
                && (self.appear_primary_init(uid,&self.comp_ability(t,i).path,&self.comp_ability(t,i).class)
                    || self.comp_specs[t][i].main.iter().any(|&spec|self.buffs.specs[spec as usize].graph.as_ref()
                    .is_some_and(|g|g.ops(crate::nodes::Ev::OwnerBorn).is_some_and(|ops|!ops.is_empty())))) {
                // [STUB PassiveBuffAbility / ON_OWNER_BORN] The written
                // birth effect needs its listener before Entity.OnBorn.
                // Apply to every unconditional passive carrying that event;
                // never replay birth for late attached buffs or by unit ID.
                // AppearSkill.OnInit9907f0 also attaches its actual primary
                // ability here, independently of which Buff events it owns.
                let st=self.world.comp[uid as usize].as_mut().unwrap();
                st.born_passive_attached.resize(n,false);st.born_passive_attached[i]=true;
                self.comp_attach(uid,t,i);
            }
        }
        self.complete_enemy_tile_init(uid);
        if let Err(why) = self.enemy_slot_attach(uid) {
            self.refuse(crate::backend::Mech::EnemyHitTiming, why);
        }
    }

    /// A7: an operator ability from its trait object (opcomp::compile_trait).
    fn comp_trait_ability(&self, uid: Uid, t: usize, i: usize) -> bool {
        self.world.op[uid as usize].as_ref().is_some_and(|o| crate::opcomp::is_trait_ability(&self.ops[o.template as usize].char_id, &self.comp_ability(t, i).path))
    }

    /// A7: Character.OnBorn aa2b30 attaches `m_traitAbility` after
    /// Unit.OnBorn (inited already true), so NewBuff 6b6940 starts its Buffs
    /// at once, at the deploy frame; the Talents and UnitMode abilities
    /// attached in OnInit start on the first BuffContainer.Tick. Device
    /// (P3 c10-cammou 20261118-081550, deploy 271): cammou_tr (trait, buid 4)
    /// starts at 271, cammou_effect (Default UnitMode, buid 3) at 272.
    pub(crate) fn comp_attach_trait_born(&mut self, uid: Uid) {
        let Some(t) = self.comp_tpl(uid) else { return };
        if self.world.comp[uid as usize].is_none() || !self.world.alive[uid as usize] { return; }
        for i in 0..self.comp_n(t) {
            if self.comp_trait_ability(uid, t, i) && self.comp_active(uid, t, i) {
                self.comp_attach(uid, t, i);
            }
        }
    }

    /// [STUB Unit.AttachCommonAbilities/AttachRootDynamicAbilities]
    pub(crate) fn comp_attach_common_born(&mut self, uid: Uid) {
        let Some(t) = self.comp_tpl(uid) else { return };
        if self.world.comp[uid as usize].is_none() { return; }
        let order = match self.comp_order_for_owner(uid,t) {
            Ok(order) => order,
            Err(reason) => { self.refuse(crate::backend::Mech::ModeAttack,reason); return; }
        };
        for i in order {
            if self.comp_trait_ability(uid, t, i) { continue; }
            if self.world.comp[uid as usize].as_ref().is_some_and(|s|s.born_passive_attached.get(i)==Some(&true)) {continue;}
            if self.comp_ability(t, i).talent { continue; } // attached by OnInit
            if self.comp_ability(t, i).mode.is_none() && self.comp_active(uid,t,i) {
                self.comp_attach(uid,t,i);
            }
        }
        self.equipment_attack_deploy(uid);
        if let Err(why)=self.enemy_transport_init(uid) {self.refuse(crate::backend::Mech::Component,why);}
        self.hold_body_mode_changed(uid);
    }

    /// C26 (`1`) TriggerAbilityUseSelector on `uid`: the
    /// attached HostLink named `name` (None: no such ability, the node
    /// returns false); its EnemyHostSelector finds the owner's live host
    /// (Some(found)); a found host gets CastToTarget, which starts a link
    /// unless the ability is casting (already linked): the `_activeBuffs`
    /// go to the host at once (source the owner), re-hit every `rehit`
    /// (`comp_update`). component.rs CKind::HostLink.
    pub(crate) fn comp_host_link_cast(&mut self, uid: Uid, name: &str) -> Option<bool> {
        let t = self.comp_tpl(uid)?;
        if !self.world.alive[uid as usize] {
            return None;
        }
        let i = (0..self.comp_n(t)).find(|&i| self.comp_active(uid, t, i) && matches!(&self.comp_ability(t, i).kind, CKind::HostLink { name: n, .. } if n == name))?;
        let CKind::HostLink { rehit, .. } = self.comp_ability(t, i).kind else { return None };
        let host = self.world.host[uid as usize].filter(|&h| self.world.alive[h as usize]);
        let Some(h) = host else { return Some(false) };
        if self.world.comp[uid as usize].as_ref().is_some_and(|s| s.link.iter().any(|l| l.0 as usize == i)) {
            return Some(true);
        }
        let added = self.host_link_hit(uid, t, i, h);
        if let Some(st) = self.world.comp[uid as usize].as_mut() {
            st.link.push((i as u16, h, rehit, added));
        }
        Some(true)
    }

    /// C26: one lasso hit -- the ability's `_activeBuffs` on the host.
    fn host_link_hit(&mut self, uid: Uid, t: usize, i: usize, h: Uid) -> Vec<u32> {
        let mut out = Vec::new();
        for spec in self.comp_specs[t][i].main.clone() {
            if let Some(b) = self.add_buff(spec, h, Some(uid)) {
                out.push(b);
            }
        }
        out
    }

    /// C26: the links of `uid` tick (re-hit) or stop (host / owner gone).
    fn host_link_update(&mut self, uid: Uid, t: usize) {
        let Some(st) = self.world.comp[uid as usize].as_ref() else { return };
        if st.link.is_empty() {
            return;
        }
        let links = std::mem::take(&mut self.world.comp[uid as usize].as_mut().unwrap().link);
        let mut keep = Vec::new();
        for (i, h, left, mut held) in links {
            if !self.world.alive[uid as usize] || !self.world.alive[h as usize] {
                self.host_link_stop(t, i as usize, held);
                continue;
            }
            let CKind::HostLink { rehit, .. } = self.comp_ability(t, i as usize).kind else { continue };
            let left = left - self.dt;
            if left <= Fp::ZERO {
                held.extend(self.host_link_hit(uid, t, i as usize, h));
                keep.push((i, h, rehit, held));
            } else {
                keep.push((i, h, left, held));
            }
        }
        if let Some(st) = self.world.comp[uid as usize].as_mut() {
            st.link.extend(keep);
        }
    }

    /// C26: a link stops -- `_detachAllBuffsWhenStopped` removes the buffs
    /// it added that still run.
    fn host_link_stop(&mut self, t: usize, i: usize, held: Vec<u32>) {
        let CKind::HostLink { detach, .. } = self.comp_ability(t, i).kind else { return };
        if !detach {
            return;
        }
        for b in held {
            if !self.buffs.insts[b as usize].finished {
                self.remove_buff(b, "lasso_stopped");
            }
        }
    }

    /// Owner's update slot: auras, blocked toggles.
    pub(crate) fn comp_update(&mut self, uid: Uid) {
        self.unique_update(uid);
        let Some(t) = self.comp_tpl(uid) else { return };
        let order = match self.comp_order_for_owner(uid,t) {
            Ok(order)=>order,
            Err(reason)=>{self.refuse(crate::backend::Mech::ModeAttack,reason);return;}
        };
        // C26: host links.
        self.host_link_update(uid, t);
        //  snapshots the ListSet once before the ability loop. A child
        // attached inside its parent callback joins the next snapshot only.
        // 假设： This is the existing component slot, not the full
        // Entity cached iterator (attack/common/skill identities remain separate).
        let grouped=self.world.comp[uid as usize].as_ref().is_some_and(|s|!s.toggle_attached.is_empty());
        let cached:Vec<_>=order.into_iter().filter(|&i|!grouped||self.comp_active(uid,t,i)).collect();
        for i in cached {
            if !self.comp_active(uid, t, i) {
                continue;
            }
            match self.comp_ability(t, i).kind {
                CKind::Aura { lifecycle, range, filter, exclude_self, prof_mask, rarity_mask, .. } => {
                    // Native 30-tick _UpdateTargetMap is guarded by
                    // controller.isOnline. Default/RoguelikeGameMode is
                    // false ( ARM64); offline uses only this
                    // independent forceTick PeriodicTimer.
                    let due = if lifecycle.is_some() {
                        self.world.comp[uid as usize].as_mut().and_then(|s| s.aura_timers.get_mut(i)).and_then(Option::as_mut).is_some_and(|timer| {
                            if timer.update(self.dt) { timer.next(); true } else { false }
                        })
                    } else { true };
                    if due { self.comp_aura(uid, t, i, range, filter, exclude_self, (prof_mask, rarity_mask)); }
                }
                CKind::Toggle { checker: c @ (Checker::Environment(_) | Checker::BuffPresence | Checker::Blocked { .. } | Checker::Compound { .. } | Checker::SpRatio { .. }), .. } => self.comp_toggle(uid, t, i, c),
                _ => {}
            }
        }
    }

    /// C18 cast event `ev` (AbilityStandard.Event: 2 ON_CAST_START, 3
    /// ON_CAST_END, 4 ON_SPELL_ON, 5 ON_SPELL_END) of the owner's normal
    /// attack slot `slot` (1 `_attack`, 2 `_combat`): the current mode's
    /// BuffToOwner objects on that slot (`BuffToOwner.OnEvent` ).
    /// Event 2 is preceded by every behaviour's OnCastStart (m_run cleared,
    /// ). `_AddBuffs`: nothing while the owner is
    /// dead; each `_buffs` entry to the owner, source the owner.
    pub(crate) fn comp_cast_event(&mut self, uid: Uid, slot: u8, ev: u8) {
        {}
        let Some(t) = self.comp_tpl(uid) else { return };
        // The callbacks belong to the ability that is actually casting,
        // including a false-_interruptAbilityOnDetach old-mode cast.
        let casting_mode = (self.sm_enabled(uid))
            .then_some(self.world.esm[uid as usize].cast_mode);
        //  ARM36-57: filter the child behaviour of a group only.
        // Ordinary slot callbacks retain the existing mode ownership Host.
        let group=casting_mode.and_then(|mode|self.world.enemy[uid as usize]
            .and_then(|e|self.sm_modes.get(e.template as usize))
            .and_then(|m|m.get(mode as usize))
            .and_then(|m|if slot==2 {m.combat_own.as_ref()} else {m.attack.as_ref()}))
            .is_some_and(|s|s.group.is_some());
        let receiver=if group {
            let Some(current)=casting_mode.and_then(|m|self.enemy_cast_receiver(uid,m,slot==2)) else {return};
            Some(current.path.clone())
        } else {None};
        let during_path = casting_mode.and_then(|m|self.enemy_cast_receiver(uid,m,slot==2)).map(|s|s.path.clone());
        if ev==2 {
            if let Err(why)=self.enemy_ability_start_event(uid,during_path.as_deref().unwrap_or(""),None){
                self.refuse(crate::backend::Mech::Component,why);return;
            }
        }
        if let Some(path) = during_path {
            let epoch=self.node_refusal_epoch;
            self.enemy_during_event(uid,&path,ev);
            if self.node_refusal_epoch!=epoch {return;}
        }
        for i in 0..self.comp_n(t) {
            let active = match casting_mode {
                Some(m) => self.comp_ability(t, i).mode.is_none_or(|own| own == m),
                None => self.comp_active(uid, t, i),
            };
            if !active {
                continue;
            }
            let CKind::CastBuff { slots, event, only_once, .. } = self.comp_ability(t, i).kind else { continue };
            //  L45-65: this behaviour belongs to the actual receiver.
            if receiver.as_ref().is_some_and(|path|&self.comp_ability(t,i).path!=path) {continue;}
            if slots & slot == 0 {
                continue;
            }
            if ev == 2 {
                if let Some(st) = self.world.comp[uid as usize].as_mut() {
                    st.cast_run[i] = false;
                }
            }
            if event != ev || !self.world.alive[uid as usize] {
                continue;
            }
            if only_once && self.world.comp[uid as usize].as_ref().is_some_and(|s| s.cast_run[i]) {
                continue;
            }
            //  raw C L108-120 -> L50-81 (rule engine): propagate a nested
            // action Host failure instead of skipping this buff then success.
            for spec in self.comp_specs[t][i].main.clone() {
                let epoch = self.node_refusal_epoch;
                self.add_buff(spec, uid, Some(uid));
                if self.node_refusal_epoch != epoch { return; }
            }
            if let Some(st) = self.world.comp[uid as usize].as_mut() {
                st.cast_run[i] = true;
            }
        }
    }

    /// C22 (`1`): cast event `ev` of the owner's enemy skill
    /// ability at `path` -- the BuffToOwner objects on that skill object
    /// (CastBuff `slots` 4, compile_skill_cast), as `comp_cast_event`.
    pub(crate) fn comp_skill_cast_event(&mut self, uid: Uid, path: &str, ev: u8) {
        if ev==2 {
            let family=self.world.enemy[uid as usize].and_then(|e|crate::enemy_skill_objects::objects(&self.level.enemies[e.template as usize].prefab))
                .and_then(|objects|objects.iter().find(|o|o.path==path)).map(|o|o.settings.family_mask as u32);
            if let Err(why)=self.enemy_ability_start_event(uid,path,family){self.refuse(crate::backend::Mech::Component,why);return;}
        }
        let epoch=self.node_refusal_epoch;
        self.enemy_during_event(uid,path,ev);
        if self.node_refusal_epoch!=epoch {return;}
        let Some(t) = self.comp_tpl(uid) else { return };
        for i in 0..self.comp_n(t) {
            let a = self.comp_ability(t, i);
            let CKind::CastBuff { slots: 4, event, only_once, .. } = a.kind else { continue };
            if a.path != path || !self.comp_active(uid, t, i) {
                continue;
            }
            if ev == 2 {
                if let Some(st) = self.world.comp[uid as usize].as_mut() {
                    st.cast_run[i] = false;
                }
            }
            if event != ev || !self.world.alive[uid as usize] {
                continue;
            }
            if only_once && self.world.comp[uid as usize].as_ref().is_some_and(|s| s.cast_run[i]) {
                continue;
            }
            //  raw C L108-120 -> L50-81 (rule engine): propagate a nested
            // action Host failure instead of skipping this buff then success.
            for spec in self.comp_specs[t][i].main.clone() {
                let epoch = self.node_refusal_epoch;
                self.add_buff(spec, uid, Some(uid));
                if self.node_refusal_epoch != epoch { return; }
            }
            if let Some(st) = self.world.comp[uid as usize].as_mut() {
                st.cast_run[i] = true;
            }
        }
    }

    ///  L50-84: checkActivate=false searches the data-bound list,
    /// with exact skillKey equality and no GameObject activity test. The
    /// admitted node path rejects checkActivate=true ( L90-97).
    pub(crate) fn comp_enemy_skill(&mut self, uid: Uid, name: &str) -> Option<usize> {
        let t = self.comp_tpl(uid)?;
        {}
        let template = self.level.enemies.get(t)?;
        let mode=self.world.comp[uid as usize].as_ref().filter(|s|s.mode_known&&s.mode_present).map(|s|s.mode);
        match crate::enemy_skill_objects::lookup_component_in_mode(template, name,mode) {
            Ok(index) => index,
            Err(why) => {
                let detail = format!("{}:{name}: {why}", template.prefab);
                self.refuse(crate::backend::Mech::EnemySkill, detail);
                None
            }
        }
    }

    /// After a packet hit `dst` (alive): HP-ratio toggles.
    pub(crate) fn comp_on_damaged(&mut self, dst: Uid) {
        let Some(t) = self.comp_tpl(dst) else { return };
        for i in 0..self.comp_n(t) {
            if !self.comp_active(dst, t, i) {
                continue;
            }
            if let CKind::Toggle { checker: c @ Checker::HpRatio { .. }, .. } = self.comp_ability(t, i).kind {
                self.comp_toggle(dst, t, i, c);
            }
        }
    }

    /// OnSpellStart/OnCastOnTarget (/): capture this
    /// ability's own active list before callbacks can change its mode.
    pub(crate) fn comp_normal_attack_buffs(&self, src: Uid, path: &str) -> Vec<SpecId> {
        let Some(t) = self.comp_tpl(src) else { return Vec::new() };
        (0..self.comp_n(t)).filter(|&i| {
            let a = self.comp_ability(t, i);
            a.path == path && matches!(a.class.as_str(), "MeleeAttack" | "MultiMeleeAttack" | "RangedAttack")
                && matches!(a.kind, CKind::AttachOnHit { .. })
        }).flat_map(|i| self.comp_specs[t][i].main.iter().copied()).collect()
    }

    /// After the owner's normal-attack packet hit `target`.
    pub(crate) fn comp_on_attack_hit(&mut self, src: Uid, target: Uid) {
        self.comp_on_attack_hit_impl(src, target, false, 1);
    }

    pub(crate) fn comp_on_attack_hit_attachments(&mut self, src: Uid, target: Uid) {
        self.comp_on_attack_hit_impl(src, target, true, 1);
    }

    pub(crate) fn comp_on_attack_family_hit(&mut self,src:Uid,target:Uid,normal_applied:bool,family:u8){
        self.comp_on_attack_hit_impl(src,target,normal_applied,family);
    }
    /// AbilityAttachment.Apply after the family test: the target validator (TargetOptions incl. the
    /// advanced abnormal-flag filters), then Dice(prob) when prob >= 0.
    pub(crate) fn attach_gate_passes(&mut self, src: Uid, target: Uid, g: &crate::component::AttachGate, family: u8) -> bool {
        if g.family & family == 0 { return false; }
        if let Some(v) = &g.validator { if !self.aura_validator_matches(src, target, v) { return false; } }
        if let Some(p) = g.prob { if !self.roll(p) { return false; } }
        true
    }

    fn comp_on_attack_hit_impl(&mut self, src: Uid, target: Uid, normal_already_applied: bool, family:u8) {
        self.operator_attachments_hit(src, target, family);
        let Some(t) = self.comp_tpl(src) else { return };
        for i in 0..self.comp_n(t) {
            if !self.world.alive[target as usize] {
                return;
            }
            if !self.comp_active(src, t, i) {
                continue;
            }
            if normal_already_applied && matches!(self.comp_ability(t, i).class.as_str(), "MeleeAttack" | "MultiMeleeAttack" | "RangedAttack") {
                continue;
            }
            if self.world.comp[src as usize].as_ref().is_some_and(|s|s.detached_hit_attachments.contains(&i)){continue;}
            if t<self.level.enemies.len() && self.level.enemies[t].comp.attachment_families.get(&self.comp_ability(t,i).path).is_some_and(|mask|mask&family==0){continue;}
            if let CKind::AttachOnHit { gate: Some(g), .. } = &self.comp_ability(t, i).kind {
                let g = g.clone();
                if !self.attach_gate_passes(src, target, &g, family) { continue; }
            }
            if let CKind::AttachOnHit { .. } = self.comp_ability(t, i).kind {
                for spec in self.comp_specs[t][i].main.clone() {
                    self.add_buff(spec, target, Some(src));
                }
            }
        }
    }

    /// The unit is in RebornState (C7 RebornTalent).
    #[inline]
    pub(crate) fn reborning(&self, uid: Uid) -> bool {
        self.world.comp[uid as usize].as_ref().is_some_and(|c| c.reborn_left.is_some())
    }

    /// C7 RebornTalent, Unit.OnHpZero -> CheckReborn: while the respawn
    /// count is below the maximum the owner fake-dies (true) instead of
    /// dying: release blocking capacity, clear nonretained buffs, then run
    /// the authored timer/handle and resulting mode through the same Host.
    pub(crate) fn comp_try_fake_death(&mut self, uid: Uid, by: Option<Uid>) -> bool {
        self.comp_begin_reborn(uid,by,false,false)
    }

    pub(crate) fn comp_manual_reborn(&mut self, uid: Uid, force: bool) -> bool {
        self.comp_begin_reborn(uid,None,true,force)
    }

    fn comp_begin_reborn(&mut self, uid: Uid, by: Option<Uid>, manual: bool, force: bool) -> bool {
        if !self.world.alive.get(uid as usize).copied().unwrap_or(false) || self.reborning(uid) {return false;}
        let Some(t) = self.comp_tpl(uid) else { return false };
        let u = uid as usize;
        let Some(i) = (0..self.comp_n(t)).find(|&i| self.comp_active(uid, t, i) &&
            matches!(&self.comp_ability(t,i).kind,CKind::Reborn{handle,..} if handle.as_ref().is_some_and(|c|c.manual)==manual)) else {
            return false;
        };
        let CKind::Reborn { max, duration, handle, .. } = self.comp_ability(t, i).kind.clone() else { return false };
        if handle.as_ref().is_some_and(|c|!self.enemy_reborn_valid(uid,c)) {return false;}
        let cnt = self.world.comp[u].as_ref().map(|s| s.reborn_cnt).unwrap_or(0);
        if !force && max >= 0 && i64::from(cnt) >= max {
            return false;
        }
        if let Some(st) = self.world.comp[u].as_mut() {
            st.reborn_cnt = cnt + 1;
            st.reborn_left = Some(duration);
            st.reborn_ab = i as u16;
            st.reborn_failed = false;
        }
        // [STUB RebornTalent] Publish before cleanup callbacks: their state
        // predicates and nested lethal packets observe this same transition.
        self.release_block(uid);
        self.enemy_casting_interrupt(uid,None);
        self.set_reborn_state_modifier(uid,true);
        self.physics_aura_fake_death(uid);
        self.global_aura_fake_death(uid);
        self.enemy_reborn_clear(uid,handle.as_deref());
        if !self.world.alive[u] {return true;}
        self.live_enemies.retain(|&x| x != uid);
        self.reborning_units.push(uid);
        if let Some(config)=handle.as_ref(){if !self.enemy_reborn_cast(uid,config){
            self.world.comp[u].as_mut().unwrap().reborn_failed=true;
            self.refuse(crate::backend::Mech::Component,"RebornTalent handle ability could not start".into());
        }}
        let (me, killer) = (self.world.uref(uid), by.map(|k| self.world.uref(k)));
        let hp = self.world.hp[u];
        self.emit(crate::event::Kind::FakeDeath, Some(me), killer, || {
            let mut logic = serde_json::Map::new();
            logic.insert("duration".into(), fpj(duration));
            logic.insert("respawn_cnt".into(), serde_json::json!(cnt + 1));
            logic.insert("max_respawn_cnt".into(), serde_json::json!(max));
            let mut pre = serde_json::Map::new();
            pre.insert("hp".into(), fpj(hp));
            crate::event::Payload::Raw { logic, pre, post: Default::default() }
        });
        true
    }

    /// RebornState.OnTick in the owner's update slot: remaining >= dt ->
    /// remaining -= dt; else Enemy.DoReborn (HP, `_buffs`, skills Init, FSM
    /// restart) and the unit is live again.
    pub(crate) fn comp_reborn_tick(&mut self, uid: Uid) {
        if !self.world.alive[uid as usize] || !self.reborning(uid) {return;}
        if self.world.comp[uid as usize].as_ref().is_some_and(|s|s.reborn_failed) {return;}
        self.physics_aura_reborning_tick(uid);
        let u = uid as usize;
        // [STUB RebornTalent/Entity.OnTick] The rebirth handle's periodic
        // owner Buffs still cross the ordinary entity boundary before its
        // ability/lifetime tick, even while absent from the live enemy list.
        if self.entity_tick_order_enabled()&&!self.entity_after_fsm(uid){return;}
        self.enemy_casting_tick(uid);
        self.enemy_reborn_recharge(uid);
        let Some(st) = self.world.comp[u].as_mut() else { return };
        let Some(left) = st.reborn_left else { return };
        if left >= self.dt {
            st.reborn_left = Some(left - self.dt);
            return;
        }
        let i = st.reborn_ab as usize;
        let Some(t) = self.comp_tpl(uid) else { return };
        let CKind::Reborn { hp_ratio, handle, .. } = self.comp_ability(t, i).kind.clone() else { return };
        if handle.as_ref().is_some_and(|c|!c.finish_ability&&!c.detach_ability&&!self.enemy_reborn_cast_done(uid,c)){return;}
        if let Some(config)=handle.as_ref(){self.enemy_reborn_finish(uid,config);}
        if !self.world.alive[u] {return;}
        let epoch=self.node_refusal_epoch;
        if let Some(mode)=handle.as_ref().filter(|c|c.ability_path.is_none()).and_then(|c|c.mode) {self.comp_switch_mode(uid,mode,"reborn");}
        if self.node_refusal_epoch!=epoch {
            if let Some(st)=self.world.comp[u].as_mut(){st.reborn_failed=true;}
            return;
        }
        if !self.world.alive[u] {return;}
        self.world.comp[u].as_mut().unwrap().reborn_left=None;
        self.set_reborn_state_modifier(uid,false);
        let pre = self.world.hp[u];
        self.world.hp[u] = self.world.stats[u].max_hp.mul(hp_ratio);
        self.reattach_fan_enemy_relics(uid);
        // SwitchMode(_modeIndex): outside `_modes` (compile rule) -> no change.
        for spec in self.comp_specs[t][i].main.clone() {
            self.add_buff(spec, uid, Some(uid));
        }
        // EnemySkill.Init; StateMachine.Start 假设：.
        self.world.enemy_sp[u] = Fp::ZERO;
        let interval = crate::systems::scheduler::attack_interval(self.world.attrs[u].get(crate::attributes::Attr::BaseAttackTime), self.world.attrs[u].get(crate::attributes::Attr::AttackSpeed));
        if let Some(a) = self.world.attack[u].as_mut() {
            a.timer = crate::world::PeriodicTimer::new_ready(interval);
        }
        if self.world.steer[u].is_some() {
            let key = self.level.enemies[t].prefab.clone();
            match crate::prefab::get().enemy(&key).and_then(|p| p.move_controller(&key)) {
                Some(Ok(f)) => {
                    let p = self.world.pos[u];
                    let mut st = crate::steering::MoveState::reset(crate::steering::V2 { x: p.0.to_f64() as f32, y: p.1.to_f64() as f32 }, f);
                    st.sep = crate::prefab::get().enemy(&key).and_then(|p| p.separation(&key));
                    self.world.steer[u] = Some(st);
                }
                Some(Err(why)) => self.refuse(crate::backend::Mech::Steering, why),
                None => {}
            }
        }
        self.reborning_units.retain(|&x| x != uid);
        self.physics_aura_reborn(uid);
        self.global_aura_on_reborn(uid);
        let at = self.live_enemies.partition_point(|&x| x < uid);
        if !self.live_enemies.contains(&uid) {self.live_enemies.insert(at, uid);}
        let me = self.world.uref(uid);
        let hp = self.world.hp[u];
        self.emit(crate::event::Kind::Reborn, Some(me), None, || {
            let mut logic = serde_json::Map::new();
            logic.insert("hp_ratio".into(), fpj(hp_ratio));
            let mut a = serde_json::Map::new();
            a.insert("hp".into(), fpj(pre));
            let mut b = serde_json::Map::new();
            b.insert("hp".into(), fpj(hp));
            crate::event::Payload::Raw { logic, pre: a, post: b }
        });
    }

    /// Owner disposal runs the same native GlobalAura detach contract as
    /// wrapper/mode detach, including the asset's removal switches.
    pub(crate) fn comp_on_death(&mut self, dead: Uid) {
        self.enemy_energy_detach(dead,None);
        self.hold_body_finish(dead);
        self.unique_detach(dead,None);
        self.reborning_units.retain(|&u|u != dead);
        if let Some(st)=self.world.comp[dead as usize].as_mut(){st.reborn_left=None;}
        self.casting_sui_owner_finished(dead);
        self.enemy_casting_interrupt(dead,None);
        if let Err(why)=self.enemy_transport_finish(dead) {self.refuse(crate::backend::Mech::Component,why);}
        self.enemy_during_clear(dead,None);
        self.common_owner_killed(dead);
        if let Some(t) = self.comp_tpl(dead) {
            for i in 0..self.comp_n(t) {
                if matches!(self.comp_ability(t, i).kind, CKind::Aura { .. }) {
                    self.comp_detach(dead, i);
                }
            }
        }
        if let Some(st) = self.world.comp[dead as usize].as_mut() {
            let aura = std::mem::take(&mut st.aura);
            for (_, _, b) in aura {
                self.remove_buff(b, "aura_source_gone");
            }
        }
        // C26: the dead owner's lasso links stop.
        if let (Some(t), Some(st)) = (self.comp_tpl(dead), self.world.comp[dead as usize].as_mut()) {
            let links = std::mem::take(&mut st.link);
            for (i, _, _, held) in links {
                self.host_link_stop(t, i as usize, held);
            }
        }
    }

    fn comp_native_hp_config(&self, uid: Uid, i: usize) -> Result<(usize, crate::g3d_hp_checker::HpCheckerConfig, bool), String> {
        // Entity.OnTick -> _UpdateCachedAbilities: the
        // checker is the owning ability's OnTick, dispatched from
        // Battle::native_hp_tail (enemy and operator ability tails) once per

        // `--enable-g3d-hp-checker` requirement.
        {}
        if uid as usize >= self.world.alive.len() { return Err(format!("HpRatioToggleChecker owner {uid} missing")); }
        {}
        let t = self.comp_tpl(uid).ok_or_else(|| format!("HpRatioToggleChecker owner {uid} has no component table"))?;
        if i >= self.comp_n(t) { return Err(format!("HpRatioToggleChecker ability {uid}/{i} missing")); }
        let CKind::Toggle { checker: Checker::NativeHpRatio { config, detach_false }, .. } = self.comp_ability(t, i).kind else {
            return Err(format!("HpRatioToggleChecker ability {uid}/{i} is not a native HP checker"));
        };
        config.require_host()?;
        Ok((t, config, detach_false))
    }

    /// Actual Checker.SetData/LoadData lifecycle. Attach never calls this
    /// again for an already-loaded checker, preserving the once latch.
    pub(crate) fn comp_load_native_hp_checker(&mut self, uid: Uid, i: usize) -> Result<(), String> {
        let (t, _, _) = self.comp_native_hp_config(uid, i)?;
        let n = self.comp_n(t);
        let st = self.world.comp.get_mut(uid as usize).and_then(Option::as_mut)
            .ok_or_else(|| format!("HpRatioToggleChecker state {uid}/{i} absent at SetData"))?;
        st.native_hp.resize(n, None);
        let next_active = st.native_hp[i].map(|s| s.next_active).unwrap_or(Fp::ZERO);
        st.native_hp[i] = Some(crate::g3d_hp_checker::HpCheckerState { has_changed: false, next_active });
        Ok(())
    }

    fn comp_attach_native_hp_checker(&mut self, uid: Uid, i: usize) -> Result<(), String> {
        let (_, config, _) = self.comp_native_hp_config(uid, i)?;
        if !self.world.comp.get(uid as usize).and_then(Option::as_ref)
            .is_some_and(|s| s.native_hp.get(i).is_some_and(Option::is_some)) {
            self.comp_load_native_hp_checker(uid, i)?;
        }
        let u = uid as usize;
        // DoAttach writes false without invoking OnToggleChanged.
        let st = self.world.comp[u].as_mut().ok_or_else(|| format!("HpRatioToggleChecker state {uid}/{i} missing at attach"))?;
        *st.on.get_mut(i).ok_or_else(|| format!("HpRatioToggleChecker toggled slot {uid}/{i} missing"))? = false;
        let initial = config.initial(self.world.alive[u], self.world.hp[u], self.world.stats[u].max_hp)?;
        let pre_time = if initial { self.play_time } else { self.play_time + Fp::from_f32(config.delay) };
        self.world.comp[u].as_mut().unwrap().native_hp[i].as_mut().unwrap().next_active = pre_time;
        self.comp_set_native_hp_toggle(uid, i, initial, true)?;
        Ok(())
    }

    fn comp_clear_native_hp_passives(&mut self, uid: Uid, i: usize) -> Result<(), String> {
        let st = self.world.comp.get_mut(uid as usize).and_then(Option::as_mut)
            .ok_or_else(|| format!("HpRatioToggleChecker state {uid}/{i} missing at ClearPassiveBuffs"))?;
        let (mine, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut st.held).into_iter().partition(|(a, _)| *a as usize == i);
        st.held = keep;
        for (_, buff) in mine {
            let epoch = self.node_refusal_epoch;
            self.remove_buff(buff, "toggle_off");
            if self.node_refusal_epoch != epoch {
                return Err(format!("HpRatioToggleChecker {uid}/{i} ClearPassiveBuffs callback refused"));
            }
        }
        Ok(())
    }

    fn comp_detach_native_hp_checker(&mut self, uid: Uid, i: usize) -> Result<(), String> {
        let (_, _, detach_false) = self.comp_native_hp_config(uid, i)?;
        // Base OnDetached clears held passive buffs. Checker.OnDetached is
        // ordinary no-op; neither this nor DoDetach clears has_changed.
        self.comp_clear_native_hp_passives(uid, i)?;
        if detach_false { self.comp_set_native_hp_toggle(uid, i, false, true)?; }
        Ok(())
    }

    /// Same ability identity throughout a synchronous OnToggleChanged.
    ///  commits bool -> callback using OLD nextActiveTime -> reads
    /// now/restoreDelay and writes nextActiveTime to this same slot.
    pub(crate) fn comp_set_native_hp_toggle(&mut self, uid: Uid, i: usize, value: bool, force: bool) -> Result<bool, String> {
        let (t, config, _) = self.comp_native_hp_config(uid, i)?;
        let u = uid as usize;
        let st = self.world.comp[u].as_ref().ok_or_else(|| format!("HpRatioToggleChecker state {uid}/{i} missing at setter"))?;
        let was = *st.on.get(i).ok_or_else(|| format!("HpRatioToggleChecker toggled {uid}/{i} absent"))?;
        let next_active = st.native_hp.get(i).and_then(Option::as_ref)
            .ok_or_else(|| format!("HpRatioToggleChecker {uid}/{i} has not received SetData"))?.next_active;
        if !force && was == value { return Ok(false); }
        self.world.comp[u].as_mut().unwrap().on[i] = value;
        if value {
            // Current admitted ordinary domain has no inverse/off buffs.
            // Entity.AddBuff can legitimately return None (IMMEDIATELY,
            // dropped/finished); a refused callback is a separate error.
            if self.play_time >= next_active {
                for spec in self.comp_specs[t][i].main.clone() {
                    let epoch = self.node_refusal_epoch;
                    if let Some(buff) = self.add_buff(spec, uid, Some(uid)) {
                        let st = self.world.comp[u].as_mut().ok_or_else(|| format!("HpRatioToggleChecker {uid}/{i} lost identity during AddPassiveBuffs"))?;
                        st.held.push((i as u16, buff));
                    }
                    if self.node_refusal_epoch != epoch { return Err(format!("HpRatioToggleChecker {uid}/{i} passive callback refused")); }
                }
                for spec in self.comp_specs[t][i].unmanaged.clone() {
                    let epoch = self.node_refusal_epoch;
                    self.add_buff(spec, uid, Some(uid));
                    if self.node_refusal_epoch != epoch { return Err(format!("HpRatioToggleChecker {uid}/{i} unmanaged callback refused")); }
                }
            }
        } else {
            self.comp_clear_native_hp_passives(uid, i)?;
        }
        // Do not call comp_tpl/current mode here: callbacks can switch it.
        // Captured table/slot is the original ability, whose SetData config
        // is immutable for the life of this compiled ability instance.
        let at = self.play_time + Fp::from_f32(config.delay);
        let st = self.world.comp[u].as_mut().ok_or_else(|| format!("HpRatioToggleChecker {uid}/{i} lost identity after callback"))?;
        st.native_hp.get_mut(i).and_then(Option::as_mut)
            .ok_or_else(|| format!("HpRatioToggleChecker {uid}/{i} state replaced during callback"))?.next_active = at;
        Ok(true)
    }

    /// Called by the native cached-ability iterator after the owner's
    /// Entity boundary. A damage packet never invokes this native variant.
    pub(crate) fn comp_tick_native_hp_checker(&mut self, uid: Uid, i: usize) -> Result<(), String> {
        let (t, config, _) = self.comp_native_hp_config(uid, i)?;
        if !self.comp_active(uid, t, i) { return Err(format!("HpRatioToggleChecker {uid}/{i} ticked while inactive")); }
        let u = uid as usize;
        let st = self.world.comp[u].as_ref().ok_or_else(|| format!("HpRatioToggleChecker state {uid}/{i} absent at OnTick"))?;
        let state = st.native_hp.get(i).and_then(Option::as_ref)
            .ok_or_else(|| format!("HpRatioToggleChecker {uid}/{i} tick before SetData"))?;
        if config.once && state.has_changed { return Ok(()); }
        let was = st.on[i];
        let condition = config.condition(self.world.alive[u], self.world.hp[u], self.world.stats[u].max_hp)?;
        if config.once {
            if was != condition {
                self.world.comp[u].as_mut().unwrap().native_hp[i].as_mut().unwrap().has_changed = true;
                // Source reads current toggled again after marking changed.
                let current = self.world.comp[u].as_ref().unwrap().on[i];
                self.comp_set_native_hp_toggle(uid, i, !current, false)?;
            }
        } else {
            self.comp_set_native_hp_toggle(uid, i, condition, false)?;
        }
        Ok(())
    }

    /// Narrow aggregation for hosts without the typed attachment iterator.
    /// [STUB HpRatioToggleChecker] Traverse the ordinary compiled ability
    /// order; callbacks may detach later slots, which then do not tick.
    pub(crate) fn comp_tick_native_hp_checkers(&mut self, uid: Uid) -> Result<(), String> {
        if uid as usize >= self.world.alive.len() { return Err(format!("HpRatioToggleChecker owner {uid} missing")); }
        let Some(t) = self.comp_tpl(uid) else { return Ok(()); };
        let slots: Vec<_> = (0..self.comp_n(t)).filter(|&i| self.comp_active(uid, t, i)
            && matches!(self.comp_ability(t, i).kind, CKind::Toggle { checker: Checker::NativeHpRatio { .. }, .. })).collect();
        for i in slots {if self.comp_active(uid,t,i) {self.comp_tick_native_hp_checker(uid,i)?;}}
        Ok(())
    }

    fn checker_on(&self, uid: Uid, c: Checker) -> bool {
        let u = uid as usize;
        match c {
            Checker::AirSupport{when_reached}=>{
                let reached=self.world.mover[u].is_some_and(|m|m.wait_until.is_some()
                    ||self.plans.get(m.plan as usize).and_then(Option::as_ref).and_then(|p|p.steps.get(m.step as usize))
                        .is_some_and(|step|matches!(step,crate::route::Step::WaitSeconds(_)|crate::route::Step::WaitFragment(_)|crate::route::Step::WaitWave(_))));
                reached==when_reached
            },
            Checker::Environment(_) => unreachable!("environment checkers propagate their query error in comp_toggle"),
            //  checks the inclusive SP interval, then both Character
            // attack slots when _waitForAttackFinished is set. A-9810 keeps
            // M1's existing OpCast as the slot-affecting producer.
            Checker::SpRatio {min,max,wait_attack}=>{
                //  tests owner.hasSp before reading the ratio; a
                // known absent SP controller is not a zero-SP controller.
                let has_sp=if let Some(enemy)=self.world.enemy[u]{self.level.enemies[enemy.template as usize].sp_data.is_some()}else{self.skill_state(uid).is_some()};
                if !has_sp{return false;}
                let (sp,capacity,_,_)=self.entity_sp(uid);
                let ratio=if capacity>0{sp.div(Fp::from_int(capacity)).clamp(Fp::ZERO,Fp::ONE)}else{Fp::ZERO};
                self.world.alive[u]&&ratio>=min&&ratio<=max&&(!wait_attack||self.world.op_cast[u].is_none())
            },
            Checker::BuffPresence => unreachable!("BuffPresence uses its owning ability's bound key"),
            Checker::NativeHpRatio { .. } => unreachable!("native HP checker requires its Result/identity path"),
            Checker::HpRatio { max, lt, .. } => {
                let lim = self.world.stats[u].max_hp.mul(max);
                if lt {
                    self.world.hp[u] < lim
                } else {
                    self.world.hp[u] <= lim
                }
            }
            Checker::Blocked { min, max } => {
                // BlockedToggleChecker._CheckCondition: a Character
                // owner (M1 `op` slot, tokens included) yields
                // `Character.get_blockedEnemies.Count`, every other target
                // casts the `get_isInCombat` bool (+0xad0 = slot 153) to 0/1;
                // then `cnt >= _blockMinCnt(+0x3c)` and `(_blockMaxCnt(+0x38)
                // < 0 || cnt <= _blockMaxCnt)`. The Count/block-volume gap of
                // the first arm is registered as A-6803.
                let cnt = if self.world.op[u].is_some() {
                    i64::from(self.world.blocker[u].map_or(0, |b| b.used))
                } else if self.unit_is_in_combat(uid) {
                    1
                } else {
                    0
                };
                cnt >= min && (max < 0 || cnt <= max)
            }
            // Evaluated with its timer in `comp_toggle`.
            Checker::Compound { .. } => true,
        }
    }

    /// C6 AdvancedCompoundToggleChecker: off while blocked, on again
    /// `delay` s after the block ends; on at attach (`_isInitToggled`).
    fn compound_on(&mut self, uid: Uid, i: usize, delay: Fp) -> bool {
        let u = uid as usize;
        let blocked = self.world.blocked_by[u].is_some();
        let now = self.play_time;
        let held = Fp::from_raw(i64::MAX);
        let Some(st) = self.world.comp[u].as_mut() else { return false };
        if blocked {
            st.restore_at[i] = Some(held);
            return false;
        }
        match st.restore_at[i] {
            None => true,
            Some(t) if t == held => {
                if delay <= Fp::ZERO {
                    st.restore_at[i] = None;
                    true
                } else {
                    st.restore_at[i] = Some(now + delay);
                    false
                }
            }
            Some(t) if now >= t => {
                st.restore_at[i] = None;
                true
            }
            Some(_) => false,
        }
    }

    /// Native `Unit.get_isInCombat` -- vslot +0xad0 = slot 153
    /// (`virtual-dispatch`, base 0x140 / 16 bytes per entry): the two overrides are
    /// Character = `BlockManager(+0x510).get_blockEnemyCnt > 0`
    /// (the owner holds at least one blocked enemy) and Enemy =
    /// `m_blocker != null` (the enemy itself is blocked) or its own
    /// `BlockManager.blockEnemyCnt > 0` (an enemy that blocks; M1 never gives
    /// an enemy a `Blocker`, so only the first term can hold). The base
    /// `Unit.get_isInCombat` has a null method pointer (abstract).
    /// Both override bodies start with the XLua hotfix delegate slot
    /// (static klass +0xb8, then +0x2b8 / +0xa0), which M1 has no producer
    /// for. Consumers: AdvancedCompoundToggleChecker.OnTick
    /// offset +0x22 `_disableWhenBlocked`, BlockedToggleChecker._CheckCondition
    ///  (non-Character target branch), Nodes.CheckBlocked.
    pub(crate) fn unit_is_in_combat(&self, uid: Uid) -> bool {
        let u = uid as usize;
        self.world.blocked_by[u].is_some() || self.world.blocker[u].is_some_and(|b| b.used > 0)
    }

    /// Native `Entity.get_category` (vslot +0x450 = slot 49; `virtual-dispatch`):
    /// `Unit.get_category` returns the constant 1 and covers
    /// Character / Enemy; `Token.get_category` returns
    /// `m_category(+0x574)` when non-zero, else the serialized `_category`
    /// (+0x544); `RallyPoint.get_category` returns `m_category`.
    /// `Entity.get_category` has a null method pointer (abstract).
    /// M1 keeps the serialized `_category` in `unit_meta.category` for the
    /// predefined (Token) prefabs and has no writer for `m_category`.
    pub(crate) fn unit_category(&self, uid: Uid) -> i64 {
        let m = &self.world.unit_meta[uid as usize];
        if m.predefined { m.category } else { 1 }
    }

    /// Native `Entity.get_changeableMotionMode`: MotionMode 0 when
    /// the unit is actually ground-bound, 1 when it actually levitates, else
    /// the raw `m_changeableMotionMode` (+0x94, `world.motion.mode`).
    /// `get_isActuallyGroundBound` = isGroundBound
    /// (GetAbnormalFlag(45) GROUND_BOUND) && (!isLevitate ||
    /// m_levitatePresentSeq(+0xa8) < m_groundBoundPresentSeq(+0xa0));
    /// Literal flag-45 Buffs share native counters with levitation; the
    /// newest of the two presentations determines motion until detached.
    pub(crate) fn changeable_motion_mode(&self, uid: Uid) -> i32 {
        // [STUB GROUND_BOUND] Native flag45 now has a literal producer.
        // Monotonic registrations order the literal ground-bound/levitate
        // presentation; detaching the newest one restores the prior mode.
        let mut bound=None;let mut levitate=None;
        for &b in self.buffs.by_owner.get(uid as usize).into_iter().flatten(){let i=&self.buffs.insts[b as usize];if !i.enabled||i.finished{continue;}if let Ok(flags)=self.buffs.spec_of(b).native_abnormal_flags{if flags&(1i64<<45)!=0{bound=Some(bound.map_or(b,|v:u32|v.max(b)));}if flags&(1i64<<25)!=0{levitate=Some(levitate.map_or(b,|v:u32|v.max(b)));}}}
        if bound.is_some_and(|b|levitate.is_none_or(|l|b>l)){return 0;}

        if self.world.abnormal[uid as usize] & crate::buff::ABN_LEVITATE != 0 {
            1
        } else {
            self.world.motion[uid as usize].mode
        }
    }

    /// BObject.get_isValid6b0340 reads the allocation's UID predicate,
    /// including finished objects waiting for their original pool recycle.
    pub(crate) fn unit_is_valid(&self,uid:Uid)->Result<bool,String>{
        let u=uid as usize;
        let kind=self.world.unit_meta.get(u).ok_or("BObject validity: allocation missing")?.native_kind;
        // RallyPoint derives from Trap, PropLikeStaticBlockToken from Token.
        if !matches!(kind,"Enemy"|"Character"|"Trap"|"Token"|"MapDependentTrap"|"BossHudTrap"|"RallyPoint"|"PropLikeStaticBlockToken"){
            return Err(format!("BObject validity: native allocation source for {kind} not established"));
        }
        self.world.bobject_is_valid(uid)
    }
    fn unit_is_valid_or_refuse(&mut self, uid:Uid)->bool {
        match self.unit_is_valid(uid) {
            Ok(value)=>value,
            Err(why)=>{self.refuse(crate::backend::Mech::Component,why);false},
        }
    }

    /// Native `Entity.get_isStateRunning` = `StateMachine.
    /// get_isRunning` = `_CheckValidState(m_currentStateId)`.
    /// `StateMachine.Stop` switches to -1 and is called by
    /// `Entity.FinishMe` and `Enemy.SwitchToDeadState`,
    /// so a finished unit does not run. A fake-dead (reborning) unit is in
    /// the registered REBORN 8 state (`Enemy.get_isInRebornState`
    /// reads the same state machine), so it still runs. `_CheckValidState`
    ///  has no body; the -1/registered-id reading is A-6806.
    pub(crate) fn unit_is_state_running(&self, uid: Uid) -> bool {
        self.world.alive[uid as usize] || self.reborning(uid)
    }

    /// Native `Character.get_tokenOrHostUid` = `Character.get_data
    ///  + 0xa0`, the BattleCharacterData's `tokenOrHostUniqueId`:
    /// a token carries its host's id, an independent character its own. M1
    /// stores the host uid in `unit_meta.token_host`; nothing in the current
    /// data produces a token-with-host (`tokenInsts` is empty in the level
    /// references and predefined tokens spawn with `token_host: None`), so
    /// the value is the unit's own uid until such a producer exists (A-6808).
    pub(crate) fn unit_token_or_host(&self, uid: Uid) -> Uid {
        self.world.unit_meta[uid as usize].token_host.unwrap_or(uid)
    }

    /// Native Unit state getters used by every G1 consumer.
    pub(crate) fn unit_in_attack_state(&self, uid: Uid) -> bool {
        let u=uid as usize;
        if let Some(state)=self.enemy_literal_cast_state(uid) {return state==2;}
        if self.world.op[u].is_some() { self.world.op_state[u] == 2 }
        else { self.world.enemy[u].is_some() && self.sm_enabled(uid) && self.world.esm[u].state == 2 }
    }
    pub(crate) fn unit_in_combat_state(&self, uid: Uid) -> bool {
        let u=uid as usize;
        if let Some(state)=self.enemy_literal_cast_state(uid) {return state==3;}
        if self.world.op[u].is_some() { self.world.op_state[u] == 3 }
        else { self.world.enemy[u].is_some() && self.sm_enabled(uid) && self.world.esm[u].state == 3 }
    }

    fn enemy_literal_cast_state(&self,uid:Uid)->Option<u8> {
        // [STUB EnemySkill] A real ordinary cast owns ATTACK/COMBAT until
        // end/interruption. The action slot is captured by the real start.
        self.enemy_casting_held.casts.iter().find_map(|((owner,_),c)| {
            if *owner!=uid {return None;}
            c.action_state
        })
    }

    fn comp_toggle(&mut self, uid: Uid, t: usize, i: usize, c: Checker) {
        if let Checker::Environment(check) = c {
            match self.enemy_toggle_condition(uid,check) {
                Ok(now) => {
                    let was=self.world.comp[uid as usize].as_ref().is_some_and(|s|s.on[i]);
                    if now!=was {self.comp_toggle_set(uid,t,i,now,false);}
                },
                Err(why) => self.refuse(crate::backend::Mech::Component,why),
            }
            return;
        }
        if c==Checker::BuffPresence {
            if self.world.comp[uid as usize].as_mut().unwrap().filter_ticks.entry(i).or_default().tick() {
                self.comp_buff_filter_sync(uid,t,i,false);
            }
            return;
        }
        if matches!(c, Checker::NativeHpRatio { .. }) {
            if let Err(e) = self.comp_tick_native_hp_checker(uid, i) { self.refuse(crate::backend::Mech::Component, e); }
            return;
        }
        let u = uid as usize;
        let Some(st) = self.world.comp[u].as_ref() else { return };
        let (was, latched) = (st.on[i], st.latched[i]);
        let once = matches!(c, Checker::HpRatio { once: true, .. });
        // SP-only disarm toggles are out-of-skill effects; an active ammo
        // skill keeps the ordinary attack path available and lets the toggle
        // remove that disarm through its normal off edge.
        let ammo_disarm_off = matches!(c, Checker::SpRatio { .. }) && self.ammo_active(uid)
            && matches!(self.comp_ability(t, i).kind, CKind::Toggle { ref buffs, .. } if buffs.iter().any(|b| b.abnormal & crate::buff::ABN_DISARMED != 0));
        let now = if ammo_disarm_off { false } else { match c {
            Checker::Compound { delay, checks: Some(c), .. } => {
                // A-6005: OnTick offset +0x22 (`_disableWhenBlocked`)
                // reads the owner's virtual `get_isInCombat` (+0xad0 = slot
                // 153), not a bare "is blocked" flag: Character
                // counts the enemies it blocks, Enemy is blocked
                // (`m_blocker`) or blocks. `unit_is_in_combat` carries both

                // expression (proven equal for every M1 block relation).
                let in_combat = {
                    self.unit_is_in_combat(uid)
                };
                let disabled = (c.blocked && in_combat) || (c.attack_state && self.unit_in_attack_state(uid)) || (c.combat_state && self.unit_in_combat_state(uid));
                if disabled {
                    // _SetToggledInternal(false) writes now+delay when it
                    // changes; otherwise OnTick calls UpdateNextActiveTime.
                    self.world.comp[u].as_mut().unwrap().restore_at[i] = Some(self.play_time + delay);
                    false
                } else {
                    was || self.world.comp[u].as_ref().unwrap().restore_at[i].is_none_or(|at| self.play_time >= at)
                }
            }
            Checker::Compound { delay, .. } => self.compound_on(uid, i, delay),
            _ => latched || self.checker_on(uid, c),
        } };
        if now == was {
            return;
        }
        self.comp_toggle_set(uid, t, i, now, once);
    }

    /// C6 `_disableWhenAttack`: the owner started a normal attack, so its
    /// compound toggles go off until `_restoreDelay` s later.
    pub(crate) fn comp_on_attack_start(&mut self, uid: Uid) {
        { return; }

    }

    /// AdvancedCompoundToggleChecker._OnOutputDamage:
    /// disabling follows the modifier output callback, not attack-start.
    pub(crate) fn comp_on_output_damage(&mut self, uid: Uid) {
        if !self.world.alive[uid as usize] { return; }
        let Some(t) = self.comp_tpl(uid) else { return };
        for i in 0..self.comp_n(t) {
            if !self.comp_active(uid, t, i) { continue; }
            let CKind::Toggle { checker: Checker::Compound { delay, on_attack: true, checks: Some(_c) }, .. } = self.comp_ability(t, i).kind else { continue };
            self.world.comp[uid as usize].as_mut().unwrap().restore_at[i] = Some(self.play_time + delay);
            if self.world.comp[uid as usize].as_ref().unwrap().on[i] {
                self.comp_toggle_set(uid, t, i, false, false);
            }
        }
    }

    fn comp_buff_filter_sync(&mut self, uid: Uid, t: usize, i: usize, initial: bool) {
        let CKind::Toggle { buff_filter: Some(config), .. } = &self.comp_ability(t,i).kind else {
            self.refuse(crate::backend::Mech::Component,"FilterBuffToggleChecker bound input missing".into());
            return;
        };
        // fc3bf0 / Entity736b70: isAlive is BObject validity, not HP.
        // With exclude=false the result is independent of that pure getter.
        let has=self.buffs.contains_enabled(uid,&config.key,None);
        let exclude=config.exclude;
        let now=if exclude { let valid=match self.unit_is_valid(uid) {
            Ok(value)=>value,Err(why)=>{self.refuse(crate::backend::Mech::Component,why);return;}
        }; has != valid } else {has};
        let was = self.world.comp[uid as usize].as_ref().is_some_and(|s|s.on[i]);
        if initial || now != was { self.comp_toggle_set(uid,t,i,now,false); }
    }

    fn comp_toggle_set(&mut self, uid: Uid, t: usize, i: usize, now: bool, once: bool) {
        let u = uid as usize;
        let st = self.world.comp[u].as_mut().unwrap();
        st.on[i] = now;
        if now && once {
            st.latched[i] = true;
        }
        if now {
            for spec in self.comp_specs[t][i].main.clone() {
                if let Some(b) = self.add_buff(spec, uid, Some(uid)) {
                    self.world.comp[u].as_mut().unwrap().held.push((i as u16, b));
                }
            }
            for spec in self.comp_specs[t][i].unmanaged.clone() {
                self.add_buff(spec, uid, Some(uid));
            }
        } else {
            let st = self.world.comp[u].as_mut().unwrap();
            let (mine, rest): (Vec<_>, Vec<_>) = st.held.iter().copied().partition(|(a, _)| *a as usize == i);
            st.held = rest;
            for (_, b) in mine {
                self.remove_buff(b, "toggle_off");
            }
        }
        if let Some(crate::toggle_group::Binding::Group(config))=self.comp_ability(t,i).toggle_group.clone() {
            let mut children=Vec::new();
            for (path,class) in config.children {
                let hit=(0..self.comp_n(t)).find(|&j|self.comp_ability(t,j).path == path && self.comp_ability(t,j).class == class);
                let Some(j)=hit else {
                    self.refuse(crate::backend::Mech::Component,format!("ToggleablePassiveAbilityGroup child {path}#{class} not compiled"));
                    return;
                };
                children.push(j);
            }
            // Virtual OnToggleChanged, original serialized order.
            // It runs before SetToggled updates nextActiveTime.
            for j in children { if now { self.comp_attach(uid,t,j); } else { self.comp_detach(uid,j); } }
        }
        {
            if let CKind::Toggle { checker: Checker::Compound { delay, checks: Some(_), .. }, .. } = self.comp_ability(t, i).kind {
                self.world.comp[u].as_mut().unwrap().restore_at[i] = Some(self.play_time + delay);
            }
        }
    }

    /// FilterBuffTargetValidator part of an aura's validator.
    fn passes_buffs(&self, t: usize, i: usize, target: Uid) -> bool {
        let CKind::Aura { filter_buffs, filter_exclude, .. } = &self.comp_ability(t, i).kind else { return true };
        if filter_buffs.is_empty() {
            return true;
        }
        let has = self.buffs.by_owner.get(target as usize).is_some_and(|l| {
            l.iter().any(|&b| {
                let x = &self.buffs.insts[b as usize];
                !x.finished && filter_buffs.iter().any(|k| *k == self.buffs.specs[x.spec as usize].key)
            })
        });
        has != *filter_exclude
    }

    pub(crate) fn passes(&self, owner: Uid, target: Uid, f: TargetFilter) -> bool {
        let (o, x) = (owner as usize, target as usize);
        // A-6004: TargetOptions.VerifyTarget / VerifyTargetWithout
        // CheckingTargetSide have no alive branch; a finished unit
        // leaves the candidate sets at the enumeration (UnitManager removal,
        // A-2205) and the selectors already skip `!world.alive`. This gate is

        {}
        let same = self.world.side[o] == self.world.side[x];
        if !f.side_any && !self.target_side_matches(owner, target, if f.same_side { 1 } else { 2 }) {
            return false;
        }
        // C10 TargetOptions._VerifyAdvanced: isTargetFree (other side) /
        // isAllyTargetFree (same side) when the advanced options ask.
        // Entity.get_isTargetFree: `!m_isLocated || BObject
        // .isDisappeared (+0x26)` is target-free before the abnormal test,
        // then Entity.isTargetFreeWithImmuneFlag ORs
        // GetAbnormalFlagWithImmune for flags 2 / 5 / 9 / 0x20 with immune
        // flag 0x2e and combo 3 假设：the AbnormalCombo veto and
        // the isStillMotionTargetFreeWithImmuneFlag / blockMode
        // motion comparison are not modelled.
        let ab = self.world.abnormal[x];
        let other_target_free = {
            self.world.disappeared[x] || ab & crate::buff::ABN_TARGET_FREE_SET != 0
        };
        if (f.tf && !same && other_target_free) || (f.atf && same && ab & crate::buff::ABN_ALLY_TARGET_FREE != 0) {
            return false;
        }
        // A6 g4 #3 (TargetFilter::selective): _VerifyAdvanced a40eb0 L85-97
        // -> Entity.IsStillTargetFreeWithImmuneFlag 727280 L45-50 (not
        // located or disappeared -> true) -> isTargetFreeWithImmuneFlag
        // 73aa30 L44-74 (flags 2 / 5 / 9 / 0x20 through
        // GetAbnormalFlagWithImmune 677c50), the same native query the level
        // GlobalBuff targets use (level_globals.rs verify). A query whose
        // Attributes sources are incomplete refuses (deferred to the tick).
        if let Some((flag, combo)) = f.selective {
            if !self.world.alive[x] || self.world.disappeared[x] {
                return false;
            }
            match self.native_buff_any_flag_ignoring(target, &[2, 5, 9, 32], flag, combo) {
                Ok(true) => return false,
                Ok(false) => {}
                Err(why) => {
                    self.deferred_refusals.borrow_mut().push((crate::backend::Mech::TargetFree, format!("selective target-free query: {why}")));
                    return false;
                }
            }
        }
        // A-6002: BattleUtil.VerifyTarget L40-52 reads
        // `1 << (Entity.get_changeableMotionMode & 0x1f)` and
        // `(Entity.get_category & targetCategory) > 0`. The getters are
        // Entity.get_changeableMotionMode (raw motion mode, or FLY
        // while LEVITATE [25] is present) and Entity.get_category (Unit ->

        // the pre-T06b `Enemy.flying` bit and the g2b-gated category.
        let (motion_ok, category_ok) = {
            let mode = self.changeable_motion_mode(target);
            (f.motion & (1i64 << (mode & 0x1f)) != 0, f.category & self.unit_category(target) != 0)
        };
        motion_ok && category_ok
    }

    /// C11-O operator validator masks (CKind::Aura `prof_mask` /
    /// `rarity_mask`): an operator target passes when its profession bit is
        /// target_options_source.rs: `profession & !mask == 0`) and its star bit
    /// inside the rarity mask. Non-operators pass the profession mask
    /// (TargetOptions: enemies are not characters) but fail a rarity mask
    /// (AdvancedCharacterValidator type-checks a Character first). 0 = any.
    pub(crate) fn passes_masks(&self, target: Uid, (prof, rarity): (i64, i64)) -> bool {
        if prof == 0 && rarity == 0 {
            return true;
        }
        let Some(o) = self.world.op[target as usize].as_ref() else { return rarity == 0 && !self.world.unit_meta[target as usize].actual_character };
        let tpl = &self.ops[o.template as usize];
        let pb = i64::from(crate::template::profession_bit(&tpl.profession));
        (prof == 0 || (pb != 0 && pb & !prof == 0)) && (rarity == 0 || (tpl.stars >= 1 && rarity & (1 << (tpl.stars - 1)) != 0))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn comp_aura(&mut self, owner: Uid, t: usize, i: usize, range: CRange, f: TargetFilter, exclude_self: bool, masks: (i64, i64)) {
        // Physics contacts are trigger callbacks after every unit moved
        // (enemy_aura_runtime.rs tick_physics_aura_contacts); this owner-slot
        // check sees the positions that frame-end pass already saw, so it
        // only moves a contact earlier inside the frame, never across one.
        if let CKind::Aura{physics:Some(p),..}=self.comp_ability(t,i).kind.clone(){
            if self.world.comp[owner as usize].as_ref().is_some_and(|s|s.physics_attached.get(i)==Some(&true)){
                self.physics_aura_contact(owner,t,i,range,exclude_self,&p);
            }
            return;
        }
        let me = self.world.pos[owner as usize];
        let w = self.level.width;
        let h = self.level.height;
        let bits = if range == CRange::OwnerRange { self.world.op[owner as usize].as_ref().map(|o| o.range_bits.clone()) } else { None };
        let inside = |p: (Fp, Fp)| match range {
            CRange::Global => true,
            CRange::Circle(r) => crate::route::distance(me, p) <= r,
            // AuraAbility same-object box collider: offset 0, unit static
            // scale, axis-aligned around the owner. 假设： the
            // target is tested by its map position (the circle host's
            // approximation) instead of Unity contact manifolds.
            CRange::Box { half_w, half_h } => (me.0 - p.0).abs() <= half_w && (me.1 - p.1).abs() <= half_h,
            CRange::OwnerRange => {
                let c = crate::world::World::cell_of(p);
                match &bits {
                    Some(b) if c.row >= 0 && c.col >= 0 && c.row < h && c.col < w => {
                        let i = (c.row * w + c.col) as usize;
                        b[i / 64] & (1u64 << (i % 64)) != 0
                    }
                    _ => false,
                }
            }
        };
        let native_global = matches!(self.comp_ability(t, i).kind, CKind::Aura { lifecycle: Some(_), .. });
        let mut cands: Vec<Uid> = Vec::new();
        // Native GlobalAura traverses UnitManager.allUnits, whose removal
        // swaps the last member into the vacated slot (@8049668).
        // 假设： ordinary pool notification -> OnRecycle bridge.
        if native_global {
            for &e in &self.world.registered_units {
                // A-6004: the dead leave the candidate set here, not in the
                // validator (UnitManager removal, A-2205).
                if !self.world.alive[e as usize] { continue; }
                if !(exclude_self && e == owner) && self.passes(owner,e,f) && inside(self.world.pos[e as usize]) && self.passes_buffs(t,i,e) && self.passes_masks(e,masks) && self.global_aura_matches(owner,t,i,e) { cands.push(e); }
            }
        } else {
        // C2 physical Aura retains its own collider candidate adapter.
        // A7: an AutoLoadBoxRange aura contains an enemy whose Collider2D
        // overlaps a range cell, as the attack search (combat.rs
        // op_ordinary_range_contains). P3 c10-ifrit (20261118-075711):
        // ifrit_t_1 lands on gopro at 712, the first frame its 0.1 circle
        // touches tile (7, 3) (centre y 3.59; 3.6126 at 711).
        let enemy_inside = |b: &Self, e: Uid| if range == CRange::OwnerRange { b.op_ordinary_range_contains(owner, e) } else { inside(b.world.pos[e as usize]) };
        for &e in &self.live_enemies {
            if !(exclude_self && e == owner) && self.passes(owner, e, f) && enemy_inside(self, e) && self.passes_buffs(t, i, e) {
                cands.push(e);
            }
        }
        for &o in &self.live_ops {
            if !(exclude_self && o == owner) && self.passes(owner, o, f) && inside(self.world.pos[o as usize]) && self.passes_buffs(t, i, o) && self.passes_masks(o, masks) {
                cands.push(o);
            }
        }
        }
        if self.comp_ability(t,i).class=="GloballUniqueBuffAbility"{
            if let Some(s)=self.comp_ability(t,i).selector.as_ref(){match self.find_selector_targets(owner,owner,s,&[]){Ok(v)=>cands=v,Err(e)=>{self.refuse(crate::backend::Mech::Component,e);return;}}}
        }
        let specs = self.comp_specs[t][i].main.clone();
        if native_global {
            // DealTarget's dictionary suppresses repeats even when all
            // buffs it once added have expired or the list was empty.
            let old_targets = self.world.comp[owner as usize].as_ref().map(|s| s.aura_targets.clone()).unwrap_or_default();
            let mut retained = Vec::new();
            for (a, target) in old_targets.into_iter().rev() {
                if a as usize != i || cands.contains(&target) { retained.push((a, target)); }
            }
            retained.reverse();
            let old_buffs = self.world.comp[owner as usize].as_ref().map(|s| s.aura.clone()).unwrap_or_default();
            let mut retained_buffs = Vec::new();
            let mut removed_buffs = Vec::new();
            for (a, target, b) in old_buffs.into_iter().rev() {
                if a as usize != i || retained.contains(&(a, target)) { retained_buffs.push((a, target, b)); }
                else { removed_buffs.push(b); }
            }
            retained_buffs.reverse();
            if let Some(st) = self.world.comp[owner as usize].as_mut() {
                st.aura = retained_buffs;
                st.aura_targets = retained;
            }
            for b in removed_buffs { self.remove_buff(b,"aura_leave"); }
            for target in cands { self.global_aura_deal_target(owner,t,i,target); }
            return;
        }
        // [STUB TargetRootTileValidator] Collision range alone is insufficient:
        // Crash affects ground units on the moving owner's real map tile.
        if self.level.enemies.get(t).is_some_and(|tpl|tpl.comp.root_tile_auras.contains(&self.comp_ability(t,i).path)) {
            let cell = crate::world::World::cell_of(me);
            cands.retain(|&target| self.level.tile(cell).is_some()
                && crate::world::World::cell_of(self.world.pos[target as usize]) == cell);
        }
        let have = self.world.comp[owner as usize].as_ref().map(|s| s.aura.clone()).unwrap_or_default();
        let mut keep: Vec<(u16, Uid, u32)> = Vec::new();
        let mut have = have;
        if native_global { have.reverse(); }
        for (a, target, b) in have {
            if a as usize != i {
                keep.push((a, target, b));
                continue;
            }
            let spec = self.buffs.insts[b as usize].spec;
            if cands.contains(&target) && specs.contains(&spec) && !self.buffs.insts[b as usize].finished {
                keep.push((a, target, b));
            } else {
                self.remove_buff(b, "aura_leave");
            }
        }
        if native_global { keep.reverse(); }
        for &target in &cands {
            for &spec in &specs {
                if keep.iter().any(|&(a, x, b)| a as usize == i && x == target && self.buffs.insts[b as usize].spec == spec) {
                    continue;
                }
                if let Some(b) = self.add_independent_buff(spec, target, Some(owner)) {
                    keep.push((i as u16, target, b));
                }
            }
        }
        if let Some(st) = self.world.comp[owner as usize].as_mut() {
            st.aura = keep;
        }
    }

    /// EventPool UNIT_BORN / RALLY_POINT_REBORN: GlobalAuraAbility deals
    /// the new entity immediately, independently of its periodic timer.
    pub(crate) fn global_aura_on_unit_born(&mut self, target: Uid) {
        let owners: Vec<Uid> = (0..self.world.len() as Uid).filter(|&u| self.world.alive[u as usize] && self.world.comp[u as usize].is_some()).collect();
        for owner in owners {
            let Some(t) = self.comp_tpl(owner) else { continue };
            for i in 0..self.comp_n(t) {
                if !self.comp_active(owner, t, i) { continue; }
                let CKind::Aura { lifecycle: Some(g), .. } = self.comp_ability(t, i).kind else { continue };
                if g.only_started && target != owner { continue; }
                self.global_aura_deal_target(owner, t, i, target);
            }
        }
    }

    /// GlobalAuraAbility._OnMapLayerChanged L42-58: `_ClearBuffs(this)`
    /// first, then `DealTarget` over `UnitManager.allUnits`. DoAttach
    ///  L125-134 subscribes it to the owner entity's
    /// ON_MAP_LAYER_CHANGED (entity event 0x1f) only when
    /// `_onlyDetectCurrentMapLayer` (+0x137) is set; DoDetach L92-101
    /// unsubscribes it with the same delegate. 假设： M1 has no
    /// MapLayer producer (every unit is NONE 0), so nothing calls this yet.
    pub fn global_aura_on_map_layer_changed(&mut self, owner: Uid) {
        let Some(t) = self.comp_tpl(owner) else { return };
        for i in 0..self.comp_n(t) {
            let CKind::Aura { lifecycle: Some(g), .. } = self.comp_ability(t, i).kind else { continue };
            // No subscription without the flag (and none once detached).
            if !g.only_current_layer || !self.comp_active(owner, t, i) { continue; }
            self.global_aura_clear_buffs(owner, i, g);
            let all: Vec<Uid> = self.world.registered_units.clone();
            for target in all {
                if !self.world.alive[target as usize] { continue; }
                self.global_aura_deal_target(owner, t, i, target);
            }
        }
    }

    /// `_ClearBuffs` L120-193, as much of it as `_OnMapLayerChanged`
    /// depends on: the ability's target map / target list rows are dropped
    /// unconditionally; a target's buff instance is removed only when
    /// `_removeBuffWhenAbilityDetached` (+0x134) is set and, with
    /// `_removeBuffIncludeReborning` (+0x135) 1, only when the target is
    /// valid and still running (L195-211).
    pub(crate) fn global_aura_clear_buffs(&mut self, owner: Uid, i: usize, g: crate::component::GlobalAuraLifecycle) {
        let mut gone = Vec::new();
        if let Some(st) = self.world.comp[owner as usize].as_mut() {
            let (rows, keep) = std::mem::take(&mut st.aura).into_iter().partition(|(a, _, _)| *a as usize == i);
            st.aura = keep;
            st.aura_targets.retain(|(a, _)| *a as usize != i);
            gone = rows;
        }
        if !g.remove_on_detach {
            return;
        }
        let mut remove: Vec<u32> = Vec::new();
        for (_, target, b) in gone {
            let ok = {
                !g.include_reborning || (self.unit_is_state_running(target) && self.unit_is_valid_or_refuse(target))
            };
            if ok {
                remove.push(b);
            }
        }
        for b in remove {
            self.remove_buff(b, "aura_layer");
        }
    }

    /// GlobalAuraAbility.DealTarget: retain target identity separately
    /// from buff uids, even if no buff is added or all later finish.
    pub(crate) fn global_aura_deal_target(&mut self, owner: Uid, t: usize, i: usize, target: Uid) {
        let CKind::Aura { lifecycle: Some(g), range, filter, exclude_self, prof_mask, rarity_mask, .. } = self.comp_ability(t, i).kind else { return };
        if !self.world.alive[target as usize] || !self.global_aura_matches(owner,t,i,target) || range != CRange::Global || (exclude_self && target == owner) || !self.passes(owner, target, filter) || !self.passes_masks(target, (prof_mask, rarity_mask)) || !self.passes_buffs(t, i, target) { return; }
        if self.world.comp[owner as usize].as_ref().is_some_and(|s| s.aura_targets.contains(&(i as u16, target)) || (g.once && s.aura_seen.contains(&(i as u16,target)))) { return; }
        // Publish target identity before ON_BUFF_START callbacks. A nested
        // attribute refresh or summon birth must see the pending attachment.
        if let Some(st) = self.world.comp[owner as usize].as_mut() {
            st.aura_targets.push((i as u16,target));
            if g.once {st.aura_seen.push((i as u16,target));}
        }
        for spec in self.comp_specs[t][i].main.clone() {
            if let Some(b) = self.add_independent_buff(spec, target, Some(owner)) {
                if self.world.comp[owner as usize].as_ref().is_some_and(|s|s.aura_targets.contains(&(i as u16,target)) && s.physics_attached.get(i)==Some(&true)) {
                    self.world.comp[owner as usize].as_mut().unwrap().aura.push((i as u16,target,b));
                } else if g.remove_on_detach {self.remove_buff(b,"aura_detached_during_start");}
            }
        }
    }
}
