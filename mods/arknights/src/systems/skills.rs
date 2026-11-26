//! Operator skill runtime (C2): SP, charges, auto / manual cast, skill end.
//!
//! Backends:
//! * `SpRecovery` -- natural SP uses the source PrecisePeriodicTimer
//!   and native recovery-stop flag; active skills produce that flag from
//!   Attack/hit recovery remains the separately tracked C2/C21 path.
//! * `SkillCharge` -- maxChargeTime > 1: a full bar becomes a stored
//!   charge while fewer than max-1 are stored; casting spends a stored
//!   charge first, else the bar 假设：.
//! * `SkillTrigger` -- skillType 2 (auto): a next-attack skill arms as soon
//!   as it is ready; a duration skill casts when ready and the operator has
//!   a normal-attack target 假设：. skillType 1 (manual): cast from the
//!   snapshot `skillScript` (tick, charId) in the PlayerInput phase, FIFO,
//!   waiting until ready (like deploy orders). skillType 0 / spType 8
//!   (passive) is never cast.
//! * `SkillCastPrefab` (C12-O) -- the cast starts the skill buff `skill:<id>`
//!   for the level duration (CastSkill; it carries the attack blackboard's
//!   AttackModifier) and adds the prefab's ActiveBuffAbility buffs to the
//!   owner (ActiveBuffAbility.DoOnSpellStart); when the skill buff ends they
//!   are removed (ActiveBuffAbility.StopAffect -> Entity.RemoveBuffs), so
//!   their ON_BUFF_FINISH (SwitchMode restoreDefault) runs then.
//! * `SkillCastNextAttack` -- the skill is a consumable next-attack buff
//!   (`buff.rs`) built from the blackboard.

use crate::battle::Battle;
use crate::buff::{BuffSpec, Effect, SourceKind, SpecId};
use crate::event::{Kind, Payload, Sink};
use crate::fp::Fp;

use crate::skill::{Family, SkillType};
use crate::world::{SkillState, Uid};

impl<S: Sink> Battle<S> {
    /// C4 `EnemySkillNextAttackStun`: called at each enemy normal attack.
    /// When the SP reached spCost this attack is the skill attack (returns
    /// the stun duration, SP back to 0); otherwise +1 SP (capped).
    /// C13: the charged `next_attack_stun` skills of an enemy (the
    /// CheckFamilyMask(1) && CheckTrigger(1) candidates of
    /// `CombatWrapper._PickAbility` that M1 casts).
    pub(crate) fn enemy_charged_next_attack_skills(&self, uid: Uid) -> usize {
        if self.world.abnormal[uid as usize] & crate::buff::ABN_SKILL_NOT_ACTIVATABLE != 0 {return 0;}
        let Some(t) = self.world.enemy[uid as usize].map(|e| e.template as usize) else { return 0 };
        let sp = self.world.enemy_sp[uid as usize];
        self.level.enemies[t].skills.iter().filter(|s| match s {
            crate::enemy_skill::EnemySkillImpl::NextAttackStun { sp_cost, .. }
            | crate::enemy_skill::EnemySkillImpl::NextAttackBuff { sp_cost, .. } => sp >= *sp_cost,
            _ => false,
        }).count()
    }

    pub(crate) fn enemy_skill_before_attack(&mut self, uid: Uid) -> Option<crate::enemy_skill::Charged> {
        self.enemy_skill_before_attack_target(uid,None)
    }

    pub(crate) fn enemy_skill_before_attack_target(&mut self, uid: Uid, target: Option<Uid>) -> Option<crate::enemy_skill::Charged> {
        if self.world.abnormal[uid as usize] & crate::buff::ABN_SKILL_NOT_ACTIVATABLE != 0 {return None;}
        let t = self.world.enemy[uid as usize]?.template as usize;
        if self.level.enemies[t].skills.is_empty() {
            return None;
        }
        for i in 0..self.level.enemies[t].skills.len() {
            let (sp_cost, prefab_key, anim, charged) = match &self.level.enemies[t].skills[i] {
                crate::enemy_skill::EnemySkillImpl::NextAttackStun { sp_cost, stun, prefab_key, anim } =>
                    (*sp_cost, prefab_key.clone(), anim.clone(), crate::enemy_skill::Charged::Stun(*stun)),
                crate::enemy_skill::EnemySkillImpl::NextAttackBuff { sp_cost, buff, prefab_key, anim } =>
                    (*sp_cost, prefab_key.clone(), anim.clone(), crate::enemy_skill::Charged::Buff(buff.clone())),
                _ => continue,
            };
            let anim = (!anim.is_empty()).then_some(anim);
            let pre = self.world.enemy_sp[uid as usize];
            if pre >= sp_cost {
                self.world.enemy_sp[uid as usize] = Fp::ZERO;
                let me = self.world.uref(uid);
                let destination=target.map(|t|self.world.uref(t));
                self.emit(Kind::SkillStart, Some(me), destination, || Payload::Skill { skill_id: prefab_key, family: "enemy_next_attack_stun", trigger: "auto", sp_pre: pre, sp_post: Fp::ZERO, charges: 0, duration: Fp::ZERO, anim, cast_ticks: 0 });
                return Some(charged);
            }
            self.world.enemy_sp[uid as usize] = (pre + Fp::ONE).min(sp_cost);
        }
        None
    }

    /// C21 (`8`): the enemy's spData when the rule is on.
    fn enemy_sp_data(&self, uid: Uid) -> Option<crate::data::EnemySpData> {
        {}
        let t = self.world.enemy[uid as usize]?.template as usize;
        self.level.enemies[t].sp_data
    }

    /// C21 `Entity.SpController.Reset` at the spawn: an enemy
    /// with spData starts at initSp (`Enemy._GenerateSpData`;
    /// none -> the default SpData, SP 0).
    pub(crate) fn enemy_sp_init(&mut self, uid: Uid) {
        if let Some(d) = self.enemy_sp_data(uid) {
            self.world.enemy_sp[uid as usize] = Fp::from_int(d.init_sp).clamp(Fp::ZERO, Fp::from_int(d.max_sp.max(0)));
        }
    }

    /// C21 `SpController.OnOutputAttackOrHeal` (`bit` 2) /
    /// `OnTakeDamage` (`bit` 4, an uncancelled packet not
    /// `_ignoreForSp`): spType & bit -> `_RecoverMp(increment, false)`
    ///  -- none while spRecoverStopped (Attributes abnormal flag 1,
    /// read as M1's stun 假设：, as the C2 operator rule); sp = sp +
    /// increment through `set_sp` (virtual, unread: clamped to [0, maxSp]
    /// 假设：, as the C4 next-attack counter). An enemy with a C4
    /// next-attack skill keeps the C4 counter (its spData is spType 2,
    /// initSp 0, increment 1, maxSp = spCost: the same gain).
    pub(crate) fn enemy_recover_sp(&mut self, uid: Uid, bit: i64) {
        let Some(d) = self.enemy_sp_data(uid) else { return };
        if d.sp_type & bit == 0 || self.world.abnormal[uid as usize] & crate::buff::ABN_STUNNED != 0 {
            return;
        }
        let t = self.world.enemy[uid as usize].map(|e| e.template as usize).unwrap_or(0);
        if bit == 2 && self.level.enemies[t].skills.iter().any(|s| matches!(s, crate::enemy_skill::EnemySkillImpl::NextAttackStun { .. } | crate::enemy_skill::EnemySkillImpl::NextAttackBuff { .. })) {
            return;
        }
        let pre = self.world.enemy_sp[uid as usize];
        let post = (pre + d.increment).clamp(Fp::ZERO, Fp::from_int(d.max_sp.max(0)));
        self.set_enemy_sp(uid, pre, post, if bit == 2 { "attack" } else { "take_damage" });
    }

    pub(crate) fn set_enemy_sp(&mut self, uid: Uid, pre: Fp, post: Fp, reason: &'static str) {
        self.world.enemy_sp[uid as usize] = post;
        if pre != post {
            let r = self.world.uref(uid);
            self.emit(Kind::SpChange, None, Some(r), || {
                let mut logic = serde_json::Map::new();
                logic.insert("reason".into(), serde_json::json!(reason));
                let mut a = serde_json::Map::new();
                a.insert("sp".into(), serde_json::json!(pre.to_f64()));
                let mut b = serde_json::Map::new();
                b.insert("sp".into(), serde_json::json!(post.to_f64()));
                Payload::Raw { logic, pre: a, post: b }
            });
        }
    }

    /// Entity SP is a total, including stored charges. SpData.get_maxSp
    ///  L54-68 returns spCost * maxChargeTime. The enemy
    /// SpData.CreateFrom L62-80 uses ESpData.maxSp as spCost
        pub(crate) fn entity_sp(&self, uid: Uid) -> (Fp, i64, i64, Fp) {
        let u = uid as usize;
        if self.world.enemy[u].is_some() {
            let d = self.enemy_sp_data(uid);
            let cost = { Fp::from_int(d.map_or(0, |d| d.max_sp)) };
            return (self.world.enemy_sp[u], d.map_or(0, |d| d.max_sp), d.map_or(0, |d| d.sp_type), cost);
        }
        if let Some(s) = self.skill_state(uid) {
            if let Some(def) = self.ops[s.def as usize].skill.as_ref() {
                {
                    let max = def.sp_cost.floor_int().wrapping_mul(i64::from(def.max_charge));
                    return (Self::skill_sp_total(s, def.sp_cost), max, def.sp_type, def.sp_cost);
                }

            }
        }
        (Fp::ZERO, 0, 0, Fp::ZERO)
    }

        /// keeps the former C21 bar/stun rules (A-0288/A-0289).
    pub(crate) fn node_modify_sp(&mut self, uid: Uid, value: Fp, force: bool) -> bool {
        self.node_modify_sp_with_ui(uid, value, force, false)
    }

    pub(crate) fn node_modify_sp_with_ui(&mut self, uid: Uid, value: Fp, force: bool, dont_show_ui: bool) -> bool {
        {
            // ModifySp calls the int overload: literal mask 4.
            let flags = if dont_show_ui { 4 } else { 0 };
            return self.modify_entity_sp_flags(uid, value, force, "modify_sp", Some(flags), None);
        }

    }

    /// Convert the M1 bar/stored-charge representation to native total SP.
    fn skill_sp_total(s: SkillState, cost: Fp) -> Fp {
        s.sp + cost.mul(Fp::from_int(i64::from(s.charges)))
    }

    /// Preserve total SP when splitting it back into M1 state. At capacity
    /// the last charge stays in the bar, matching skill_ready/cast_skill.
    fn split_skill_sp(s: &mut SkillState, total: Fp, cost: Fp, max_charge: u32) {
        if cost <= Fp::ZERO {
            s.sp = Fp::ZERO;
            s.charges = 0;
            return;
        }
        let full = (total.raw() / cost.raw()).max(0) as u32;
        s.charges = full.min(max_charge.saturating_sub(1));
        s.sp = total - cost.mul(Fp::from_int(i64::from(s.charges)));
    }

    /// Entity.ApplyModifier L57-60 rejects dead entities even
    /// with force. DoApplyModifier L103-140 uses independent
    /// stop flags: spModifyStopped rejects; spRecoverStopped permits only
    /// negative deltas; force bypasses both. DoSetSpInternal
    /// L60-73 clamps the result to [0, maxSp]. This is the SP application
    /// branch; the surrounding generic modifier callback chain is separate.
    pub(crate) fn modify_entity_sp(&mut self, uid: Uid, value: Fp, force: bool, reason: &'static str) -> bool {
        // SpController._RecoverMp writes SP directly, without an applied-modifier event.
        self.modify_entity_sp_flags(uid, value, force, reason, None, None)
    }

    pub(crate) fn node_modify_sp_from(&mut self, uid: Uid, value: Fp, force: bool, dont_show_ui: bool, source: Option<Uid>) -> bool {
        self.modify_entity_sp_flags(uid,value,force,"modify_sp",Some(if dont_show_ui {4}else{0}),source)
    }

