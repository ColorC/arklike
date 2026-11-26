//! [STUB ActiveBuffAbility/AuraAbility] Text controls use the ordinary Buff,
//! damage, attack cooldown, skill SP and removal paths.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{self, BuffSpec, SourceKind},
    crowd_control::{Plan, Style},
    data::DamageType,
    event::Sink,
    fp::Fp,
    world::{Uid, World},
};
use std::{collections::BTreeMap, sync::Arc};
#[derive(Default)]
pub struct Runtime {
    active: BTreeMap<Uid, State>,
    zones: Vec<Zone>,
    waking: Vec<Wake>,
    silenced: BTreeMap<Uid, Vec<usize>>,
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    fn battle() -> Battle<crate::event::NullSink> {
        let d = crate::data::GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let mut s: crate::snapshot::Snapshot = serde_json::from_str(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        s.deploy_script.clear();
        s.skill_script.clear();
        let mut b = Battle::new(&d, &s, crate::event::NullSink, false).unwrap();
        b.sched.done = true;
        let route=b.plans.iter().position(Option::is_some).unwrap();
        b.spawn_enemy(0, route, Fp::ZERO, Fp::ZERO, (0, 0, 0));
        b
    }
    #[test]
    fn literal_control_immunity_and_combo_immunity_are_distinct() {
        let mut b = battle();
        let t = b.live_enemies[0];
        b.world.state_immune[t as usize] = buff::ABN_STUNNED;
        assert!(b.literal_cc_status(t, t, "stun", Fp::ONE).is_none());
        assert!(b.literal_cc_status(t, t, "sleep", Fp::ONE).is_some());
        b.world.state_immune[t as usize] = 0;
        b.world.combo_immune_base[t as usize] = 1;
        assert!(b.literal_cc_status(t, t, "sleep", Fp::ONE).is_none());
        assert!(b.literal_cc_status(t, t, "root", Fp::ONE).is_some());
    }
    #[test]
    fn cold_reduces_attack_speed_and_second_cold_freezes_with_resistance_loss() {
        let mut b = battle();
        let t = b.live_enemies[0];
        let u = t as usize;
        b.world.attrs[u].raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
        b.world.attrs[u].raw[Attr::MagicResistance.idx()] = Fp::from_int(30);
        b.world.attrs[u].recompute(std::iter::empty());
        b.world.stats[u] = crate::world::Stats::from_attrs(&b.world.attrs[u]);
        b.literal_cc_status(t, t, "cold", Fp::ONE).unwrap();
        assert_eq!(b.world.attrs[u].get(Attr::AttackSpeed), Fp::from_int(70));
        b.literal_cc_status(t, t, "cold", Fp::ONE).unwrap();
        assert_ne!(b.world.abnormal[u] & buff::ABN_FROZEN, 0);
        assert_eq!(
            b.world.attrs[u].get(Attr::MagicResistance),
            Fp::from_int(15)
        );
    }
    #[test]
    fn ground_bound_and_levitate_restore_the_latest_live_presentation() {
        let mut b=battle();let e=b.live_enemies[0];b.world.motion[e as usize].mode=1;
        let bound=b.literal_cc_status(e,e,"ground_bound",Fp::from_int(3)).unwrap();
        assert_eq!(b.changeable_motion_mode(e),0);
        let lev=b.literal_cc_status(e,e,"levitate",Fp::from_int(2)).unwrap();
        assert_eq!(b.changeable_motion_mode(e),1);
        b.remove_buff(lev,"text_end_levitate");assert_eq!(b.changeable_motion_mode(e),0);
        b.remove_buff(bound,"text_end_ground_bound");assert_eq!(b.changeable_motion_mode(e),1);
    }
}
struct State {
    plan: Arc<Plan>,
    start: Fp,
    end: Option<Fp>,
    next: Fp,
    holder: u32,
    held: Vec<u32>,
    charged: bool,
    awake: bool,
    aura: BTreeMap<Uid, u32>,
}
struct Zone {
    source: Uid,
    center: (Fp, Fp),
    plan: Arc<Plan>,
    next: Fp,
    end: Fp,
    atk: Fp,
}
struct Wake {
    source: Uid,
    target: Uid,
    buff: u32,
    atk: Fp,
    scale: Fp,
}
/// The keys `literal_cc_status` accepts.
pub(crate) const LITERAL_CC_KEYS: &[&str] = &["stun", "root", "sleep", "silence", "disarmed_combat", "levitate", "cold", "frozen", "ground_bound", "fear", "sluggish"];

impl<S: Sink> Battle<S> {
    /// Shared literal abnormalities retain their real native immunity identity.
    pub(crate) fn literal_cc_status(
        &mut self,
        source: Uid,
        target: Uid,
        key: &str,
        life: Fp,
    ) -> Option<u32> {
        if life <= Fp::ZERO
            || !self
                .world
                .alive
                .get(target as usize)
                .copied()
                .unwrap_or(false)
        {
            return None;
        }
        if key == "cold" && self.world.abnormal[target as usize] & buff::ABN_COLD != 0 {
            return self.literal_cc_status(source, target, "frozen", life);
        }
        let (bits, native, combo) = match key {
            "stun" => (buff::ABN_STUNNED, 1, 0),
            "root" => (buff::ABN_UNMOVABLE, 1i64 << 13, 0),
            "sleep" => (
                buff::ABN_SLEEP
                    | buff::ABN_STUNNED
                    | buff::ABN_UNMOVABLE
                    | buff::ABN_BLOCK_FREE
                    | buff::ABN_INVINCIBLE
                    | buff::ABN_TARGET_FREE,
                0,
                1,
            ),
            "silence" => (buff::ABN_SILENCED, 1i64 << 12, 0),
            "disarmed_combat" => (buff::ABN_DISARMED_COMBAT,1i64 << 31,0),
            "levitate" => (
                buff::ABN_LEVITATE | buff::ABN_STUNNED | buff::ABN_BLOCK_FREE | buff::ABN_UNMOVABLE,
                1i64 << 25,
                0,
            ),
            "cold" => (buff::ABN_COLD, 1i64 << 23, 0),
            "frozen" => (buff::ABN_FROZEN, 1i64 << 16, 0),
            "ground_bound" => (0,1i64<<45,0),
            "fear" => (buff::ABN_FEARED | buff::ABN_BLOCK_FREE, 1i64 << 33, 0),
            "sluggish" => (0, 0, 0),
            _ => return None,
        };
        let immunity = match key {
            "sleep" => buff::ABN_SLEEP,
            "levitate" => buff::ABN_LEVITATE,
            _ => bits,
        };
        if self.world.state_immune[target as usize] & immunity != 0 {
            return None;
        }
        if key == "sleep"
            && (self.world.combo_immune_base[target as usize] & 1 != 0
                || self.combo_immune_mask(target).is_ok_and(|m| m & 1 != 0))
        {
            return None;
        }
        if native != 0
            && self
                .native_buff_immune(target, native.trailing_zeros() as i32)
                .unwrap_or(false)
        {
            return None;
        }
        // P3 D17: a buff_table row's buffKey is the buff's native identity
        // (key and override group; buff_table overrideKey is null for these).
        let name = if self.literal_cc_db_keys.contains(&key) { key.to_string() } else { format!("literal_cc_{key}") };
        let mut spec = BuffSpec::simple(
            name,
            SourceKind::Abnormal,
            Some(life),
            vec![],
        );
        spec.abnormal = bits;
        spec.native_abnormal_flags = Ok(native);
        spec.native_abnormal_combos = Ok(combo);
        spec.status_resistable = matches!(key, "stun" | "sleep" | "levitate" | "ground_bound" | "cold" | "frozen" | "fear");
        spec.refresh_when_stack_max = true;
        if key == "sluggish" {
            spec.mods.push((
                Attr::MoveSpeed,
                FormulaItem::FinalScaler,
                Fp::from_data(0.2),
            ));
        }
        if key == "cold" {
            spec.mods
                .push((Attr::AttackSpeed, FormulaItem::Addition, Fp::from_int(-30)));
        }
        if key == "frozen" {
            spec.mods.push((
                Attr::MagicResistance,
                FormulaItem::Addition,
                Fp::from_int(-15),
            ));
        }
        let id = self.buffs.register(spec);
        let result = self.add_buff(id, target, Some(source));
        if key=="levitate"{self.goal54_splash_levitate(source,target,life);}
        if key == "silence"
            && result.is_some()
            && !self.crowd_runtime.silenced.contains_key(&target)
        {
            if let Some(t) = self.comp_tpl(target) {
                let indices: Vec<_> = (0..self.comp_n(t))
                    .filter(|&i| self.literal_cc_silenceable(t, i))
                    .collect();
                for &i in &indices {
                    self.comp_detach(target, i);
                }
                self.crowd_runtime.silenced.insert(target, indices);
            }
        }
        result
    }
    /// [STUB SilenceableTalent] Only containers declared silenceable lose
    /// their abilities; independent, unsilenceable talents keep running.
    fn literal_cc_silenceable(&self, t: usize, i: usize) -> bool {
        let Some(e) = self.level.enemies.get(t) else {
            return false;
        };
        let a = self.comp_ability(t, i);
        a.talent
            && crate::prefab::get().enemy(&e.prefab).is_some_and(|p| {
                p.comps.iter().any(|c| {
                    c.class == "SilenceableTalent"
                        && (a.path == c.path || a.path.starts_with(&format!("{}/", c.path)))
                })
            })
    }
    pub(crate) fn literal_cc_silences_component(&self, uid: Uid, t: usize, i: usize) -> bool {
        self.world.abnormal[uid as usize] & buff::ABN_SILENCED != 0
            && self.literal_cc_silenceable(t, i)
    }
    /// [STUB SilenceableTalent] Every ordinary status producer reaches this
    /// attach/detach path, including PassiveAttachmentAbility hit buffs.
    pub(crate) fn sync_component_silence(&mut self, uid: Uid) {
        let Some(t) = self.comp_tpl(uid) else {return;};
        if self.world.abnormal[uid as usize] & buff::ABN_SILENCED != 0 {
            if self.crowd_runtime.silenced.contains_key(&uid) {return;}
            let indices: Vec<_> = (0..self.comp_n(t)).filter(|&i|self.literal_cc_silenceable(t,i)).collect();
            self.crowd_runtime.silenced.insert(uid,indices.clone());
            for i in indices {self.comp_detach(uid,i);}
        } else if let Some(indices) = self.crowd_runtime.silenced.remove(&uid) {
            for i in indices {if self.world.alive[uid as usize] && self.comp_active(uid,t,i) {self.comp_attach(uid,t,i);}}
        }
    }
    pub(crate) fn literal_cc_modifier(
        &mut self,
        source: Uid,
        target: Uid,
        key: &str,
        life: Option<Fp>,
        mods: Vec<(Attr, FormulaItem, Fp)>,
    ) -> Option<u32> {
        let spec = BuffSpec::simple(key, SourceKind::Skill, life, mods);
        let id = self.buffs.register(spec);
        self.add_buff(id, target, Some(source))
    }
    pub(crate) fn literal_cc_enemies(&self, owner: Uid, ground: bool) -> Vec<Uid> {
        let u = owner as usize;
        let Some(op) = self.world.op[u].as_ref() else {
            return vec![];
        };
        let mut out: Vec<_> = self.live_hostiles().iter()
            .copied()
            .filter(|&e| {
                let t = e as usize;
                if !self.world.alive[t]
                    || (ground && self.changeable_motion_mode(e)==1)
                    || self.world.abnormal[t] & buff::ABN_TARGET_FREE_SET != 0
                {
                    return false;
                }
                let c = World::cell_of(self.world.pos[t]);
                if c.row < 0 || c.col < 0 || c.row >= self.level.height || c.col >= self.level.width
                {
                    return false;
                }
                let bit = (c.row * self.level.width + c.col) as usize;
                op.range_bits
                    .get(bit / 64)
                    .is_some_and(|x| x & (1u64 << (bit % 64)) != 0)
            })
            .collect();
        // 假设：未指定优先级时复用普通剩余路程顺序，再以UID消歧。
        out.sort_by_key(|&t| (self.remaining_distance(t), t));
        out
    }
    pub(crate) fn literal_cc_near(&self, center: (Fp, Fp), radius: Fp) -> Vec<Uid> {
        self.live_hostiles().iter()
            .copied()
            .filter(|&e| {
                self.world.alive[e as usize] && {
                    let d = (
                        self.world.pos[e as usize].0 - center.0,
                        self.world.pos[e as usize].1 - center.1,
                    );
                    d.0.mul(d.0) + d.1.mul(d.1) <= radius.mul(radius)
                }
            })
            .collect()
    }
    fn crowd_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        self.ops[self.world.op[owner as usize].as_ref()?.template as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .crowd
            .clone()
    }
    fn crowd_first_talent_factor(&self, p: &Plan, target: Uid) -> Fp {
        if p.style != Style::BlockedBurst
            || self.world.abnormal[target as usize] & buff::ABN_STUNNED == 0
        {
            return Fp::ONE;
        }
        p.v("talent_scale").mul(if p.literal_first_talent {
            p.first_talent_scale.unwrap_or(Fp::ONE)
        } else {
            Fp::ONE
        })
    }
    pub(crate) fn literal_crowd_passive(&mut self, owner: Uid) {
        let Some(p) = self
            .crowd_plan(owner)
            .filter(|p| p.style == Style::Toggle && p.text.contains("被动效果"))
        else {
            return;
        };
        if self.buffs.by_owner[owner as usize].iter().any(|&id| {
            !self.buffs.insts[id as usize].finished
                && self.buffs.specs[self.buffs.insts[id as usize].spec as usize].key
                    == "literal_crowd_passive_atk"
        }) {
            return;
        }
        self.literal_cc_modifier(
            owner,
            owner,
            "literal_crowd_passive_atk",
            None,
            vec![(Attr::Atk, FormulaItem::Multiplier, p.v("atk"))],
        );
    }
    pub(crate) fn close_literal_crowd(&mut self, owner: Uid) -> bool {
        let Some(s) = self.crowd_runtime.active.get(&owner) else {
            return false;
        };
        if s.plan.style != Style::Toggle {
            return false;
        }
        let holder = s.holder;
        self.remove_buff(holder, "discard");
        true
    }
    pub(crate) fn prepare_literal_crowd(&mut self, owner: Uid) {
        // Captured before normal SP payment: charged skills require two full costs.
        if let Some(p) = self.crowd_plan(owner).filter(|p| p.style == Style::Charged) {
            let s = self.skill_state(owner).unwrap();
            let def = self.ops[s.def as usize].skill.as_ref().unwrap();
            let charged = s.sp + def.sp_cost.mul(Fp::from_int(s.charges as i64))
                >= def.sp_cost.mul(Fp::from_int(2));
            if charged {
                self.crowd_charged.insert(owner);
            } else {
                self.crowd_charged.remove(&owner);
            }
            let _ = p;
        }
    }
    pub(crate) fn cast_literal_crowd(&mut self, owner: Uid, spec: u32) -> bool {
        let Some(plan) = self.crowd_plan(owner) else {
            return false;
        };
        let Some(holder) = self.add_buff(spec, owner, Some(owner)) else {
            return true;
        };
        if let Some(mut s) = self.skill_state(owner) {
            s.active = Some(holder);
            self.set_skill_state(owner, s);
        }
        self.skill_active_since.insert(owner, self.frame);
        self.world.op_cast[owner as usize] = None;
        self.rebuild_range(owner);
        let mut state = State {
            plan: plan.clone(),
            start: self.play_time,
            end: (plan.duration > Fp::ZERO).then_some(self.play_time + plan.duration),
            next: self.play_time,
            holder,
            held: vec![],
            charged: self.crowd_charged.remove(&owner),
            awake: false,
            aura: BTreeMap::new(),
        };
        let u = owner as usize;
        let mut mods = vec![];
        for a in [
            Attr::Atk,
            Attr::Def,
            Attr::BlockCnt,
            Attr::AttackSpeed,
            Attr::BaseAttackTime,
            Attr::AbilityRangeForwardExtend,
            Attr::HpRecoveryPerSecByMaxHpRatio,
        ] {
            let k = a.bb_key();
            if !plan.bb.contains_key(k) {
                continue;
            }
            if plan.style == Style::AllyDefense && a == Attr::Def {
                continue;
            }
            if plan.style == Style::Charged && a == Attr::Atk && !state.charged {
                continue;
            }
            if plan.style == Style::Hibernation {
                continue;
            }
            if plan.style == Style::Toggle && a == Attr::Atk && plan.text.contains("被动效果") {
                continue;
            }
            mods.push((
                a,
                if matches!(a, Attr::Atk | Attr::Def) {
                    FormulaItem::Multiplier
                } else {
                    FormulaItem::Addition
                },
                plan.v(k),
            ));
        }
        if !mods.is_empty() {
            if let Some(id) =
                self.literal_cc_modifier(owner, owner, "literal_crowd_stats", None, mods)
            {
                state.held.push(id);
            }
        }
        if plan.style == Style::AllyDefense {
            let p = self.world.pos[u];
            let mut allies: Vec<_> = self
                .live_ops
                .iter()
                .copied()
                .filter(|&t| {
                    t != owner
                        && self.world.alive[t as usize]
                        && self.world.op[t as usize].as_ref().is_some_and(|o| o.melee)
                        && {
                            let c = World::cell_of(self.world.pos[t as usize]);
                            let a = World::cell_of(p);
                            (c.row - a.row).abs() <= 1 && (c.col - a.col).abs() <= 1
                        }
                })
                .collect();
            allies.sort_by_key(|&t| (-self.world.attrs[t as usize].get(Attr::BlockCnt), t));
            let target = allies.first().copied().unwrap_or(owner);
            if let Some(id) = self.literal_cc_modifier(
                owner,
                target,
                "literal_crowd_ally_defense",
                None,
                vec![(Attr::Def, FormulaItem::Multiplier, plan.v("def"))],
            ) {
                state.held.push(id);
            }
        }
        if plan.style == Style::BlockedBurst {
            for target in self.live_hostiles()
                .into_iter()
                .filter(|&e| self.world.blocked_by[e as usize] == Some(owner))
                .collect::<Vec<_>>()
            {
                self.deal_damage(
                    owner,
                    target,
                    self.world.stats[u]
                        .atk
                        .mul(plan.v("atk_scale"))
                        .mul(self.crowd_first_talent_factor(&plan, target)),
                    DamageType::Physical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
                self.literal_cc_status(owner, target, "stun", plan.v("stun"));
            }
        }
        if plan.style == Style::SilenceBurst {
            for target in self.literal_cc_enemies(owner, false) {
                self.deal_damage(
                    owner,
                    target,
                    self.world.stats[u].atk.mul(plan.v("atk_scale")),
                    DamageType::Magical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
                self.literal_cc_status(owner, target, "sluggish", plan.v("sluggish"));
                self.literal_cc_status(owner, target, "silence", plan.v("silence"));
            }
        }
        if plan.style == Style::SleepExplosion {
            for target in self
                .literal_cc_enemies(owner, false)
                .into_iter()
                .take(plan.n("max_target"))
            {
                if let Some(buff) = self.literal_cc_status(owner, target, "sleep", plan.v("sleep"))
                {
                    self.crowd_runtime.waking.push(Wake {
                        source: owner,
                        target,
                        buff,
                        atk: self.world.stats[u].atk,
                        scale: plan.v("atk_scale"),
                    });
                }
            }
            self.crowd_runtime.active.insert(owner, state);
            self.remove_buff(holder, "instant_complete");
            return true;
        }
        if matches!(plan.style, Style::Orb | Style::Storm) {
            let mut targets = self.literal_cc_enemies(owner, false);
            if plan.style == Style::Storm {
                targets.sort_by_key(|&t| (-self.world.hp[t as usize], t));
            }
            if let Some(&t) = targets.first() {
                let duration = if plan.style == Style::Storm {
                    plan.v("duration")
                } else {
                    plan.v("projectile_delay_time")
                };
                self.crowd_runtime.zones.push(Zone {
                    source: owner,
                    center: self.world.pos[t as usize],
                    plan: plan.clone(),
                    next: self.play_time + plan.v("interval"),
                    end: self.play_time + duration,
                    atk: self.world.stats[u].atk,
                });
            }
            self.crowd_runtime.active.insert(owner, state);
            self.remove_buff(holder, "instant_complete");
            return true;
        }
        if plan.style == Style::Hibernation {
            if let Some(b) = self.literal_cc_status(owner, owner, "sleep", plan.v("sleep")) {
                state.held.push(b);
            }
        }
        if plan.style == Style::Retaliate {
            self.world.op_cast[u] = None;
        }
        if plan.style == Style::SlowAura {
            state.next = self.play_time + plan.v("interval");
        }
        self.crowd_runtime.active.insert(owner, state);
        true
    }
    pub(crate) fn tick_literal_crowd(&mut self) {
        for (target, indices) in std::mem::take(&mut self.crowd_runtime.silenced) {
            if !self.world.alive[target as usize] {
                continue;
            }
            if self.world.abnormal[target as usize] & buff::ABN_SILENCED != 0 {
                self.crowd_runtime.silenced.insert(target, indices);
            } else if let Some(t) = self.comp_tpl(target) {
                for i in indices {
                    if self.comp_active(target, t, i) {
                        self.comp_attach(target, t, i);
                    }
                }
            }
        }
        for owner in self
            .crowd_runtime
            .active
            .keys()
            .copied()
            .collect::<Vec<_>>()
        {
            let Some(mut state) = self.crowd_runtime.active.remove(&owner) else {
                continue;
            };
            let p = state.plan.clone();
            if !self.world.alive[owner as usize] || state.end.is_some_and(|e| self.play_time >= e) {
                let holder = state.holder;
                self.crowd_runtime.active.insert(owner, state);
                self.remove_buff(holder, "time_up");
                continue;
            }
            if p.style == Style::SlowAura && self.play_time >= state.next {
                state.next += p.v("interval");
                for t in self.literal_cc_enemies(owner, false) {
                    self.literal_cc_status(owner, t, "sluggish", p.v("sluggish"));
                }
            }
            if p.style == Style::Hibernation && !state.awake {
                let elapsed = self.play_time - state.start;
                let targets = if elapsed < p.v("sleep") {
                    self.literal_cc_enemies(owner, false)
                } else {
                    vec![]
                };
                let leave: Vec<_> = state
                    .aura
                    .keys()
                    .copied()
                    .filter(|t| !targets.contains(t))
                    .collect();
                for t in leave {
                    if let Some(id) = state.aura.remove(&t) {
                        self.remove_buff(id, "hibernation_aura_exit");
                    }
                }
                for t in targets {
                    if !state.aura.contains_key(&t) {
                        if let Some(id) = self.literal_cc_modifier(
                            owner,
                            t,
                            "literal_crowd_hibernation_slow",
                            None,
                            vec![(Attr::MoveSpeed, FormulaItem::Multiplier, p.v("move_speed"))],
                        ) {
                            state.aura.insert(t, id);
                        }
                    }
                }
                if elapsed >= p.v("sleep") {
                    state.awake = true;
                    for t in self.literal_cc_enemies(owner, true) {
                        self.literal_cc_status(owner, t, "stun", p.v("stun"));
                    }
                    let mods = vec![
                        (Attr::Atk, FormulaItem::Multiplier, p.v("atk")),
                        (Attr::Def, FormulaItem::Multiplier, p.v("def")),
                        (
                            Attr::BaseAttackTime,
                            FormulaItem::Addition,
                            p.v("base_attack_time"),
                        ),
                    ];
                    if let Some(id) =
                        self.literal_cc_modifier(owner, owner, "literal_crowd_awake", None, mods)
                    {
                        state.held.push(id);
                    }
                }
            }
            if p.style == Style::Glue && self.play_time >= state.next {
                state.next += p.v("interval");
                let targets = self.glue_targets(owner);
                for t in targets {
                    self.deal_damage(
                        owner,
                        t,
                        self.world.stats[owner as usize].atk.mul(p.v("atk_scale")),
                        DamageType::Physical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    self.literal_cc_status(owner, t, "sluggish", p.v("sluggish"));
                }
            }
            self.crowd_runtime.active.insert(owner, state);
        }
        for z in std::mem::take(&mut self.crowd_runtime.zones) {
            let mut z = z;
            if self.play_time >= z.next && z.next <= z.end {
                z.next += z.plan.v("interval");
                // 假设：小范围区域半径1.5格；未明示的连锁距离采用职业通用1.7格。
                let mut targets = self.literal_cc_near(z.center, Fp::from_data(1.5));
                if z.plan.style == Style::Storm && !targets.is_empty() {
                    let i = self.roll_index(targets.len());
                    let first = targets[i];
                    targets = vec![first];
                    while targets.len() < z.plan.n("chain.max_target") {
                        let last = *targets.last().unwrap();
                        let next = self
                            .literal_cc_near(self.world.pos[last as usize], Fp::from_data(1.7))
                            .into_iter()
                            .find(|t| !targets.contains(t));
                        if let Some(t) = next {
                            targets.push(t);
                        } else {
                            break;
                        }
                    }
                }
                let mut scale = Fp::ONE;
                for t in targets {
                    self.deal_damage(
                        z.source,
                        t,
                        z.atk.mul(z.plan.v("atk_scale")).mul(scale),
                        DamageType::Magical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    if z.plan.style == Style::Storm || self.roll(z.plan.v("prob")) {
                        self.literal_cc_status(z.source, t, "sluggish", z.plan.v("sluggish"));
                    }
                    if z.plan.style == Style::Storm {
                        scale = scale.mul(Fp::from_data(0.85));
                    }
                }
            }
            if self.play_time < z.end {
                self.crowd_runtime.zones.push(z);
            }
        }
        for wake in std::mem::take(&mut self.crowd_runtime.waking) {
            if self.buffs.insts[wake.buff as usize].finished {
                for t in
                    self.literal_cc_near(self.world.pos[wake.target as usize], Fp::from_data(1.5))
                {
                    self.deal_damage(
                        wake.source,
                        t,
                        wake.atk.mul(wake.scale),
                        DamageType::Magical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                }
            } else {
                self.crowd_runtime.waking.push(wake);
            }
        }
    }
    fn glue_targets(&self, owner: Uid) -> Vec<Uid> {
        let o = self.world.op[owner as usize].as_ref().unwrap();
        let dir = crate::systems::deploy::rotate(0, 1, o.range_dir);
        self.live_hostiles().iter()
            .copied()
            .filter(|&e| {
                if !self.world.alive[e as usize]
                    || self.world.enemy[e as usize].is_some_and(|e| e.flying)
                {
                    return false;
                }
                let c = World::cell_of(self.world.pos[e as usize]);
                (1..=4).any(|i| {
                    c.row == o.tile.row + dir.0 * i
                        && c.col == o.tile.col + dir.1 * i
                        && self.level.tile(c).is_some_and(|x| x.walkable())
                })
            })
            .collect()
    }
    pub(crate) fn literal_crowd_attack(&mut self, owner: Uid) -> bool {
        let Some(state) = self.crowd_runtime.active.get(&owner) else {
            return false;
        };
        let p = state.plan.clone();
        if matches!(
            p.style,
            Style::SlowAura | Style::Retaliate | Style::SleepExplosion | Style::Orb | Style::Storm
        ) {
            self.op_cooldown_tick(owner);
            return true;
        }
        if p.style == Style::Hibernation && !state.awake {
            self.op_cooldown_tick(owner);
            return true;
        }
        if !self.normal_attack_ready(owner, false, false) {
            self.op_cooldown_tick(owner);
            return true;
        }
        let charged = state.charged;
        let holder = state.holder;
        let n = match p.style {
            Style::Piercing => p.n("attack@max_target"),
            Style::ChainNext => p.n("max_target"),
            Style::RandomBurst => 1,
            Style::Hibernation => usize::MAX,
            _ => 1,
        };
        let mut targets = self.literal_cc_enemies(owner, false);
        if p.style == Style::BlockedBurst {
            targets.sort_by_key(|&t| {
                (
                    self.world.abnormal[t as usize] & buff::ABN_STUNNED == 0,
                    self.remaining_distance(t),
                    t,
                )
            });
        }
        if p.style == Style::Hibernation {
            targets.retain(|&t| self.world.blocked_by[t as usize] == Some(owner));
        }
        if p.style == Style::Piercing {
            let o = self.world.op[owner as usize].as_ref().unwrap();
            let dir = crate::systems::deploy::rotate(0, 1, o.range_dir);
            targets.retain(|&t| {
                let c = World::cell_of(self.world.pos[t as usize]);
                if dir.0 == 0 {
                    c.row == o.tile.row && (c.col - o.tile.col) * dir.1 >= 0
                } else {
                    c.col == o.tile.col && (c.row - o.tile.row) * dir.0 >= 0
                }
            });
        }
        if targets.is_empty() {
            self.op_cooldown_tick(owner);
            return true;
        }
        let all = targets.clone();
        targets.truncate(n);
        self.sandbox54_attack_targets(owner,&mut targets);
        self.run_owner_event(owner, crate::nodes::Ev::BeforeAttack, None);
        self.world.attack[owner as usize]
            .as_mut()
            .unwrap()
            .timer
            .next();
        let times = if p.style == Style::RandomBurst {
            p.n("attack@times")
        } else {
            1
        };
        let scale = if p.style == Style::RandomBurst {
            p.v("attack@atk_scale")
        } else if matches!(
            p.style,
            Style::SleepNext | Style::SlowNext | Style::ChainNext
        ) {
            p.v("atk_scale")
        } else {
            Fp::ONE
        };
        let dtype = if matches!(
            p.style,
            Style::RandomBurst | Style::ChainNext | Style::SlowNext
        ) {
            DamageType::Magical
        } else {
            self.world.attack[owner as usize].unwrap().damage_type
        };
        for _ in 0..times {
            let hits = if p.style == Style::RandomBurst {
                vec![all[self.roll_index(all.len())]]
            } else {
                targets.clone()
            };
            for t in hits {
                if p.style == Style::ChainNext {
                    let mut chain = vec![t];
                    while chain.len() < p.n("chain.max_target") {
                        let last = *chain.last().unwrap();
                        let next = self
                            .literal_cc_near(self.world.pos[last as usize], Fp::from_data(1.7))
                            .into_iter()
                            .find(|e| !chain.contains(e));
                        if let Some(e) = next {
                            chain.push(e);
                        } else {
                            break;
                        }
                    }
                    let mut factor = Fp::ONE;
                    for e in chain {
                        self.deal_damage(
                            owner,
                            e,
                            self.world.stats[owner as usize].atk.mul(scale).mul(factor),
                            dtype,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                        self.literal_cc_status(owner, e, "sluggish", p.v("sluggish"));
                        factor = factor.mul(Fp::from_data(0.85));
                    }
                } else {
                    let bonus = self.cond_attack(owner, t, dtype).map_or(Fp::ONE, |x| x.0);
                    let bonus = bonus.mul(self.crowd_first_talent_factor(&p, t));
                    self.deal_damage(
                        owner,
                        t,
                        self.world.stats[owner as usize].atk.mul(scale).mul(bonus),
                        dtype,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    let (key, life) = match p.style {
                        Style::SleepNext => ("sleep", p.v("sleep")),
                        Style::SlowNext => ("sluggish", p.v("sluggish")),
                        Style::Charged if charged => ("root", p.v("attack@root")),
                        Style::Toggle if p.bb.contains_key("attack@stun") => {
                            ("stun", p.v("attack@stun"))
                        }
                        _ => ("sluggish", p.v("attack@sluggish")),
                    };
                    self.literal_cc_status(owner, t, key, life);
                }
            }
        }
        self.gain_sp(owner, 2);
        if matches!(
            p.style,
            Style::SleepNext | Style::SlowNext | Style::ChainNext
        ) {
            self.remove_buff(holder, "next_attack_consumed");
        }
        true
    }
    pub(crate) fn finish_literal_crowd(&mut self, owner: Uid, why: &str) {
        let Some(s) = self.crowd_runtime.active.remove(&owner) else {
            return;
        };
        for id in s.held {
            if !self.buffs.insts[id as usize].finished {
                self.remove_buff(id, "literal_crowd_end");
            }
        }
        for (_, id) in s.aura {
            if !self.buffs.insts[id as usize].finished {
                self.remove_buff(id, "literal_crowd_end");
            }
        }
        if self.world.alive[owner as usize]
            && !matches!(why, "owner_dead" | "withdraw" | "fake_death")
            && s.plan.text.contains("结束后")
            && s.plan.text.contains("晕眩")
        {
            self.literal_cc_status(owner, owner, "stun", s.plan.v("stun"));
        }
        self.rebuild_range(owner);
    }
    pub(crate) fn literal_crowd_after_damage(
        &mut self,
        source: Option<Uid>,
        target: Uid,
        dtype: DamageType,
        amount: Fp,
    ) {
        if amount <= Fp::ZERO {
            return;
        }
        let Some(source) = source else {
            return;
        };
        if let Some(p) = self
            .crowd_runtime
            .active
            .get(&target)
            .map(|s| s.plan.clone())
            .filter(|p| p.style == Style::Retaliate)
        {
            if self.world.alive[target as usize]
                && self.world.side[source as usize] != self.world.side[target as usize]
            {
                self.deal_damage(
                    target,
                    source,
                    self.world.stats[target as usize].atk.mul(p.v("atk_scale")),
                    DamageType::Magical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
                self.literal_cc_status(target, source, "silence", p.v("silence"));
            }
        }
        if dtype == DamageType::Physical {
            for owner in self
                .crowd_runtime
                .active
                .iter()
                .filter(|(_, s)| s.plan.style == Style::Glue)
                .map(|(&u, _)| u)
                .collect::<Vec<_>>()
            {
                if source == owner
                    || !self.world.unit_meta[source as usize].actual_character
                    || self.world.side[source as usize] != self.world.side[owner as usize]
                    || !self.glue_targets(owner).contains(&target)
                {
                    continue;
                }
                let p = self.crowd_runtime.active[&owner].plan.clone();
                self.element_damage(owner, target, 2, p.v("ep_damage_ratio[damage]"));
            }
        }
    }
}
