//! C8 buff-template node interpreter: run side (compile side `nodes.rs`).
//!
//! Hooks on the existing buff glue (`systems/buffs.rs`): a new buff
//! instance runs its graph's ON_BUFF_START list; a finishing instance runs
//! ON_BUFF_FINISH; an IMMEDIATELY buff (lifetime 0) is finished right after
//! its start, so both lists run at the add. The context is the buff's
//! owner and source; every effect goes through the existing damage / buff
//! paths, so the event bus sees the usual `damage` / `buff_*` events.

use crate::battle::Battle;
use crate::buff::BuffUid;
use crate::event::Sink;
use crate::fp::Fp;
use crate::nodes::{Area, Ev, Op, Role};
use crate::world::{Uid, World};

/// C9 `Context.Snapshot` subset the interpreter reads (GetActionTarget).
/// Buff._RunActions: buff = this, source = buff.source, target
/// = buff.owner (setMeAsTarget); the modifier comes from the caller's
/// ChangeGuard (ON_AFTER_OUTPUT_DAMAGE); a projectile hit list has the
/// projectile (source, trace target) and the hit unit as TARGET.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Ctx {
    /// The actual node-created SP modifier; ordinary HP events leave it false.
    pub sp_modifier: bool,
    pub buff: Option<BuffUid>,
    pub source: Option<Uid>,
    pub target: Option<Uid>,
    ///  L64-70 writes the projectile trace target independently of
    /// rewriteTarget. Node MAIN_TARGET consumers remain separately gated.
    pub main_target: Option<Uid>,
    pub kill_target_hosted: bool,
    /// (modifier source, modifier target).
    pub modifier: Option<(Option<Uid>, Uid)>,
    /// (projectile source, projectile trace target).
    pub projectile: Option<(Option<Uid>, Option<Uid>)>,
    /// C19: the context modifier's kind and value (Snapshot+0x20 copy).
    pub modk: Option<ModInfo>,
    /// Original value at the packet event entry; the shared factor reflects
    /// preceding DamageScale nodes/buffs, including nested action lists.
    pub packet_base: Option<Fp>,
    pub tile: Option<crate::data::Cell>,
    /// T07a: the packet's `Modifier.ignoreForSp` as the snapshot carries it
    /// (`Nodes.IsIgnoreForSp.Execute ` reads the byte at snapshot
    /// +0x48, the modifier the ChangeGuard pushed). Kept on the snapshot
    /// as well as the modifier because a node reads it without touching the
    /// modifier validity (FilterDamageModifer's first check).
    pub ignore_for_sp: bool,
}

/// C19 (`1`): what the interpreter reads of a context
/// `Battle.Modifier` (fields per rule-symbols fields.jsonl:
/// m_value +0x30, targetType +0x60, damageType +0x68, cancelReason +0x70,
/// attackType +0x74).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ModInfo {
    ///  L51-66: target HP and damageType neither NONE nor HEAL.
    pub damage: bool,
    /// `get_isHeal`: an HP modifier whose delta is a gain.
    pub heal: bool,
    pub dtype: crate::data::DamageType,
    /// /42: unknown producer is distinct from authored NONE.
    pub attack_type: Option<crate::damage_context::SourceAttackType>,
    /// The packet's value (damage after the formula and scales, or the
    /// heal amount before the max-hp cap).
    pub value: Fp,
    /// Represented deltaType==0 branch (INVINCIBLE -> UNHURTABLE in M1).
    /// Numerical cancellation is queried from the CURRENT value, not stored.
    pub cancelled: bool,
    /// A0000/T06a: the packet's shared flags (`Modifier.CheckSharedFlag`;
    /// environment bit5; NoSourceDamage also produces bits3/4).
    pub shared: u32,
    /// T07a: `Modifier.ignoreForSp` (+0x38, set by
    /// Modifier.NewDamageModifierAfterCalculate / the
    /// NoSourceDamage family): a packet that gives no SP to the hit target.
    /// Read by `Nodes.IsIgnoreForSp.Execute ` (snapshot +0x48).
    pub ignore_for_sp: bool,
}

/// Exact serialized Modifier.CancelReason identities (metadata 81 enum).
/// NONE remains distinct from an uncancelled Modifier: Cancel(NONE) cancels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelReason { None, Unhurtable, Miss, Blocked, BlockedWithDamageNumber, Interrupt, HitFailed, MinusHealth }
impl CancelReason {
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "NONE" => Self::None, "UNHURTABLE" => Self::Unhurtable, "MISS" => Self::Miss,
            "BLOCKED" => Self::Blocked, "BLOCKED_WITH_DAMAGE_NUMBER" => Self::BlockedWithDamageNumber,
            "INTERRUPT" => Self::Interrupt, "HIT_FAILED" => Self::HitFailed, "MINUS_HEALTH" => Self::MinusHealth,
            _ => return None,
        })
    }
}
/// 假设： M1 Snapshot bridge for the same current native packet.
/// Its represented producers reject non-default ignore-miss/cancel masks;
/// other Modifier targets (SP/EP/heal/HP-zero) have no such live Host yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LiveModifier {
    pub source: Option<Uid>, pub target: Uid,
    /// Some(None) is native deltaType=0, cancelReason=NONE.
    pub cancelled: Option<CancelReason>,
}

/// C21 (`4`): the TrySetHpZero modifier of one
/// Entity.SetHpInternal while ON_BEFORE_TRY_SET_HP_ZERO runs:
/// `delta` is the modifier field +0x38 SetHpInternal adds to the old hp
/// when the modifier comes back cancelled (finalDelta = new - old until a
/// ConsumeTrySetHpZeroModifier writes it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HpZero {
    pub delta: Fp,
    pub cancelled: bool,
}

impl<S: Sink> Battle<S> {
    /// [STUB FilterModifierTargetType] ModifySp supplies its real source and
    /// SP target before the ordinary modification. Natural timer recovery is
    /// a direct SP write and does not enter this modifier callback.
    pub(crate) fn before_sp_modifier(&mut self,source:Option<Uid>,target:Uid,value:Fp,shared:u32)->Result<Option<Fp>,String>{
        use crate::systems::nodes::{LiveModifier,ModInfo};
        use crate::nodes::Ev;
        let saved=(self.live_modifier,self.packet_value,self.packet_scale);
        self.live_modifier=Some(LiveModifier{source,target,cancelled:None});self.packet_value=Some(value);self.packet_scale=Fp::ONE;
        let epoch=self.node_refusal_epoch;
        for id in self.buffs.by_owner.get(target as usize).cloned().unwrap_or_default(){
            let inst=self.buffs.insts[id as usize];if inst.finished||!inst.enabled{continue;}
            let Some(graph)=self.buffs.spec_of(id).graph.clone()else{continue};let Some(ops)=graph.ops(Ev::BeforeApplyingModifier)else{continue};
            let current=self.packet_value.unwrap_or(value).mul(self.packet_scale);
            let mut cx=self.buff_ctx(id);cx.modifier=Some((source,target));cx.sp_modifier=true;cx.packet_base=Some(current);
            cx.modk=Some(ModInfo{damage:false,heal:false,dtype:crate::data::DamageType::True,attack_type:None,value:current,cancelled:self.live_modifier.is_some_and(|m|m.cancelled.is_some()),shared,ignore_for_sp:false});
            self.run_buff_event_list(id,Ev::BeforeApplyingModifier,&cx,ops);
            if self.node_refusal_epoch!=epoch{break;}
        }
        let cancelled=self.live_modifier.is_some_and(|m|m.cancelled.is_some());let result=self.packet_value.unwrap_or(value).mul(self.packet_scale);
        (self.live_modifier,self.packet_value,self.packet_scale)=saved;
        if self.node_refusal_epoch!=epoch{Err("SP before-modifier callback refused".into())}else{Ok((!cancelled).then_some(result))}
    }

    /// Modifier.Cancel default-mask branch: a second cancel fails,
    /// preserves reason/value; success writes CANCELLED and the exact reason.
    /// The represented ordinary packet stores deltaType=0 as a reason
    /// presence flag. Other nonzero delta enums have the same getter result.
    pub(crate) fn modifier_is_cancelled(&self,zero_delta:bool,value:Fp)->bool {
        {}
        match crate::damage_context::modifier_is_cancelled(zero_delta,||Ok::<_,std::convert::Infallible>(value)) {
            Ok(v)=>v,Err(e)=>match e{}
        }
    }
    pub(crate) fn cancel_live_modifier(&mut self, reason: CancelReason, value:Fp) -> bool {
        let Some(active) = self.live_modifier else { return false };
        // Cancel L42-54 queries the complete getter, preserving value
        // and reason when an uncancelled packet is numerically zero already.
        if self.modifier_is_cancelled(active.cancelled.is_some(),value) {return false;}
        self.live_modifier.as_mut().unwrap().cancelled = Some(reason);
        true
    }
    pub(crate) fn packet_uses_cancel_modifier(&self, source: Option<Uid>, target: Uid) -> bool {
        [source, Some(target)].into_iter().flatten().any(|owner| {
            self.buffs.by_owner.get(owner as usize).is_some_and(|ids| ids.iter().any(|&id| {
                let i = self.buffs.insts[id as usize];
                !i.finished && i.enabled && self.buffs.specs[i.spec as usize].graph.as_ref().is_some_and(|g| g.uses_cancel_modifier())
            }))
        })
    }
    fn live_modifier_matches(&self, source: Option<Uid>, target: Uid) -> bool {
        self.live_modifier.is_some_and(|m| m.source == source && m.target == target)
    }
    pub(crate) fn live_modifier_cancelled(&self, source: Option<Uid>, target: Uid) -> bool {
        self.live_modifier.is_some_and(|m| m.source == source && m.target == target && m.cancelled.is_some())
    }

    /// Unit.get_currentModeIndex: a null currentMode is -1.
    pub(crate) fn node_current_mode_index(&self, uid: Uid) -> Option<i64> {
        let state = self.world.comp[uid as usize].as_ref();
        {}
        let s = state.filter(|s| s.mode_known)?;
        Some(if s.mode_present { i64::from(s.mode) } else { -1 })
    }

    // Entity.SetHpInternal re-reads isUndeadable after callbacks.
    // Force/Suicide do not enter this normal HP-write path.
    fn hp_lower_bound(&self, dst: Uid, post: Fp, cancelled: bool) -> Fp {
        {}
        let max = self.world.stats[dst as usize].max_hp;
        if cancelled || self.world.abnormal[dst as usize] & crate::buff::ABN_UNDEADABLE != 0 {
            post.max(Fp::ONE).min(max)
        } else {
            // Entity.SetHpInternal: m_hp = Clamp(value, 0, maxHp),
            // so the lethal hit's realDelta is the remaining hp (P3 02-01:
            // -175, not the 215 packet). Minus-hp holders bypass this path
            // (small_c_keep_negative).
            post.max(Fp::ZERO)
        }
    }

    /// C21 (`4`) Entity.SetHpInternal, not forced: a
    /// packet sets `dst`'s hp from `pre` to `post`. `post` <= 0 runs
    /// BuffContainer.OnBeforeTrySetHpZero (every unfinished
    /// enabled buff of `dst`, in buff order, modifier context = the
    /// TrySetHpZero modifier; the first buff after which it is cancelled is
    /// the consumer); cancelled -> the hp is clamp(pre + delta, 1, max hp)
    /// (the cancellation term of the min clamp). G1 also clamps UNDEADABLE
    /// after callbacks, including paths without event graphs. Returns the hp
    /// and the consumer (for `post_hp_zero`).
    pub(crate) fn try_set_hp_zero(&mut self, dst: Uid, pre: Fp, post: Fp) -> (Fp, Option<BuffUid>) {
        if let Some(hp)=self.tv_tokens_prevent_death(dst,post){return(hp,None);}
        let post = self.healing_transform_lethal(dst, post).unwrap_or(post);
        let post = self.special_cc_lethal(dst,post).unwrap_or(post);
        let post = self.ammo_lethal(dst, post).unwrap_or(post);
        if post > Fp::ZERO || self.graph_ev_mask & crate::nodes::ev_bit(Ev::BeforeTrySetHpZero) == 0 {
            return (self.hp_lower_bound(dst, post, false), None);
        }
        let guard = self.buffs.owner_event_iter(dst);
        let hit: Vec<BuffUid> = guard.iter()
            .filter(|&x| {
                let i = &self.buffs.insts[x as usize];
                self.buffs.native_event_iteration || !i.finished && i.enabled && self.buffs.specs[i.spec as usize].graph.as_ref().is_some_and(|g| g.ops(Ev::BeforeTrySetHpZero).is_some())
            })
            .collect();
        if hit.is_empty() {
            return (self.hp_lower_bound(dst, post, false), None);
        }
        let saved = self.hpz.replace(HpZero { delta: post - pre, cancelled: false });
        let mut consumer = None;
        for b in hit {
            let i = &self.buffs.insts[b as usize];
            if i.finished || !i.enabled {
                continue;
            }
            let spec = i.spec as usize;
            let Some(g) = self.buffs.specs[spec].graph.clone() else { continue };
            let Some(ops) = g.ops(Ev::BeforeTrySetHpZero) else { continue };
            let st = self.hpz.expect("hp zero modifier");
            let mut cx = self.buff_ctx(b);
            cx.modifier = Some((None, dst));
            cx.modk = Some(ModInfo { attack_type: None, damage: false, heal: false, dtype: crate::data::DamageType::True, value: (post - pre).abs(), cancelled: st.cancelled, shared: 0, ignore_for_sp: false });
            self.run_buff_event_list(b,Ev::BeforeTrySetHpZero,&cx,ops);
            if consumer.is_none() && self.hpz.is_some_and(|h| self.modifier_is_cancelled(h.cancelled,h.delta)) {
                consumer = Some(b);
            }
        }
        let st = std::mem::replace(&mut self.hpz, saved).expect("hp zero modifier");
        if !self.modifier_is_cancelled(st.cancelled,st.delta) {
            return (self.hp_lower_bound(dst, post, false), None);
        }
        (self.hp_lower_bound(dst, pre + st.delta, true), consumer)
    }

    /// C21 (`4`) BuffContainer.OnPostTrySetHpZero at
    /// the end of SetHpInternal (the unit alive): ON_POST_TRY_SET_HP_ZERO on
    /// the unit's buffs with `consumer` in the context.
    pub(crate) fn post_hp_zero(&mut self, dst: Uid, consumer: Option<BuffUid>) {
        let Some(c) = consumer else { return };
        if !self.world.alive[dst as usize] || self.graph_ev_mask & crate::nodes::ev_bit(Ev::PostTrySetHpZero) == 0 {
            return;
        }
        let saved = self.hpz_consumer.replace(c);
        self.run_owner_event(dst, Ev::PostTrySetHpZero, None);
        self.hpz_consumer = saved;
    }