    fn modify_entity_sp_flags(&mut self, uid: Uid, value: Fp, force: bool, reason: &'static str, shared_flags: Option<u32>, source: Option<Uid>) -> bool {
        // [STUB ModifySp] Force bypasses recovery-stop flags; it is still a gain,
        // not a raw assignment, so the selected positive-gain multiplier applies.
        let value=if value>Fp::ZERO {value.mul(self.equipment_wave48_b_sp_scale(uid))}else{value};
        let u = uid as usize;
        if !self.world.alive[u] {
            return false;
        }
        let value=if shared_flags.is_some(){
            match self.before_sp_modifier(source,uid,value,shared_flags.unwrap()){
                Ok(Some(value))=>value,Ok(None)=>return false,
                Err(why)=>{self.refuse(crate::backend::Mech::Component,why);return false;}
            }
        }else{value};
        if value>Fp::ZERO && !self.support_sp_allowed(uid){return true;}
        if !force {
            if self.world.abnormal[u] & crate::buff::ABN_SP_MODIFY_STOPPED != 0 {
                return false;
            }
            if self.world.abnormal[u] & crate::buff::ABN_SP_RECOVER_STOPPED != 0 && value >= Fp::ZERO {
                return true;
            }
        }
        let (pre, max, _, cost) = self.entity_sp(uid);
        let post = (pre + value).clamp(Fp::ZERO, Fp::from_int(max.max(0)));
        if self.world.enemy[u].is_some() {
            self.set_enemy_sp(uid, pre, post, reason);
            if let Some(flags) = shared_flags { self.consume_sp_modifier_ui(uid, value, post - pre, flags); self.sp_applied_event(source,uid,value,post-pre); }
            return true;
        }
        let Some(mut s) = self.skill_state(uid) else { return true };
        let max_charge = self.ops[s.def as usize].skill.as_ref().map_or(1, |d| d.max_charge);
        Self::split_skill_sp(&mut s, post, cost, max_charge);
        self.set_skill_state(uid, s);
        if let Some(flags) = shared_flags { self.consume_sp_modifier_ui(uid, value, post - pre, flags); self.sp_applied_event(source,uid,value,post-pre); }
        { // Accepted modification receipt, including a clamped no-op.
            // src = the modifier m_source (ModifySp node: the buff source), None for direct writes.
            let r = self.world.uref(uid);
            let by = source.map(|s| self.world.uref(s));
            self.emit(Kind::SpChange, by, Some(r), || {
                let mut logic = serde_json::Map::new();
                logic.insert("reason".into(), serde_json::json!(reason));
                logic.insert("value".into(), serde_json::json!(value.to_f64()));
                let mut a = serde_json::Map::new();
                a.insert("sp".into(), serde_json::json!(pre.to_f64()));
                let mut b = serde_json::Map::new();
                b.insert("sp".into(), serde_json::json!(post.to_f64()));
                Payload::Raw { logic, pre: a, post: b }
            });
        }
        true
    }

    /// UIUnitHUD._OnAppliedModifier L60-95: mask4 suppresses;
    /// SP target + MathUtil.GT(actualDelta, 0) requests text from rounded finalDelta.
    /// Flags belong to this modifier value, so nested node calls cannot leak them.
    fn consume_sp_modifier_ui(&mut self, uid: Uid, final_delta: Fp, actual_delta: Fp, shared_flags: u32) {
        if shared_flags & 4 == 0 && actual_delta > Fp::from_raw(42_950) {
            self.sp_ui_requests.push(crate::battle::SpUiRequest {
                target: uid, amount: crate::g3f::round_fp_to_i32(final_delta),
            });
        }
    }

    /// C8: buff specs of the cooldown_self_buff enemy skills.
    pub(crate) fn register_enemy_skill_specs(&mut self) {
        let mut all = Vec::with_capacity(self.level.enemies.len());
        let mut all_after = Vec::with_capacity(self.level.enemies.len());
        let mut all_child = Vec::with_capacity(self.level.enemies.len());
        for t in 0..self.level.enemies.len() {
            let mut per = Vec::new();
            let mut per_after = Vec::new();
            let mut per_child_all = Vec::new();
            for s in self.level.enemies[t].skills.clone() {
                let mut ids = Vec::new();
                let mut after_ids = Vec::new();
                let mut child_ids: Vec<Vec<SpecId>> = Vec::new();
                if let crate::enemy_skill::EnemySkillImpl::CooldownSelfBuff { buffs, .. } = &s {
                    for b in buffs {
                        let spec = crate::systems::components::spec_of(b, SourceKind::EnemyTalent, &mut self.programs);
                        ids.push(self.buffs.register(spec));
                    }
                }
                if let crate::enemy_skill::EnemySkillImpl::ActiveBuffCooldown { buffs, .. } = &s {
                    for b in buffs {
                        let spec = crate::systems::components::spec_of(b, SourceKind::EnemyTalent, &mut self.programs);
                        ids.push(self.buffs.register(spec));
                    }
                }
                if let crate::enemy_skill::EnemySkillImpl::CooldownCast { buffs, after, .. } = &s {
                    for b in buffs {
                        let spec = crate::systems::components::spec_of(b, SourceKind::EnemyTalent, &mut self.programs);
                        ids.push(self.buffs.register(spec));
                    }
                    for b in after {
                        let spec = crate::systems::components::spec_of(b, SourceKind::EnemyTalent, &mut self.programs);
                        after_ids.push(self.buffs.register(spec));
                    }
                }
                if let crate::enemy_skill::EnemySkillImpl::CooldownRandomCast { children, .. } = &s {
                    let mut per_child = Vec::new();
                    for c in children {
                        let mut child_ids = Vec::new();
                        for b in &c.buffs {
                            let spec = crate::systems::components::spec_of(b, SourceKind::EnemyTalent, &mut self.programs);
                            child_ids.push(self.buffs.register(spec));
                        }
                        per_child.push(child_ids);
                    }
                    child_ids = per_child;
                }
                per.push(ids);
                per_after.push(after_ids);
                per_child_all.push(child_ids);
            }
            all.push(per);
            all_after.push(per_after);
            all_child.push(per_child_all);
        }
        self.enemy_skill_specs = all;
        self.enemy_skill_after_specs = all_after;
        self.enemy_skill_child_specs = all_child;
        self.has_programs = !self.programs.is_empty();
    }

    /// C8 `EnemySkillCooldownSelfBuff`, in the owner's update slot (before
    /// the stun gate): each skill's cooldown counts down by dt; at 0, when
    /// EnemySkill.CheckAvailable passes (not used up, not stunned unless
    /// `_ignoreSilence`; AlwaysTrigger), the skill casts: `skill_start`,
    /// then BuffAfterAffecting adds its buffs to the owner, and the cooldown
    /// restarts 假设：.
    pub(crate) fn enemy_skill_tick(&mut self, uid: Uid) {
        let u = uid as usize;
        let Some(t) = self.world.enemy[u].map(|e| e.template as usize) else { return };
        // T10a: a trigger cast waiting its `_preDelay` (EnemySkill.CastToTarget
        //  -> AbilityStandard._DoCast).
        let due: Vec<usize> = self.pending_enemy_casts.iter().enumerate()
            .filter(|(_, c)| c.0 == uid && c.2 <= self.play_time).map(|(i, _)| i).collect();
        for idx in due.into_iter().rev() {
            let (o, i, _, tgt) = self.pending_enemy_casts.remove(idx);
            if let Err(why) = self.enemy_cooldown_cast(o, i as usize, tgt) {
                self.refuse(crate::backend::Mech::EnemySkill, why);
                return;
            }
        }
        // 假设： Legacy deadline removal is not the native
        // StopAffect chain. The restored spell leaf never schedules this queue.
        let now = self.play_time;
        let mut k = 0;
        while k < self.active_buff_casts.len() {
            if self.active_buff_casts[k].0 == uid && now >= self.active_buff_casts[k].1 {
                let (_, _, held) = self.active_buff_casts.remove(k);
                for b in held {
                    if !self.buffs.insts[b as usize].finished {
                        self.remove_buff(b, "skill_stop_affect");
                    }
                }
            } else {
                k += 1;
            }
        }
        let n = self.level.enemies[t].skills.len();
        let restored_limits = true;
        if self.world.enemy_skill_cd[u].is_empty() {
            //  L60-76: count=0 and the same Init parameter selection
            // for every EnemySkill ability class, including RandomGroup.
            self.world.enemy_skill_cd[u] = self.level.enemies[t].skills.iter()
                .map(|s| (s.initial_cooldown(restored_limits), 0)).collect();
        }
        if self.world.enemy_skill_search[u].len() != n {
            // SelectorTrigger.ctor: CompoundPeriodicTicker(3,
            // waitFirstPeriod=false) -> ready on the first frame.
            self.world.enemy_skill_search[u] = vec![0; n];
        }
        // Init/readiness is per EnemySkill, not conditional on a flat buff
        // list. RandomGroup has child specs and damage-only casts have none.
        //  L60-76 / L50-91 apply to both as well.
        if n == 0 { return; }
        {}
        for i in 0..n {
            if self.world.abnormal[u] & crate::buff::ABN_SKILL_NOT_ACTIVATABLE != 0
                && !matches!(self.level.enemies[t].skills[i],crate::enemy_skill::EnemySkillImpl::CastingBuff{..}) {
                let left=&mut self.world.enemy_skill_cd[u][i].0;*left=(*left-self.dt).max(Fp::ZERO);
                continue;
            }
            //  L44-80: protect restored/injected plans as well as
            // compilation; never spend a trigger or apply packets/buffs while
            // the required behaviour lifecycle is unhosted.
            {}
            if let crate::enemy_skill::EnemySkillImpl::CooldownCast { prefab_key, cooldown, max_trigger, ignore_silence,
                trigger_selector, min_targets, search_tick_frames, pre_delay, .. } = &self.level.enemies[t].skills[i]
            {
                let (cooldown, max_trigger, ignore_silence, pre_delay) = (*cooldown, *max_trigger, *ignore_silence, *pre_delay);
                let prefab_key = prefab_key.clone();
                let trigger = trigger_selector.clone();
                let min_targets = *min_targets;
                // SelectorTrigger.FixedUpdate ticks the search
                // ticker (`CompoundPeriodicTicker.Tick`) every fixed frame,
                // independently of the skill's cooldown timer.
                let tick = &mut self.world.enemy_skill_search[u][i];
                if *tick > 0 {
                    *tick -= 1;
                }
                let tick_ready = *tick == 0;
                let search_tick_frames = *search_tick_frames;
                let (left, cnt) = self.world.enemy_skill_cd[u][i];
                let left = (left - self.dt).max(Fp::ZERO);
                self.world.enemy_skill_cd[u][i].0 = left;
                if left > Fp::ZERO || crate::enemy_skill::is_used_up(max_trigger, cnt, restored_limits) {
                    continue;
                }
                if !ignore_silence && self.world.abnormal[u] & crate::buff::ABN_SILENCED != 0 {
                    continue;
                }
                // SelectorTrigger.Search L57-62: not ready and not
                // forced -> no search this frame; L68 `Next` re-arms it, so
                // a failed search (L78-83: fewer than `_minTargetNum`) also
                // consumes the cycle while the skill stays ready.
                if trigger.is_some() {
                    if !tick_ready {
                        continue;
                    }
                    self.world.enemy_skill_search[u][i] = search_tick_frames;
                }
                let target = match trigger {
                    Some(sel) => match self.find_selector_targets_rng(uid, uid, &sel, &[]) {
                        // L78: `count < _minTargetNum` clears the target.
                        Ok(v) if (v.len() as i64) >= min_targets && !v.is_empty() => Some(v[0]),
                        Ok(_) => continue,
                        Err(e) => { self.refuse(crate::backend::Mech::EnemySkill, format!("{prefab_key} trigger: {e}")); continue; }
                    },
                    None => None,
                };
                let skill_id = prefab_key.clone();
                // EnemySkill.CastToTarget L75-86: the cast calls
                // `ResetSkillCooldownIfNeeded ` (only while
                // m_triggerCnt == 0, i.e. the first cast, which swaps the
                // timer period from `initCooldown` to `cooldown`) and then
                // `_OnCastFinish ` restarts it with waitFirstPeriod
                // = true. M1's cast is instantaneous (no enemy skill
                // animation host), so cast start and finish coincide.
                self.world.enemy_skill_cd[u][i] = (cooldown, cnt + 1);
                let me = self.world.uref(uid);

                if pre_delay > Fp::ZERO {
                    let at = self.play_time + pre_delay;
                    self.pending_enemy_casts.push((uid, i as u8, at, target));
                } else {
                    if let Err(why) = self.enemy_cooldown_cast(uid, i, target) {
                        self.refuse(crate::backend::Mech::EnemySkill, why);
                        return;
                    }
                }
                // [STUB EnemySkill] Rejecting an immediate payload cannot
                // claim a successful start. A delayed cast starts at scheduling.
                let destination=target.map(|t|self.world.uref(t));
                self.emit(Kind::SkillStart, Some(me), destination, || Payload::Skill { skill_id, family: "enemy_skill_cast", trigger: "auto", sp_pre: Fp::ZERO, sp_post: Fp::ZERO, charges: 0, duration: Fp::ZERO, anim: None, cast_ticks: 0 });
                continue;
            }
            if let crate::enemy_skill::EnemySkillImpl::CooldownRandomCast { prefab_key, cooldown, max_trigger, ignore_silence,
                trigger_selector, min_targets, search_tick_frames, children, sp_cost, .. } = &self.level.enemies[t].skills[i]
            {
                let (cooldown, max_trigger, ignore_silence, sp_cost) = (*cooldown, *max_trigger, *ignore_silence, *sp_cost);
                let trigger = trigger_selector.clone();
                let min_targets = *min_targets;
                let search_tick_frames = *search_tick_frames;
                let count = children.len();
                let prefab_key = prefab_key.clone();
                // rule engine C44-47: empty groups do not
                // call the selector/RNG. An injected empty M1 plan has no Host.
                if count == 0 {
                    self.refuse(crate::backend::Mech::EnemySkill, "random group child array is empty in the runtime plan".into());
                    return;
                }
                let tick = &mut self.world.enemy_skill_search[u][i];
                if *tick > 0 {
                    *tick -= 1;
                }
                let tick_ready = *tick == 0;
                let (left, cnt) = self.world.enemy_skill_cd[u][i];
                //  L50-91: timer readiness and sufficient SP are
                // cumulative conditions. SP does not bypass the initial period.
                // This preserves the existing timer/finish host; it does not
                // claim that its casting/slowDown lifecycle is now restored.
                {
                    let left = (left - self.dt).max(Fp::ZERO);
                    self.world.enemy_skill_cd[u][i].0 = left;
                    if left > Fp::ZERO || crate::enemy_skill::is_used_up(max_trigger, cnt, true)
                        || self.world.enemy_sp[u] < sp_cost { continue; }
                }
                if !ignore_silence && self.world.abnormal[u] & crate::buff::ABN_SILENCED != 0 {
                    continue;
                }
                if trigger.is_some() {
                    if !tick_ready {
                        continue;
                    }
                    self.world.enemy_skill_search[u][i] = search_tick_frames;
                }
                let target = match trigger {
                    Some(sel) => match self.find_selector_targets_rng(uid, uid, &sel, &[]) {
                        Ok(v) if (v.len() as i64) >= min_targets && !v.is_empty() => Some(v[0]),
                        Ok(_) => continue,
                        Err(e) => { self.refuse(crate::backend::Mech::EnemySkill, format!("{prefab_key} trigger: {e}")); continue; }
                    },
                    None => None,
                };
                let skill_id = prefab_key.clone();
                self.world.enemy_skill_cd[u][i] = (cooldown, cnt + 1);
                // EnemySkill.CastToTarget L52-60: the SP cost is
                // spent before the cast (`TryReduceSp`, a
                // `Modifier.NewSp(-spCost)` on the owner 假设：).
                let (mut sp_pre, mut sp_post) = (Fp::ZERO, Fp::ZERO);
                if sp_cost > Fp::ZERO {
                    sp_pre = self.world.enemy_sp[u];
                    sp_post = (sp_pre - sp_cost).max(Fp::ZERO);
                    self.set_enemy_sp(uid, sp_pre, sp_post, "enemy_skill_cost");
                }
                let me = self.world.uref(uid);

                // AbilityRandomGroup._GetAbilityInternal: mode 0 ->
                // _SelectAbilityForRandom L55-70 draws
                // `randomImp.Range(0, _period)` once and returns that child.
                let pick = self.roll_index(count);
                if let Err(why) = self.enemy_random_group_cast(uid, i, pick, target) {
                    self.refuse(crate::backend::Mech::EnemySkill, why);
                    return;
                }
                let destination=target.map(|t|self.world.uref(t));
                self.emit(Kind::SkillStart, Some(me), destination, || Payload::Skill { skill_id, family: "enemy_random_group_cast", trigger: "auto", sp_pre, sp_post, charges: 0, duration: Fp::ZERO, anim: None, cast_ticks: 0 });
                continue;
            }
            if let crate::enemy_skill::EnemySkillImpl::ActiveBuffCooldown { prefab_key, cooldown, max_trigger, ignore_silence, life, .. } = &self.level.enemies[t].skills[i] {
                if (self.active_buff_options.contains_key(&(uid,i))
                        || self.active_buff_starts.contains_key(&(uid,i))
                        || self.active_buff_waits.contains_key(&(uid,i))
                        || self.active_buff_spell_states.contains_key(&(uid, i))
                        || self.active_buff_spelling.contains(&(uid, i))) {
                    self.refuse(crate::backend::Mech::EnemySkill,
                        "ActiveBuffAbility native cast continuation must finish before another EnemySkill tick".into());
                    continue;
                }
                let (cooldown, max_trigger, ignore_silence, life) = (*cooldown, *max_trigger, *ignore_silence, *life);
                let (left, cnt) = self.world.enemy_skill_cd[u][i];
                let left = (left - self.dt).max(Fp::ZERO);
                self.world.enemy_skill_cd[u][i].0 = left;
                if left > Fp::ZERO || crate::enemy_skill::is_used_up(max_trigger, cnt, restored_limits) {
                    continue;
                }
                if !ignore_silence && self.world.abnormal[u] & crate::buff::ABN_SILENCED != 0 {
                    continue;
                }
                let skill_id = prefab_key.clone();
                self.world.enemy_skill_cd[u][i] = (cooldown, cnt + 1);
                let me = self.world.uref(uid);
                // [STUB ActiveBuffAbility] The continuation below refuses; it never starts successfully.
                {
                    let result = {
                        self.active_buff_start_waits(uid,t,i).map(|_|true)
                    };
                    if let Err(why) = result {
                        self.refuse(crate::backend::Mech::EnemySkill, why);
                    }
                    // The leaf/wait subset cannot stand in for Attach, base Start,
                    // full Finish, OnTick and StopAffect. Never schedule
                    // the old lifetime deadline or report a completed cast.
                    self.refuse(crate::backend::Mech::EnemySkill,
                        {
                            "ActiveBuffAbility native cast continuation/Attach/base Start/Finish/OnTick/StopAffect Host missing (0600f686/680/06016361/53)".into()
                        });
                    continue;
                }

            }
            let crate::enemy_skill::EnemySkillImpl::CooldownSelfBuff { prefab_key, cooldown, max_trigger, ignore_silence, anim, .. } = &self.level.enemies[t].skills[i] else { continue };
            let (cooldown, max_trigger, ignore_silence) = (*cooldown, *max_trigger, *ignore_silence);
            let (left, cnt) = self.world.enemy_skill_cd[u][i];
            let left = (left - self.dt).max(Fp::ZERO);
            self.world.enemy_skill_cd[u][i].0 = left;
            if left > Fp::ZERO || crate::enemy_skill::is_used_up(max_trigger, cnt, restored_limits) {
                continue;
            }
            if !ignore_silence && self.world.abnormal[u] & crate::buff::ABN_SILENCED != 0 {
                continue;
            }
            let skill_id = prefab_key.clone();
            let anim = (!anim.is_empty()).then(|| anim.clone());
            self.world.enemy_skill_cd[u][i] = (cooldown, cnt + 1);
            let me = self.world.uref(uid);
            self.emit(Kind::SkillStart, Some(me), None, || Payload::Skill { skill_id, family: "enemy_cooldown_self_buff", trigger: "auto", sp_pre: Fp::ZERO, sp_post: Fp::ZERO, charges: 0, duration: Fp::ZERO, anim, cast_ticks: 0 });
            for spec in self.enemy_skill_specs[t][i].clone() {
                self.add_buff(spec, uid, Some(uid));
            }
        }
    }

    /// T10a: the cast of an `EnemySkill` cooldown ability
    /// (EnemySkill.CastToTarget -> AbilityStandard.CastToTarget
    /// ): targets = the ability's own selector (`_selectTargetSource`
    /// 1) or the trigger's target (source 2, or the owner when there is none);
    /// per target OnCastOnTarget adds the `_activeBuffs` and the
    /// damage packet follows (the projectile `_projectileKey` settles at the
    /// reach, else the direct `_damageType` x `_atkScale` packet).
    fn enemy_cooldown_cast(&mut self, uid: Uid, i: usize, target: Option<Uid>) -> Result<(), String> {
        let u = uid as usize;
        if !*self.world.alive.get(u).ok_or("enemy skill owner identity unregistered")? { return Ok(()); }
        let t = self.world.enemy.get(u).and_then(|e|*e).ok_or("enemy skill owner template unproduced")?.template as usize;
        let skill = self.level.enemies.get(t).and_then(|t|t.skills.get(i)).ok_or("enemy skill runtime plan missing")?.clone();
        let crate::enemy_skill::EnemySkillImpl::CooldownCast { ability_selector, buffs, after, damage, projectile, projectile_extra, cached_atk_only, .. } = skill
            else { return Err("enemy cooldown payload has the wrong runtime class".into()); };
        // rule engine BuffAfterAffecting C44-85: the actual plan,
        // not the possibly missing spec row, determines this dependency.
        {}
        let selection_epoch = self.node_refusal_epoch;
        let targets = match ability_selector {
            Some(sel) => self.find_selector_targets_rng(uid, uid, &sel, &[])
                .map_err(|e|format!("enemy skill cast selector: {e}"))?,
            None => vec![target.unwrap_or(uid)], // existing known input/owner profile
        };
        if self.node_refusal_epoch != selection_epoch { return Err("enemy skill selector dependency refused".into()); }
        if targets.is_empty() { return Ok(()); }
        let specs = self.enemy_skill_specs.get(t).and_then(|v|v.get(i))
            .ok_or("enemy skill active-buff spec row unproduced")?.clone();
        if specs.len() != buffs.len() { return Err("enemy skill active-buff spec row is incomplete".into()); }
        // rule engine RangedAttack C67-179 attempts projectile creation;
        // an unavailable asset/motion Host is not a direct-damage branch.

        let proj = match projectile.as_deref() {
            None => None,
            Some(key) => match self.projectile_spec(key) {
                Some(p) => Some(p),
                None if false => None,
                None => return Err(format!("enemy skill projectile {key}: asset/motion Host unavailable")),
            },
        };
        //  C67 has no direct buff list; C42-60 gives
        // the projectile its source ability. C45-82 captures that
        // ability's lists. Keep them on the real carrier until its hit.
        let delivery = proj.as_ref().map(|p| {
            if p.area.is_some() || p.hits.is_some() || !p.actions.is_empty() || !p.reached_actions.is_empty() {
                return Err("A-9309: EnemySkill child requires unsupported projectile action/hit-plan Host".into());
            }
            crate::enemy_skill_projectile::delivery(&p.key)
        }).transpose()?;
        for tgt in targets {
            if !*self.world.alive.get(tgt as usize).ok_or("enemy skill selected target identity unregistered")? { continue; }
            if let (Some(ps), Some(d)) = (&proj, delivery) {
                let packet = damage.map(|(dtype, scale)| {
                    (self.packet_atk(scale, self.world.stats[u].atk.mul(scale), cached_atk_only), dtype, self.attacker_pen_ratio(uid, dtype))
                });
                let pl = crate::systems::projectile::Payload::EnemySkillChild {
                    element:None,
                    damage: packet, buffs: if d.buffs { specs.clone() } else { Vec::new() }, attach: d.attachments,
                };
                self.spawn_projectile(ps.clone(), Some(uid), tgt, self.world.pos[u], pl);
                self.projectile_extra_init(self.proj_seq,Ok(projectile_extra.clone()));
            } else {
                self.enemy_skill_child_buffs(uid, tgt, &specs)?;
                // Standard C187-200: actual AddBuff calls return

                // its historical projection, not native ranged certification.
                let epoch = self.node_refusal_epoch;
                if let Some((dtype, scale)) = damage {
                    let pen = self.attacker_pen_ratio(uid, dtype);
                    self.deal_damage(uid, tgt, self.world.stats[u].atk.mul(scale), dtype, pen, Fp::ZERO);
                }
                if self.node_refusal_epoch != epoch { return Err("enemy skill target payload dependency refused".into()); }
            }
        }

        // still unhosted. Even this old transport may not hide a missing row.
        let tail = self.enemy_skill_after_specs.get(t).and_then(|v|v.get(i))
            .ok_or("enemy skill after-buff spec row unproduced")?.clone();
        if tail.len() != after.len() { return Err("enemy skill after-buff spec row is incomplete".into()); }
        self.enemy_skill_child_buffs(uid, uid, &tail)
    }