    /// +0x480 -> slot52 -> Entity.get_rootTile (virtual-dispatch).
    /// Character L40 / Enemy L40 return stored tiles;
    /// neither getter converts current mapPosition to a grid cell.
    fn node_buff_root_tile(&mut self, cx: &Ctx) -> Result<Option<crate::data::Cell>, &'static str> {
        let u=self.node_role(cx,Role::BuffOwner).ok_or("Buff.owner missing")? as usize;
        if self.world.enemy.get(u).is_some_and(Option::is_some) {
            {}
            return self.world.motion.get(u).map(|m|m.current_tile).ok_or("Enemy.currentTile storage missing");
        }
        if let Some(op)=self.world.op.get(u).and_then(Option::as_ref) {return Ok(Some(op.tile));}
        Err("Entity.rootTile subclass Host missing")
    }

    pub(crate) fn node_role(&mut self, cx: &Ctx, r: Role) -> Option<Uid> {
        match r {
            Role::BuffOwner => cx.buff.map(|b| self.buffs.insts[b as usize].owner),
            Role::BuffSource => cx.buff.and_then(|b| self.buffs.insts[b as usize].source),
            Role::MainBuffSource => self.buffs.main_buff().and_then(|b| self.buffs.insts[b as usize].source),
            Role::ModuleBuffSourceHost => cx.buff.and_then(|b|self.buffs.insts[b as usize].source)
                .and_then(|s|self.world.unit_meta[s as usize].token_host),
            Role::Target => cx.target,
            Role::Source => cx.source,
            Role::ModifierTarget => cx.modifier.map(|m| m.1),
            Role::ModifierSource => cx.modifier.and_then(|m| m.0),
            Role::ProjectileSource => cx.projectile.and_then(|p| p.0),
            Role::ProjectileTraceTarget => cx.projectile.and_then(|p| p.1),
            Role::MainTarget => {
                {}
                if cx.projectile.is_none() && !cx.kill_target_hosted {
                    self.refuse(crate::backend::Mech::Component, "MAIN_TARGET producer Host missing: native projectile snapshot 0601171f required".into());
                    return None;
                }
                //  case6: LDR x0,[snapshot,#0xb8],
                //  B -> RET. Never substitute TARGET,
                // projectile.traceTarget, a living unit, or a guessed owner.
                cx.main_target
            },
        }
    }

    /// A6 g6b: Entity.get_direction (m_direction). A unit with
    /// OperatorComp keeps its authored four-way direction there (deploy /
    /// predefined direction, SetBodyDirection updates it, systems/facing.rs
    /// native_set_body); any other Entity keeps it in the native body
    /// direction.
    pub(crate) fn node_entity_direction(&self, u: Uid) -> crate::facing::Direction {
        use crate::facing::Direction as N;
        use crate::snapshot::Direction as D;
        match self.world.op[u as usize].as_ref() {
            Some(op) => match op.range_dir { D::Up => N::Up, D::Right => N::Right, D::Down => N::Down, D::Left => N::Left },
            None => self.world.native_facing[u as usize].body_direction,
        }
    }

    /// The buff-event snapshot of `b` (setMeAsTarget = true).
    pub(crate) fn buff_ctx(&self, b: BuffUid) -> Ctx {
        let i = &self.buffs.insts[b as usize];
        Ctx { sp_modifier:false, buff: Some(b), source: i.source, target: Some(i.owner), main_target: None, kill_target_hosted: false, modifier: None, projectile: None, modk: None, packet_base:None, tile:self.node_tile, ignore_for_sp: false }
    }

    /// Run the graph list of event `ev` of buff `b` (ActionUtil.RunActions:
    /// a node returning false ends the list).
    pub(crate) fn run_buff_graph(&mut self, b: BuffUid, ev: Ev) {
        //  ASM L1-206: no interpreter Ctx/private snapshot substitute.
        {}
        let spec = self.buffs.insts[b as usize].spec as usize;
        let Some(g) = self.buffs.specs[spec].graph.clone() else { return };
        let Some(ops) = g.ops(ev) else { return };
        let cx = self.buff_ctx(b);
        self.run_buff_event_list(b,ev,&cx,ops);
    }

    /// C9: run event `ev` on every enabled, unfinished graph buff of
    /// `owner` (ascending buff uid; BuffContainer iterates its list), with
    /// the context modifier `modifier` when given.
    pub(crate) fn run_owner_event(&mut self, owner: Uid, ev: Ev, modifier: Option<(Option<Uid>, Uid)>) {
        self.run_owner_event_mod(owner, ev, modifier, None);
    }

    /// C19: `run_owner_event` with the context modifier's kind / value
    /// (ON_BEFORE_APPLYING_MODIFIER / ON_APPLIED_MODIFIER /
    /// ON_AFTER_OUTPUT_DAMAGE read it through IsDamage / IsHeal /
    /// HealViaDamage).
    pub(crate) fn run_owner_event_mod(&mut self, owner: Uid, ev: Ev, modifier: Option<(Option<Uid>, Uid)>, modk: Option<ModInfo>) {
        let guard = self.buffs.owner_event_iter(owner);
        let hit: Vec<BuffUid> = guard.iter()
            .filter(|&x| {
                let i = &self.buffs.insts[x as usize];
                if self.fan_rows_only && !self.buffs.specs[i.spec as usize].fan_row { return false; }
                self.buffs.native_event_iteration || !i.finished && i.enabled && self.buffs.specs[i.spec as usize].graph.as_ref().is_some_and(|g| g.ops(ev).is_some())
            })
            .collect();
        for b in hit {
            let state=self.buffs.insts[b as usize];
            if state.finished || (!state.enabled) {
                continue;
            }
            let spec = self.buffs.insts[b as usize].spec as usize;
            let Some(g) = self.buffs.specs[spec].graph.clone() else { continue };
            let Some(ops) = g.ops(ev) else { continue };
            let mut cx = self.buff_ctx(b);
            cx.modifier = modifier;
            cx.modk = modk;
            cx.ignore_for_sp = modk.is_some_and(|m| m.ignore_for_sp);
            cx.packet_base=if matches!(ev,Ev::TakeDamage|Ev::OutputDamage) {modk.map(|m|m.value)}else{None};
            let epoch = self.node_refusal_epoch;
            self.run_buff_event_list(b,ev,&cx,ops);
            if modk.is_some() && self.node_refusal_epoch != epoch { break; }
        }
    }

    /// [STUB ON_ABILITY_SPELL_ON] The ordinary cast's real event4 notifies
    /// the caster's live Buffs. No invented native event number is needed.
    pub(crate) fn casting_ability_spell_event(&mut self,owner:Uid){
        self.lifecycle_signal(owner,super::relic_buff_lifecycle::Signal::Spell);
        let buffs=self.buffs.by_owner.get(owner as usize).cloned().unwrap_or_default();
        for buff in buffs{let instance=self.buffs.insts[buff as usize];if instance.finished||!instance.enabled{continue;}
            let actions=self.buffs.specs[instance.spec as usize].graph.as_ref().map(|g|g.ability_spell.clone()).unwrap_or_default();
            if !actions.is_empty(){let mut cx=self.buff_ctx(buff);cx.main_target=self.enemy_casting_held.last_input.get(&owner).copied();cx.kill_target_hosted=true;self.run_list(&cx,&actions);}
        }
        self.flush_finished_buffs_native(owner);
    }
    /// [STUB ON_BEFORE_DISAPPEAR] Route disappearance records live flight
    /// time before changing the actual visibility state. This literal hook
    /// uses the ordinary node context without inventing a native event number.
    pub(crate) fn casting_before_disappear(&mut self,owner:Uid){
        self.global_aura_on_disappear(owner);
        if self.world.disappeared[owner as usize]{return;}
        let buffs=self.buffs.by_owner.get(owner as usize).cloned().unwrap_or_default();
        for buff in buffs {let instance=self.buffs.insts[buff as usize];if instance.finished||!instance.enabled{continue;}
            let actions=self.buffs.specs[instance.spec as usize].graph.as_ref().map(|g|g.before_disappear.clone()).unwrap_or_default();
            if !actions.is_empty(){let cx=self.buff_ctx(buff);self.run_list(&cx,&actions);}
        }
    }

    /// [STUB ON_BEFORE_APPEAR] Run actual enabled Buff callbacks while the
    /// owner is still hidden, then flush the finished one-shot checker.
    pub(crate) fn casting_before_appear(&mut self,owner:Uid)->bool{
        if !self.world.alive[owner as usize]{return false;}
        if !self.world.disappeared[owner as usize]{return true;}
        let epoch=self.node_refusal_epoch;
        let buffs=self.buffs.by_owner.get(owner as usize).cloned().unwrap_or_default();
        for buff in buffs {
            let instance=self.buffs.insts[buff as usize];if instance.finished||!instance.enabled{continue;}
            let actions=self.buffs.specs[instance.spec as usize].graph.as_ref().map(|g|g.before_appear.clone()).unwrap_or_default();
            if !actions.is_empty(){let cx=self.buff_ctx(buff);self.run_list(&cx,&actions);}
            if self.node_refusal_epoch!=epoch||!self.world.alive[owner as usize]{return false;}
        }
        self.flush_finished_buffs_native(owner);
        self.node_refusal_epoch==epoch&&self.world.alive[owner as usize]
    }

    pub(crate) fn casting_abnormal_dirty(&mut self,owner:Uid){
        self.sync_buff_status_switches(owner);
        let buffs=self.buffs.by_owner.get(owner as usize).cloned().unwrap_or_default();
        for buff in buffs {
            let inst=self.buffs.insts[buff as usize];
            if inst.finished||!inst.enabled {continue;}
            let actions=self.buffs.specs[inst.spec as usize].graph.as_ref()
                .map(|g|g.abnormal_dirty.clone()).unwrap_or_default();
            if !actions.is_empty(){let cx=self.buff_ctx(buff);self.run_list(&cx,&actions);}
        }
        self.flush_finished_buffs_native(owner);
    }

    /// [STUB ON_ABILITY_CAST_ON_TARGET] Literal attack companion damage uses
    /// the actual selected target before delivery, including projectiles.
    pub(crate) fn ability_cast_target_event(&mut self,owner:Uid,target:Uid,main:Option<Uid>){
        self.special_charge_release(owner,target);
        let ev=Ev::AbilityCastOnTarget;
        let ids=self.buffs.by_owner.get(owner as usize).cloned().unwrap_or_default();
        for buff in ids{
            let inst=self.buffs.insts[buff as usize];if inst.finished||!inst.enabled{continue;}
            let Some(graph)=self.buffs.specs[inst.spec as usize].graph.clone()else{continue;};
            let Some(ops)=graph.ops(ev)else{continue;};
            let mut cx=self.buff_ctx(buff);cx.target=Some(target);cx.main_target=main;
            self.run_buff_event_list(buff,ev,&cx,ops);
        }
    }
    /// Entity.OnFinish -> killer.OnTargetKilled
    /// -> BuffContainer.OnTargetKilled. The target stack holds
    /// the dying entity; Buff.OnTargetKilled runs event 9 without replacing
    /// TARGET with the buff owner. The target's buffs still exist here.
    pub(crate) fn target_killed_event(&mut self, killer: Uid, target: Uid) {
        if self.graph_ev_mask & crate::nodes::ev_bit(Ev::TargetKilled) == 0 {
            return;
        }
        let guard = self.buffs.owner_event_iter(killer);
        for b in guard.iter() {
            let inst = &self.buffs.insts[b as usize];
            // Check at each dispatch, since an earlier callback can finish
            // or disable a later buff in this same container.
            if inst.finished || !inst.enabled {
                continue;
            }
            let Some(g) = self.buffs.specs[inst.spec as usize].graph.clone() else { continue };
            let Some(ops) = g.ops(Ev::TargetKilled) else { continue };
            let mut cx = self.buff_ctx(b);
            cx.target = Some(target);
            cx.main_target = Some(target);
            cx.kill_target_hosted = true;
            self.run_buff_event_list(b,Ev::TargetKilled,&cx,ops);
        }
    }

    /// [STUB Entity.OnBorn/Unit.OnBorn ] Entity callbacks run
    /// before registration; only Buffs already on the Entity see OwnerBorn.
    pub(crate) fn owner_born_event(&mut self, uid: Uid) {
        use crate::world::BornPhase;
        let u = uid as usize;
        if self.world.born_phase[u] != BornPhase::Allocated { return; }
        if let Err(why)=self.act41_entity_construct(uid){self.act41_fail(why);return;}
        self.world.inited[u] = true;
        self.world.born_phase[u] = BornPhase::EntityBorn;
        self.world.unregister_unit(uid);
        if self.graph_ev_mask & crate::nodes::ev_bit(Ev::OwnerBorn) != 0 && self.world.alive[u] {
            self.run_owner_event(uid, Ev::OwnerBorn, None);
        }
        if self.world.alive[u] { self.world.register_unit(uid); }
        self.world.born_phase[u] = BornPhase::Attaching;
    }

    /// [STUB Unit.OnBorn/BuffContainer.OnOwnerPostBorn/Buff.OnOwnerPostBorn]
    /// Call after common/root-dynamic Buff attachment and before derived
    /// Character/Enemy tails. Controller.OnUnitBorn first attaches global
    /// Buffs and sends UNIT_BORN; event 35 uses the ordinary Buff context.
    pub(crate) fn owner_post_born_event(&mut self, uid: Uid) -> bool {
        use crate::world::BornPhase;
        let u = uid as usize;
        if self.world.born_phase[u] == BornPhase::PostBorn { return self.world.alive[u]; }
        if self.world.born_phase[u] != BornPhase::Attaching {
            self.refuse(crate::backend::Mech::Component, crate::nodes::OWNER_POST_BORN_HOST_GAP.into());
            return false;
        }
        // Publish before callbacks so nested/duplicate notifications cannot reenter.
        self.world.born_phase[u] = BornPhase::PostBorn;
        if !self.world.alive[u] { return false; }
        self.level_globals_on_unit_created(uid);
        self.env_unit_born(uid);
        self.relic_dynamic_on_born(uid);
        self.global_aura_on_unit_born(uid);
        if self.world.alive[u] && self.graph_ev_mask & crate::nodes::ev_bit(Ev::OwnerPostBorn) != 0 {
            self.run_owner_event(uid, Ev::OwnerPostBorn, None);
            self.flush_finished_buffs_native(uid);
        }
        if self.world.alive[u] && !self.predefined_summon_on_born(uid) { return false; }
        self.world.alive[u]
    }

    /// C19 (`4`) Enemy.OnRootTileChanged: root
    /// tile written, then BuffContainer.OnOwnerRootTileChanged ->
    /// ON_OWNER_ROOT_TILE_CHANGED (Buff: event 0x2c,
    /// setMeAsTarget) on the enemy's buffs.
    pub(crate) fn root_tile_changed_event(&mut self, uid: Uid) {
        self.faction_root_changed(uid);
        if self.graph_ev_mask & crate::nodes::ev_bit(Ev::OwnerRootTileChanged) != 0 && self.world.alive[uid as usize] {
            // BuffContainer.OnOwnerRootTileChanged pushes
            // newTile on Context.tileStack for this whole callback list.
            let previous=self.node_tile;
            {
                let cell=World::cell_of(self.world.pos[uid as usize]);
                self.node_tile=self.level.tile(cell).map(|_|cell);
            }
            self.run_owner_event(uid, Ev::OwnerRootTileChanged, None);
            self.node_tile=previous;
        }
    }

    /// Buff.OnMotionModeChanged runs native event 0x3b.
    pub(crate) fn owner_motion_mode_changed_event(&mut self,uid:Uid) {
        if self.graph_ev_mask & crate::nodes::ev_bit(Ev::OwnerMotionModeChanged)!=0 && self.world.alive[uid as usize] {
            self.run_owner_event(uid,Ev::OwnerMotionModeChanged,None);
        }
    }

    /// C19 (`2`) BuffContainer.OnOwnerFinish ->
    /// Buff.OnOwnerFinish(reason, killer) (rule-spec spec) per
    /// enabled, unfinished graph buff of `owner` in ascending uid: reason
    /// REACH_EXIT -> ON_OWNER_REACH_EXIT (0x22, `4`); a dead
    /// reason (`world::finish::is_death`) -> ON_OWNER_KILLED (3) [then 0x1d
    /// ON_OWNER_KILLED_BY_MAIN_TARGET when a killer exists and the reason is
    /// not HP_ZERO_WITH_NO_SOURCE: that event refuses at compile]; then
    /// ON_OWNER_FINISH (4) for every reason; all with setMeAsTarget.
    pub(crate) fn owner_finish_events(&mut self, owner: Uid, reason: u8) {
        self.owner_finish_events_with_source(owner,reason,None);
    }

    pub(crate) fn owner_finish_events_with_source(&mut self, owner:Uid, reason:u8, killer:Option<Uid>) {
        self.route_lifecycle_owner_finish(owner);
        self.enemy_during_clear(owner,None);
        if let Err(why)=self.enemy_transport_finish(owner){self.refuse(crate::backend::Mech::Component,why);}
        let exit = reason == crate::world::finish::REACH_EXIT;
        let dead = crate::world::finish::is_death(reason);
        let mut evs: Vec<Ev> = Vec::with_capacity(2);
        if exit {
            evs.push(Ev::OwnerReachExit);
        }
        if dead {
            evs.push(Ev::OwnerKilled);
            if killer.is_some() && reason!=crate::world::finish::HP_ZERO_WITH_NO_SOURCE {evs.push(Ev::OwnerKilledByMainTarget);}
        }
        evs.push(Ev::OwnerFinish);
        if evs.iter().all(|&e| self.graph_ev_mask & crate::nodes::ev_bit(e) == 0) {
            return;
        }
        let guard = self.buffs.owner_event_iter(owner);
        let hit: Vec<BuffUid> = guard.iter()
            .filter(|&x| {
                let i = &self.buffs.insts[x as usize];
                self.buffs.native_event_iteration || !i.finished && i.enabled && self.buffs.specs[i.spec as usize].graph.as_ref().is_some_and(|g| evs.iter().any(|&e| g.ops(e).is_some()))
            })
            .collect();
        for b in hit {
            if !self.buffs.insts[b as usize].enabled {continue;}
            for &e in &evs {
                if self.buffs.insts[b as usize].finished || (self.buffs.native_event_iteration && !self.buffs.insts[b as usize].enabled) {
                    break;
                }
                let spec = self.buffs.insts[b as usize].spec as usize;
                let Some(g) = self.buffs.specs[spec].graph.clone() else { break };
                let Some(ops) = g.ops(e) else { continue };
                let mut cx = self.buff_ctx(b);
                cx.main_target=killer;cx.kill_target_hosted=true;
                self.run_buff_event_list(b,e,&cx,ops);
            }
        }
    }

    /// C23 (`2`) ON_TAKE_DAMAGE on `dst`'s graph buffs for an
    /// damage packet from `src` (Entity.OnTakeDamage ->
    /// BuffContainer.OnTakeDamage, ensure c23-a: every unfinished
    /// enabled buff, ChangeGuard modifier set, no cancel check), run before
    /// the hp is set (inside `_OnApplyingModifier`) and ahead of the
    /// evasion rolls (the unhurtable / miss cancel happens in OnTakeDamage
    /// before the container runs).
    #[inline]
    pub(crate) fn take_damage_event(&mut self, src: Option<Uid>, dst: Uid, info: ModInfo) -> Fp {
        let saved=std::mem::replace(&mut self.packet_scale,Fp::ONE);
        if self.graph_ev_mask & crate::nodes::ev_bit(Ev::TakeDamage) != 0 && self.world.alive[dst as usize] {
            self.run_owner_event_mod(dst, Ev::TakeDamage, Some((src, dst)), Some(info));
        }
        std::mem::replace(&mut self.packet_scale,saved)
    }

    /// C26 (`2`) ON_OUTPUT_DAMAGE on the source `src`'s
    /// graph buffs for a damage packet to `dst` (modifier context; nodes.rs
    /// Ev::OutputDamage).
    #[inline]
    pub(crate) fn output_damage_event(&mut self, src: Option<Uid>, dst: Uid, info: ModInfo) -> Fp {
        let Some(s) = src else { return Fp::ONE };
        let saved=std::mem::replace(&mut self.packet_scale,Fp::ONE);
        self.comp_on_output_damage(s);
        if !info.cancelled && info.value>Fp::ZERO {self.passive_talent_output(s);}
        if self.graph_ev_mask & crate::nodes::ev_bit(Ev::OutputDamage) != 0 && self.world.alive[s as usize] && self.world.alive[dst as usize] {
            self.run_owner_event_mod(s, Ev::OutputDamage, Some((Some(s), dst)), Some(info));
        }
        std::mem::replace(&mut self.packet_scale,saved)
    }

    /// ApplyModifier's source output phase, then target take phase.
    pub(crate) fn damage_modifier_event(&mut self, src: Option<Uid>, dst: Uid,
        info: ModInfo, ev: Ev, shared_flags: u32) -> ModInfo {
        let owner = if ev == Ev::OutputDamage {
            let Some(owner) = src else { return info };
            self.comp_on_output_damage(owner);
            if !info.cancelled && info.value>Fp::ZERO {self.passive_talent_output(owner);}
            owner
        } else { dst };
        self.damage_modifier_owner_event(owner, src, dst, info, ev, shared_flags)
    }

    /// Evade.Execute calls snapshot.source.OnEvadeDamage after a
    /// successful Cancel(2). Its native Buff event 15 writes the modifier back.
    pub(crate) fn evade_damage_event(&mut self, owner: Uid, src: Option<Uid>, dst: Uid,
        info: ModInfo, shared_flags: u32) -> ModInfo {
        self.damage_modifier_owner_event(owner, src, dst, info, Ev::EvadeDamage, shared_flags)
    }

    /// One owner list, with C3 and graph actions sharing the actual modifier.
    /// Value scopes are stacked; cancellation stays in the local ModInfo, so
    /// nested packets and nested OnEvadeDamage cannot clear the outer state.
    pub(crate) fn damage_modifier_owner_event(&mut self, owner: Uid, src: Option<Uid>, dst: Uid,
        mut info: ModInfo, ev: Ev, shared_flags: u32) -> ModInfo {
        if !self.world.alive[owner as usize] || !self.world.alive[dst as usize] { return info; }
        info.shared = shared_flags;
        let saved = self.packet_value.replace(info.value);
        let guard = self.buffs.owner_event_iter(owner);
        for b in guard.iter() {
            let inst = self.buffs.insts[b as usize];
            if inst.finished || !inst.enabled { continue; }
            if self.fan_rows_only && !self.buffs.specs[inst.spec as usize].fan_row { continue; }
            info.value = self.packet_value.expect("active modifier");
            info.cancelled |= self.live_modifier_cancelled(src, dst);
            let trig = match ev { Ev::OutputDamage => Some(crate::template::Trigger::OutputDamage),
                Ev::TakeDamage => Some(crate::template::Trigger::TakeDamage), _ => None };
            if let Some(trig) = trig {
                info = self.c3_damage_actions_at_event(b, src, dst, info, shared_flags, trig);
                self.packet_value = Some(info.value);
            }
            let Some(graph) = self.buffs.specs[inst.spec as usize].graph.clone() else { continue };
            let Some(ops) = graph.ops(ev) else { continue };
            let mut cx = self.buff_ctx(b);
            cx.modifier = Some((src, dst));
            cx.modk = Some(info);
            cx.main_target = Some(dst);
            cx.kill_target_hosted = true;
            cx.ignore_for_sp = info.ignore_for_sp;
            cx.packet_base = Some(info.value);
            let epoch = self.node_refusal_epoch;
            self.run_buff_event_list(b,ev,&cx,ops);
            if self.node_refusal_epoch != epoch { break; }
        }
        info.value = self.packet_value.expect("active modifier");
        info.cancelled |= self.live_modifier_cancelled(src, dst);
        self.packet_value = saved;
        info
    }

    /// Entity._OnApplyingModifier L50-88: target buff container
    /// before damage/heal-specific processing. Buff L42-46 writes
    /// the snapshot modifier back; container L111-118 sets it again
    /// for each unfinished enabled buff. Reuse the scoped mutable value lane.
    pub(crate) fn applying_modifier_event(&mut self, src: Option<Uid>, dst: Uid, info: ModInfo, shared: u32) -> ModInfo {
        if self.graph_ev_mask & crate::nodes::ev_bit(Ev::ApplyingModifier) == 0 { return info; }
        // A nested heal is a different modifier even when source/target
        // coincide. It must not inherit an outer damage cancellation lane.
        let independent = info.heal || !info.damage;
        let outer = if independent { self.live_modifier.take() } else { None };
        let result = self.damage_modifier_event(src, dst, info, Ev::ApplyingModifier, shared);
        if independent { self.live_modifier = outer; }
        result
    }

    /// C8: the spec of a node-created child buff (registered on first use;
    /// C26: with its `CBuff::peek` values).
    pub(crate) fn node_child_spec(&mut self, buff: &crate::nodes::ChildBuff, b: BuffUid) -> crate::buff::SpecId {
        let key = std::sync::Arc::as_ptr(&buff.0) as usize;
        match self.node_child_specs.get(&key) {
            Some(&s) => s,
            None => {
                let kind = self.buffs.specs[self.buffs.insts[b as usize].spec as usize].source_kind;
                let sp = crate::systems::components::spec_of(&buff.0, kind, &mut self.programs);
                let s = self.buffs.register(sp);
                self.has_programs = !self.programs.is_empty();
                self.node_child_specs.insert(key, s);
                if !buff.0.peek.is_empty() {
                    self.spec_peek.insert(s, buff.0.peek.clone());
                }
                s
            }
        }
    }

    /// C19 (`1`): `ev` (ON_BEFORE_APPLYING_MODIFIER /
    /// ON_APPLIED_MODIFIER) on `dst`'s graph buffs for a packet from `src`.
    #[inline]
    pub(crate) fn modifier_event(&mut self, ev: Ev, src: Option<Uid>, dst: Uid, info: ModInfo) {
        if self.graph_ev_mask & crate::nodes::ev_bit(ev) != 0 && self.world.alive[dst as usize] {
            self.run_owner_event_mod(dst, ev, Some((src, dst)), Some(info));
        }
    }

    /// C11 ON_CALCULATE_DAMAGE (nodes.rs Ev::CalculateDamage): the damage
    /// source's graph buffs run event 0xe in the owner event iterator with TARGET
    /// = the damage target; AtkScaleUp merges into the AttackInfo atkScale
    /// (starting at 1: the caller's atk already carries the base scale);
    /// the formula atk is `atk` x the merged factor.
    pub(crate) fn calc_damage_atk(&mut self, src: Uid, dst: Uid, atk: Fp) -> Fp {
        let guard = self.buffs.owner_event_iter(src);
        let hit: Vec<BuffUid> = guard.iter()
            .filter(|&x| {
                let i = &self.buffs.insts[x as usize];
                self.buffs.native_event_iteration || !i.finished && i.enabled && self.buffs.specs[i.spec as usize].graph.as_ref().is_some_and(|g| g.ops(Ev::CalculateDamage).is_some())
            })
            .collect();
        if hit.is_empty() {
            return atk;
        }
        let saved = self.calc_scale;
        self.calc_scale = Fp::ONE;
        for b in hit {
            let state=self.buffs.insts[b as usize];
            if state.finished || (!state.enabled) {
                continue;
            }
            let spec = self.buffs.insts[b as usize].spec as usize;
            let Some(g) = self.buffs.specs[spec].graph.clone() else { continue };
            let Some(ops) = g.ops(Ev::CalculateDamage) else { continue };
            let mut cx = self.buff_ctx(b);
            cx.target = Some(dst);
            self.run_buff_event_list(b,Ev::CalculateDamage,&cx,ops);
        }
        let k = self.calc_scale;
        self.calc_scale = saved;
        if k == Fp::ONE {
            atk
        } else {
            atk.mul(k)
        }
    }

    /// C9 ON_OWNER_BLOCKEE_CHANGED (Character.OnBlockeeChanged /
    /// Enemy.OnBlockeeChanged -> Buff.OnOwnerBlockeeChanged):
    /// the blocker's buffs, then the blocked enemy's 假设：, each
    /// while alive.
    pub(crate) fn blockee_changed(&mut self, blocker: Uid, enemy: Uid) {
        // C11 BlockedToggleChecker `_buffsToBlockee` (owner event 0x18).
        self.comp_on_blockee_changed(enemy);
        if self.graph_ev_mask & crate::nodes::ev_bit(Ev::OwnerBlockeeChanged) == 0 {
            return;
        }
        for u in [blocker, enemy] {
            if self.world.alive[u as usize] {
                self.run_owner_event(u, Ev::OwnerBlockeeChanged, None);
            }
        }
    }

    /// ActionUtil.RunActions over `ops` (module doc of `nodes.rs`).
    pub(crate) fn run_list(&mut self, cx: &Ctx, ops: &[Op]) -> bool {
        // 假设： Context.ChangeGuard keeps unmodified snapshot
        // fields across child buff action lists; restore ambient tile at exit.
        let previous=self.node_tile;
        self.node_tile=cx.tile.or(previous);
        // Evidence: the running Buff owns what its actions add (`evidence.rs`).
        let _origin=cx.buff.and_then(|b|self.evidence_scope(Some(b)));
        let result=self.run_list_inner(cx,ops);
        self.node_tile=previous;
        result
    }

    fn run_list_inner(&mut self, cx:&Ctx, ops:&[Op])->bool {
        let mut result = true;
        for op in ops {
            let run = match op.exec_condition() {
                0 => true,
                1 => result,
                2 => !result,
                _ => false,
            };
            if !run {
                return false;
            }
            let mut current=*cx;
            if let (Some(base),Some(info))=(cx.packet_base,current.modk.as_mut()) {info.value=self.packet_value.unwrap_or_else(||base.mul(self.packet_scale));}
            if current.packet_base.is_some() {
                if let (Some((src, dst)), Some(info)) = (current.modifier, current.modk.as_mut()) {
                    info.cancelled |= self.live_modifier_cancelled(src, dst);
                }
            }
            let epoch = self.node_refusal_epoch;
            result = self.run_op(&current, op);
            if self.node_refusal_epoch != epoch { return false; }
        }
        result
    }

    fn contains_buff(&self, owner: Uid, key: &str) -> bool {
        { return self.buffs.contains_enabled(owner, key, None); }

    }

    /// C8 AddDerivedBuffSafe(child, finishIfParentFinish): the parent's
    /// derived children finish with it.
    pub(crate) fn finish_derived(&mut self, parent: BuffUid) {
        if let Some(kids) = self.derived_buffs.remove(&parent) {
            for k in kids {
                if !self.buffs.insts[k as usize].finished {
                    self.remove_buff(k, "parent_finished");
                }
            }
        }
    }

    /// C8: start the periodic trigger of a new instance whose graph has
    /// ON_BUFF_TRIGGER.
    pub(crate) fn node_trigger_start(&mut self, b: BuffUid) {
        let spec = self.buffs.insts[b as usize].spec as usize;
        if let Some((first, _)) = self.buffs.specs[spec].graph.as_ref().and_then(|g| g.trigger) {
            self.buff_triggers.insert(b, first);
            if let Some(n) = self.buffs.specs[spec].graph.as_ref().and_then(|g| g.trigger_count) {
                self.buff_trigger_counts.insert(b, n);
            }
        }
    }

    /// C8 Buff.OnTick trigger part for the owner's instances (before the
    /// lifetime countdown): while enabled, the timer counts down; at 0 it
    /// restarts at the interval and ON_BUFF_TRIGGER runs.
    pub(crate) fn node_trigger_tick(&mut self, owner: Uid) {
        let list: Vec<BuffUid> = match self.buffs.by_owner.get(owner as usize) {
            Some(l) => l.iter().copied().filter(|x| self.buff_triggers.contains_key(x)).collect(),
            None => return,
        };
        for b in list {self.node_trigger_tick_one(b);}
    }

    /// BuffContainer.Tick's native per-instance OnTick order: trigger and
    /// lifetime belong to one buff before advancing to the next one.
    pub(crate) fn node_trigger_tick_one(&mut self,b:BuffUid) {
        let i = self.buffs.insts[b as usize];
        if i.finished {
            self.buff_triggers.remove(&b);
            self.buff_trigger_counts.remove(&b);
            return;
        }
        if !i.enabled || !self.world.alive[i.owner as usize] {return;}
        if self.buff_trigger_counts.get(&b) == Some(&0) {return;}
        let Some(&remaining)=self.buff_triggers.get(&b) else {return;};
        let graph=self.buffs.specs[i.spec as usize].graph.as_ref();
        // [STUB Buff.OnTick] A read-only slot may be absent on this Buff
        // while present on a child. GetFpOrDefault then uses this Buff's
        // authored period; an explicit live zero still disables its timer.
        let literal=graph.and_then(|g|g.trigger).map(|t|t.1);
        let period=graph.and_then(|g|g.rt_keys.iter().position(|k|k.eq_ignore_ascii_case("interval")))
            .and_then(|slot|self.bb_get(b,crate::nodes::BbRef::Rt(slot as u8))).map(Fp::from_f32).or(literal);
        let Some(period)=period else {self.refuse(crate::backend::Mech::Component,"Buff trigger period source missing".into());return;};
        let period=period.max(Fp::ZERO);
        if period<=Fp::from_raw(42_950){return;}
        let left = remaining - self.dt;
        // PeriodicTimer readiness uses the existing native MathUtil.LE
        // tolerance: a serialized float 0.1 is three 30 Hz ticks.
        if !crate::nodes::Cmp::Le.test_source(left,Fp::ZERO,true) {
            self.buff_triggers.insert(b, left);
            return;
        }
        // Buff.OnTick: m_triggerTimer is a PrecisePeriodicTimer;
        // when ready, Next adds the period to the remaining time
        // (remaining += period), keeping the overshoot. A first trigger from
        // 0 therefore re-fires period - dt later (P3 D18, c1-gravel).
        self.buff_triggers.insert(b, left + period);
        //  raw C L40-54 (rule engine): same native signed
        // count as a manual Trigger call. Keep this old
        // timer host's existing count/timing contract, including its guards.
        self.buffs.insts[b as usize].triggerable = i.trigger_count.is_some_and(|n| n > 1);
        self.run_buff_graph(b, Ev::BuffTrigger);
        if let Some(n)=self.buffs.insts[b as usize].trigger_count.as_mut() {
            if *n > 0 {*n -= 1;}
        }
        // C10: a finite count decrements after the actions; at 0 the
        // trigger stops (Buff.OnTick skips count 0).
        if let Some(n) = self.buff_trigger_counts.get_mut(&b) {
            *n -= 1;
            if *n == 0 {
                self.buff_trigger_counts.remove(&b);
                self.buff_triggers.remove(&b);
            }
        }
    }

    /// C8 sourceless PURE packet (NoSourceDamage): no evasion, no damage
    /// modifier, def / res do not apply to PURE; INVINCIBLE blocks it; then
    /// the usual callbacks (SP on hit taken unless `ignore_for_sp`, the
    /// owner's ON_TAKE_DAMAGE program, death without a killer).
    pub(crate) fn no_source_damage(&mut self, dst: Uid, value: Fp, ignore_for_sp: bool) {
        {
            self.node_damage(crate::systems::damage::NodePacket { attack_type: None, src: None, at: dst, dst,
                atk: value, dtype: crate::data::DamageType::True, calc: false,
                skip: false, unhurtable: true, ignore_for_sp });
            return;
        }

    }

    /// Buff.TryUpdateAttributeModifier -> _SetAttributeModifier
    /// : compare all four cached final channels using native FP Equals,
    /// then replace the complete attribute cache and dirty the owner.
    pub(crate) fn node_set_attribute_channels(&mut self,b:BuffUid,attr:crate::attributes::Attr,next:[Fp;4]) {
        use crate::attributes::{FormulaItem as F,process_final_scaler};
        let inst=&self.buffs.insts[b as usize];
        let old=self.buffs.channel_overrides.get(&b).and_then(|v|v.iter().find(|(a,_)|*a==attr)).map(|(_,c)|*c).unwrap_or_else(|| {
            let mut c=[Fp::ZERO,Fp::ZERO,Fp::ZERO,Fp::ONE];
            for &(a,f,v) in &self.buffs.spec_of(b).mods {
                if a!=attr {continue;}
                match f {F::Addition=>c[0]+=v,F::Multiplier=>c[1]+=v,F::FinalAddition=>c[2]+=v,F::FinalScaler=>c[3]=c[3].mul(process_final_scaler(v)),_=>{}}
            }
            c
        });
        if old.into_iter().zip(next).all(|(a,b)|crate::nodes::Cmp::Eq.test_source(a,b,true)) {return;}
        let owner=inst.owner;let pre=self.world.attrs[owner as usize];
        let v=self.buffs.channel_overrides.entry(b).or_default();
        if let Some((_,c))=v.iter_mut().find(|(a,_)|*a==attr) {*c=next;} else {v.push((attr,next));}
        self.recompute_attrs(owner,&pre);
        // Report the new attributes (e.g. RemainingRatioToAttributeModifier on
        // each ON_BUFF_TRIGGER) so traces see graph-driven attribute changes.
        self.emit_buff(crate::event::Kind::BuffRefresh,b,"attribute_channels",0,&pre,None);
    }

    /// C21: an operand's value on buff `b` (None = the key is missing).
    pub(crate) fn bb_get(&self, b: BuffUid, r: crate::nodes::BbRef) -> Option<f32> {
        match r {
            crate::nodes::BbRef::Lit(v) => v,
            crate::nodes::BbRef::Rt(i) => self.rt_bb.get(&b).and_then(|v| v.get(i as usize).copied().flatten()),
        }
    }

    /// C21: Blackboard.Assign of slot `i` on buff `b`.
    pub(crate) fn bb_set(&mut self, b: BuffUid, i: u8, v: f32) {
        if let Some(x) = self.rt_bb.get_mut(&b).and_then(|s| s.get_mut(i as usize)) {
            *x = Some(v);
        }
    }

    pub(crate) fn run_op(&mut self, cx: &Ctx, op: &Op) -> bool {
        // Buff-context nodes (CreateBuff / FinishBuff / NoSourceDamage)
        // compile only in buff lists, so `b` is set for them.
        let b = cx.buff.unwrap_or(0);
        match op {
            Op::Act46(action)=>match self.act46_action(cx,action){Ok(value)=>value,Err(why)=>{self.refuse(crate::backend::Mech::Component,why);false}},
            Op::AttackPayload(plan)=>self.run_attack_payload_node(cx,plan),
            Op::ModifierDamageHost(plan)=>self.run_modifier_damage_host(cx,plan),
            Op::PassiveBlackboard(plan)=>self.run_passive_blackboard(cx,plan),
            Op::PassiveAppearance(plan)=>self.run_passive_appearance(cx,plan),
            Op::PassiveEvent(plan)=>self.run_passive_event(cx,plan),
            Op::DamageEventHost(plan)=>self.run_damage_event_host(cx,plan),
            Op::G6Passive(plan)=>self.run_g6_passive(cx,plan),
            Op::EpModifier(node)=>self.run_ep_modifier_node(cx,node),
            Op::RouteMovement(plan)=>self.run_route_movement_op(cx,plan),
            Op::BuffLifecycle(plan)=>self.run_buff_lifecycle_host(cx,plan),
            Op::FanOnly(plan)=>self.run_fan_only(cx,plan),
            Op::TileDeployment(plan)=>self.run_tile_deployment_node(cx,plan),
            Op::AuraPush(plan)=>self.aura_push_node(cx,plan),
            Op::RelicEvent { key,bb,event } => self.run_relic_literal(b,key,bb,*event,cx),
            Op::LogExtra {at,key,value,default,host,kind,attribute} => {
                let Some(mut target)=self.node_role(cx,*at) else {return false;};
                if *host {if let Some(h)=self.world.unit_meta[target as usize].token_host {
                    if self.world.unit_meta[h as usize].actual_character {target=h;}
                }}
                let key=match kind.as_str() {
                    "SIMPLE"=>key.clone(),
                    "DETAILED"=>format!("DETAILED:{target}:{key}"),
                    "ATTRIBUTE"=>{
                        let u=target as usize;
                        let v=match attribute.as_str() {
                            "HP_RATIO"=>self.world.hp[u].div(self.world.stats[u].max_hp),
                            "SP"=>self.world.op[u].as_ref().and_then(|o|o.skill).map(|s|s.sp).unwrap_or(self.world.enemy_sp[u]),
                            _=>Fp::ZERO, // Native enum fallthrough explicitly serializes 0.
                        };
                        format!("ATTRIBUTE:{attribute}:{target}:{}",v.to_f64())
                    },
                    _=>format!("{kind}:{key}"),
                };
                let v=value.and_then(|v|cx.buff.and_then(|b|self.bb_get(b,v))).map(|v|v.floor() as i64).unwrap_or(*default);
                self.log_extra_battle_info(target,&key,v,false)
            }
            Op::LogEnemyTotal { at,key } => {
                let Some(t)=self.node_role(cx,*at) else {return false;};
                self.log_enemy_total(t,key)
            }
            Op::Trap(op) => self.run_trap_op(cx,op),
            Op::Branch(op) => self.move_next_level_branch(op),
            Op::CastingCard(op) => self.run_casting_card_op(cx,op),
            Op::GameMode(op) => self.run_game_mode_op(cx,op),
            Op::CastingCleanup(op)=>self.run_casting_cleanup_op(cx,op),
            Op::CastingRope(op)=>self.run_casting_rope_op(cx,op),
            Op::ElementBlock(op)=>self.run_element_block_op(cx,op),
            Op::BounceForce(op) => self.run_bounce_force(cx,op),
            Op::EnvironmentTile(op) => self.run_environment_tile_node(cx,op),
            Op::CastingNative(op) => self.run_casting_native_op(cx,op),
            Op::CastingSeal(op)=>self.run_casting_seal_op(cx,op),
            Op::CastingSui(op) => self.run_casting_sui_op(cx,op),
            Op::CastingTrace(op) => self.run_casting_trace_op(cx,op),
            Op::CastingComplex(op) => self.run_casting_complex_op(cx,op),
            Op::AdjustEnemyRootHeight { at, instant } => {
                self.adjust_enemy_root_height(cx, *at, *instant)
            }
            Op::OwnerAction(op)=>self.owner_action_node(cx,op),
            Op::CastingAdjacent(op) => self.run_casting_adjacent_op(cx,op),
            Op::CastingEnd(op) => self.run_casting_end_op(cx,op),
            Op::CastingBridge(op) => self.run_casting_bridge_op(cx,op),
            Op::EmptyAnimated(op) => self.run_empty_animated_effect(cx,op),
            Op::CastingSide(op) => self.run_casting_side_op(cx,op),
            Op::EnemyToggle(op) => self.run_enemy_toggle_node(cx,op),
            Op::Act44(op) => self.run_act44_node(cx,op),
            Op::NativeCardRecharge(op) => self.run_native_card_recharge(cx,op),
            Op::TileSpatialNode(op)=>self.run_tile_spatial_node(cx,op),
            Op::Transport(op) => self.run_transport_op(cx,op),
            Op::TransportCheck(op) => self.run_transport_check(cx,op),
            Op::RandomBranch(op) => self.pick_random_branch_phase(op),
            Op::BuffViaSelector { source,centre,ability_from,name,override_source,buff_source,exclude,buff,derived,finish_if_parent_done,fail_if_empty,target_count } => {
                let (Some(source),Some(centre))=(self.node_role(cx,*source),self.node_role(cx,*centre)) else {return false;};
                let override_src=self.node_role(cx,*buff_source);
                let buff_src=if *override_source {override_src.unwrap_or(source)}else{source};
                let owner=match ability_from {Some(at)=>{let Some(o)=self.node_role(cx,*at) else{return false;};o},None=>source};
                if name.is_empty() {return false;}
                let selector=match self.attached_selector(owner,name) {None=>return false,Some(None)=>return true,Some(Some(s))=>s};
                if exclude.is_some() && !matches!(selector.class.as_str(),"AdvancedSelector"|"AdvancedSelectorWithTagAndBuffKey"|"SecondaryFilterAdvancedSelector") {return false;}
                if let Some(at)=exclude {
                    if let Some(e)=self.node_role(cx,*at) {
                        let Some(st)=self.world.comp[owner as usize].as_mut() else{return false;};
                        st.selector_excludes.push((name.clone(),e));
                    }
                }
                let excluded:Vec<_>=self.world.comp[owner as usize].as_ref().into_iter().flat_map(|s|s.selector_excludes.iter()).filter_map(|(n,e)|(n==name).then_some(*e)).collect();
                let targets=match self.find_selector_targets_rng(owner,centre,&selector,&excluded) {Ok(v)=>v,Err(e)=>{self.refuse(crate::backend::Mech::Component,format!("selector {name}: {e}"));return false;}};
                let empty=targets.is_empty();
                let mut copied_bb=self.rt_bb.get(&b).cloned();
                if let Some(slot)=target_count {
                    let mut bb=copied_bb.take().map(Vec::from).unwrap_or_default();
                    bb.resize(bb.len().max(*slot as usize+1),None);
                    bb[*slot as usize]=Some(targets.len() as f32);
                    copied_bb=Some(bb.into_boxed_slice());
                }
                if let Some(buff)=buff {
                    let spec=self.node_child_spec(buff,b);
                    for target in targets {
                        self.rt_parent=copied_bb.clone();
                        let child=self.add_buff(spec,target,Some(buff_src));self.rt_parent=None;
                        if let Some(child)=child {
                            if *derived {
                                if !self.buffs.insts[b as usize].finished {self.derived_buffs.entry(b).or_default().push(child);}
                                else if *finish_if_parent_done&&!self.buffs.insts[child as usize].finished {self.remove_buff(child,"parent_finished");}
                            }
                        }
                    }
                }
                if *fail_if_empty&&empty {return false;}
                if exclude.is_some() {if let Some(st)=self.world.comp[owner as usize].as_mut() {st.selector_excludes.retain(|(n,_)|n!=name);}}
                true
            }
            Op::CharacterRootHeight { at, .. } | Op::EnemyId { at, .. } => {
                let target = self.node_role(cx, *at);
                let result = match op {
                    Op::CharacterRootHeight { height, unset, .. } => self.g3d_character_root_height(target, *height, *unset),
                    Op::EnemyId { ids, unset, .. } => self.g3d_enemy_id(target, ids, *unset),
                    _ => unreachable!(),
                };
                match result { Ok(v) => v, Err(e) => { self.refuse(crate::backend::Mech::Component, e); false } }
            }
            Op::GlobalUnitStatus(action)=>self.global_unit_status_action(cx,action),
            Op::EnemyTalentKey{at,key} => {
                // [STUB CheckEnemyTalentContainsKey] The parasitic text only
                // affects enemies carrying that authored talent. A non-Enemy
                // is a false predicate, not a missing Enemy data fallback.
                let Some(owner)=self.node_role(cx,*at) else {return false;};
                let Some(enemy)=self.world.enemy[owner as usize] else {return false;};
                let Some(template)=self.level.enemies.get(enemy.template as usize) else {
                    self.refuse(crate::backend::Mech::Component,"CheckEnemyTalentContainsKey enemy data missing".into());return false;
                };
                !key.is_empty() && template.talent_bb.iter().any(|(name,_,_)|name.eq_ignore_ascii_case(key))
            },
            Op::CheckTriggerable => cx.buff.is_some_and(|id|self.buffs.insts[id as usize].triggerable),
            Op::CheckSkillAffecting{at}=>self.node_role(cx,*at).and_then(|uid|self.world.op[uid as usize].as_ref()).and_then(|o|o.skill).and_then(|s|s.active).is_some_and(|b|!self.buffs.insts[b as usize].finished),
            Op::NamedDamage {key,damage} => {
                let old=self.enemy_damage_events.pending_key.replace(key.clone());
                let result=self.run_op(cx,damage);
                self.enemy_damage_events.pending_key=old;
                result
            },
            Op::AdvancedApplyDamageRt {src,at,dtype,scale,default} => {
                let (Some(source),Some(target))=(self.node_role(cx,*src),self.node_role(cx,*at)) else{return false;};
                if !self.world.alive[target as usize] {return true;}
                let scale=self.bb_get(b,*scale).map(Fp::from_f32).unwrap_or(*default);
                let atk=self.world.stats[source as usize].atk.mul(scale);
                self.deal_damage_with_producer(source,target,atk,*dtype,Fp::ZERO,Fp::ZERO,false,None,cx.buff);true
            }
            Op::AdvancedApplyDamage { src, at, dtype, scale } => {
                let (Some(s), Some(t)) = (self.node_role(cx, *src), self.node_role(cx, *at)) else { return false };
                if !self.world.alive[t as usize] {
                    return true;
                }
                let atk = self.world.stats[s as usize].atk.mul(*scale);
                self.deal_damage_with_producer(s,t,atk,*dtype,Fp::ZERO,Fp::ZERO,false,None,cx.buff);
                true
            }
            Op::KnockbackRelative { source, target, force } => {
                let (Some(source), Some(target)) =
                    (self.node_role(cx, *source), self.node_role(cx, *target))
                else { return false };
                let target_index = target as usize;
                if self.world.enemy[target_index].is_none() || !self.world.alive[target_index] {
                    return false;
                }
                if self.world.pos[source as usize] == self.world.pos[target_index] {
                    return false;
                }
                // Keep the shared displacement behavior for this host.
                // The relative node supplies its actual source and target.
                self.literal_cc_shift(source, target, *force, false);
                true
            }
            Op::SwitchMode { at, mode, restart } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                // C12-O: operators too (the skill prefab's switch_mode
                // buffs); one SwitchMode path for both sides.
                let before = self.world.comp[t as usize].as_ref().map(|state| state.mode);
                let epoch = self.node_refusal_epoch;
                self.comp_switch_mode(t, *mode, "switch_mode_node");
                if self.node_refusal_epoch != epoch {
                    return false;
                }
                if *restart && before != Some(*mode)
                    && self.world.comp[t as usize].as_ref().is_some_and(|state| state.mode == *mode)
                {
                    self.restart_active_buff_skill_state(t, cx.buff);
                }
                true
            }
            // [STUB CheckBlockMode] Literal walking/flying Character gate;
            // use the live motion Host so levitation/landing changes it too.
            Op::CheckBlockMode{at,mode}=>self.node_role(cx,*at).is_some_and(|u|self.world.unit_meta[u as usize].actual_character&&i64::from(self.changeable_motion_mode(u))==*mode),
            Op::EnemyProjectilePayload{src,at,plan,actions,inherit_bb}=>{
                let Some(owner)=self.node_role(cx,*src)else{return false;};
                let Some(target)=self.node_role(cx,*at)else{return false;};
                let content=if *inherit_bb {
                    let Some(buff)=cx.buff else{self.refuse(crate::backend::Mech::Component,"projectile source blackboard context missing".into());return false;};
                    super::enemy_projectile_payload_hosts::Content::BuffNodes{actions:actions.clone(),buff,blackboard:self.rt_bb.get(&buff).cloned()}
                }else{super::enemy_projectile_payload_hosts::Content::Nodes(actions.clone())};
                self.payload_launch(owner,target,plan.clone(),content);true
            }
            Op::EnemyProjectileTalent(plan) => self.enemy_projectile_talent_emit(cx,plan.clone()),
            Op::EmitProjectile { src, at, proj, stop } => {
                let Some(s) = self.node_role(cx, *src) else { return false };
                let Some(t) = self.node_role(cx, *at) else { return false };
                let start = self.world.pos[s as usize];
                if s==t && proj.area.is_some() && crate::prefab::get().projectiles.get(&proj.key)
                    .and_then(|p|p.hit.as_ref()).is_some_and(|h|!h.on_reach) {
                    self.casting_contact_burst(proj.clone(),s,start,stop.clone());
                    return true;
                }
                self.spawn_projectile(proj.clone(), Some(s), t, start, crate::systems::projectile::Payload::Actions);
                self.projectile_extra_init(self.proj_seq,Ok(stop.clone()));
                true
            }
            Op::TriggerEnvironment {key,at} => {
                let target=self.node_role(cx,*at);
                match self.trigger_environment(key,target) {
                    Ok(result)=>result,
                    Err(reason)=>{self.refuse(crate::backend::Mech::Component,format!("TriggerEnvSystem: {reason}"));false}
                }
            }
            Op::RootTileInfoMask {at,mask} => {
                let Some(owner)=self.node_role(cx,*at) else {return false};
                match self.root_tile_info_mask(owner,*mask) {
                    Ok(value)=>value,
                    Err(reason)=>{self.refuse(crate::backend::Mech::Component,format!("CheckTargetRootTileInfoMask: {reason}"));false}
                }
            }
            Op::TileBlackboard(plan)=>self.run_tile_blackboard(cx,plan),
            Op::TriggerAbilityTargeted {owner,target,name,checked}=>{
                let Some(o)=self.node_role(cx,*owner)else{return false;};
                // [STUB Entity.canUseAbility] Literal control gate for
                // checked ordinary triggers; disarm alone still permits skills.
                if *checked && (!self.world.alive[o as usize] || self.world.abnormal[o as usize]
                    & (crate::buff::ABN_STUNNED|crate::buff::ABN_FROZEN|crate::buff::ABN_PALSY|crate::buff::ABN_LEVITATE|crate::buff::ABN_SLEEP)!=0) {return false;}
                let input=self.node_role(cx,*target);
                if let Some(cast)=self.cammou_funnel_trigger(o,name,input) {return cast;}
                if let Some(t)=self.comp_tpl(o) {
                    if let Some(i)=(0..self.comp_n(t)).find(|&i|self.comp_active(o,t,i) && self.comp_ability(t,i).alias==*name
                        && crate::predefined_animated::owns(&self.comp_ability(t,i).path)) {
                        if input!=Some(o) {return false;}
                        return match self.common_cast_direct(o,i) {Ok(v)=>v,Err(e)=>{self.refuse(crate::backend::Mech::Component,e);false}};
                    }
                }
                // A6 g9g: predefined Unit._commonAbilities RangedAttackWithExtraActions.
                if let Some(cast)=self.predefined_ranged_extra_trigger(o,name,input) {return cast;}
                self.enemy_component_cast_named_target(o,name,input).unwrap_or(false)
            }
            Op::TriggerAbility { owner, target, name } => {
                let Some(o) = self.node_role(cx, *owner) else { return false };
                let _=self.node_role(cx,*target);
                self.comp_trigger_ability(o, name)
            }
            Op::InterruptAbility { owner, name } => {
                // Nodes.InterruptAbility.Execute: the named ability's
                // InterruptIfNot (+0x380 -> slot36 ->, virtual-dispatch).
                let Some(o) = self.node_role(cx, *owner) else { return false };
                self.comp_interrupt_ability(o, name)
            }
            Op::StopAffectAbility { owner, name } => {
                let Some(o) = self.node_role(cx, *owner) else { return false };
                if self.comp_wrapper(o,name).is_some() {return self.comp_interrupt_ability(o,name);}
                {}
                // : +0x3d0 -> slot41 -> AbilityStandard.StopAffect
                // (virtual-dispatch); other concrete overrides stay explicit gaps.
                match self.common_named_control(o, name, true) {
                    Some(Ok(value)) => value,
                    Some(Err(why)) => { self.refuse(crate::backend::Mech::CastEventPath, why); false }
                    None => { self.refuse(crate::backend::Mech::CastEventPath, "StopAffect lifecycle Host missing".into()); false }
                }
            }
            Op::TriggerEnemySkill { owner, target, name, interrupt, try_direct } => {
                // Nodes.TriggerEnemySkill.Execute.
                let Some(o) = self.node_role(cx, *owner) else { return false };
                if self.world.enemy[o as usize].is_none() || !self.world.alive[o as usize] {
                    return false;
                }
                let Some(i) = self.comp_enemy_skill(o, name) else { return false };
                let tg = self.node_role(cx, *target);
                if tg.is_none() && !*try_direct {
                    return false;
                }
                if *interrupt!=0&&self.enemy_casting_held.parallel_owner==Some(o){
                    self.enemy_casting_held.parallel_skills.push((o,i,*interrupt,tg));
                    true // Scheduled above; the batch flush propagates failure.
                }else{self.trigger_enemy_skill_targeted(o, i, *interrupt, tg)}
            }

            Op::Summon(s) => {
                // C23 Nodes.SummonEnemiesFollowMyRoute.Execute.
                let Some(h) = self.node_role(cx, s.host) else { return false };
                let s = s.clone();
                self.summon_follow_route(h, &s)
            }
            Op::TemplateSummon(n)=>self.run_template_summon_node(cx,n),
            Op::GlobalAuraNode(p) => self.run_global_aura_node(cx,p),
            Op::CastingSequenceSummon(p)=>self.casting_sequence_summon(cx,p),
            Op::RuntimeSummon(s) => {
                {}
                let Some(source) = self.node_role(cx, s.source) else { return false; };
                let Some(target) = self.node_role(cx, s.target) else { return false; };
                let Some(host) = s.host.map_or(Some(source), |r| self.node_role(cx, r)) else { return false; };
                if !s.buffs.is_empty() && cx.buff.is_none() {
                    self.refuse(crate::backend::Mech::Component, "SummonEnemyWithRuntimeRoute buffs require a containing buff Host".into());
                    return false;
                }
                let number = |r: crate::nodes::BbRef| -> Result<Option<f32>, String> {
                    let value = match r {
                        crate::nodes::BbRef::Lit(v) => v,
                        crate::nodes::BbRef::Rt(i) => {
                            let pb = cx.buff.ok_or("runtime blackboard requires a containing buff Host")?;
                            self.rt_bb.get(&pb).and_then(|v| v.get(i as usize)).copied().ok_or("runtime blackboard slot Host missing")?
                        }
                    };
                    if value.is_some_and(|v| !v.is_finite()) { return Err("nonfinite blackboard operand".into()); }
                    Ok(value)
                };
                let grid = |pair: (crate::nodes::BbRef, crate::nodes::BbRef)| -> Result<crate::data::Cell, String> {
                    // GetIntOrDefault's absent-key default is explicitly zero.
                    let row = number(pair.0)?.unwrap_or(0.0);
                    let col = number(pair.1)?.unwrap_or(0.0);
                    Ok(crate::data::Cell { row: bb_int(row, true), col: bb_int(col, true) })
                };
                let operands = (|| -> Result<_, String> {
                    let mut start = match s.source_grid {
                        Some(pair) => grid(pair)?,
                        None => if s.snapshot_tile { cx.tile.unwrap_or_else(||World::cell_of(self.world.pos[source as usize])) } else { World::cell_of(self.world.pos[source as usize]) },
                    };
                    start.row = start.row.wrapping_add(s.certain_offset.0);
                    start.col = start.col.wrapping_add(s.certain_offset.1);
                    let end = if s.source_end {
                        // The original casts the source to Enemy before using
                        // its BasicCursor.route.data.endPosition.
                        if self.world.enemy[source as usize].is_none() { return Ok(None); }
                        let mv = self.world.mover[source as usize].ok_or("source enemy BasicCursor Host missing")?;
                        self.level.routes.get(mv.plan as usize).and_then(|r| r.as_ref()).ok_or("source enemy RouteData Host missing")?.end
                    } else {
                        match s.target_grid {
                            Some(pair) => grid(pair)?,
                            // NoEnd is the original ZERO target, never an
                            // invalid sentinel. sourceEnd above and targetBB
                            // here retain their original priority over it.
                            None if s.no_end => crate::data::Cell { row: 0, col: 0 },
                            None => World::cell_of(self.world.pos[target as usize]),
                        }
                    };
                    Ok(Some((start, end, number(s.bound)?.unwrap_or(s.bound_default))))
                })();
                let (start, end, bound) = match operands {
                    Ok(Some(v)) => v,
                    Ok(None) => return false,
                    Err(e) => { self.refuse(crate::backend::Mech::Component, format!("SummonEnemyWithRuntimeRoute {e}")); return false; }
                };
                let Some(mut offset) = self.map_random_offset((bound, bound)) else { return false; };
                if s.avoid_highland {
                    // Scheduler checks after RandomVector2, retaining both
                    // consumed draws even when it resets the offset to zero.
                    let at = crate::route::centre(start);
                    if self.level.tile(World::cell_of((at.0 + offset.0, at.1 + offset.1))).is_none_or(|t| t.height_type != 0) {
                        offset = (Fp::ZERO, Fp::ZERO);
                    }
                }
                let Some(unit) = self.summon_runtime_route(host, start, end, s, offset) else { return false; };
                let buff_source = self.node_role(cx, s.buffs_source).or(cx.source);
                for buff in &s.buffs {
                    let pb = cx.buff.expect("buff Host checked before spawning");
                    let spec = self.node_child_spec(buff, pb);
                    self.rt_parent = self.rt_bb.get(&pb).cloned();
                    let refusal_epoch = self.node_refusal_epoch;
                    self.add_buff(spec, unit, buff_source);
                    self.rt_parent = None;
                    if self.node_refusal_epoch != refusal_epoch { return false; }
                }
                true
            }
            Op::HasToken { at } => {
                // C23 Nodes.EnemyHasValidToken.Execute.
                let Some(h) = self.node_role(cx, *at) else { return false };
                if self.world.enemy[h as usize].is_none() {
                    return false;
                }
                (0..self.world.side.len()).any(|x| self.world.enemy[x].is_some() && self.world.alive[x] && self.world.host[x] == Some(h))
            }
            Op::KillToken { at } => {
                // C23 Nodes.EnemyKillToken.Execute.
                let Some(h) = self.node_role(cx, *at) else { return false };
                if self.world.enemy[h as usize].is_none() {
                    return false;
                }
                let n = self.world.side.len();
                for x in 0..n {
                    if self.world.enemy[x].is_some() && self.world.alive[x] && self.world.host[x] == Some(h) {
                        self.suicide(x as Uid, false, true);
                    }
                }
                true
            }
            Op::IfNot => true,
            Op::IsDamage => cx.modk.is_some_and(|m| m.damage),
            Op::IsHeal => cx.modk.is_some_and(|m| m.heal),
            // : the byte at snapshot+0x48, the context modifier's
            // ignoreForSp (false with no modifier).
            Op::IsIgnoreForSp => cx.ignore_for_sp,
            Op::CachedBuffDamage {cache,scale,dtype} => {
                let Some(buff)=cx.buff else{return false;};
                let (Some(atk),Some(scale))=(self.bb_get(buff,crate::nodes::BbRef::Rt(*cache)),self.bb_get(buff,*scale))else{
                    self.refuse(crate::backend::Mech::Component,"cached Buff damage operands missing".into());return false;
                };
                let inst=self.buffs.insts[buff as usize];
                self.node_damage_with_producer(super::damage::NodePacket{src:inst.source,at:inst.owner,dst:inst.owner,
                    atk:Fp::from_f32(atk).mul(Fp::from_f32(scale)),dtype:*dtype,
                    attack_type:Some(crate::damage_context::SourceAttackType::BUFF),calc:true,skip:false,
                    unhurtable:true,ignore_for_sp:false},0,cx.buff)
            }
            Op::HealViaMaxHpRatio { at, ratio, force, skip_events } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                let tu = t as usize;
                if !self.world.alive[tu] {
                    return false;
                }
                if !*force && self.world.abnormal[tu] & crate::buff::ABN_HEAL_FREE != 0 {
                    return false;
                }
                let v = ratio.mul(self.world.stats[tu].max_hp);
                self.heal_ex(cx.source, t, v, *skip_events);
                true
            }
            Op::FinishCurrentWave => {
                // rule-spec: Scheduler.FinishCurrentWave(false), then true.
                self.finish_current_wave();
                true
            }
            Op::ModifyAttackMaxTileNum { at, count, mode } => {
                let Some(t)=self.node_role(cx,*at)else{return false;};
                match self.attack_payload_set_cap(t,cx.buff,crate::enemy_attack_multitarget_mode_payload_hosts::Cap::Tiles(*mode),*count,false) {
                    Ok(v)=>v, Err(why)=>{self.refuse(crate::backend::Mech::Component,why);false}
                }
            }
            Op::ModifyEnemySkillMaxTarget { at, skill, count, check_active } => {
                let Some(t)=self.node_role(cx,*at)else{return false;};
                match self.attack_payload_set_cap(t,cx.buff,crate::enemy_attack_multitarget_mode_payload_hosts::Cap::Skill(skill.clone()),*count,*check_active) {
                    Ok(v)=>v, Err(why)=>{self.refuse(crate::backend::Mech::Component,why);false}
                }
            }
            Op::BuffExistingTime {slot}=>{let Some(buff)=cx.buff else{return false;};let Some(inst)=self.buffs.insts.get(buff as usize)else{self.refuse(crate::backend::Mech::Component,"Buff existingTime object missing".into());return false;};let time=inst.existing_time;self.bb_set(buff,*slot,time.as_f32());true}
            // [STUB InstantKill._markReachExit] The authored exit follows
            // ordinary escape accounting, including the real zero LP cost.
            Op::InstantExit {at} | Op::InstantExitSwitchState {at} => {
                let Some(target)=self.node_role(cx,*at)else{return false;};
                if self.world.alive[target as usize] {
                    // [STUB InstantKill/FinishWithReachExit] Prey is removed
                    // through its real exit lifecycle, including authored zero
                    // life cost; _switchState also publishes REACH_EXIT.
                    if matches!(op,Op::InstantExitSwitchState {..}) && self.enemy_host(target) {self.world.esm[target as usize].state=crate::enemy_sm::REACH_EXIT;}
                    if self.enemy_host(target){self.enemy_escape(target);}else{self.finish_unit_code(target,None,"marked_exit",crate::world::finish::REACH_EXIT);}
                }
                self.world.alive[target as usize]
            }
            Op::InstantKillNoReason {at,skip_reborn}=>{
                let Some(target)=self.node_role(cx,*at)else{return false;};
                if self.world.alive[target as usize]{
                    self.world.hp[target as usize]=Fp::ZERO;
                    if *skip_reborn || !self.enemy_host(target) || !self.comp_try_fake_death(target,None){self.finish_unit_code(target,None,"instant_kill_no_reason",crate::world::finish::NONE);}
                }
                self.world.alive[target as usize]
            }
            Op::InstantKill { at, no_source, skip_reborn } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                if self.world.alive[t as usize] {
                    self.suicide_from(t, *no_source, *skip_reborn,cx.source);
                }
                self.world.alive[t as usize]
            }
            Op::CheckCurMode { at, mode } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                let Some(current) = self.node_current_mode_index(t) else {
                    self.refuse(crate::backend::Mech::ModeAttack, "CheckUnitCurrentMode requires a known current-mode producer".into());
                    return false;
                };
                current == *mode
            },
            Op::FilterCharacterLastDeathReason { at, reason } => self.node_role(cx, *at).is_some_and(|t| self.character_host(t) && self.world.last_death_reason[t as usize] == *reason),
            Op::FilterDeathReason { at, reason } => self.node_role(cx, *at).is_some_and(|t| self.world.finish_reason[t as usize] == *reason),
            Op::AlwaysNext => true,
            Op::TalentSelectorCast(node) => self.run_talent_selector_cast(cx, node),
            Op::BbAdd { key, add, addition, max, out, float } => {
                let Some(pb) = cx.buff else { return false };
                let v = if *float {
                    let mut v = self.bb_get(pb, *key).unwrap_or(0.0) + add.map_or(*addition as f32, |r| self.bb_get(pb, r).unwrap_or(*addition as f32));
                    if let Some(m) = max.map(|r| self.bb_get(pb, r).unwrap_or(v)) {
                        if m <= v {
                            v = m;
                        }
                    }
                    v
                } else {
                    let int = |x: Option<f32>, d: i32| x.map_or(d, |x| bb_int(x, true));
                    let mut v = int(self.bb_get(pb, *key), 0).wrapping_add(add.map_or(*addition, |r| int(self.bb_get(pb, r), *addition)));
                    if let Some(r) = max {
                        let m = int(self.bb_get(pb, *r), v);
                        if m <= v {
                            v = m;
                        }
                    }
                    v as f32
                };
                self.bb_set(pb, *out, v);
                true
            }
            Op::BbModify { key, from, value, add_based, check_from } => {
                let Some(pb) = cx.buff else { return false };
                let f = from.and_then(|r| self.bb_get(pb, r));
                if *check_from && f.is_none() {
                    return false;
                }
                let v = match f {
                    Some(f) => {
                        let mut x = Fp::from_f32(f);
                        if *add_based {
                            x = x + Fp::from_f32(self.bb_get(pb, crate::nodes::BbRef::Rt(*key)).unwrap_or(0.0));
                        }
                        {x.as_f32()}
                    }
                    None => *value,
                };
                self.bb_set(pb, *key, v);
                true
            }
            Op::BbAssign { key, copy, value } => {
                let Some(pb) = cx.buff else { return false };
                let v = copy.map_or(*value, |r| self.bb_get(pb, r).unwrap_or(*value));
                self.bb_set(pb, *key, v);
                true
            }
            Op::BbCalc { input, out, mul, div, add, minus, min, max, rem, abs, ceil, floor, round } => {
                let Some(pb) = cx.buff else { return false };
                let Some(x0) = self.bb_get(pb, *input) else { return false };
                let g = |s: &Self, r: &Option<crate::nodes::BbRef>, d: f32| r.map_or(d, |r| s.bb_get(pb, r).unwrap_or(d));
                let (m, d, a, mi) = (g(self, mul, 1.0), g(self, div, 1.0), g(self, add, 0.0), g(self, minus, 0.0));
                let (lo, hi) = (min.map(|r| self.bb_get(pb, r).unwrap_or(0.0)), max.map(|r| self.bb_get(pb, r).unwrap_or(0.0)));
                if d > 0.0 {
                    let mut x = if *rem { (x0 * m) % d } else { x0 * m / d };
                    if a != 0.0 {
                        x += a;
                    }
                    if mi != 0.0 {
                        x -= mi;
                    }
                    if *abs {
                        x = x.abs();
                    }
                    if *ceil {
                        x = f32_int(x.ceil());
                    }
                    if *floor {
                        x = f32_int(x.floor());
                    }
                    if *round {
                        x = f32_int(x.round_ties_even());
                    }
                    if let Some(lo) = lo {
                        if x <= lo {
                            x = lo;
                        }
                    }
                    if let Some(hi) = hi {
                        if hi <= x {
                            x = hi;
                        }
                    }
                    self.bb_set(pb, *out, x);
                }
                true
            }
            Op::CheckProfession { at, mask } => {
                let Some(t)=self.node_role(cx,*at) else {return false};
                let Some(o)=self.world.op[t as usize].as_ref() else {return false};
                let name=self.ops[o.template as usize].profession.clone();
                let Some(p)=crate::nodes::source_profession_bit(&name) else {self.refuse(crate::backend::Mech::Component,format!("CheckTargetProfession unsupported Character.data profession {name}"));return false;};
                p & !mask == 0
            }
            Op::FilterEvolvePhase { at, phase } => {
                let Some(t)=self.node_role(cx,*at) else {return false};
                self.world.op[t as usize].as_ref().is_some_and(|o|self.ops[o.template as usize].evolve_phase as i64==*phase)
            }
            Op::FilterCharacterKey { at, key } => {
                let Some(t)=self.node_role(cx,*at) else {return false};
                self.world.op[t as usize].as_ref().is_some_and(|o|key.as_ref().is_some_and(|k|self.ops[o.template as usize].char_id==*k))
            }
            Op::CharacterInBornState{at}=>self.node_role(cx,*at).is_some_and(|u|self.character_host(u)&&self.world.op_state[u as usize]==crate::systems::combat::OP_BORN),
            Op::IsCharacter { at } => {
                let Some(t)=self.node_role(cx,*at) else {return false};
                let Some(o)=self.world.op[t as usize].as_ref() else {return false};
                let name=self.ops[o.template as usize].profession.clone();
                let Some(p)=crate::nodes::source_profession_bit(&name) else {self.refuse(crate::backend::Mech::Component,format!("IsCharacter unsupported Character.data profession {name}"));return false;};
                p & !0x27f == 0
            }
            Op::IsMimicEnemy { at } => {
                let Some(t)=self.node_role(cx,*at) else {return false};
                {}
                //  L150-190: gameModeType == 1 (RoguelikeGameMode);
                // a non-roguelike battle returns false.
                if self.topic_id.is_empty() { return false; }
                let Some(keys)=crate::systems::random_k3::retain_keys(&self.topic_id) else {
                    self.refuse(crate::backend::Mech::Component,format!("IsMimicEnemy unknown roguelike topic {:?}",self.topic_id));
                    return false;
                };
                // L181-190: CheckIsMimicEnemy(target.get_id).
                let id=&self.world.unit_meta[t as usize].id;
                keys.mimic_enemy_ids.iter().any(|k|k==id)
            }
            Op::IfTarget { at, motion, alive, unit_type, target_free } => {
                let Some(t)=self.node_role(cx,*at) else {return false};let u=t as usize;
                let bit={match self.world.motion[u].mode {0=>1,1=>2,_=>0}};
                if motion & bit==0 || (*alive&&!self.world.alive[u]) {return false;}
                // Nodes.IfTarget.Execute / Entity.get_isTargetFree.
                if *target_free && (!self.world.alive[u] || self.world.abnormal[u] & crate::buff::ABN_TARGET_FREE_SET != 0) {return false;}
                match unit_type {Some(1)=>self.world.op[u].is_some(),Some(2)=>self.world.enemy[u].is_some(),Some(_)=>false,None=>true}
            }
            Op::BlackboardZero { value } => {
                let Some(pb)=cx.buff else {return false};
                Fp::from_f32(self.bb_get(pb,*value).unwrap_or(0.0)).abs()<Fp::from_raw(42_950)
            }
            Op::OverwriteRawAttribute { at, attr, value } => {
                let Some(pb)=cx.buff else {return false};let Some(t)=self.node_role(cx,*at) else {return false};
                let value=Fp::from_f32(self.bb_get(pb,*value).unwrap_or(1.0));
                let pre=self.world.attrs[t as usize];self.world.attrs[t as usize].raw[attr.idx()]=value;self.recompute_attrs(t,&pre);true
            }
            Op::RemainingRatioAttribute { attr, formula, inversed, end_time, value } => {
                let Some(buff) = cx.buff else { return false };
                let Some(value) = self.bb_get(buff, *value).map(Fp::from_f32) else { return false };
                let lifetime = self.buffs.life_of(buff);
                let remaining = self.buffs.insts[buff as usize].remaining;
                // RemainingRatioToAttributeModifier.Execute 10d74c0 uses
                // the buff clock before the next lifetime decrement.
                let ratio = match (lifetime, remaining) {
                    (Some(life), Some(left)) if *end_time > Fp::ZERO && life > *end_time => {
                        (left - *end_time).div(life - *end_time).clamp(Fp::ZERO, Fp::ONE)
                    }
                    (Some(life), Some(left)) if *end_time <= Fp::ZERO && life > Fp::ZERO => left.div(life),
                    _ => Fp::ONE,
                };
                let portion = value.mul(ratio);
                let mut channels = [Fp::ZERO, Fp::ZERO, Fp::ZERO, Fp::ONE];
                channels[*formula as usize] = if *inversed { value - portion } else { portion };
                self.node_set_attribute_channels(buff, *attr, channels);
                true
            }
            Op::AttributeByBuffCount { at, attr, formula, max, key, value, one_min, out } => {
                let Some(pb)=cx.buff else {return false};
                let Some(t)=self.node_role(cx,*at) else {return false};
                if *max<=0 {return false;}
                let Some(value)=self.bb_get(pb,*value) else {return false};
                let mut n=self.buffs.by_owner.get(t as usize).and_then(|v|v.iter().find(|&&x|!self.buffs.insts[x as usize].finished && self.buffs.spec_of(x).key==*key)).map(|&x|self.buffs.insts[x as usize].stack).unwrap_or(0);
                if *one_min && n==0 {n=1;}
                let value=Fp::from_int(n as i64).div(Fp::from_int(*max as i64)).clamp(Fp::ZERO,Fp::ONE).mul(Fp::from_f32(value));
                let mut channels=[Fp::ZERO,Fp::ZERO,Fp::ZERO,Fp::ONE];channels[*formula as usize]=value;
                self.node_set_attribute_channels(pb,*attr,channels);
                if let Some(out)=out {self.bb_set(pb,*out,value.as_f32());}
                true
            }
            Op::BbAssignRawAttribute { at, attr, out } => {
                let Some(pb)=cx.buff else {return false};
                let Some(t)=self.node_role(cx,*at) else {return false};
                let value=self.world.attrs[t as usize].raw[attr.idx()];
                self.bb_set(pb,*out,value.as_f32());
                true
            }
            Op::BbAssignAttribute { at, attr, scale, out } => {
                let Some(pb)=cx.buff else {return false};
                let Some(t)=self.node_role(cx,*at) else {return false};
                let scale=scale.and_then(|r|self.bb_get(pb,r)).map_or(Fp::ONE,Fp::from_f32);
                let value=self.world.attrs[t as usize].get(*attr).mul(scale);
                self.bb_set(pb,*out,value.as_f32());
                true
            }
            Op::FilterExecuteBb { left, right, value, cmp } => {
                let Some(pb)=cx.buff else {return false};
                let left=Fp::from_f32(self.bb_get(pb,*left).unwrap_or(0.0));
                let right=right.and_then(|r|self.bb_get(pb,r)).map_or(*value,Fp::from_f32);
                cmp.test_source(left,right,true)
            }
            Op::FinishDerivedById { key, decrement } => {
                let Some(parent)=cx.buff else {return false};
                let mut i=0;
                while let Some(child)=self.derived_buffs.get(&parent).and_then(|v|v.get(i)).copied() {
                    if !self.buffs.insts[child as usize].finished && key.as_ref().is_some_and(|key|self.buffs.spec_of(child).key==*key) {
                        if *decrement {self.dec_stack_or_finish(child,1,"finish_derived_by_id");}
                        else {self.remove_buff(child,"finish_derived_by_id");}
                    }
                    i+=1;
                }
                true
            }
            Op::FilterBbRt { at, left, right, value, cmp } => {
                if self.node_role(cx, *at).is_none() {
                    return false;
                }
                let Some(pb) = cx.buff else { return false };
                // [STUB FilterByBlackboardValue] An absent optional key fails
                // the predicate. Authored defaults explicitly initialize zero.
                let Some(l)=self.bb_get(pb,*left).map(Fp::from_f32)else{return false;};
                let r = match right {
                    Some(r) => self.bb_get(pb, *r).map_or(*value, Fp::from_f32),
                    None => *value,
                };
                cmp.test_source(l, r,true)
            }
            Op::ConsumeHpZero { block, dont_when_undeadable } => {
                if *dont_when_undeadable && self.node_role(cx, Role::BuffOwner).is_some_and(|u| self.world.abnormal[u as usize] & crate::buff::ABN_UNDEADABLE != 0) {
                    return false;
                }
                match self.hpz {
                Some(h) if !self.modifier_is_cancelled(h.cancelled,h.delta) => {
                    self.hpz = Some(HpZero { delta: if *block { Fp::ZERO } else { h.delta }, cancelled: true });
                    true
                }
                _ => false,
                }
            }
            Op::IsConsumerHpZero => cx.buff.is_some() && cx.buff == self.hpz_consumer,
            Op::CheckInAttackState { at, unset } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                // G1 shares the native Unit getter with the toggle checker;

                let attacking = { self.unit_in_attack_state(t) };
                *unset != attacking
            }
            Op::CheckHasSp { at, cmp, value } => {
                if cx.buff.is_none() {
                    return false;
                }
                let Some(t) = self.node_role(cx, *at) else { return false };
                cmp.test_source(self.entity_sp(t).0, *value,true)
            }
            Op::FilterSpRatio { at, cmp, value } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                let (sp, max, _, _) = self.entity_sp(t);
                // Entity.spRatio: Clamp01(sp / FP(maxSp)); maxSp 0
                // reads 0 假设：.
                let r = if max > 0 { sp.div(Fp::from_int(max)).clamp(Fp::ZERO, Fp::ONE) } else { Fp::ZERO };
                cmp.test_source(r, *value,true)
            }
            Op::ClearCharacterSp { at, force } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                if self.world.op[t as usize].is_none() { return false; }
                let sp = self.entity_sp(t).0;
                self.modify_entity_sp(t, -sp, *force, "clear_character_sp")
            }
            Op::ModifySp { at, mask, val, minus, force, dont_show_ui } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                let (sp, max, sp_type, cost) = self.entity_sp(t);
                if (*mask).is_some_and(|m| i64::from(m) & sp_type == 0) {
                    return false;
                }
                // MathUtil.RoundToInt: half to even 假设：.
                let v = match *val {
                    crate::nodes::SpVal::MaxRatio(k) => Fp::from_int(max).mul(k).to_f64().round_ties_even() as i64,
                    crate::nodes::SpVal::CurRatio(k) => sp.mul(k).to_f64().round_ties_even() as i64,
                    crate::nodes::SpVal::Cost => cost.to_f64().round() as i64,
                    crate::nodes::SpVal::Int(n) => n,
                };
                let v = if *minus { -v } else { v };
                self.node_modify_sp_from(t, Fp::from_int(v), *force, *dont_show_ui, cx.source)
            }
            Op::FixedDamage { attack_type, at, dst, src, value, mult, scale, dtype, calc, skip, unhurtable, ignore_for_sp } | Op::EnvironmentFixedDamage { attack_type, at, dst, src, value, mult, scale, dtype, calc, skip, unhurtable, ignore_for_sp } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                let Some(d) = self.node_role(cx, *dst) else { return false };
                let s = src.and_then(|r| self.node_role(cx, r));
                let mut v = Fp::from_f32(self.bb_get(b, *value).unwrap_or(0.0));
                if let Some(m) = mult {
                    v = v.mul(Fp::from_f32(self.bb_get(b, *m).unwrap_or(1.0)));
                }
                let k = Fp::from_f32(self.bb_get(b, *scale).unwrap_or(1.0));
                self.node_damage_with_producer(crate::systems::damage::NodePacket { attack_type: { *attack_type }, src: s, at: t, dst: d, atk: v.mul(k), dtype: *dtype, calc: *calc, skip: *skip, unhurtable: *unhurtable, ignore_for_sp: *ignore_for_sp },if matches!(op,Op::EnvironmentFixedDamage{..}){crate::trap_runtime::ENVIRONMENT_DAMAGE}else{0},cx.buff)
            }
            Op::MaxHpDamage { attack_type, undeadable, at, hp_from_source, ratio, mult, no_source, dtype, skip, ignore_for_sp } | Op::CurHpDamage { attack_type, undeadable, at, hp_from_source, ratio, mult, no_source, dtype, skip, ignore_for_sp } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                let hp_of = if *hp_from_source {
                    match cx.source {
                        Some(s) => s,
                        None => return false,
                    }
                } else {
                    t
                };
                let Some(value) = self.bb_get(b, *ratio) else {
                    self.refuse(crate::backend::Mech::Component, "HP-ratio damage hp_ratio blackboard value missing".into());
                    return false;
                };
                let mut r = Fp::from_f32(value);
                if let Some(m) = mult {
                    let n = self.bb_get(b, *m).map_or(1, |x| bb_int(x, true));
                    r = r.mul(Fp::from_int(n as i64));
                }
                let basis = if matches!(op, Op::CurHpDamage { .. }) { self.world.hp[hp_of as usize] } else { self.world.stats[hp_of as usize].max_hp };
                let atk = r.mul(basis);
                let s = if *no_source { None } else { cx.source };
                self.node_damage_with_producer(crate::systems::damage::NodePacket { attack_type: { *attack_type }, src: s, at: t, dst: t, atk, dtype: *dtype, calc: false, skip: *skip, unhurtable: !*skip, ignore_for_sp: *ignore_for_sp },if *undeadable {crate::systems::damage::DAMAGE_UNDEADABLE}else{0},cx.buff)
            }
            Op::HealViaDamage { scale, value, filter_cancelled } => {
                let Some(m) = cx.modk else {
                    if *filter_cancelled {
                        self.refuse(crate::backend::Mech::Component,"HealViaDamage current Modifier delta/value Host missing".into());return false;
                    }
                    return true;
                };
                if *filter_cancelled && self.modifier_is_cancelled(m.cancelled,m.value) {
                    return false;
                }
                if m.damage {
                    let amount = match scale {
                        Some(k) => m.value.mul(Fp::from_f32(self.bb_get(b, *k).unwrap_or(0.0))),
                        None => Fp::from_f32(self.bb_get(b, *value).unwrap_or(0.0)),
                    };
                    if amount > Fp::ZERO {
                        if let Some(s) = cx.source {
                            self.heal_ex(Some(s), s, amount, false);
                        }
                    }
                }
                true
            }
            Op::EnvironmentElementDamage {at,element,fixed:(key,base,scale)} => {
                let Some(target)=self.node_role(cx,*at) else{return false;};
                let mut amount=crate::systems::element::element_formula(self.bb_get(b,*key).map_or(*base,Fp::from_f32).max(Fp::ZERO),Fp::ZERO);
                if let Some(key)=scale {amount=amount.mul(self.bb_get(b,*key).map_or(Fp::ONE,Fp::from_f32));}
                self.element_add_optional_shared(None,target,*element,amount,Fp::ZERO,crate::trap_runtime::ENVIRONMENT_DAMAGE)
            },
            Op::ElementDamage { src, at, element, fixed, ratio, stack } | Op::EnemyHostElementDamage {src,at,element,fixed,ratio,stack} => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                let Some(s) = self.node_role(cx, *src) else { return false };
                // [STUB ApplyElementDamage] A summoned enemy uses its actual
                // host's live ATK. An unhosted enemy is its own attack owner.
                let atk_owner=if matches!(op,Op::EnemyHostElementDamage{..}){self.world.host[s as usize].unwrap_or(s)}else{s};
                let (amount, r) = match fixed {
                    Some((key, base, k)) => {
                        let v = self.bb_get(b, *key).map_or(*base, Fp::from_f32).max(Fp::ZERO);
                        let v = crate::systems::element::element_formula(v, Fp::ZERO);
                        let v = match k {
                            Some(k) => v.mul(self.bb_get(b, *k).map_or(Fp::ONE, Fp::from_f32)),
                            None => v,
                        };
                        (v, Fp::ZERO)
                    }
                    None => {
                        let mut r = Fp::from_f32(self.bb_get(b, *ratio).unwrap_or(0.0));
                        if let Some((owner, key)) = stack {
                            if let Some(o) = self.node_role(cx, *owner) {
                                let n = self.buffs.by_owner.get(o as usize).and_then(|l| l.iter().find(|&&x| !self.buffs.insts[x as usize].finished && self.buffs.specs[self.buffs.insts[x as usize].spec as usize].key == *key)).map(|&x| self.buffs.insts[x as usize].stack).unwrap_or(0);
                                r = r.mul(Fp::from_int(n as i64)).max(Fp::ZERO);
                            }
                        }
                        (crate::systems::element::element_formula(self.world.stats[atk_owner as usize].atk.mul(r), Fp::ZERO), r)
                    }
                };
                self.element_add(s, t, *element, amount, r)
            }
            Op::DamageViaAttr { src, at, attr, dtype, scale, ignore_for_sp } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                let Some(s) = self.node_role(cx, *src) else { return false };
                if !self.world.alive[t as usize] {
                    return true;
                }
                let atk = self.world.attrs[s as usize].get(*attr).mul(*scale);
                self.deal_damage_with_producer(s,t,atk,*dtype,Fp::ZERO,Fp::ZERO,*ignore_for_sp,None,cx.buff);
                true
            }
            Op::FilterStackCount { at, key, threshold, cmp, instances } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                let n = if *instances {
                    self.buffs.by_owner.get(t as usize).map(|l|l.iter().filter(|&&x|{let b=&self.buffs.insts[x as usize];let s=&self.buffs.specs[b.spec as usize];!b.finished && s.key==*key && s.override_key.is_empty()}).count() as i32).unwrap_or(0)
                } else {self.buffs.by_owner.get(t as usize).and_then(|l| l.iter().find(|&&x| !self.buffs.insts[x as usize].finished && self.buffs.specs[self.buffs.insts[x as usize].spec as usize].key == *key)).map(|&x| self.buffs.insts[x as usize].stack).unwrap_or(0)};
                cmp.test_source(Fp::from_int(n as i64), Fp::from_int(*threshold),true)
            }
            Op::CheckBlocked { at, by, count } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                let tu = t as usize;
                let enemy = self.world.enemy[tu].is_some();
                let blocked: Vec<Uid> = if enemy { Vec::new() } else { self.live_enemies.iter().copied().filter(|&e| self.world.blocked_by[e as usize] == Some(t)).collect() };
                let in_combat = if enemy { self.world.blocked_by[tu].is_some() } else { !blocked.is_empty() };
                if !in_combat {
                    return false;
                }
                if let Some(r) = by {
                    let src = self.node_role(cx, *r);
                    let ok = if enemy { src.is_some() && self.world.blocked_by[tu] == src } else { src.is_some_and(|s| blocked.contains(&s)) };
                    if !ok {
                        return false;
                    }
                }
                match count {
                    None => true,
                    Some((min, max)) => {
                        let n = blocked.len() as i64;
                        !enemy && self.world.blocker[tu].is_some_and(|b| b.capacity > 0) && *min <= n && (*max < 0 || n <= *max)
                    }
                }
            }
            Op::CheckDerived { key } => cx.buff.is_some_and(|pb| {
                self.derived_buffs.get(&pb).is_some_and(|kids| {
                    kids.iter().any(|&k| {
                        let i = &self.buffs.insts[k as usize];
                        !i.finished && key.as_ref().map_or(true, |key| self.buffs.specs[i.spec as usize].key == *key)
                    })
                })
            }),
            Op::CheckTileCntInAttackRange { cmp, value, ignore_contains } => {
                let Some(owner) = cx.buff.and_then(|b| self.buffs.insts.get(b as usize).map(|i| i.owner)) else { return false; };
                let key = self.bb_get(cx.buff.unwrap_or_default(), *value).map(|v| v.floor() as i64).unwrap_or(0);
                // CheckTileCntInAttackRange reads the current mode selector's
                // tile list. The predefined range projection is the same
                // list used by the ordinary attack selector; only authored
                // target tiles (tree_target for fttree/fttreant) count.
                let Some(op) = self.world.op.get(owner as usize).and_then(Option::as_ref) else { return false; };
                let mut count = 0i64;
                for (i, tile) in self.level.tiles.iter().enumerate() {
                    if op.range_bits.get(i / 64).is_none_or(|word| word & (1u64 << (i % 64)) == 0) { continue; }
                    if !tile.blackboard.iter().any(|(k, _, _)| k == "tree_target") { continue; }
                    if *ignore_contains && self.op_at_cell.get(i).and_then(|u| *u).is_some() { continue; }
                    count += 1;
                }
                cmp.test(Fp::from_int(count), Fp::from_int(key))
            },
            Op::CheckComboImmune { at, combo, unset } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                match self.combo_immune_mask(t) {
                    Ok(mask) => *unset != (mask & (1 << *combo) != 0),
                    Err(e) => {
                        self.refuse(crate::backend::Mech::Component, format!("CheckAbnormalComboImmune: {e}"));
                        false
                    }
                }
            }
            Op::CheckNativeImmune { at, flag, unset } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                {}
                //  L53-68: null target false, otherwise unset != getter.
                match self.native_buff_immune(t, *flag) {
                    Ok(value) => *unset != value,
                    Err(error) => {
                        self.refuse(crate::backend::Mech::Component, format!("CheckAbnormalImmune: {error}"));
                        false
                    }
                }
            }
            Op::CheckImmune { at, bit, unset } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                *unset != (self.buffs.owner_immune(t) & *bit != 0)
            }
            Op::FilterBbValue { at, pass } => self.node_role(cx, *at).is_some() && *pass,
            Op::IfTargetSide { at, side } => {
                {}
                // Entity remains readable after death; GetActionTarget null is false.
                self.node_role(cx, *at).and_then(|t| self.world.side.get(t as usize))
                    .is_some_and(|s| s.mask() == *side)
            }
            Op::FilterDamageContext { exclude_cancelled, attack, damage, shared } => {
                {}
                // Some historical damage producers permit HEAL in their dtype;
                //  L51-66 excludes it even when their old flag is true.
                let Some(m) = cx.modk.filter(|m| m.damage && m.dtype != crate::data::DamageType::Heal) else { return false };
                // FilterDamageModifer L64-68: cancellation precedes
                // attack-type reads, so zero packets never read an unknown type.
                if *exclude_cancelled {
                    {}
                    if self.modifier_is_cancelled(m.cancelled,m.value){return false;}
                }
                if let Some(required) = attack {
                    match required.filter(m.attack_type) {
                        Ok(false) => return false,
                        Ok(true) => {},
                        Err(e) => { self.refuse(crate::backend::Mech::Component, e); return false; }
                    }
                }
                // : attack, then damage mask, then shared flag.
                damage.is_none_or(|mask| mask.contains(m.dtype)) && shared.is_none_or(|mask| m.shared & mask != 0)
            }
            Op::CheckDamageShared{mask,unset}=>cx.modk.is_some_and(|m|(m.shared & *mask!=0)!=*unset),
            Op::AdvancedDamageTyped{src,at,dtype,scale,default,attack,ignore_for_sp}=>{
                let (Some(source),Some(target))=(self.node_role(cx,*src),self.node_role(cx,*at))else{return false;};
                let scale=match scale{crate::nodes::BbRef::Lit(v)=>*v,crate::nodes::BbRef::Rt(_)=>cx.buff.and_then(|b|self.bb_get(b,*scale))}.map(Fp::from_f32).unwrap_or(*default);
                // [STUB AdvancedApplyDamage] The action succeeds on an accepted
                // nonlethal hit too; its next elemental action must still run.
                self.deal_damage_with_producer(source,target,self.world.stats[source as usize].atk.mul(scale),*dtype,Fp::ZERO,Fp::ZERO,*ignore_for_sp,Some(*attack),cx.buff).0
            }
            Op::FilterModifierHasSource { filter, no_source } => {
                // A6 g6b FilterDamageModifer: the node's other
                // queries first (any false returns false), then L202-211
                // `(Modifier.source == null) == _isNoSource`.
                if !self.run_op(cx, filter) {return false;}
                cx.modifier.is_some_and(|(src,_)| src.is_none()==*no_source)
            }
            Op::FilterSharedFlag { mask } => {
                {}
                //  L62: damage-only, then the packet's shared flag.
                cx.modk.is_some_and(|m| (m.damage && m.dtype != crate::data::DamageType::Heal) && m.shared & *mask != 0)
            }
            Op::CheckReborn { at } => self.node_role(cx,*at).is_some_and(|t|self.reborning(t)),
            Op::ManualReborn { at,force } => {
                let Some(t) = self.node_role(cx,*at) else { return false; };
                self.comp_manual_reborn(t,*force)
            },
            Op::CheckAlive { at } => self.node_role(cx, *at).is_some_and(|t| self.world.alive[t as usize]),
            Op::CheckDisappeared { at } => self.node_role(cx, *at).is_some_and(|t| self.world.disappeared[t as usize]),
            Op::CheckUnbalanced { at } => self.node_role(cx, *at).is_some_and(|t| self.world.enemy[t as usize].is_some() && (self.world.esm[t as usize].state == 9 || self.enemy_route_movement.unbalanced.contains(&t) || self.enemy_route_movement.ending_unbalance.contains(&t))),
            Op::FilterHpRatio { at, cmp, value } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                let m = self.world.stats[t as usize].max_hp;
                if m <= Fp::ZERO {
                    return false;
                }
                cmp.test_source(self.world.hp[t as usize].div(m), *value,true)
            }
            Op::FilterPlayerSide { at, src, map_layer, target_side, source_side } => {
                {}
                let Some(t) = self.node_role(cx, *at) else { return false };
                let Some(t_side) = self.world.unit_meta.get(t as usize).map(|m| m.player_side) else { return false };
                // Every M1 level is single-player: BattleController.playerSide
                //  is 0 (no writer of a nonzero local side), the map
                // has one layer (tiles.rs requires map_layer 0), so
                // Map.GetPlayerSide(0) = 0 == 0 and
                // Character.get_isMine (playerSide 0 -> true) /
                // Entity.get_isMine (no XLua delegate -> 1) both
                // hold for a unit whose playerSide is 0. A unit carrying a
                // co-op playerSide / layer instead refuses.
                if *map_layer && t_side != 0 {
                    self.refuse(crate::backend::Mech::Component, "FilterTargetWithPlayerSide co-op map layer Host not installed".into());
                    return false;
                }
                if *target_side && t_side != 0 {
                    self.refuse(crate::backend::Mech::Component, "FilterTargetWithPlayerSide isMine local player side Host not installed".into());
                    return false;
                }
                if *source_side {
                    if let Some(s) = src.and_then(|r| self.node_role(cx, r)) {
                        let Some(s_side) = self.world.unit_meta.get(s as usize).map(|m| m.player_side) else { return false };
                        if s_side != t_side { return false; }
                    }
                }
                true
            }
            Op::FilterEpBreakRecovery { at, element } => {
                let Some(target) = self.node_role(cx, *at) else {
                    self.refuse(crate::backend::Mech::Component,
                        "FilterEPBreakRecoveryType target context missing (11d5e00)".into());
                    return false;
                };
                let Some(state) = self.world.element.get(target as usize) else {
                    self.refuse(crate::backend::Mech::Component,
                        "FilterEPBreakRecoveryType target ElementState missing (11d5e00)".into());
                    return false;
                };
                let now = self.play_time;
                let mut active = (1..state.until.len()).filter(|&index| now < state.until[index]);
                let recovery = active.next();
                if active.next().is_some() {
                    self.refuse(crate::backend::Mech::Component, format!(
                        "FilterEPBreakRecoveryType cannot read one native recoveryType from overlapping EP recovery windows on target {target} (734dd0)"
                    ));
                    return false;
                }
                recovery == Some(*element)
            }
            Op::IfElse { cond, then, els } => {
                let epoch = self.node_refusal_epoch;
                let r = self.run_op(cx, cond);
                if self.node_refusal_epoch != epoch { return false; }
                self.run_list(cx, if r { then } else { els })
            }
            Op::FinishBuff => {
                if !self.buffs.insts[b as usize].finished {
                    self.remove_buff(b, "finish_buff_node");
                }
                true
            }
            Op::FinishBuffsById { at, key, dec } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                let hit: Vec<BuffUid> = self.buffs.by_owner.get(t as usize).map(|l| l.iter().copied().filter(|&x| !self.buffs.insts[x as usize].finished && self.buffs.specs[self.buffs.insts[x as usize].spec as usize].key == *key).collect()).unwrap_or_default();
                for x in hit {
                    if let Some(n) = dec {
                        self.dec_stack_or_finish(x, *n, "finish_buffs_by_id");
                    } else if !self.buffs.insts[x as usize].finished {
                        self.remove_buff(x, "finish_buffs_by_id");
                    }
                }
                true
            }
            Op::CancelModifier { reason } => {
                let live = cx.modifier.is_some_and(|(src, dst)| self.live_modifier_matches(src, dst));
                if !live || cx.packet_base.is_none() || self.packet_value.is_none() {
                    self.refuse(crate::backend::Mech::Component,
                        "CancelModifier: current mutable native ordinary damage Modifier Host missing (legacy/heal/SP/EP/HP-zero/after-event unsupported)".into());
                    return false;
                }
                self.cancel_live_modifier(*reason,self.packet_value.expect("checked current Modifier value"));
                true // native Execute discards Cancel's result, including already-cancelled.
            }
            Op::PacketDamageScaleCached{scale,out}=>{
                let (Some(buff),Some(base))=(cx.buff,cx.packet_base)else{return false;};
                let pre=self.packet_value.unwrap_or_else(||base.mul(self.packet_scale));
                if !self.run_op(cx,scale){return false;}
                let post=self.packet_value.unwrap_or_else(||base.mul(self.packet_scale));
                self.bb_set(buff,*out,(pre-post).to_f64() as f32);true
            }
            Op::PacketDamageScaleStack {mask,value,one_minus,valid} => {
                let Some(m)=cx.modk else {return false;};
                if mask.is_some()&&!m.damage{return false;}
                if (m.damage && (m.dtype!=crate::data::DamageType::Heal) && self.modifier_is_cancelled(m.cancelled,m.value)) || mask.is_some_and(|mask|!mask.has(m.dtype)) {return false;}
                // : a stackable scale without an executing buff logs an error and returns false
                let Some(buff)=cx.buff else {return false;};
                if cx.packet_base.is_none() {self.refuse(crate::backend::Mech::Component,"DamageScale requires an active modifier value Host".into());return false;}
                let inst=&self.buffs.insts[buff as usize];
                let cap=self.buffs.specs[inst.spec as usize].max_valid_stack;
                let n=if *valid && cap>=0 {inst.stack.min(cap)} else {inst.stack};
                let n=Fp::from_int(i64::from(n));
                let raw=match value {crate::nodes::BbRef::Lit(v)=>*v,crate::nodes::BbRef::Rt(_)=>self.bb_get(buff,*value)}.unwrap_or(1.0);
                if !raw.is_finite() {self.refuse(crate::backend::Mech::Component,"DamageScale nonfinite BB".into());return false;}
                let v=Fp::from_f32(raw);
                let scale=if *one_minus {(Fp::ONE-v.mul(n)).max(Fp::ZERO)} else {Fp::ONE+v.max(Fp::ZERO).mul(n)};
                if let Some(value) = self.packet_value.as_mut() {
                    *value = value.mul(scale);
                } else {
                    self.packet_scale=self.packet_scale.mul(scale);
                }
                true
            }
            Op::PacketDamageScale {mask,value,one_minus} => {
                let Some(m)=cx.modk else {return false;};
                if mask.is_some()&&!m.damage{return false;}
                // DamageScale L67-68 and L209-217: a cancelled
                // DAMAGE returns false; a non-damage Modifier continues.
                if (m.damage && (m.dtype!=crate::data::DamageType::Heal) && self.modifier_is_cancelled(m.cancelled,m.value)) || mask.is_some_and(|mask|!mask.has(m.dtype)) {return false;}
                if cx.packet_base.is_none() {self.refuse(crate::backend::Mech::Component,"DamageScale requires an active modifier value Host".into());return false;}
                let raw=match value {crate::nodes::BbRef::Lit(v)=>*v,crate::nodes::BbRef::Rt(_)=>cx.buff.and_then(|b|self.bb_get(b,*value))}.unwrap_or(1.0);
                if !raw.is_finite() {self.refuse(crate::backend::Mech::Component,"DamageScale nonfinite BB".into());return false;}
                let scale=Fp::from_f32(raw);
                let scale=if *one_minus {(Fp::ONE-scale).max(Fp::ZERO)}else{scale};
                if let Some(value) = self.packet_value.as_mut() {
                    *value = value.mul(scale);
                } else {
                    self.packet_scale=self.packet_scale.mul(scale);
                }
                true
            }
            Op::CheckDirection {source,target,judge} => {
                let (Some(s),Some(t))=(self.node_role(cx,*source),self.node_role(cx,*target)) else {return false;};
                // Written directional effects compare deployment direction for
                // characters and movement intent for enemies, independently of
                // the animator's left/right display direction.
                let direction=|u:Uid| {
                    let f=&self.world.native_facing[u as usize];
                    if self.world.enemy[u as usize].is_some(){crate::facing::parse_direction(f.last_move_dir,0.0)}
                    else if let Some(op)=self.world.op[u as usize].as_ref(){Ok(match op.range_dir {
                        crate::snapshot::Direction::Up=>crate::facing::Direction::Up,
                        crate::snapshot::Direction::Right=>crate::facing::Direction::Right,
                        crate::snapshot::Direction::Down=>crate::facing::Direction::Down,
                        crate::snapshot::Direction::Left=>crate::facing::Direction::Left,
                    })}
                    else{Ok(f.body_direction)}
                };
                // : both _GetDirectionVector reads precede the
                // judge switch, so FACE_TARGET still needs a readable target.
                match (direction(s),direction(t)) {
                    (Ok(a),Ok(b))=>match judge {0=>a==b,1=>a.inverse()==b,2=>a!=b&&a.inverse()!=b,
                        // A6 g6b FACE_TARGET (JudgeType 3): a =
                        // (target.mapPosition.y - source.mapPosition.y) * dir.y
                        // + (target.x - source.x) * dir.x over the source's
                        // direction vector; MathUtil.GT(a, 0) is
                        // `0 + 1e-5 < a` in binary32.
                        3=>{
                            let v=a.vector();
                            let (sp,tp)=(self.world.pos[s as usize],self.world.pos[t as usize]);
                            let (dx,dy)=((tp.0-sp.0).as_f32(),(tp.1-sp.1).as_f32());
                            let dot=dy*v.1+dx*v.0;
                            if !dot.is_finite() {self.refuse(crate::backend::Mech::Component,"CheckDirection FACE_TARGET nonfinite position".into());return false;}
                            0.0f32+1e-5f32<dot
                        }
                        _=>false},
                    _=>{self.refuse(crate::backend::Mech::Component,"CheckDirection nonfinite direction".into());false}
                }
            }
            Op::CheckDefaultDirection {at,direction,bb} => {
                // A6 g6b Nodes.CheckCharacterDefaultDirection.Execute pc
                // : target isinst Character (Token / Trap /
                // MapDependentTrap / BossHudTrap derive from it; every unit
                // with OperatorComp is a Character) -- null / other -> false.
                let Some(u)=self.node_role(cx,*at) else {return false;};
                let meta=&self.world.unit_meta[u as usize];
                if !(self.world.op[u as usize].is_some() || matches!(meta.native_kind,"Character"|"Token"|"PropLikeStaticBlockToken") || meta.is_trap()) {return false;}
                // GetIntOrDefault(_bbKey, _direction): a missing key keeps the
                // serialized direction; a present float is read as PC
                // Blackboard.TryGetInt (floor, g3f::pc_blackboard_int).
                let want=match bb {
                    None=>*direction,
                    Some(r)=>{
                        let v=match r {crate::nodes::BbRef::Lit(v)=>*v,crate::nodes::BbRef::Rt(_)=>cx.buff.and_then(|b|self.bb_get(b,*r))};
                        v.map(crate::g3f::pc_blackboard_int).unwrap_or(*direction)
                    }
                };
                // Entity.get_direction = m_direction.
                self.node_entity_direction(u) as i32==want
            }
            Op::GridFace { source,target,offset,want,same } => {
                let source=self.node_role(cx,*source).map(|u|(self.native_grid(u).col,self.world.native_facing[u as usize].face_sign()));
                let target=self.node_role(cx,*target).map(|u|(self.native_grid(u).col,self.world.native_facing[u as usize].face_to));
                match crate::facing::grid_face(source,target,*offset,*want,*same) {Ok(v)=>v,Err(e)=>{self.refuse(crate::backend::Mech::Component,format!("grid face {e:?}"));false}}
            }
            Op::EnemyFaceMove {at,opposite} => {
                let state=self.node_role(cx,*at).filter(|&u|self.world.enemy[u as usize].is_some()).map(|u|{
                    let s=self.world.native_facing[u as usize];(s.disable_switch_face_by_move,s.last_move_dir,s.face_sign())
                });
                match crate::facing::enemy_face_and_move(state,*opposite) {Ok(v)=>v,Err(e)=>{self.refuse(crate::backend::Mech::Component,format!("face and move {e:?}"));false}}
            }
            Op::DisableMoveFace {at,disabled} => {
                let Some(t)=self.node_role(cx,*at).filter(|&u|self.world.enemy[u as usize].is_some()) else {return false;};
                self.world.native_facing[t as usize].disable_switch_face_by_move=*disabled;true
            }
            Op::MoreTargetsFace {at,filter,profession_mask} => {
                let Some(owner)=self.node_role(cx,*at).filter(|&u|self.world.enemy[u as usize].is_some()||self.world.op[u as usize].is_some()) else {return false;};
                let cols:Vec<i32>=(0..self.world.len()).filter_map(|u|{
                    let uid=u as Uid;
                    // A-6004: a finished unit is not in the candidate set.
                    if !self.world.alive[u] {return None;}
                    if !self.passes(owner,uid,*filter) {return None;}
                    if *profession_mask!=0 {
                        if let Some(o)=self.world.op[u].as_ref() {
                            let p=crate::nodes::source_profession_bit(&self.ops[o.template as usize].profession)?;
                            if p & !*profession_mask!=0 {return None;}
                        }
                    }
                    Some(self.native_grid(uid).col)
                }).collect();
                let st=self.world.native_facing[owner as usize];
                match crate::facing::more_targets_direction(self.native_grid(owner).col,&cols,st.face_sign(),st.face_l_or_r) {
                    Ok(Some(dir))=>{self.native_set_body_and_face(owner,dir.vector(),false);true},
                    Ok(None)=>false,Err(e)=>{self.refuse(crate::backend::Mech::Component,format!("more targets face {e:?}"));false}
                }
            }
            Op::SetBodyDirection {at,direction,value,source,include_face,only_face,force} => {
                let Some(t)=self.node_role(cx,*at) else {return false;};
                let mut d=*direction;let mut invalid_bb=false;
                if let Some(v)=value {
                    let n=match v {crate::nodes::BbRef::Lit(v)=>*v,crate::nodes::BbRef::Rt(_)=>cx.buff.and_then(|pb|self.bb_get(pb,*v))}.unwrap_or(3.0);
                    invalid_bb=!n.is_finite();
                    d=n as i32;
                }
                if let Some(src)=source.and_then(|r|self.node_role(cx,r)) {d=self.world.native_facing[src as usize].body_direction as i32;invalid_bb=false;}
                if invalid_bb {self.refuse(crate::backend::Mech::Component,"body direction nonfinite blackboard".into());return false;}
                let Ok(dir)=crate::facing::Direction::from_native(d) else {self.refuse(crate::backend::Mech::Component,format!("SetBodyDirection shared array index {d}"));return false;};
                if *only_face {self.native_face_to(t,dir.vector(),*force,false);}
                else if *include_face {self.native_set_body_and_face(t,dir.vector(),*force);}
                else {self.native_set_body(t,dir.vector(),*force);}
                true
            }
            Op::ChangeMotionMode {at,mode,value,reset} => {
                let Some(t)=self.node_role(cx,*at) else {return false;};
                let mode=value.and_then(|v|match v {crate::nodes::BbRef::Lit(v)=>v,crate::nodes::BbRef::Rt(_)=>cx.buff.and_then(|b|self.bb_get(b,v))}).map_or(*mode,|v|v as i32);
                self.change_motion_mode(t,mode,*reset)
            }
            Op::EnemyMovingBySelf {at} => self.node_role(cx,*at).is_some_and(|u|self.world.enemy[u as usize].is_some()&&self.enemy_is_moving_by_self(u)),
            Op::ReleaseFromBlocker {at} => {
                let Some(t)=self.node_role(cx,*at).filter(|&u|self.world.enemy[u as usize].is_some()) else {return false;};self.release_block(t);true
            }
            Op::UpdateEnemyCurrentTile {at,force} => {
                let Some(t)=self.node_role(cx,*at).filter(|&u|self.world.enemy[u as usize].is_some()) else {return false;};self.update_enemy_current_tile(t,*force)
            }
            Op::CheckFilterTag { at, tag } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                // Character.CheckHasFilterTag returns false;
                // Enemy tests exact membership of enemyTags.
                // [STUB CheckFilterTag] Concrete Trap assets also declare
                // filter tags (tower/winfire); a plain Character stays false.
                let meta=&self.world.unit_meta[t as usize];
                !tag.is_empty() && (self.world.enemy[t as usize].is_some_and(|e| self.level.enemies[e.template as usize].filter_tags.iter().any(|x| x == tag))
                    || meta.is_trap() && meta.filter_tags.iter().any(|x|x==tag))
            }
            Op::TriggerBuffsByKeys {at,keys,exclude,exclude_all,force,all} => {
                //  rule engine raw C L46-88: excludeThisBuff
                // forces the single-success path even when triggerAll is set.
                let Some(owner) = self.node_role(cx,*at) else {return false;};
                if keys.is_empty() {return false;}
                let excluded = (*exclude || *all && *exclude_all).then_some(cx.buff).flatten();
                match self.trigger_buffs_by_keys(owner,keys,excluded,*force,*all && !*exclude) {
                    Ok(value) => value,
                    Err(why) => {self.refuse(crate::backend::Mech::Component,why);false}
                }
            }
            Op::CheckCombo {at,combo,unset} => {
                let Some(owner)=self.node_role(cx,*at) else{return false;};
                match self.owner_buff_combo(owner,*combo) {
                    Ok(present)=>*unset!=present,
                    Err(why)=>{self.refuse(crate::backend::Mech::Component,format!("CheckAbnormalCombo: {why}"));false}
                }
            }
            Op::OwnerBuffPush {source,target,force} => {
                let (Some(source),Some(target))=(self.node_role(cx,*source),self.node_role(cx,*target))else{return false;};
                if !self.world.unit_meta[target as usize].actual_character && self.world.op[target as usize].is_none(){return false;}
                self.literal_cc_shift(source,target,*force,false);
                true
            }
            Op::OwnerSaveLostHp {source,out,always} => {
                let (Some(source),Some(buff))=(self.node_role(cx,*source),cx.buff)else{return false;};
                if *always || self.bb_get(buff,crate::nodes::BbRef::Rt(*out)).is_none() {
                    let lost=(self.world.stats[source as usize].max_hp-self.world.hp[source as usize]).max(Fp::ZERO);
                    self.bb_set(buff,*out,lost.to_f64() as f32);
                }
                true
            }
            Op::CheckContainsBuff { at, keys, all, source } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                if keys.is_empty() {
                    return false;
                }
                let source = source.map(|r| self.node_role(cx, r));
                let matches = |key: &String| match source {
                    Some(source) => self.buffs.contains_enabled_from(t, key, source),
                    None => self.contains_buff(t, key),
                };
                if *all {
                    keys.iter().all(matches)
                } else {
                    keys.iter().any(matches)
                }
            }
            Op::CheckNativeAbnormal { at, flag, unset } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                {}
                match self.native_buff_any_flag(t, &[*flag]) {
                    Ok(value) => *unset != value,
                    Err(error) => {
                        self.refuse(crate::backend::Mech::Component, format!("CheckAbnormalFlag: {error}"));
                        false
                    }
                }
            }
            Op::CheckNativeAnyAbnormal { at, flags } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                {}
                match self.native_buff_any_flag(t, flags) {
                    Ok(value) => value,
                    Err(error) => {
                        self.refuse(crate::backend::Mech::Component, format!("CheckAbnormalFlags: {error}"));
                        false
                    }
                }
            }
            Op::CheckAbnormal { at, bit, unset } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                let set = self.world.abnormal[t as usize] & *bit != 0;
                *unset != set
            }
            //  L51-84: any listed flag set -> true; empty / none -> false.
            Op::CheckAnyAbnormal { at, mask } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                *mask != 0 && self.world.abnormal[t as usize] & *mask != 0
            }
            //  L51-84: the Character cast + the native withdraw path.
            Op::Withdraw { at, switch_to_dead, force, need_log } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                self.withdraw_node(t, *switch_to_dead, *force, *need_log)
            }
            Op::AtkScaleUp { scale, default } => {
                // GetFpOrDefault reads the current Buff board on every execution.
                let value=match scale {crate::nodes::BbRef::Lit(v)=>*v,crate::nodes::BbRef::Rt(_)=>cx.buff.and_then(|b|self.bb_get(b,*scale))};
                let scale=value.map(Fp::from_f32).unwrap_or(*default);
                // BattleUtil.MergeScale: max(0, a x b).
                let m = self.calc_scale.mul(scale);
                self.calc_scale = if m < Fp::ZERO { Fp::ZERO } else { m };
                true
            }
            Op::DecStackOrFinish => match cx.buff {
                Some(pb) => {
                    self.dec_stack_or_finish(pb, 1, "finish_buff_node");
                    true
                }
                None => false,
            },
            Op::AttachDerivedById {source,key,finish_without_parent} => {
                let Some(child)=cx.buff else{return false;};
                let owner=self.node_role(cx,*source);
                let parent=owner.and_then(|o|self.buffs.by_owner.get(o as usize)).and_then(|ids|ids.iter().rev().copied().find(|&id|id!=child&&!self.buffs.insts[id as usize].finished&&self.buffs.spec_of(id).key==*key));
                if let Some(parent)=parent {let children=self.derived_buffs.entry(parent).or_default();if !children.contains(&child){children.push(child);}}
                else if *finish_without_parent{self.remove_buff(child,"derived_parent_absent");}
                true
            }
            Op::TriggerBuff { force, derived } => {
                let Some(b) = cx.buff else { return false };
                let list: Vec<crate::buff::BuffUid> = if *derived {
                    self.derived_buffs.get(&b).cloned().unwrap_or_default()
                } else { vec![b] };
                let mut any = false;
                for id in list {
                    match self.trigger_buff(id, *force) {
                        Ok(t) => any |= t,
                        Err(why) => { self.refuse(crate::backend::Mech::Component, why); return false; }
                    }
                }
                any
            }
            Op::FinishDerivedBuff => match cx.buff {
                Some(pb) => {
                    self.finish_derived(pb);
                    true
                }
                None => false,
            },
            Op::DeferredCreateBuff(plan) => self.run_casting_lazy_buff(cx,plan),
            Op::CreateInstantBuff { owner } => self.node_role(cx, *owner).is_some_and(|o| self.world.alive[o as usize]),
            Op::CreateBuffStacked { buff, owner, derived, finish_if_parent_done, count, default_count, repeated } => {
                // Native Execute checks the action target object, not whether
                // AddBuff subsequently accepts the child; it returns true at
                // count<=0 and after a dropped/finished child as well.
                let Some(o) = self.node_role(cx, *owner) else { return false };
                let Some(parent) = cx.buff else { return false };
                let n = if *repeated {
                    count.and_then(|r| self.bb_get(parent, r))
                        .map(crate::g3f::blackboard_int).unwrap_or(*default_count).max(0)
                } else { 1 };
                let source = self.buffs.insts[parent as usize].source;
                let copied_bb = self.rt_bb.get(&parent).cloned();
                let spec = self.node_child_spec(buff, parent);
                self.buffs.ensure_owner(o);
                for _ in 0..n {
                    self.rt_parent = copied_bb.clone();
                    let child = self.add_buff(spec, o, source);
                    self.rt_parent = None;
                    if *derived {
                        if let Some(child) = child {
                            if !self.buffs.insts[parent as usize].finished {
                                self.derived_buffs.entry(parent).or_default().push(child);
                            } else if *finish_if_parent_done && !self.buffs.insts[child as usize].finished {
                                self.remove_buff(child, "parent_finished");
                            }
                        }
                    }
                }
                true
            }
            Op::CreateBuff { buff, owner, source, derived, finish_if_parent_done, count } => {
                let Some(o) = self.node_role(cx, *owner) else { return false };
                if !self.world.alive[o as usize] {
                    return false;
                }
                let src = match source {
                    Some(r) => self.node_role(cx, *r),
                    None => self.buffs.insts[b as usize].source,
                };
                let spec = self.node_child_spec(buff, b);
                self.buffs.ensure_owner(o);
                for _ in 0..*count {
                    // C21: Nodes.CreateBuff copies the context blackboard
                    // into the child (`rt_parent`, consumed by add_buff).
                    self.rt_parent = self.rt_bb.get(&b).cloned();
                    // A6 g9j: the copied context blackboard also carries its
                    // string pairs (AssignUidToBlackBoard output), consumed
                    // with `rt_parent` by add_buff.
                    self.rt_parent_strings = self.rt_strings.get(&b).cloned();
                    let added = self.add_buff(spec, o, src);
                    self.rt_parent = None;
                    self.rt_parent_strings = None;
                    if let Some(child) = added {
                        if *derived {
                            // AddDerivedBuffSafe.
                            if !self.buffs.insts[b as usize].finished {
                                self.derived_buffs.entry(b).or_default().push(child);
                            } else if *finish_if_parent_done && !self.buffs.insts[child as usize].finished {
                                self.remove_buff(child, "parent_finished");
                            }
                        }
                    }
                }
                true
            }
            Op::TriggerUseSelector { owner, target, name, ret_false } => {
                let (Some(o), Some(_)) = (self.node_role(cx, *owner), self.node_role(cx, *target)) else { return false };
                match self.comp_host_link_cast(o, name) {
                    None => false,
                    Some(found) => !*ret_false || found,
                }
            }
            Op::IsSummonerAlive { at } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                if self.world.enemy[t as usize].is_none() {
                    return false;
                }
                self.world.host[t as usize].is_some_and(|h| self.world.alive[h as usize])
            }
            Op::Dice { p } => self.roll(*p),
            Op::DiceValue { p } => {
                let v = match p {
                    crate::nodes::BbRef::Lit(v) => *v,
                    crate::nodes::BbRef::Rt(_) => cx.buff.and_then(|b| self.bb_get(b, *p)),
                };
                //  C55-65 GetFpOrDefault(key,0).
                self.roll(Fp::from_f32(v.unwrap_or(0.0)))
            }
            Op::InterruptEnemyCombat { at } => {
                let Some(t) = self.node_role(cx, *at).filter(|&u| self.world.enemy[u as usize].is_some()) else { return false };
                // [STUB ] A-9802: shared combat-only interrupt.
                // disarmed_combat ON_BUFF_START / talent templates call it;
                // it must not cancel an unblocked ranged/skill ATTACK cast.
                if self.world.esm[t as usize].casting == crate::enemy_sm::COMBAT {
                    self.interrupt_cast(t);
                }
                true
            }
            Op::FinishBuffsBySource { at, key, by } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                let Some(s) = self.node_role(cx, *by) else { return true };
                let hit: Vec<BuffUid> = self.buffs.by_owner.get(t as usize).map(|l| l.iter().copied().filter(|&x| !self.buffs.insts[x as usize].finished && self.buffs.insts[x as usize].source == Some(s) && self.buffs.specs[self.buffs.insts[x as usize].spec as usize].key == *key).collect()).unwrap_or_default();
                for x in hit {
                    if !self.buffs.insts[x as usize].finished {
                        self.remove_buff(x, "finish_buffs_by_source");
                    }
                }
                true
            }
            Op::AssignBbOthers { at, slot, key, value_key, dynamic, filter_source } => {
                let Some(t) = self.node_role(cx, *at) else { return false };
                let Some(pb) = cx.buff else { return false };
                let required_source = if let Some(role) = filter_source {
                    let Some(s) = self.node_role(cx, *role) else { return false };
                    Some(s)
                } else { None };
                let first = self.buffs.by_owner.get(t as usize).and_then(|l| l.iter().copied().find(|&x| !self.buffs.insts[x as usize].finished
                    && self.buffs.specs[self.buffs.insts[x as usize].spec as usize].key == *key
                    && required_source.is_none_or(|s| self.buffs.insts[x as usize].source == Some(s))));
                if let Some(x) = first {
                    if let Some(value)=self.rt_strings.get(&x).and_then(|v|v.get(&value_key.to_ascii_lowercase())).cloned(){
                        let output=self.buffs.spec_of(pb).graph.as_ref().and_then(|g|g.rt_keys.get(*slot as usize)).cloned();
                        if let Some(output)=output {self.rt_strings.entry(pb).or_default().insert(output.to_ascii_lowercase(),value);return true;}
                    }
                    let named=self.rt_numbers.get(&x).and_then(|v|v.get(&value_key.to_ascii_lowercase())).copied();
                    let spec = self.buffs.insts[x as usize].spec;
                    let live_slot = if *dynamic {
                        self.buffs.specs[spec as usize].graph.as_ref().and_then(|g| g.rt_keys.iter().position(|k| k.eq_ignore_ascii_case(value_key)))
                    } else { None };
                    // The graph slot stays authoritative after arithmetic;
                    // named storage supplies empty-template donor DataPairs.
                    let live=live_slot.and_then(|i|self.rt_bb.get(&x).and_then(|values|values.get(i).copied().flatten()));
                    let v=live.or(named).or_else(||self.spec_peek.get(&spec).and_then(|p|p.iter().find(|(k,_)|k.eq_ignore_ascii_case(value_key)).and_then(|(_,v)|*v))).unwrap_or(0.0); // : missing DataPair assigns numeric zero.
                    self.bb_set(pb, *slot, v);
                } else if *dynamic {
                    return false;
                }
                true
            }
            Op::CreateBuffSide { buffs, enemy, no_source, derived, finish_if_parent_done } => {
                let Some(pb) = cx.buff else { return false };
                let src = if *no_source { None } else { self.buffs.insts[pb as usize].source };
                let native = true;
                let side = if *enemy { crate::event::Side::Enemy } else { crate::event::Side::Ally };
                let mut legacy: Vec<Uid> = { Vec::new() };
                legacy.sort_unstable();
                let mut index = 0;
                loop {
                    // Native single-side bucket, live index and Count on
                    // every iteration, including callback edits.
                    let next = { self.world.side_units(side).get(index).copied() };
                    let Some(o) = next else { break; };
                    index += 1;
                    {}
                    let u=o as usize;
                    let class=if self.world.enemy[u].is_some() {1}
                        else if self.world.side[u]!=crate::event::Side::Neutral && (self.world.op[u].is_some() || self.world.unit_meta[u].native_kind=="Entity") {0}
                        else {
                            self.refuse(crate::backend::Mech::Component,format!("CreateBuffSide target {}: native CLR owner Host missing",self.world.unit_meta[u].id));
                            return false;
                        };
                    let buff=match &buffs[class] {
                        Ok(buff)=>buff,
                        Err(reason)=>{
                            self.refuse(crate::backend::Mech::Component,format!("CreateBuffSide target {}: {reason}",self.world.unit_meta[u].id));
                            return false;
                        }
                    };
                    let spec=self.node_child_spec(buff,pb);
                    self.buffs.ensure_owner(o);
                    self.rt_parent = self.rt_bb.get(&pb).cloned();
                    let epoch = self.node_refusal_epoch;
                    let added = self.add_buff(spec, o, src);
                    self.rt_parent = None;
                    if self.node_refusal_epoch != epoch { return false; }
                    if let Some(child) = added {
                        if *derived {
                            if !self.buffs.insts[pb as usize].finished {
                                self.derived_buffs.entry(pb).or_default().push(child);
                            } else if *finish_if_parent_done && !self.buffs.insts[child as usize].finished {
                                self.remove_buff(child, "parent_finished");
                            }
                        }
                    }
                }
                true
            }
            Op::CreateBuffLayer { source, buffs, filter } => {
                // : source = GetActionTarget(_source); the snapshot
                // source and the action target must resolve, else false.
                let Some(src) = self.node_role(cx, *source) else { return false };
                if cx.source.is_none() { return false; }
                let Some(pb) = cx.buff else { return false };
                // TargetOptions.Init against the source: same map layer
                // (playerSide) 假设：.
                let layer = self.world.unit_meta[src as usize].player_side;
                let targets: Vec<Uid> = (0..self.world.len() as Uid)
                    .filter(|&u| self.world.alive[u as usize]
                        && self.world.unit_meta[u as usize].player_side == layer
                        && self.passes(src, u, *filter))
                    .collect();
                for o in targets {
                    let u = o as usize;
                    let class = if self.world.enemy[u].is_some() { 1 }
                        else if self.world.op[u].is_some() { 0 }
                        else {
                            self.refuse(crate::backend::Mech::Component,
                                format!("CreateBuffToUnitInCurrentMapLayer target {}: native CLR owner Host missing", self.world.unit_meta[u].id));
                            return false;
                        };
                    let buff = match &buffs[class] {
                        Ok(buff) => buff,
                        Err(reason) => {
                            self.refuse(crate::backend::Mech::Component,
                                format!("CreateBuffToUnitInCurrentMapLayer target {}: {reason}", self.world.unit_meta[u].id));
                            return false;
                        }
                    };
                    let spec = self.node_child_spec(buff, pb);
                    self.buffs.ensure_owner(o);
                    self.rt_parent = self.rt_bb.get(&pb).cloned();
                    let epoch = self.node_refusal_epoch;
                    self.add_buff(spec, o, Some(src));
                    self.rt_parent = None;
                    if self.node_refusal_epoch != epoch { return false; }
                }
                // The enumeration's own return: a resolved source / target is
                // enough, even with no candidate.
                true
            }
            Op::ModifyLifePoint { src, delta } | Op::ReachExitLifePoint {src,delta} => {
                // [STUB Nodes.ModifyLifePoint ] M1's ordinary
                // single-side battle applies the compiled, explicit delta.
                // For example upeople_t ON_OWNER_KILLED reads Dead.value=-2.
                let r = self.node_role(cx, *src).map(|s| self.world.uref(s));
                // Same BattleController.ModifyLifePoint -> _DoApplyGlobalModifier write as an escape.
                let (pre, post) = self.apply_life_delta(*delta);
                let delta = post - pre;
                self.emit(crate::event::Kind::LifePointChange, r, None, || crate::event::Payload::Life { pre, post, delta });
                true
            }
            Op::ModifyCost { src, delta } => {
                let who = self.node_role(cx, *src);
                let pre = self.cost;
                let cap = self.level.options.max_cost.max(pre);
                self.cost = (self.cost + *delta).clamp(0, cap);
                let post = self.cost;
                if S::ENABLED && post != pre {
                    self.emit_cost_change(who, "modify_cost", pre, post);
                }
                true
            }
            // 假设： Same-list newly-added visibility uses M1 BuffStore.
            Op::AssignBuffStackValid{at,key,out,peeling,first,valid,source_only}=>{
                let (Some(owner),Some(parent))=(self.node_role(cx,*at),cx.buff)else{return false;};
                let source=self.buffs.insts[parent as usize].source;
                let guard=self.buffs.owner_event_iter(owner);let mut used=0;let mut count=0;
                for id in guard.iter(){
                    let inst=&self.buffs.insts[id as usize];let spec=self.buffs.spec_of(id);
                    if inst.finished||!inst.enabled||spec.key!=*key{continue;}
                    let raw=inst.stack.max(0);
                    let n=if *valid && spec.max_valid_stack>=0 {raw.min((spec.max_valid_stack-used).max(0))}else{raw};
                    used+=n;
                    if *source_only && inst.source!=source{continue;}
                    count+=n;if *first{break;}
                }
                drop(guard);
                if self.rt_bb.get(&parent).is_none_or(|v|*out as usize>=v.len()){self.refuse(crate::backend::Mech::Component,"AssignBuffCountIntoBlackboard output RT storage missing".into());return false;}
                self.bb_set(parent,*out,count.wrapping_add(*peeling) as f32);true
            }
            Op::AssignBuffStack {at,key,out,peeling} => {
                let (Some(owner),Some(parent))=(self.node_role(cx,*at),cx.buff)else{return false};
                let Some(ids)=self.buffs.by_owner.get(owner as usize)else{self.refuse(crate::backend::Mech::Component,"AssignBuffCountIntoBlackboard target BuffContainer missing".into());return false};
                let mut count=None;
                for &id in ids {
                    let x=&self.buffs.insts[id as usize];
                    if x.finished||!x.enabled||self.buffs.specs[x.spec as usize].key!=*key{continue;}
                    if count.is_some(){self.refuse(crate::backend::Mech::Component,"AssignBuffCountIntoBlackboard multiple enabled matches: native sorted-list first Host not installed".into());return false;}
                    count=Some(x.stack);
                }
                if self.rt_bb.get(&parent).is_none_or(|v|*out as usize>=v.len()) {self.refuse(crate::backend::Mech::Component,"AssignBuffCountIntoBlackboard output RT storage missing".into());return false;}
                self.bb_set(parent,*out,count.unwrap_or(0).wrapping_add(*peeling) as f32);true
            }
            Op::TriggerTiles {at,range,keys} => {
                let Some(u)=self.node_role(cx,*at) else {return false};
                let cell=World::cell_of(self.world.pos[u as usize]);
                let Some(grids)=self.range_grids.get(range).cloned() else {
                    self.refuse(crate::backend::Mech::SpecialTiles,format!("TriggerTileInRange {range}: missing supported range Host"));return false;
                };
                let epoch=self.node_refusal_epoch;
                for (dr,dc) in grids {
                    let c=crate::data::Cell{row:cell.row+dr,col:cell.col+dc};
                    let Some(t)=self.level.tile(c) else {continue};
                    if keys.as_ref().is_some_and(|k|!k.contains(&t.key)){continue;}
                    self.trigger_tile(c);
                    if self.node_refusal_epoch!=epoch{return false;}
                }
                true
            }
            Op::RewriteTileBuildOptions(patch) => {
                {}
                //  L69-117: +0x480 -> slot52 -> Entity.get_rootTile
                // (virtual-dispatch). Character L40 / Enemy L40
                // return cached tiles, not a fresh position-to-cell conversion.
                let cell=if patch.restore {
                    cx.buff.and_then(|b|self.enemy_passive_templates.tiles.get(&b).copied()).or(cx.tile)
                }else if patch.owner_root {
                    match self.node_buff_root_tile(cx) {
                        Ok(cell)=>cell,
                        Err(e)=>{self.refuse(crate::backend::Mech::SpecialTiles,format!("RewriteTileOptions {e}"));return false;}
                    }
                } else {cx.tile};
                let Some(cell)=cell else {return false};
                if self.level.tile(cell).is_none() {return false;}
                let index=(cell.row*self.level.width+cell.col)as usize;
                let snapshots=true;
                let zero_dirty=true;
                let result={
                    {
                        match self.native_passability.as_mut() {
                            Some(maps)=>crate::tile_build_options::apply_transaction_with_map(&mut self.level.tiles[index],patch,snapshots,zero_dirty,maps,cell),
                            None=>Err("Map passability Host not installed".into()),
                        }
                    }
                };
                match result {
                    Ok(result)=>{
                        if result {if let Some(buff)=cx.buff {if patch.restore {self.enemy_passive_templates.tiles.remove(&buff);}else if patch.owner_root {self.enemy_passive_templates.tiles.insert(buff,cell);}}}
                        if patch.kill_unbuildable {if let Err(e)=self.passive_clear_unbuildable(cell){self.refuse(crate::backend::Mech::SpecialTiles,e);return false;}}
                        result
                    },
                    Err(e)=>{self.refuse(crate::backend::Mech::SpecialTiles,e);false},
                }
            }
            Op::SwitchTileMode {operation,index,decrement,owner_root,use_result,reed_only} => {
                let native=true;
                //  L57-77: Snapshot.tile unless useOwnerRootTile;
                // the latter calls the same cached getter as.
                let cell=if *owner_root {
                    match self.node_buff_root_tile(cx) {
                        Ok(cell)=>cell,
                        Err(e)=>{self.refuse(crate::backend::Mech::SpecialTiles,format!("SwitchDynamicBuffTileMode {e}"));return false;}
                    }
                } else if *owner_root {
                    self.node_role(cx,Role::BuffOwner).map(|u|World::cell_of(self.world.pos[u as usize]))
                } else {cx.tile};
                let Some(cell)=cell else {return false};
                let Some(tile)=self.level.tile(cell) else {return false};
                let asset=crate::tiles::asset(&tile.key);
                if *reed_only&&asset.is_none_or(|a|a.class!="ReedTile") {return false;}
                let ti=(cell.row*self.level.width+cell.col)as usize;
                let current=self.tile_plans.get(ti).and_then(Option::as_ref).and_then(|p|p.dynamic.as_ref()).map(|p|p.mode);
                let Some(current)=current else {
                    if asset.is_some_and(|a|a.class.contains("DynamicBuff")||a.class=="CreepTile"||a.class=="ReedTile") {
                        self.refuse(crate::backend::Mech::SpecialTiles,format!("{}: dynamic mode host not installed for node",tile.key));
                    }
                    return false;
                };
                let next=match operation {0=>current.wrapping_add(1)%2,1=>*index,2=>current.wrapping_sub(*decrement).max(0),_=>unreachable!()};
                match self.switch_tile_mode(cell,next) {
                    Ok(changed)=>!*use_result||changed,
                    Err(e)=>{self.refuse(crate::backend::Mech::SpecialTiles,e);false},
                }
            }
            Op::NoSourceDamageConfigured { value, dtype, attack_type, ignore_for_sp, skip, environment, undeadable, without_modify } => {
                let Some(dst) = cx.target else { return false };
                let native = true;
                {}
                //  L91-109 -> L45: per-packet bits3/4.
                // ApplyModifier L71 reads a distinct SKIP bit7.
                let shared = if *environment {crate::trap_runtime::ENVIRONMENT_DAMAGE} else {0}
                    | if *undeadable {crate::systems::damage::DAMAGE_UNDEADABLE} else {0}
                    | if *without_modify {crate::systems::damage::DAMAGE_WITHOUT_MODIFY} else {0};
                let packet=crate::systems::damage::NodePacket {attack_type: { *attack_type }, src:None,at:dst,dst,atk:*value,dtype:*dtype,calc:false,
                    skip:*skip,unhurtable:true,ignore_for_sp:*ignore_for_sp};
                self.node_damage_with_producer(packet,shared,cx.buff)
            }
            Op::NoSourceDamage { value, ignore_for_sp } => {
                let owner = self.buffs.insts[b as usize].owner;
                self.node_damage_with_producer(super::damage::NodePacket{src:None,at:owner,dst:owner,atk:*value,
                    dtype:crate::data::DamageType::True,attack_type:None,calc:false,skip:false,unhurtable:true,ignore_for_sp:*ignore_for_sp},0,cx.buff);
                true
            }
            Op::AoeDamage { src, at, dtype, scale, area, filter, exclude_at, buffs, attack, radius_bb, bb_damage } => {
                let (Some(s), Some(c)) = (self.node_role(cx, *src), self.node_role(cx, *at)) else { return false };
                // A6 g9c: _TryGetEntities 10f3cb0 L132-135 reads the radius
                // at Execute; a run-time key overrides the `_radius` default.
                let radius_now = radius_bb.and_then(|k| self.bb_get(b, k)).map(Fp::from_f32);
                let centre = self.world.pos[c as usize];
                let cell = World::cell_of(centre);
                let grids = match area {
                    Area::Range(id) => match self.range_grids.get(id) {
                        Some(g) => Some(g.clone()),
                        None => return false,
                    },
                    Area::Circle(_) => None,
                };
                let inside = |p: (Fp, Fp)| match (area, &grids) {
                    (Area::Circle(r), _) => crate::route::distance(centre, p) <= radius_now.unwrap_or(*r),
                    (_, Some(g)) => {
                        let q = World::cell_of(p);
                        g.iter().any(|&(dr, dc)| cell.row + dr == q.row && cell.col + dc == q.col)
                    }
                    _ => false,
                };
                let mut hit: Vec<Uid> = self
                    .live_enemies
                    .iter()
                    .chain(self.live_ops.iter())
                    .copied()
                    .filter(|&x| !(*exclude_at && x == c) && self.passes(s, x, *filter) && inside(self.world.pos[x as usize]))
                    .collect();
                hit.sort_unstable();
                let atk = self.world.stats[s as usize].atk.mul(*scale);
                for x in hit {
                    for buff in buffs {
                        let Some(parent)=cx.buff else {
                            self.refuse(crate::backend::Mech::Component,"AOEDamage child Buff context missing".into());return false;
                        };
                        let spec=self.node_child_spec(buff,parent);
                        self.rt_parent=self.rt_bb.get(&parent).cloned();
                        let epoch=self.node_refusal_epoch;
                        self.add_buff(spec,x,Some(s));
                        self.rt_parent=None;
                        if self.node_refusal_epoch!=epoch {return false;}
                    }
                    match bb_damage {
                        // A6 g9c: _GetModifier 10f3990 `_useDamageFromBB` ->
                        // CalculateDamageByAtkWithSourceNoOnCalDmg(bb value x
                        // damageScale, source, target): no ON_CALCULATE_DAMAGE.
                        Some(k) => {
                            let v = self.bb_get(b, *k).map_or(Fp::ZERO, Fp::from_f32).mul(*scale);
                            self.node_damage_with_producer(super::damage::NodePacket{src:Some(s),at:x,dst:x,atk:v,dtype:*dtype,
                                attack_type:*attack,calc:false,skip:false,unhurtable:true,ignore_for_sp:false},0,cx.buff);
                        }
                        None => {self.deal_damage_with_producer(s,x,atk,*dtype,Fp::ZERO,Fp::ZERO,false,*attack,cx.buff);}
                    }
                }
                true
            }
        }
    }
}

/// C21: Blackboard.TryGetInt (rule-spec spec): the float through a Mathf
/// helper (the class init precedes the cast) to int, INT_MIN when out of
/// range 假设：
///.
fn bb_int(x: f32, native: bool) -> i32 {
    if native { return crate::g3f::blackboard_int(x); }
    let r = x.round_ties_even();
    if r.is_finite() && r >= i32::MIN as f32 && r < i32::MAX as f32 { r as i32 } else { i32::MIN }
}

/// C21: (float)Mathf.XToInt(x) as spec: -2147483648 when the int
/// conversion overflows.
fn f32_int(x: f32) -> f32 {
    if x.is_finite() && x >= i32::MIN as f32 && x < i32::MAX as f32 { (x as i32) as f32 } else { -2.147_483_6e9 }
}