    /// rule engine RandomGroup C44-81 calls the selected
    /// actual child. This is the existing M1 target/buff payload Host, not
    /// native child readiness, coroutine timing or whole-class certification.
    fn enemy_random_group_cast(&mut self, uid: Uid, i: usize, pick: usize, _target: Option<Uid>) -> Result<(), String> {
        let u = uid as usize;
        if !*self.world.alive.get(u).ok_or("random group owner identity unregistered")? { return Ok(()); }
        let t = self.world.enemy.get(u).and_then(|e|*e).ok_or("random group owner template unproduced")?.template as usize;
        let skill = self.level.enemies.get(t).and_then(|t|t.skills.get(i)).ok_or("random group runtime plan missing")?.clone();
        let crate::enemy_skill::EnemySkillImpl::CooldownRandomCast { children, .. } = skill
            else { return Err("random group payload has the wrong runtime class".into()); };
        let child = children.get(pick).ok_or("random group selected child outside authored array")?;
        let sel = child.ability_selector.as_ref().ok_or("random group selected child selector Host unproduced")?.clone();
        let selection_epoch = self.node_refusal_epoch;
        let targets = self.find_selector_targets_rng(uid, uid, &sel, &[])
            .map_err(|e|format!("random group child selector: {e}"))?;
        if self.node_refusal_epoch != selection_epoch { return Err("random group selector dependency refused".into()); }
        if targets.is_empty() { return Ok(()); }
        let specs = self.enemy_skill_child_specs.get(t).and_then(|v|v.get(i)).and_then(|v|v.get(pick))
            .ok_or("random group selected child spec row unproduced")?.clone();
        if specs.len() != child.buffs.len() { return Err("random group selected child spec row is incomplete".into()); }
        for tgt in targets {
            if !*self.world.alive.get(tgt as usize).ok_or("random group selected target identity unregistered")? { continue; }
            self.enemy_skill_child_buffs(uid, tgt, &specs)?;
        }
        Ok(())
    }

    /// ActionController.OnHitTarget C64-85 -> _AttachBuffs
    /// C91-185 -> _RunActions C43-88 (rule engine).
    /// Use the existing attachment interface, with its refusal propagated;
    /// do not run normal-attack talent callbacks or mutate their contract.
    pub(crate) fn enemy_skill_projectile_hit(&mut self, p: &crate::systems::projectile::Projectile, target: Uid) -> Result<(), String> {
        let crate::systems::projectile::Payload::EnemySkillChild { damage, buffs, attach,element } = &p.payload
            else { return Err("enemy skill projectile payload class mismatch".into()); };
        let source = p.source.ok_or("enemy skill projectile source identity missing")?;
        if source as usize >= self.world.stats.len() { return Err("enemy skill projectile source unregistered".into()); }
        // [STUB RangedAttack] Compiled hit Buffs use the actual projectile
        // source and hit recipient. Their ordinary graph nodes receive the
        // same Buff context as melee contacts; unsupported nodes still refuse.
        for &id in buffs {
            self.enemy_skill_child_buffs(source, target, &[id])?;
        }
        let epoch = self.node_refusal_epoch;
        // 假设： Installed M1 attachment interface only; native
        // typed family registry/lifetime remains unhosted, not certified.
        if *attach { self.comp_on_attack_hit_attachments(source, target); }
        if self.node_refusal_epoch != epoch { return Err("enemy skill projectile attachment dependency refused".into()); }
        if let Some((atk, dtype, pen)) = damage {
            let atk = atk.resolve(self.world.stats[source as usize].atk);
            if let Some((kind,ratio,attack_type))=element {
                // [STUB RangedAttack] Elemental damage belongs to the actual
                // successful contact, with the real projectile source UID.
                let applied=self.node_damage(crate::systems::damage::NodePacket{attack_type:Some(*attack_type),src:Some(source),at:target,dst:target,atk,dtype:*dtype,calc:true,skip:false,unhurtable:true,ignore_for_sp:false});
                if applied{self.element_damage(source,target,*kind,*ratio);}
            }else{self.deal_damage(source, target, atk, *dtype, *pen, Fp::ZERO);}
        }
        if self.node_refusal_epoch != epoch { return Err("enemy skill projectile damage dependency refused".into()); }
        Ok(())
    }

    /// rule engine AbilityStandard C143-197: per-item buff
    /// lookup/add in order. An actual refusal aborts following buffs/targets/
    /// damage. A known legal drop/immediate buff returning None is distinct.
    fn enemy_skill_child_buffs(&mut self, source: Uid, target: Uid, specs: &[crate::buff::SpecId]) -> Result<(), String> {
        for &spec in specs {
            if self.buffs.specs.get(spec as usize).is_none() {
                return Err(format!("enemy skill child buff spec {spec} unproduced"));
            }
            let epoch = self.node_refusal_epoch;
            self.add_buff(spec, target, Some(source));
            if self.node_refusal_epoch != epoch { return Err("enemy skill child buff dependency refused".into()); }
        }
        Ok(())
    }

    pub(crate) fn register_skill_specs(&mut self) {
        let mut specs = Vec::new();
        let mut buff_specs = Vec::new();
        let mut after_specs = Vec::new();
        let mut discard_specs = Vec::new();
        let mut during_specs = Vec::new();
        let mut attack_cast_specs = Vec::with_capacity(self.ops.len());
        for ti in 0..self.ops.len() {
            let mut ids = Vec::new();
            let mut after = Vec::new();
            let mut discard = Vec::new();
            let mut during = Vec::new();
            let mut attack_cast = Default::default();
            if let Some(p) = self.ops[ti].skill.as_ref().and_then(|s| s.prefab.clone()) {
                if let Some(plan) = &p.operator_attack_cast {
                    attack_cast = self.register_operator_attack_cast_buffs(plan);
                }
                for b in p.discard.iter().flatten() {
                    let s = crate::systems::components::spec_of(b, SourceKind::Skill, &mut self.programs);
                    let id=self.buffs.register(s);
                    if !b.peek.is_empty(){self.spec_peek.insert(id,b.peek.clone());}
                    discard.push(id);
                }
                // R2 BuffDuringSkill: OnSkillStart adds them at the skill
                // start, ahead of the ability's spell; one list with the
                // ActiveBuffAbility buffs (both end with the skill).
                for b in p.skill_start.iter().chain(p.buffs.iter()) {
                    let s = crate::systems::components::spec_of(b, SourceKind::Skill, &mut self.programs);
                    let id=self.buffs.register(s);
                    if !b.peek.is_empty(){self.spec_peek.insert(id,b.peek.clone());}
                    ids.push(id);
                }
                for b in &p.after {
                    let s = crate::systems::components::spec_of(b, SourceKind::Skill, &mut self.programs);
                    let id=self.buffs.register(s);
                    if !b.peek.is_empty(){self.spec_peek.insert(id,b.peek.clone());}
                    after.push(id);
                }
                for d in &p.during {
                    let mut per = Vec::new();
                    for b in &d.buffs {
                        let s = crate::systems::components::spec_of(b, SourceKind::Skill, &mut self.programs);
                        let id=self.buffs.register(s);
                        if !b.peek.is_empty(){self.spec_peek.insert(id,b.peek.clone());}
                        per.push(id);
                    }
                    during.push(per);
                }
            }
            buff_specs.push(ids);
            after_specs.push(after);
            discard_specs.push(discard);
            during_specs.push(during);
            attack_cast_specs.push(attack_cast);
        }
        self.skill_buff_specs = buff_specs;
        self.skill_after_specs = after_specs;
        self.skill_discard_specs = discard_specs;
        self.skill_during_specs = during_specs;
        self.operator_attack_cast_specs = attack_cast_specs;
        self.has_programs = !self.programs.is_empty();
        let native_sp_recovery = true;
        let mut missing_recovery_assets = Vec::new();
        for t in &self.ops {
            let spec = t.skill.as_ref().and_then(|sk| {
                let recover = sk.recover_sp_when_affecting();
                if sk.family.supported() && recover.is_none() {
                    missing_recovery_assets.push(sk.skill_id.clone());
                    return None;
                }
                let mut spec = match &sk.family {
                Family::Prefab { .. } => {
                    let infinite = sk.prefab.as_ref().is_some_and(|p| p.infinite);
                    let mut s = BuffSpec::simple(format!("skill:{}", sk.skill_id), SourceKind::Skill, (!infinite).then_some(sk.duration), vec![]);
                    if let Some(am) = sk.prefab.as_ref().and_then(|p| p.attack) {
                        s.effect = Effect::AttackModifier(am);
                    }
                    Some(s)
                }
                Family::NextAttack(am) => {
                    let mut s = BuffSpec::simple(format!("skill:{}", sk.skill_id), SourceKind::Skill, None, vec![]);
                    s.effect = Effect::NextAttack(*am);
                    Some(s)
                }
                Family::Unsupported(_) => None,
                };
                spec
            });
            specs.push(spec.map(|s| self.buffs.register(s)));
        }
        self.skill_specs = specs;
        for skill_id in missing_recovery_assets {
            self.refuse(crate::backend::Mech::SpRecoveryAttribute, format!("{skill_id}: missing BasicSkill._allowSpRecoveryWhenAffecting asset"));
        }
    }

    pub fn skill_state(&self, uid: Uid) -> Option<SkillState> {
        self.world.op[uid as usize].as_ref().and_then(|o| o.skill)
    }

    pub(crate) fn set_skill_state(&mut self, uid: Uid, s: SkillState) {
        let changed=self.skill_state(uid).is_some_and(|old|old.active.is_some()!=s.active.is_some());
        if let Some(o) = self.world.op[uid as usize].as_mut() {
            o.skill = Some(s);
        }
        if changed {self.mode_aura_skill_changed(uid,s.active.is_some());self.support_skill_changed(uid);self.comp_skill_changed(uid);}
    }

    pub fn skill_ready(&self, uid: Uid) -> bool {
        if self.basic_skill_casts.contains_key(&uid)||self.basic_skill_chants.contains_key(&uid) {return false;}
        if self.world.abnormal[uid as usize] & crate::buff::ABN_SKILL_NOT_ACTIVATABLE != 0 {return false;}
        if let Some(ready)=self.remaining_mode_ready(uid){return ready;}
        let Some(s) = self.skill_state(uid) else { return false };
        let def = self.ops[s.def as usize].skill.as_ref().expect("skill def");
        if def.prefab.as_ref().and_then(|p|p.predefined_summon.as_ref()).is_some_and(|p|p.passive.is_some()) {
            return self.world.comp[uid as usize].as_ref().is_some_and(|s|!s.appear_summoned&&s.appear_cast.is_none());
        }
        let cost=self.crowd_special_sp_cost(uid).unwrap_or(def.sp_cost);
        s.active.is_none() && (s.charges > 0 || s.sp >= cost) && self.predefined_skill_cost_ready(uid) && self.skill_limit_ready(uid)
    }

    pub(crate) fn skill_limit_ready(&self, uid: Uid) -> bool {
        let Some(s) = self.skill_state(uid) else { return false };
        let Some((max, global)) = self.ops[s.def as usize].skill.as_ref().and_then(|s|s.prefab.as_ref()).and_then(|p|p.trigger_limit) else { return true };
        self.skill_trigger_counts.get(&(s.def as usize, (!global).then_some(uid))).copied().unwrap_or(0) < max
    }

    /// Entity.spRecoveryPerSec L47-54 multiplies native
    /// attributes 14 and 30 (get_spRecoverRatio L40-43).
    pub(crate) fn entity_sp_recovery_rate(&self, uid: Uid) -> Fp {
        use td_core::slots::{RulePolicies, SpChargePolicy, SpTrigger};
        let a = &self.world.attrs[uid as usize];
        crate::slots::AK_RULES.sp().sp_delta(
            SpTrigger::PerSecond,
            a.get(crate::attributes::Attr::SpRecoveryPerSec),
            a.get(crate::attributes::Attr::SpRecoverRatio),
            self.dt,
        )
    }

    /// UpdateSpRecoveryPerSec: when the old timer is valid,
    /// settle OnTick(0) before retaining elapsed seconds under the new
    /// period. A zero rate invalidates the timer; restarting waits one
    /// complete new period (Reset / PeriodicTimer.Reset ).
    pub(crate) fn sync_sp_recovery_rate(&mut self, uid: Uid) {
        if !self.world.alive[uid as usize] {
            return;
        }
        if self.entity_sp(uid).2 & 1 == 0 {
            return;
        }
        let u = uid as usize;
        let rate = self.entity_sp_recovery_rate(uid);
        let Some(old) = self.world.sp_recovery_timer[u] else {
            self.world.sp_recovery_timer[u] = Some(crate::world::SpRecoveryTimer::new(rate));
            return;
        };
        if old.rate == rate {
            return;
        }
        if old.valid() {
            self.recover_sp_timer_tick(uid, Fp::ZERO);
            let mut timer = self.world.sp_recovery_timer[u].expect("SP timer");
            if rate > Fp::from_raw(42_950) {
                timer.reset_keep_past(rate);
            } else {
                timer = crate::world::SpRecoveryTimer::new(rate);
            }
            self.world.sp_recovery_timer[u] = Some(timer);
        } else {
            self.world.sp_recovery_timer[u] = Some(crate::world::SpRecoveryTimer::new(rate));
        }
    }

    /// Entity.OnTick L65-70 calls SpController.OnTick after
    /// buff/HP recovery, independently of the owner's FSM state. The
    /// battle phase calls this once; legacy gain_sp(kind 1) stays gated off.
    pub(crate) fn tick_sp_recovery(&mut self, uid: Uid) {
        if self.small_a_no_natural_sp(uid)||!self.support_sp_allowed(uid){return;}
        if !self.world.alive[uid as usize] {
            return;
        }
        self.sync_sp_recovery_rate(uid);
        self.recover_sp_timer_tick(uid, self.dt);
        if self.extra_skills.any {
            self.extra_sp_natural(uid);
        }
    }

    /// SpController.OnTick L42-70: spType bit 1, valid timer,
    /// recovery-stop and full gates precede UpdateMultiple/NextMultiple.
    /// Each completed period recovers one SP, not SpData.increment.
    fn recover_sp_timer_tick(&mut self, uid: Uid, dt: Fp) {
        let u = uid as usize;
        let (pre, max, sp_type, _) = self.entity_sp(uid);
        if sp_type & 1 == 0 {
            return;
        }
        let Some(mut timer) = self.world.sp_recovery_timer[u] else { return };
        if !timer.valid() || self.ak_tokens_sp_blocked(uid) || self.world.abnormal[u] & crate::buff::ABN_SP_RECOVER_STOPPED != 0 || pre >= Fp::from_int(max) {
            return;
        }
        let count = timer.update_multiple(dt);
        self.world.sp_recovery_timer[u] = Some(timer);
        if count > 0 {
            // _RecoverMp does not test spModifyStopped. Its
            // recovery gate was checked above; the setter clamps total SP.
            {
                self.modify_entity_sp(uid, Fp::from_int(i64::from(count)), true, "sp_recovery");
            }
        }
    }

    /// Add SP of `kind` (1 per second x dt, 2 per attack, 4 per hit).
    /// Returns (pre, post).
    pub(crate) fn gain_sp(&mut self, uid: Uid, kind: i64) -> (Fp, Fp) {
        // Entity.OnOutputAttackOrHeal: BuffContainer.OnOutputAtkOrHeal, then the SpController.
        // Fan rows only (fan_only.rs): native operator lists keep their frames.
        if kind == 2 && self.fan_rows_present && self.graph_ev_mask & crate::nodes::ev_bit(crate::nodes::Ev::OutputAtkOrHeal) != 0 {
            let saved = std::mem::replace(&mut self.fan_rows_only, true);
            self.run_owner_event(uid, crate::nodes::Ev::OutputAtkOrHeal, None);
            self.fan_rows_only = saved;
        }
        if kind != 1 && self.extra_skills.any {
            self.extra_sp_gain(uid, kind);
        }
        if kind == 1 {
            let sp = self.skill_state(uid).map_or(Fp::ZERO, |s| s.sp);
            return (sp, sp);
        }
        let Some(mut s) = self.skill_state(uid) else { return (Fp::ZERO, Fp::ZERO) };
        let pre = s.sp;
        let def = self.ops[s.def as usize].skill.as_ref().expect("skill def");
        if !self.support_sp_allowed(uid) || def.sp_type != kind || s.active.is_some() || self.world.abnormal[uid as usize] & crate::buff::ABN_STUNNED != 0 {
            return (pre, pre);
        }
        // `SpRecoveryAttribute`: per-second gain scales with SP_RECOVERY_PER_SEC.
        let amount = if kind == 1 { def.increment.mul(self.world.attrs[uid as usize].get(crate::attributes::Attr::SpRecoveryPerSec)).mul(self.dt) } else { def.increment };
        s.sp += amount;
        if s.sp >= def.sp_cost {
            if s.charges + 1 < def.max_charge {
                s.charges += 1;
                s.sp -= def.sp_cost;
            } else {
                s.sp = def.sp_cost;
            }
        }
        let post = s.sp;
        self.set_skill_state(uid, s);
        (pre, post)
    }

    /// Cast now (caller checked readiness). `trigger` is "auto" / "manual".
    /// CastSkill's gates before it pays anything (SP, cost, prepare side
    /// effects): the skill can be cast now. A manual order waits on these
    /// (skill_manual_orders) instead of being consumed by a refused cast.
    pub(crate) fn cast_gates_ready(&mut self, uid: Uid, trigger: &'static str) -> bool {
        if self.world.abnormal[uid as usize] & crate::buff::ABN_SKILL_NOT_ACTIVATABLE != 0 {return false;}
        let Some(s) = self.skill_state(uid) else { return false };
        if !self.skill_limit_ready(uid) { return false; }
        if self.skill_specs[s.def as usize].is_none() { return false; }
        // [STUB SelectorTrigger] Its target threshold is an AUTO condition;
        // manual casts retain CastSkill's authored allow-no-target contract.
        if trigger=="auto"{
            if let Some(cast)=self.ops[s.def as usize].skill.as_ref().and_then(|s|s.prefab.as_ref()).and_then(|p|p.cast.clone()).filter(|c|c.min_targets>0){
                let Some(selector)=cast.selector.as_ref()else{return false;};
                match self.find_selector_targets_rng(uid,uid,selector,&[]){Ok(v) if v.len()>=cast.min_targets=>{},Ok(_)=>return false,Err(e)=>{self.refuse(crate::backend::Mech::SkillCastOther,e);return false;}}
            }
        }
        // CastSkill.DoCast checks the selector before ReduceSp.
        if !self.remaining_ready(uid){return false;}
        if !self.around_target_ready(uid) || !self.other_lz_ready(uid) || !self.ak_move_ready(uid) || !self.social_ready(uid) || !self.ak_tokens_ready(uid) { return false; }
        if !self.ability_group_ready(uid) || !self.prefab_target_ready(uid) || !self.target_skill_ready(uid) || !self.group_skill_ready(uid) || !self.healing_skill_ready(uid) || !self.multi_target_ready(uid) || !self.instant_damage_ready(uid) || !self.area_support_ready(uid) || !self.talent_probability_cost_ready(uid) { return false; }
        if !self.crowd_special_ready(uid)||!self.replacement_remaining_ready(uid)||!self.next_attack_extra_ready(uid){return false;}
        true
    }

    fn unhosted_predefined_skill(&self,uid:Uid)->Option<String>{
        let t=&self.ops[self.world.op.get(uid as usize)?.as_ref()?.template as usize];
        if !t.predefined{return None;}
        let s=t.skill.as_ref()?;
        if let crate::skill::Family::Unsupported(label)=&s.family {Some(format!("{}:{} ({})",t.char_id,s.skill_id,s.refusal.as_deref().unwrap_or(label)))}else{None}
    }
    pub(crate) fn cast_skill(&mut self, uid: Uid, trigger: &'static str) -> bool {
        if let Some(why)=self.unhosted_predefined_skill(uid){self.refuse(crate::backend::Mech::SkillCastOther,why);return false;}
        if self.skill_state(uid).and_then(|s|self.ops[s.def as usize].skill.as_ref()).and_then(|s|s.prefab.as_ref())
            .and_then(|p|p.predefined_summon.as_ref()).is_some_and(|p|p.passive.is_some()) {
            return self.cast_skill_without_check(uid,trigger);
        }
        if !self.cast_gates_ready(uid, trigger) { return false; }
        self.cast_skill_without_check(uid,trigger)
    }
    /// [STUB TriggerSkill._checkBeforeTrigger] Execute the actual selected skill.
    pub(crate) fn cast_skill_without_check(&mut self,uid:Uid,trigger:&'static str)->bool {
        if let Some(why)=self.unhosted_predefined_skill(uid){self.refuse(crate::backend::Mech::SkillCastOther,why);return false;}
        if self.skill_state(uid).and_then(|s|self.ops[s.def as usize].skill.as_ref()).and_then(|s|s.prefab.as_ref())
            .and_then(|p|p.predefined_summon.as_ref()).is_some_and(|p|p.passive.is_some()) {
            return match self.appear_passive_use(uid){Ok(v)=>v,Err(why)=>{self.refuse(crate::backend::Mech::SkillCastOther,why);false}};
        }
        if self.basic_skill_chants.contains_key(&uid){return false;}
        let plan=self.skill_state(uid).and_then(|s|self.ops[s.def as usize].skill.as_ref()).and_then(|d|d.prefab.clone());
        if let Some(p)=plan.as_ref().filter(|p|p.switch_state&&p.begin_anim){
            let u=uid as usize;
            let dir=self.world.op[u].as_ref().map(|o|o.range_dir);
            let down=dir==Some(crate::snapshot::Direction::Down);
            let up=dir==Some(crate::snapshot::Direction::Up);
            let key=if down&&!p.begin_key_down.is_empty(){&p.begin_key_down}else{&p.begin_key};
            let t=self.world.op[u].as_ref().expect("skill owner").template as usize;
            match crate::skill_begin::chant(&self.ops[t].char_id,key,up){
                Ok(Some(time))=>{
                    // OnBeforeSkillStart995580 runs the begin coroutine before
                    // _StartSkillad2610 calls BasicSkill.Cast and spends SP.
                    self.world.op_state[u]=crate::systems::combat::OP_SKILL;
                    if let Some(mut cast)=self.world.op_cast[u].take(){self.finish_replacement_cast(uid,&mut cast,1);}
                    // P3 (11-19): a player command starts the begin coroutine
                    // in PlayerOperationQueue.Drain, before CoroutineSimulator
                    // .SimulateTick (BattleController.OnTick), and StartCoroutine
                    //  runs its first MoveNext at once: the command
                    // frame already counts one frame of the wait (the sim's
                    // Units phase, which steps op_skill_cast, ran before this
                    // PlayerInput phase). B1 s1 saga S3 (Skill_3_Begin
                    // 0.1333 s = 4 frames): command 639, skill_start 642; the
                    // auto path keeps waiting from the next frame.
                    let time=if trigger=="manual"{crate::systems::scheduler::fixed_wait_after_tick(time,self.dt)}else{time};
                    self.world.op_skill_cast[u]=Some((0,self.frame,time));
                    self.basic_skill_chants.insert(uid,trigger);
                    return true;
                }
                Ok(None)=>{},
                Err(why)=>{self.refuse(crate::backend::Mech::OperatorSkillState,why);return false;}
            }
        }
        self.cast_skill_body(uid,trigger)
    }

    pub(crate) fn finish_basic_skill_chant(&mut self,uid:Uid){
        let Some(trigger)=self.basic_skill_chants.remove(&uid)else{return;};
        self.world.op_skill_cast[uid as usize]=None;
        if self.skill_ready(uid)&&self.cast_gates_ready(uid,trigger){
            self.cast_skill_body(uid,trigger);
        }else if self.world.op_state[uid as usize]==crate::systems::combat::OP_SKILL{
            self.world.op_state[uid as usize]=crate::systems::combat::OP_IDLE;
        }
    }

    fn cast_skill_body(&mut self,uid:Uid,trigger:&'static str)->bool {
        if let Some(why)=self.unhosted_predefined_skill(uid){self.refuse(crate::backend::Mech::SkillCastOther,why);return false;}
        let Some(mut s) = self.skill_state(uid) else { return false };
        let Some(spec) = self.skill_specs[s.def as usize] else { return false };
        self.small_a_prepare_skill(uid);
        self.prepare_healing_skill(uid);
        self.prepare_literal_crowd(uid);
        self.prepare_tv_core(uid);
        self.prepare_instant_damage(uid);
        let wz_all_sp=self.prepare_active_wz(uid);
        let modes_all_sp=self.other_modes_prepare_sp(uid);
        let replacement_charged=self.prepare_replacement_remaining(uid);
        let next_extra_charged=self.prepare_next_attack_extra(uid);
        if !self.pay_predefined_skill_cost(uid) { return false; }
        let charge_all_sp=match self.equipment_charge_prepare(uid){Ok(all)=>all,Err(())=>return false};
        // [STUB BasicSkill] Count an accepted use once. A global limit is
        // owned by the card/template, so withdrawing cannot reset it.
        if let Some((_, global)) = self.ops[s.def as usize].skill.as_ref().and_then(|s|s.prefab.as_ref()).and_then(|p|p.trigger_limit) {
            *self.skill_trigger_counts.entry((s.def as usize, (!global).then_some(uid))).or_default() += 1;
        }
        let sp_pre = s.sp;
        if let Some(cost)=self.remaining_mode_sp_cost(uid).or_else(||self.crowd_special_sp_cost(uid)){
            s.sp=(s.sp-cost).max(Fp::ZERO);
        } else if self.crowd_charged.contains(&uid) || wz_all_sp || modes_all_sp || replacement_charged || next_extra_charged || charge_all_sp {
            s.charges=0;s.sp=Fp::ZERO;
        } else if self.healing_spends_all_sp(uid) || self.instant_damage_spends_all_sp(uid) || self.prepare_ammo(uid) || self.prepare_multi_target(uid) {
            s.charges = 0;
            s.sp = Fp::ZERO;
        } else if s.charges > 0 {
            s.charges -= 1;
        } else {
            s.sp = Fp::ZERO;
        }
        self.set_skill_state(uid, s);
        self.basic_skill_cast_succeeded(uid);
        let (sp_post, charges) = (s.sp, s.charges);
        let def = self.ops[s.def as usize].skill.as_ref().expect("skill def");
        let (skill_id, family, duration) = (def.skill_id.clone(), def.family.label(), def.duration);
        let duration=self.active_wz_cast_duration(uid,duration);
        let duration=self.equipment_charge_duration(uid,duration);
        let me = self.world.uref(uid);
        // cast_ticks 0: the engine holds no cast animation 假设：; no
        // operator skill animation key is read yet.
        self.emit(Kind::SkillStart, Some(me), None, || Payload::Skill { skill_id, family, trigger, sp_pre, sp_post, charges, duration, anim: None, cast_ticks: 0 });
        // C20 (`1`, with 2): a `_switchToState`
        // skill casts from SKILL 4 (CastSkill.UseSkill ->
        // Character.SwitchToSkillState; SkillState.OnEnter
        //  -> _DoStartSkill -> BasicSkill.Cast). The
        // state switch interrupts a running attack cast (AttackState.OnExit);
        // the spell (the skill buff and the ActiveBuffAbility buffs) runs one
        // frame later (systems/combat.rs `op_skill_step`).
        let plan = self.ops[s.def as usize].skill.as_ref().and_then(|d| d.prefab.clone());
        if let Some(wait) = plan.as_ref().and_then(|p| p.other_ak.as_ref())
            .and_then(|p| p.special.as_ref()).and_then(|p| p.early_finish)
        {
            self.arm_channel_finish(uid, wait);
        }
        if plan.as_ref().is_some_and(|p| p.attach_before_skill_start) {
            return self.cast_duration_attachment(uid, spec);
        }
        if let Some(attack_cast) = plan.as_ref().and_then(|p| p.operator_attack_cast.clone()) {
            return match self.start_operator_attack_cast(uid, attack_cast) {
                Ok(()) => true,
                Err(why) => {
                    self.refuse(crate::backend::Mech::OperatorSkillState, why);
                    false
                }
            };
        }
        if plan.as_ref().is_some_and(|p|p.group_cast.is_some()) {
            return self.start_group_skill(uid,spec);
        }
        if plan.as_ref().is_some_and(|p|p.target_cast.is_some()) {
            return self.start_target_skill(uid, spec);
        }
        // T09a: the token target-cast ability waits its `_preDelay` (the
        // AbilityStandard._DoCast coroutine) before the spell; the same
        // op_skill_cast stages do the wait, then `skill_spell` runs the cast.
        if let Some(c) = plan.as_ref().and_then(|p| p.cast.as_ref()) {
            if c.pre_delay > Fp::ZERO {
                let u = uid as usize;
                self.world.op_state[u] = crate::systems::combat::OP_SKILL;
                self.world.op_skill_cast[u] = Some((0, self.frame, c.pre_delay));
                return true;
            }
            self.skill_spell(uid, spec);
            return true;
        }
        if let Some(p) = plan.as_ref().filter(|p| p.switch_state) {
            {
                // OnBeforeSkillStart995580 has completed the begin animation
                // before _StartSkillad2610 enters this actual Cast call.
                let u=uid as usize;
                let chant:Result<Option<Fp>,String>=Ok(None);
                let why = chant.as_ref().err().cloned();
                if let Some(why) = why {
                    let def = self.ops[s.def as usize].skill.as_ref().expect("skill def");
                    let d = format!("{}: {why}", def.skill_id);
                    self.refuse(crate::backend::Mech::OperatorSkillState, d);
                    return false;
                } else {
                    self.world.op_state[u] = crate::systems::combat::OP_SKILL;
                    self.world.op_cast[u] = None;
                    self.world.op_skill_cast[u] = Some(match chant.clone().ok().flatten() {
                        Some(t) => (0, self.frame, t),
                        None => (1, self.frame, Fp::ZERO),
                    });
                    match self.start_active_buff_fixed_yields(uid,spec){
                        Ok(_)=>return true,
                        Err(why)=>{self.refuse(crate::backend::Mech::OperatorSkillState,why);return false;}
                    }
                }
            }
        }
        if let Some(p) = plan.as_ref().filter(|p| !p.wrapped_indices.is_empty()) {
            // T11b: CastSkill casts the wrapper ability; AbilityStandard._DoCast
            // emits ON_CAST_START 2 on that frame (AbilityStandard.OnEvent
            //  -> BuffToOwnerDuringAbility.OnEvent ), then
            // EasyToStartAbility waits `_preDelay` (get_preDelay )
            // before OnSpellStart (the attach and ON_SPELL_ON 4). The same
            // op_skill_cast stages hold the wait.
            self.skill_ability_event(uid, 2);
            if p.wrapper_pre_delay > Fp::ZERO {
                let u = uid as usize;
                self.world.op_state[u] = crate::systems::combat::OP_SKILL;
                self.world.op_skill_cast[u] = Some((0, self.frame, p.wrapper_pre_delay));
                return true;
            }
            self.skill_spell(uid, spec);
            return true;
        }
        self.begin_skill_spell(uid,spec)
    }

    /// AttachOrDetachSkill.DoCast  attaches its ability before
    /// OnSkillStart and then invokes the finish delegate without a cast wait.
    fn cast_duration_attachment(&mut self, uid: Uid, spec: u32) -> bool {
        let u = uid as usize;
        let Some(skill) = self.skill_state(uid) else { return false };
        let epoch = self.node_refusal_epoch;
        self.skill_spell_payload(uid, spec, skill);
        let active = self.skill_state(uid).and_then(|skill| skill.active);
        let succeeded = active.is_some() && self.world.alive[u] && self.node_refusal_epoch == epoch;
        if succeeded {
            self.character_skill_start_callbacks(uid);
        } else if let Some(buff) = active {
            if !self.buffs.insts[buff as usize].finished {
                self.remove_buff(buff, "skill_attach_failed");
            }
        }
        // SkillState finish delegate: OnAfterSkill and immediate IDLE
        // for the supported zero-escape case. The attached Buffs stay active.
        if self.world.alive[u] && self.world.op_state[u] == crate::systems::combat::OP_SKILL {
            self.world.op_state[u] = crate::systems::combat::OP_IDLE;
        }
        if succeeded {
            self.phoenix54_skill_replay(uid);
        }
        succeeded
    }

    /// The skill's spell: the skill buff `skill:<id>` and the prefab
    /// ActiveBuffAbility buffs (`ActiveBuffAbility.DoOnSpellStart`
    /// ). 假设： the `skill:<id>` duration starts here too.
    // [STUB PassiveBuffAbility] An instant skill has a spell window even
    // without a duration Buff; finish its once-per-cast kill receipt on return.
    pub(crate) fn skill_spell(&mut self,uid:Uid,spec:u32){
        self.skill_spell_body(uid,spec);
        self.phoenix54_skill_replay(uid);
        if self.skill_state(uid).is_some_and(|s|s.active.is_none())&&self.world.op_skill_cast[uid as usize].is_none_or(|(stage,_,_)|stage>=2){self.small_b_finish(uid,"instant_complete");self.equipment_attack_skill_finish(uid);self.passive_talent_instant_finished(uid);}
    }
    fn skill_spell_body(&mut self, uid: Uid, spec: u32) {
        let Some(s) = self.skill_state(uid) else { return };
        self.character_skill_start_callbacks(uid);
        self.skill_spell_payload(uid,spec,s);
    }

    pub(crate) fn character_skill_start_callbacks(&mut self,uid:Uid){
        self.env_skill_event(uid,true);
        self.small_b_start(uid);
        self.passive_talent_start(uid);
        self.aura_skill_started(uid);
        self.misc_talent_start(uid);
        self.small_c_skill_start(uid);
        self.small_a_skill_started(uid);
        self.global_talent_skill(uid);
        self.equipment_mode_skill_start(uid);
        self.equipment_attack_skill_start(uid);
        self.equipment_talent_skill_started(uid);
        self.lz_attacks_skill_started(uid);
    }

    fn skill_spell_payload(&mut self,uid:Uid,spec:u32,s:SkillState){
        // [STUB AbilitySequenceGroup] The charge owner executes the cost,
        // opener and following active mode together, before partial hosts.
        if self.ops[s.def as usize].equipment_charge_plan.is_some() && self.cast_talent_probability_cost(uid) {return;}
        if self.cast_relic_toolgun(uid){return;}
        if self.cast_replacement_remaining(uid) {return;}
        if self.cast_next_attack_extra(uid) {return;}
        if self.cast_next_attack_range(uid) {return;}
        if self.cast_ranged_extra(uid,spec) {return;}
        if self.cast_around_target(uid,spec) { return; }
        if self.cast_other_lz_tokens(uid,spec) { return; }
        if self.cast_lz_attacks(uid,spec) { return; }
        if self.cast_other_lz(uid,spec) { return; }
        if self.cast_remaining_mode(uid,spec){return;}
        if self.cast_dependency(uid,spec){return;}
        if self.cast_remaining(uid,spec){return;}
        if self.cast_other_ak(uid,spec) { return; }
        if self.cast_ability_group(uid,spec) {return;}
        if self.cast_prefab_target(uid,spec) { return; }
        if self.cast_active_buff_text(uid,spec) { return; }
        if self.cast_area_defense(uid,spec) { return; }
        if self.cast_area_lifetime(uid,spec) { return; }
        if self.cast_area_support(uid) { return; }
        if self.cast_area_funnel(uid, spec) { return; }
        if self.cast_area_mode(uid, spec) { return; }
        if self.cast_multi_target(uid) { return; }
        if self.cast_healing_skill(uid, spec) { return; }
        if self.cast_talent_probability_cost(uid) { return; }
        if self.cast_instant_damage(uid) { return; }
        if self.cast_literal_crowd(uid,spec) || self.cast_crowd_displacement(uid,spec)
            || self.cast_crowd_summons(uid,spec) || self.cast_crowd_special(uid,spec) {return;}
        // T09a: a predefined token's target-cast skill has no skill buff and
        // no owner buffs: CastSkill.DoCast -> the ability's
        // CastToTarget/CastDirectly -> AbilityStandard.OnCastOnTarget
        //  adds `_activeBuffs` to the selected targets instead.
        let cast = self.ops[s.def as usize].skill.as_ref().and_then(|d| d.prefab.as_ref()).and_then(|p| p.cast.clone());
        if let Some(cast) = cast {
            self.token_cast(uid, &cast);
            return;
        }
        let b = self.add_buff(spec, uid, Some(uid));
        if let Some(mut s) = self.skill_state(uid) {
            s.active = b;
            self.set_skill_state(uid, s);
            self.skill_active_since.insert(uid, self.frame);
        }
        // ReplacementSkill.ApplyModification L80-94 registers only
        // on actual successful use. 假设： M1 logical binding;
        // never substitute every buff with Effect::NextAttack as a provider.
        if let Some(binding)=b {
            if matches!(self.ops[s.def as usize].skill.as_ref().map(|d|&d.family),Some(Family::NextAttack(_))) {
                match self.world.character_replacement[uid as usize].read() {
                    Ok(None)=>{},
                    Ok(Some(_))=>{self.refuse(crate::backend::Mech::OperatorHitTiming,"replacement of an installed provider lifecycle Host pending".into());return;},
                    Err(why)=>{self.refuse(crate::backend::Mech::OperatorHitTiming,why);return;},
                }
                self.world.character_replacement[uid as usize].publish(Some(crate::ability_context::Reference::Buff{instance:binding}));
            }
        }
        self.activate_wrapped_skill(uid);
        // T11b: ActiveAbilityWrapper.OnSpellStart L66-74 -- after
        // `Ability.Attach` of every `_wrappedAbilities` entry, the life time
        // and `UpdateCooldown(true)`, it emits AbilityStandard.Event 4
        // (`Torappu_Battle_AbilityStandard__OnEvent(param_1,4,0,0)` L74), which
        // AbilityStandard.OnEvent delivers to the ability's
        // behaviours (the BuffToOwnerDuringAbility ON_SPELL_ON buffs).
        self.skill_ability_event(uid, 4);
        self.start_ammo(uid);
        // C12-O ActiveBuffAbility.DoOnSpellStart: the prefab buffs on the
        // owner (source owner), kept for StopAffect.
        let t = self.world.op[uid as usize].as_ref().expect("op").template as usize;
        self.attach_skill_buffs(uid);
        if self.ops[s.def as usize].skill_range.is_some() {
            self.rebuild_range(uid);
        }
        self.ammo_after_range_change(uid);
    }

    /// T11b: dispatch an `AbilityStandard.Event` of the owner's wrapped-skill
    /// ability to its `BuffToOwnerDuringAbility` behaviours.
    ///
    /// AbilityStandard.OnEvent L77-106 walks the ability's
    /// `m_behaviours` (+0x100); +0x1e0 -> slot10 -> Behaviour.OnEvent
    /// (virtual-dispatch, override ), calling every
    /// `Behaviour.OnEvent(ev)`; BuffToOwnerDuringAbility.OnEvent:
    /// L40-46 (m_buffAdded false and `_startEvent` == ev) `_AddBuffs` then
    /// m_buffAdded = true; L48-51 (`_endEvent` == ev) `_ClearBuffs`,
    /// m_buffAdded = false; L57-60 with m_buffAdded still true, `ev == 3` and
    /// `_forceFinishBuffOnCastEnd`, or `ev == 1` (ON_DETACHED): `_ClearBuffs`.
    /// `_AddBuffs` adds `_buffs` to the owner with source owner and
    /// the ability's blackboard; `_ClearBuffs` calls
    /// `Entity.RemoveBuffs(owner, m_buffUid)`, i.e. exactly the uids it added.
    pub(crate) fn skill_ability_event(&mut self, uid: Uid, ev: u8) {
        {}
        let Some(t) = self.world.op[uid as usize].as_ref().map(|o| o.template as usize) else { return };
        let Some(plan) = self.ops[t].skill.as_ref().and_then(|s| s.prefab.as_ref()) else { return };
        if plan.during.is_empty() { return; }
        let during = plan.during.clone();
        let specs = self.skill_during_specs.get(t).cloned().unwrap_or_default();
        for (b, d) in during.iter().enumerate() {
            {
                // Base Behaviour.OnEvent: archived ARM64 L19,
                // L27-30 (255e1b4 -> 255e1d4..255e1e0) returns in the
                // ordinary/no-hotfix contract; no substitute base effect.
                let key = (uid, b);
                if !self.during_added.contains(&key) {
                    if d.start != ev { continue; } //  L40-44: bVar1=false.
                    // _AddBuffs L52-63 first clears stale held UIDs.
                    // AddBuffsToIdList only appends non-null results;
                    // OnEvent still sets m_buffAdded when the list stays empty.
                    self.skill_during_clear(uid, b);
                    for spec in specs.get(b).cloned().unwrap_or_default() {
                        if let Some(x) = self.add_buff(spec, uid, Some(uid)) {
                            self.during_held.entry(uid).or_default().push((b, x));
                        }
                    }
                    self.during_added.insert(key); //  L45-46, after _AddBuffs.
                }
                // Same invocation continues into end, then forced clear.
                //  L49-60: clearing UIDs precedes clearing +0x40.
                if d.end == ev || ((d.clear_on_cast_end && ev == 3) || ev == 1) {
                    self.skill_during_clear(uid, b);
                    self.during_added.remove(&key);
                }
                continue;
            }

        }
    }

    /// `BuffToOwnerDuringAbility._ClearBuffs`: remove exactly the
    /// buff uids this behaviour added (its `m_buffUid` list).
    fn skill_during_clear(&mut self, uid: Uid, behaviour: usize) {
        {
            //  L52-55: Entity.RemoveBuffs runs before List.Clear.
            // It does not mutate m_buffAdded; the OnEvent caller owns that.
            let mine: Vec<_> = self.during_held.get(&uid).into_iter().flatten()
                .filter(|(i, _)| *i == behaviour).map(|(_, b)| *b).collect();
            for b in mine {
                if !self.buffs.insts[b as usize].finished {
                    self.remove_buff(b, "during_ability_end");
                }
            }
            if let Some(held) = self.during_held.get_mut(&uid) {
                held.retain(|(i, _)| *i != behaviour);
                if held.is_empty() { self.during_held.remove(&uid); }
            }
            return;
        }

    }

    /// Shared owner Buff lifetime for ordinary and literal target-cast skills.
    pub(crate) fn attach_skill_buffs(&mut self,uid:Uid){
        let t=self.world.op[uid as usize].as_ref().expect("operator skill Buff owner").template as usize;
        let count=self.ops[t].skill.as_ref().and_then(|d|d.prefab.as_ref()).map_or(0,|p|p.skill_start.len());
        for spec in self.skill_buff_specs[t].iter().skip(count).copied().collect::<Vec<_>>(){
            if let Some(buff)=self.add_buff(spec,uid,Some(uid)){
                self.world.op[uid as usize].as_mut().expect("operator").skill_buffs.push(buff);
            }
        }
    }

    /// T09a: apply a token target-cast skill's `_activeBuffs` to the
    /// AdvancedSelector targets (owner as the selector centre and buff
    /// source). AbilityStandard.OnCastOnTarget: each target gets
    /// every BuffData of the ability, source = owner, blackboard = the
    /// ability's (the skill level blackboard, bound at compile time).
    fn token_cast(&mut self, uid: Uid, cast: &crate::opskill::TokenCast) {
        self.skill_ability_event(uid,2);
        if let Some(a) = &cast.attack {
            self.token_shoot(uid, a);
            return;
        }
        let Some(selector) = cast.selector.as_ref() else { return };
        let t = match self.world.op[uid as usize].as_ref() { Some(o) => o.template as usize, None => return };
        let specs = self.skill_buff_specs.get(t).cloned().unwrap_or_default();
        // T10a: AutoLoadBoxRange loads the range the skill is cast with: the
        // active duration skill's `rangeId` (C6 AutoLoadBoxRange, the same
        // rule rebuild_range applies when a skill buff is active). A token
        // cast holds no skill buff, so the skill's grid is put in place for
        // the target selection and the deploy range restored after it.
        let skill_range = self.ops[t].skill_range.clone();
        if let Some(grid) = skill_range.clone() {
            self.set_range_grid(uid, &grid);
        }
        let targets = match self.find_selector_targets_rng(uid, uid, selector, &[]) {
            Ok(v) => v,
            Err(e) => {
                self.rebuild_range(uid);
                self.refuse(crate::backend::Mech::SkillCastOther, format!("token cast selector: {e}"));
                return;
            }
        };
        for tgt in targets {
            for spec in &specs {
                self.add_buff(*spec, tgt, Some(uid));
            }
            //  -> DoApplyActionsOnTarget: the ability's
            // action nodes (the AbstractBasicAttack damage node) run on the
            // target after its `_activeBuffs` (T10a melee cast).
            if let Some(m) = &cast.melee {
                let atk = self.world.stats[uid as usize].atk.mul(m.atk_scale);
                self.deal_damage(uid, tgt, atk, m.dtype, Fp::ZERO, Fp::ZERO);
            }
        }
        if skill_range.is_some() {
            self.rebuild_range(uid);
        }
        for spec in self.skill_after_specs.get(t).cloned().unwrap_or_default(){self.add_buff(spec,uid,Some(uid));}
        // ActionToOwner / _RunActions: the ON_CAST_END
        // actions with source = target = the ability owner.
        if !cast.on_cast_end.is_empty() {
            let cx = crate::systems::nodes::Ctx { sp_modifier:false, buff: None, source: Some(uid), target: Some(uid), main_target: None, kill_target_hosted: false, modifier: None, projectile: None, modk: None, packet_base: None, tile: None, ignore_for_sp: false };
            self.run_list(&cx, &cast.on_cast_end);
        }
        self.skill_ability_event(uid,3);
    }

    /// T09a: RangedAttack with `_selectTargetSource` 2 / no selector --
    /// launch one straight projectile along the caster's facing. The damage
    /// attack is cached at the launch (ApplyDamage.PreprocessForProjectile
    /// ).
    fn token_shoot(&mut self, uid: Uid, a: &crate::opskill::TokenAttack) {
        let Some(op) = self.world.op[uid as usize].as_ref() else { return };
        let dir = match op.range_dir {
            crate::snapshot::Direction::Up => (Fp::ZERO, Fp::ONE),
            crate::snapshot::Direction::Down => (Fp::ZERO, -Fp::ONE),
            crate::snapshot::Direction::Left => (-Fp::ONE, Fp::ZERO),
            crate::snapshot::Direction::Right => (Fp::ONE, Fp::ZERO),
        };
        let start = self.world.pos[uid as usize];
        let atk_scale = a.atk_scale;
        // FarthestPointMovement: the map edge in that direction. A level
        // diagonal is a safe finite bound; a hit before it ends the flight.
        let remaining = Fp::from_data(self.level.width as f64 + self.level.height as f64);
        self.spawn_line_projectile(crate::systems::projectile::LineProjectile {
            id: 0,
            key: a.projectile.clone(),
            source: uid,
            pos: start,
            dir,
            speed: a.speed,
            radius: a.radius,
            remaining,
            // ApplyDamage.CreateDamageModifier reads the source's
            // atk at the hit; PreprocessForProjectile only fills
            // the cache that ApplyCacheAtkDamageFromProjectile
            // consumes.
            atk: {
                crate::systems::projectile::PacketAtk::Live { scale: atk_scale }
            },
            dtype: a.dtype,
            side: a.side,
            category: a.category,
            motion: a.motion,
        });
    }

    /// C20: the skill spec of `uid`'s skill (for the delayed spell).
    pub(crate) fn skill_spec_of(&self, uid: Uid) -> Option<u32> {
        let s = self.skill_state(uid)?;
        self.skill_specs[s.def as usize]
    }

    /// Auto-trigger check (each operator update after SP changes).
    pub(crate) fn skill_auto(&mut self, uid: Uid) {
        // [STUB ReplacementSkill] This effect spends SP at ordinary attack start.
        if self.next_attack_range_plan(uid).is_some() { return; }
        let Some(s) = self.skill_state(uid) else { return };
        if self.world.op_skill_cast[uid as usize].is_some() {
            return;
        }
        let def = self.ops[s.def as usize].skill.as_ref().expect("skill def");
        if (def.skill_type != SkillType::Auto && !self.instant_special_auto(uid) && !self.dynamic_auto_skill(uid)) || !def.family.supported() || !self.skill_ready(uid) {
            return;
        }
        match def.family {
            Family::NextAttack(_) => {
                // Native 11d9f requires a real trigger for tick-driven AUTO;
                // the supported no-trigger replacement starts in OnBeforeAttack.
                {}
            }
            Family::Prefab { .. } => {
                // C20 (`4`): ActiveBuffAbility.
                // get_allowNoTarget is always true.
                {
                    self.cast_skill(uid, "auto");
                }
            }
            Family::Unsupported(_) => {}
        }
    }

    /// Manual skill orders (PlayerInput phase).
    pub(crate) fn skill_manual_orders(&mut self) {
        if self.skill_orders.is_empty() {
            return;
        }
        let mut i = 0;
        while i < self.skill_orders.len() {
            if self.skill_orders[i].tick > self.frame {
                i += 1;
                continue;
            }
            // A due order waits here every frame until it can run: lend its
            // id to this evaluation instead of cloning it (no other code
            // reads the queue), and put it back when the order stays.
            let char_id = std::mem::take(&mut self.skill_orders[i].char_id);
            if self.skill_manual_order(i, &char_id) {
                continue;
            }
            self.skill_orders[i].char_id = char_id;
            i += 1;
        }
    }

    /// One due order of `skill_manual_orders`; true when it was removed.
    fn skill_manual_order(&mut self, i: usize, char_id: &str) -> bool {
        let target_uid=self.skill_order_target(i,char_id);
        if self.crowd_summon_manual_skill_target(char_id,target_uid){self.pop_skill_order(i,char_id);return true;}
        let uid = self.live_ops.iter().copied().find(|&u| {
            let t = self.world.op[u as usize].as_ref().expect("op").template as usize;
            self.ops[t].char_id == char_id && target_uid.is_none_or(|wanted|wanted==u)
        });
        // CastSkillWithSuspendable.UseSkill: an order while
        // the skill affects discards it (R4 discard_skill).
        if let Some(u) = uid {
            if let Some(done)=self.remaining_retrigger(u){if done{self.pop_skill_order(i,char_id);}return done;}
            if let Some(done)=self.other_modes_retrigger(u){if done{self.pop_skill_order(i,char_id);}return done;}
            if let Some(done)=self.ak_move_retrigger(u){if done{self.pop_skill_order(i,char_id);}return done;}
            if let Some(done) = self.talent_probability_cost_retrigger(u) {
                if done { self.pop_skill_order(i,char_id); }
                return done;
            }
            if self.close_ammo(u)||self.close_literal_crowd(u)||self.close_crowd_special(u){self.pop_skill_order(i,char_id);return true;}
            let affecting_discardable = self.skill_state(u).is_some_and(|s| {
                s.active.is_some() && self.ops[s.def as usize].skill.as_ref().and_then(|d| d.prefab.as_ref()).is_some_and(|p| p.discard.is_some())
            });
            if affecting_discardable {
                let o = self.pop_skill_order(i,char_id);
                // An activation queued before an automatic cast is already
                // fulfilled by that cast; it must not close the new skill.
                // Other stale orders still refuse rather than becoming discards.
                let since = self.skill_active_since.get(&u).copied().unwrap_or(0);
                if since > o.tick {
                    if !self.dynamic_auto_skill(u) {
                        self.refuse(crate::backend::Mech::SkillCastOther, format!("{}: discard order (tick {}) came due before this cast started (frame {since}); not run", char_id, o.tick));
                    }
                } else {
                    if !self.discard_skill(u) {
                        self.session_input.skill_reasons.insert(u, "skill_not_discardable".into());
                    }
                }
                return true;
            }
        }
        // Devices (device_work.rs): their skill is the device rule's.
        if let Some(u) = uid {
            match self.device_skill_order(u) {
                Some(Ok(())) => { self.pop_skill_order(i, char_id); return true; }
                Some(Err(why)) => { self.session_input.skill_reasons.insert(u, why.into()); return false; }
                None => {}
            }
        }
        let castable = uid.map(|u| {
            let result = self.manual_skill_check(u);
            if let Err(reason) = result { self.session_input.skill_reasons.insert(u, reason.into()); }
            result.is_ok()
        });
        if castable == Some(true) {
            self.pop_skill_order(i,char_id);
            self.cast_skill(uid.unwrap(), "manual");
            return true;
        }
        false
    }

    pub(crate) fn skill_order_target(&self,i:usize,char_id:&str)->Option<Uid>{
        let tick=self.skill_orders[i].tick;
        let rank=self.skill_orders[..i].iter().filter(|o|o.tick==tick&&o.char_id==char_id).count();
        self.session_input.targets.get(&("skillScript".into(),tick,char_id.into())).and_then(|v|v.get(rank)).copied().flatten()
    }
    pub(crate) fn pop_skill_order(&mut self,i:usize,char_id:&str)->crate::snapshot::SkillOrder{
        let tick=self.skill_orders[i].tick;
        let rank=self.skill_orders[..i].iter().filter(|o|o.tick==tick&&o.char_id==char_id).count();
        if let Some(v)=self.session_input.targets.get_mut(&("skillScript".into(),tick,char_id.into())){if rank<v.len(){v.remove(rank);}}
        self.skill_orders.remove(i)
    }

    /// Ordinary manual-cast gates, also used to explain live-input rejections.
    fn manual_skill_check(&mut self, u: Uid) -> Result<(), &'static str> {
        let supported = self.skill_state(u).map(|s| {
            let d = self.ops[s.def as usize].skill.as_ref().expect("def");
            d.skill_type == SkillType::Manual && d.family.supported()
        }).unwrap_or(false);
        if !supported { return Err("skill_not_manual_or_unsupported"); }
        if !self.skill_ready(u) { return Err("skill_not_ready"); }
        if self.world.op_skill_cast[u as usize].is_some() { return Err("skill_cast_in_progress"); }
        if self.skill_locked(u) { return Err("skill_locked"); }
        if !(self.world.abnormal[u as usize] & crate::buff::ABN_STUNNED == 0 || self.active_lp_special_can_cast_abnormal(u) || self.next_attack_extra_can_cleanse(u)) {return Err("unit_stunned");}
        if !self.target_skill_ready(u) { return Err("skill_target_not_ready"); }
        if !self.healing_skill_ready(u) { return Err("healing_skill_not_ready"); }
        if !self.cast_gates_ready(u, "manual") { return Err("skill_cast_gates_not_ready"); }
        Ok(())
    }

    /// PC CastSkillWithSuspendable.IsDiscardable 9ac850 returns false for
    /// an abnormal owner; UseSkill 9aca90 must not run its affecting branch
    /// unless this gate succeeds. A failed input is not a missing mechanism.
    /// This uses the existing supported abnormal-state projection; prefab
    /// discardableInDoze and limited discard counts remain compile gates.
    pub(crate) fn discard_skill(&mut self, u: Uid) -> bool {
        use crate::buff::{ABN_FROZEN, ABN_LEVITATE, ABN_PALSY, ABN_STUNNED, ABN_SLEEP};
        if self.world.abnormal[u as usize] & (ABN_STUNNED | ABN_FROZEN | ABN_PALSY | ABN_LEVITATE | ABN_SLEEP) != 0 {
            return false;
        }
        let Some(s) = self.skill_state(u) else { return false };
        for spec in self.skill_discard_specs.get(s.def as usize).cloned().unwrap_or_default() {
            if self.world.alive[u as usize] {
                self.add_buff(spec, u, Some(u));
            }
        }
        if let Some(b) = self.skill_state(u).and_then(|s| s.active) {
            if !self.buffs.insts[b as usize].finished {
                self.remove_buff(b, "discard");
            }
            // StopAffect ends the cast now. A finished marker must not leave
            // literal attack/attribute clauses active until a later Buff tick.
            self.flush_finished_buff_native(b);
        }
        true
    }

    /// A buff finished: if it was an operator's active skill, end the skill.
    pub(crate) fn on_buff_finished(&mut self, buff: u32, why: &'static str) {
        let owner = self.buffs.insts[buff as usize].owner;
        // C8 node interpreter: ON_BUFF_FINISH 假设：
        //
        //.
        if self.buffs.specs[self.buffs.insts[buff as usize].spec as usize].graph.is_some() {
            self.run_buff_graph(buff, crate::nodes::Ev::BuffFinish);
        }
        if !self.derived_buffs.is_empty() {
            self.finish_derived(buff);
        }
        //  L58-80 -> L39-43: identity-checked unregister.
        // Reread after callbacks so finishing an old binding never clears a
        // newly registered provider. 假设： M1 binding lifecycle.
        let provider=match self.world.character_replacement[owner as usize].read(){
            Ok(p)=>p,Err(why)=>{self.refuse(crate::backend::Mech::OperatorHitTiming,why);return;}
        };
        if provider==Some(crate::ability_context::Reference::Buff{instance:buff}) {
            self.world.character_replacement[owner as usize].publish(None);
        }
        self.skill_buff_finished(buff,why);
    }

    pub(crate) fn skill_buff_finished(&mut self,buff:u32,why:&'static str){
        let owner=self.buffs.insts[buff as usize].owner;
        let Some(s) = self.skill_state(owner) else { return };
        if s.active != Some(buff) {
            return;
        }
        // ActiveBuff.StopAffect removes its own returned Buffs immediately.
        // BasicSkill's BuffDuringSkill has a different owner/lifetime and
        // remains until OnSkillEnd, which can wait for the cast coroutine.
        let held=self.world.op[owner as usize].as_mut().map(|o|std::mem::take(&mut o.skill_buffs)).unwrap_or_default();
        let swept=matches!(why,"owner_dead"|"fake_death");
        for x in held {
            if !swept&&!self.buffs.insts[x as usize].finished {self.remove_buff(x,"skill_stop_affect");}
        }
        // OnCastFinish995cb0 waits until the actual cast has finished.
        if self.world.alive[owner as usize] && why!="discard" {
            if let Some(p)=self.basic_skill_casts.get_mut(&owner) {
                p.finished_buff=Some((buff,why));return;
            }
        } else {self.basic_skill_casts.remove(&owner);}
        self.target_element_finish(owner,why);
        self.target_tokens_finish(owner,why);
        self.clear_group_skill(owner);
        self.finish_ability_group(owner,why=="time_up");
        self.finish_other_lz_tokens(owner,why);
        self.finish_lz_attacks(owner,why);
        self.finish_other_lz(owner,why);
        self.finish_around_target(owner);
        self.finish_remaining_mode(owner);
        self.finish_dependency(owner);
        self.finish_remaining(owner);
        self.finish_other_ak(owner,why);
        self.finish_ammo(owner);
        self.finish_literal_healing_skill(owner, why);
        self.finish_literal_crowd(owner,why);
        self.finish_crowd_displacement(owner,why);
        self.finish_crowd_summons(owner,why);
        self.finish_area_funnel(owner,why);
        self.finish_area_mode(owner);
        self.finish_active_buff_text(owner,why);
        self.finish_crowd_special(owner,why);
        self.finish_talent_probability_cost(owner,why);
        // T11b: the cast end. ActiveAbilityWrapper.OnCastEnd L36-58
        // runs EasyToStartAbility.OnCastEnd (which reaches
        // AbilityStandard.OnCastEnd -> AbilityStandard.Event 3) and only then
        // detaches every `_wrappedAbilities` entry (Ability.Detach L58).
        self.skill_ability_event(owner, 3);
        self.deactivate_wrapped_skill(owner);
        self.skill_subtalents_changed(owner,false);
        // End callbacks can legitimately change SP/charges. Preserve the
        // live state instead of overwriting it with the pre-callback copy.
        let Some(mut s2) = self.skill_state(owner) else { return; };
        s2.active = None;
        self.set_skill_state(owner, s2);
        // C12-O ActiveBuffAbility.StopAffect: Entity.RemoveBuffs(the list).
        // On death / fake death the owner's buff sweep (clear_buffs) ends
        // them in its own order 假设：, so they are left to it.
        let held = self.basic_skill_buffs.remove(&owner).unwrap_or_default();
        let swept = matches!(why, "owner_dead" | "fake_death");
        for x in held {
            if !swept && !self.buffs.insts[x as usize].finished {
                self.remove_buff(x, "skill_stop_affect");
            }
        }
        if self.ops[s.def as usize].skill_range.is_some() || self.active_buff_text_plan(owner).is_some() {
            self.rebuild_range(owner);
        }
        let def = self.ops[s.def as usize].skill.as_ref().expect("def");
        let skill_id = def.skill_id.clone();
        let reason = match why {
            "time_up" => "duration_end",
            other => other,
        };
        let me = self.world.uref(owner);
        self.emit(Kind::SkillEnd, Some(me), None, || Payload::SkillEnd { skill_id, reason });
        self.character_skill_end_callbacks(owner,why);
    }

    pub(crate) fn character_skill_end_callbacks(&mut self,owner:Uid,why:&'static str){
        if !self.take_channel_finish_event(owner) { self.env_skill_event(owner,false); }
        self.equipment_attack_skill_finish(owner);
        self.equipment_family_skill_finish(owner);
        self.equipment_charge_finish(owner);
        self.passive_talent_finish(owner,why);
        self.small_b_finish(owner,why);
        self.misc_talent_finish(owner);
        self.small_c_skill_end(owner,why);
        // C12-O BuffAfterAffecting (skill prefab) on the owner.
        if let Some(s)=self.skill_state(owner){self.skill_end_after(owner, s.def as usize);}
    }
}
