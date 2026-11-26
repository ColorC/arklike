//! C12-E: the enemy state machine's update slot (backends
//! `EnemyStateMachine`, `EnemyRangedStop`, `AttackCycle`).
//!
//! One enemy update is `Entity.OnTick`: the state machine ticks
//! first (`StateMachine.Tick` -> the current state's OnTick; a
//! `SwitchState` runs OnExit / OnEnter at once, `_SwitchStateInternal`
//! , and the new state's OnTick waits for the next frame), then
//! the buffs, SP, and the ability loop, which ticks every ability except one
//! on its first cast frame (`Ability.IsOnFirstCastFrame` ). The
//! attack cooldown is the ability's PeriodicTimer (`Ability.ResetCooldown`
//! at the cast, `get_isReady` = castable && cooled down && not casting,
//! rule-spec), so readiness is read before that frame's countdown.
//!
//! * MOVE (`MoveState.OnTick` ): a blocker -> COMBAT; else
//!   `_SearchAttackTarget` (canUseAtkOrCbt = canUseAbility &&
//!   !disarmed, then `AttackWrapper.SearchTarget`: the `_attack`
//!   ability isReady and the `_attackTrigger` finds a target) -> ATTACK;
//!   else walk the route.
//! * ATTACK (`AttackState.OnEnter`: `AttackWrapper.Cast` +
//!   OnStartAttack; `OnTick`: back to MOVE once the cast ends;
//!   `OnExit` ): the enemy stands while the `_attack` ability
//!   casts -- this is the ranged stop.
//! * COMBAT: `CombatState.OnEnter / OnTick / OnExit` -a2 and
//!   `CombatWrapper.GetTarget / PickCombatAbility / NextCombatOrExit` are
//!   packed in rule-spec and rule-spec. [HISTORICAL A-0239] the `_combat` ability casts on
//!   the blocker whenever it is ready (from the entry frame), and the state
//!   returns to MOVE the frame the blocker is gone, without walking in it.
//! * STUN: `StunState` bodies packed. 假设： as C1-C11: nothing runs
//!   while stunned (the attack timer included), and the frame the stun ends
//!   the enemy is back in MOVE and acts in it.
//!
//! C13 (`1`; the C12-E rules above stay behind the switch):
//! COMBAT and STUN per the rule-spec bodies P2 restored.
//! * COMBAT (`CombatState.OnEnter` / `OnTick` /
//!   `OnExit`; `CombatWrapper.GetTarget`,
//!   `PickCombatAbility`, `NextCombatOrExit`,
//!   `StartCombat`, `_PickAbility`, `_DoCast`
//!   , `CombatFinishCallback` ): the target is the
//!   blocker, otherwise the first alive non-invincible Enemy in the owner
//!   BlockManager (shares that source lookup with Character); only `_combat` casts (no `_attack`
//!   fallback -- a blocked enemy without `_combat` stands); while the
//!   `_combat` cast runs nothing is picked; without a target COMBAT exits to
//!   MOVE once fixedPlayTime >= escape_end (last cast end + `_escapeTime`);
//!   a cast that ends normally with `_combat` ready chains the next cast in
//!   the same callback; OnExit interrupts the cast without a cooldown reset.
//!   `_combat` has its own cooldown (`combat_cd`, Ability.OnTick
//!   ticks each ability's m_cooldownTimer). `_PickAbility`: the same-top-
//!   priority EnemySkills passing CheckFamilyMask(1) && CheckTrigger(1) --
//!   in M1 the charged `next_attack_stun` skills -- are drawn from with
//!   `BattleController.randomImp` (one `Battle::roll_index` per pick that
//!   has a candidate: the RNG consumption point), and mainCombat restarts
//!   its cooldown (`ResetCooldown(true)` in `_DoCast`). The cast end is
//!   taken in the ability loop after the cooldowns (the animation-driven
//!   finish of AbstractAnimatedAbility is not read; cast length as ATTACK).
//! * STUN (`StunState.OnEnter` / `OnTick` /
//!   `CheckSwitchOut` ): MOVE / ATTACK / COMBAT.OnTick switch to 4
//!   at the frame head when stunned (their OnExit interrupts the cast); STUN
//!   does nothing while stunned; once not stunned it switches to MOVE
//!   (`SwitchState(0)` -> the default state) and MOVE's OnTick runs the next
//!   frame. The ability loop has no stun gate (`Entity.OnTick`
//!   only checks alive), so cooldowns keep counting down while stunned.

use crate::battle::Battle;
use crate::enemy_sm::{self, SlotKind, ZeroClipWait, ATTACK, COMBAT, MOVE, STUN};
use crate::event::{Kind, Payload, Sink};
use crate::fp::Fp;
use crate::systems::combat::EnemyProj;
use crate::world::Uid;

/// AnimatedActionToOwnerAbility slots (empty or A6 g9b action list): the
/// base spell performs no damage packet (OnSpellStart f40070 L31-93).
/// A6 g5b InstantActionToOwnerAbility: OnSpellStart f4d990 runs only its
/// `_actions`; EmptyAbility.get_ignorePalsyInterrupt 60a740 is true.
fn owner_kind(kind: SlotKind) -> bool {
    matches!(kind, SlotKind::OwnerActions | SlotKind::OwnerActionList | SlotKind::InstantOwnerActions)
}

/// C18: the CastBuff slot bit of a casting slot (ATTACK -> 1, COMBAT -> 2).
fn cast_slot(casting: u8) -> u8 {
    if casting == COMBAT { 2 } else { 1 }
}

impl<S: Sink> Battle<S> {

    /// The state-machine mode spec of an enemy's current mode, if its
    /// prefab has UnitModes.
    fn sm_mode(&self, uid: Uid) -> Option<&enemy_sm::ModeSpec> {
        let u = uid as usize;
        let t = self.world.enemy[u]?.template as usize;
        let mode = self.world.comp[u].as_ref().map(|s| s.mode as usize).unwrap_or(0);
        self.sm_modes.get(t)?.get(mode)
    }

    /// the child currently cast by a group wrapper; ordinary slots
    /// retain their original profile. This never selects or consumes RNG.
    pub(crate) fn sm_cast_slot(&self, uid: Uid, combat: bool) -> Option<&enemy_sm::Slot> {
        let m = self.sm_mode(uid)?;
        let p = if combat { m.combat_own.as_ref()? } else { m.attack.as_ref()? };
        if let Some(g) = &p.group {
            if let Some(i) = self.world.esm[uid as usize].groups[usize::from(combat)].current {
                return g.children.get(i as usize);
            }
        }
        Some(p)
    }

    ///  ARM L36-57: events/buffs belong to the selected child.
    pub(crate) fn enemy_cast_receiver(&self, uid:Uid, mode:u8, combat:bool)->Option<&enemy_sm::Slot> {
        let u=uid as usize;let t=self.world.enemy[u]?.template as usize;
        let m=self.sm_modes.get(t)?.get(mode as usize)?;
        let parent=if combat {m.combat_own.as_ref()?} else {m.attack.as_ref()?};
        match &parent.group {
            Some(g)=>g.children.get(self.world.esm[u].groups[usize::from(combat)].current? as usize),
            None=>Some(parent),
        }
    }

    /// Compiler refusal is an unavailable ability, never permission to
    /// skip its timing/buffs and emit an immediate attack packet.
    pub(crate) fn sm_require_program(&mut self, uid: Uid, slot: &enemy_sm::Slot) -> bool {
        {}
        {}
        // A slot whose authored component graph already refused the attack
        // must retain that single source refusal. The later timing probe can
        // also see the same clipless/_timeMode slot when a changed route lets
        // the FSM reach it; emitting a second EnemyHitTiming refusal would
        // turn an existing refusal into a new gate regression.
        if let Some(e) = self.world.enemy[uid as usize] {
            let template = &self.level.enemies[e.template as usize];
            if let Some(why) = template.comp.refused_attacks.get(&slot.path) {
                let detail = format!("{}:{}:{why}", template.prefab, slot.path);
                self.refuse(crate::backend::Mech::Component, detail);
                return false;
            }
        }
        // `sm_refusals` has already recorded the canonical EnemyStateMachine
        // refusal for a clipless slot. Do not add a second EnemyHitTiming
        // reason when the route reaches that unavailable slot at runtime.
        // A6 g9d: a clip-less slot whose native clock resolves (`_timeMode`
        // 1 / 2, enemy_slot_clock::for_slot) has its cast length from
        // get_cooldown f91d60 / UpdatePlaybackSpeed f91530 and is not refused.
        let native_clock = self.enemy_slot_resolve_clock(uid, slot).ok().flatten().is_some();
        if slot.timing.is_none() && slot.clip.is_none() && !native_clock {
            return false;
        }
        // A6 g9b: an owner-action slot without its compiled `_actions` was
        // refused once at load (sm_refusals); it never casts an empty spell.
        if slot.kind == SlotKind::OwnerActionList && !self.world.enemy[uid as usize].is_some_and(|e|
            matches!(self.level.enemies[e.template as usize].comp.owner_action_programs.get(&slot.path), Some(Ok(_)))) {
            return false;
        }
        // A6 g5b: the same once-at-load refusal for an InstantActionToOwnerAbility
        // `_actions` list and a RangedHeal plan (sm_refusals).
        if slot.kind == SlotKind::InstantOwnerActions && !self.world.enemy[uid as usize].is_some_and(|e|
            matches!(self.level.enemies[e.template as usize].comp.instant_owner_action_programs.get(&slot.path), Some(Ok(_)))) {
            return false;
        }
        if slot.kind == SlotKind::RangedHeal && !self.world.enemy[uid as usize].is_some_and(|e|
            matches!(self.level.enemies[e.template as usize].comp.ranged_heal_plans.get(&slot.path), Some(Ok(_)))) {
            return false;
        }
        if slot.timing.is_none() && !native_clock {
            let why = crate::attack_timing::compile_enemy(crate::attack_timing::lookup_path(&slot.path))
                .err().unwrap_or_else(|| "casting slot timing unavailable".into());
            self.refuse(crate::backend::Mech::EnemyHitTiming, format!("{}: {why}", slot.path));
            return false;
        }
        true
    }

    /// AbilityRandomGroup.DoAttach attaches/reset each child ability. A
    /// newly activated mode receives its own ready wrapper/child timers.
    fn sm_group_sync(&mut self, uid: Uid) {
        let u = uid as usize;
        let mode = self.world.comp[u].as_ref().map(|c| c.mode).unwrap_or(0);
        let slots = self.sm_mode(uid).map(|m| [m.attack.as_ref().and_then(|s| s.group.as_ref()).map(|g| (g.children.len(),g.selection==enemy_sm::GroupSelection::Selectable)), m.combat_own.as_ref().and_then(|s| s.group.as_ref()).map(|g| (g.children.len(),g.selection==enemy_sm::GroupSelection::Selectable))]).unwrap_or([None; 2]);
        for (i, children) in slots.into_iter().enumerate() {
            let Some((children,selectable)) = children else { continue };
            if self.world.esm[u].groups[i].mode != mode {
                // Reset reads the actual mode attack blackboard, not the
                // template's unstripped family.attack@key entry or an
                // invented empty blackboard. runtime literal is
                // native rule offset: "random_range_num".
                let value = self.world.enemy[u].and_then(|e| self.level.enemies.get(e.template as usize)).map(|t| (if selectable {None} else {crate::component::mode_attack_bb(t, mode as usize, "random_range_num")}, crate::component::mode_attack_bb(t, mode as usize, "atk_scale")));
                let range = match value {
                    Some((_, Some(scale))) if scale as f32 != 1.0 => Err("AbilityRandomGroup child blackboard atk_scale is not one; scaling Host not installed".into()),
                    Some((_, _)) if selectable => Ok(None), // this class has no random-range field
                    Some((v, _)) => enemy_sm::group_random_range_num(v, children).map(Some),
                    None => Err("AbilityRandomGroup Reset without owner template".into()),
                };
                let range = match range {
                    Ok(n) => n,
                    Err(why) => { self.refuse(crate::backend::Mech::EnemyStateMachine, why); continue }
                };
                self.world.esm[u].groups[i] = enemy_sm::GroupRuntime { mode, random_range_num: range, ..Default::default() };
                if i == 1 { self.world.esm[u].combat_cd = Fp::ZERO; }
                else if let Some(a) = self.world.attack[u].as_mut() { a.timer.remaining = Fp::ZERO; }
            }
        }
    }

    /// /619/615: select one native child before inspecting its
    /// readiness. Uniform failure consumes its draw; sequential failure keeps its advance.
    fn sm_group_select(&mut self, uid: Uid, parent: enemy_sm::Slot, combat: bool, _input_target: Uid) -> Option<enemy_sm::Slot> {
        let Some(g) = parent.group else { return Some(parent) };
        let u = uid as usize;
        //  L57-119: child/config attachment must have succeeded.
        // A refused mode blackboard is not an initialized Selectable group.
        let mode=self.world.comp[u].as_ref().map(|c|c.mode).unwrap_or(0);
        if self.world.esm[u].groups[usize::from(combat)].mode!=mode {return None;}
        if g.selection==enemy_sm::GroupSelection::Selectable {
            // rule engine ARM L36-57 performs its child
            // cast before C L124-130 publishes the parent result.
            // This selection-only entry cannot perform the real cast.
            self.refuse(crate::backend::Mech::EnemyStateMachine,
                "Selectable requires its actual child-cast dispatch".into());
            return None;
        }
        let Some(n) = self.world.esm[u].groups[usize::from(combat)].random_range_num else { return None };
        //  ARM L44-56 / L49-73: choose before ready;
        // sequential uses Reset's cached range, advances on failure, no draw.
        let i = match g.selection {
            enemy_sm::GroupSelection::Uniform => {
                if n <= 0 {
                    self.refuse(crate::backend::Mech::EnemyStateMachine, format!("AbilityRandomGroup native Range(0, {n}) invalid interval"));
                    return None;
                }
                self.roll_index(n as usize)
            }
            enemy_sm::GroupSelection::Selectable => unreachable!("handled above"),
            enemy_sm::GroupSelection::Sequential => {
                let index = &mut self.world.esm[u].groups[usize::from(combat)].loop_index;
                match crate::attack_group::sequential_next(index, n, g.children.len()) {
                    Ok(i) => i,
                    Err(why) => { self.refuse(crate::backend::Mech::EnemyStateMachine, why); return None; }
                }
            }
        };
        let rt = &mut self.world.esm[u].groups[usize::from(combat)];
        rt.last = Some(i as u8);
        rt.current = None;
        let cd = rt.cooldowns[i];
        if cd > Fp::ZERO && !enemy_sm::is_zero(cd) { return None }
        let child = g.children[i].clone();
        // Both this supported group's _timeMode and every child's
        // _timeMode are zero, so each has owner.attackTime as cooldown.
        rt.cooldowns[i] = self.world.attack[u].expect("attack comp").timer.period;
        rt.current = Some(i as u8);
        Some(child)
    }

    fn sm_group_tick(&mut self, uid: Uid, skip: u8) {
        let sm = &mut self.world.esm[uid as usize];
        for (slot, rt) in sm.groups.iter_mut().enumerate() {
            if rt.mode == u8::MAX { continue }
            for (i, cd) in rt.cooldowns.iter_mut().enumerate() {
                // Entity.OnTick skips both newly casting abilities on
                // their own first cast frame, not all children in a group.
                if skip == (if slot == 1 { COMBAT } else { ATTACK }) && rt.current == Some(i as u8) { continue }
                *cd = (*cd - self.dt).max(Fp::ZERO);
            }
        }
    }

    /// _OnSubAbilityFinished forwards reason/resetCd to the wrapper.
    /// Supported groups set _clearInternalCooldownWhenFinish: after the
    /// child's end/interrupt, group.OnCastEnd clears every child timer.
    fn sm_group_finish(&mut self, uid: Uid, slot: u8) {
        if !matches!(slot, ATTACK | COMBAT) { return }
        let rt = &mut self.world.esm[uid as usize].groups[usize::from(slot == COMBAT)];
        if rt.current.take().is_some() { rt.cooldowns.fill(Fp::ZERO); }
    }

    /// Called before the old UnitMode detaches. Group.InterruptIfNot first
    /// interrupts its active child, whose callback finishes the wrapper.
    pub(crate) fn enemy_group_detach(&mut self, uid: Uid) {
        // Ability.DoDetach:46-50 only interrupts when the
        // serialized flag is true. A false flag retains the old ability.
        let detach_epoch = self.node_refusal_epoch;
        let sm = &self.world.esm[uid as usize];
        let mode = self.world.comp[uid as usize].as_ref().map(|s| s.mode).unwrap_or(0);
        if matches!(sm.casting, ATTACK | COMBAT)
            && sm.skill.is_none() && sm.cast_mode == mode {
            let combat = self.world.esm[uid as usize].casting == COMBAT;
            if let Some(s) = self.sm_cast_slot(uid, combat) {
                if matches!(s.kind, SlotKind::Melee) {
                    match s.interrupt_on_detach {
                        Some(true) => self.interrupt_cast(uid),
                        Some(false) => {},
                        None => {
                            let path = s.path.clone();
                            self.refuse(crate::backend::Mech::Component, format!("{path}: missing _interruptAbilityOnDetach"));
                            return;
                        }
                    }
                }
            }
        }
        // rule engine C52-64: no caller continuation
        // after an unavailable OnCastEnd leaf/delegate.
        if self.node_refusal_epoch != detach_epoch { return; }
        if !self.sm_mode(uid).is_some_and(|m| m.attack.as_ref().is_some_and(|s| s.group.is_some()) || m.combat_own.as_ref().is_some_and(|s| s.group.is_some())) { return }
        let u = uid as usize;
        if self.world.esm[u].groups.iter().any(|g| g.current.is_some()) {
            self.interrupt_cast(uid);
            if self.node_refusal_epoch != detach_epoch { return; }
        }
        self.world.esm[u].groups = [enemy_sm::GroupRuntime::default(); 2];
    }

    /// C14 (`8`): the current mode is DISARMED by its own
    /// INFINITY passive buff (`ModeSpec::self_disarmed`).
    fn mode_self_disarmed(&self, uid: Uid) -> bool {
        self.sm_mode(uid).is_some_and(|m| m.self_disarmed)
    }

    /// True when the enemy has a state-machine spec (else it keeps the C11
    /// update; the spawn recorded the refusal).
    pub(crate) fn sm_enabled(&self, uid: Uid) -> bool {
        self.world.enemy[uid as usize].is_some_and(|e| self.sm_modes.get(e.template as usize).is_some_and(|m| !m.is_empty()))
    }

    /// Source attack-slot IsZero; M1's pending-tick boundary is A-9701.
    fn sm_ready(&self, uid: Uid) -> bool {
        self.normal_attack_ready(uid, false, false)
    }

    // [STUB UnitMode] A compiled ordinary ability owns its slot even while
    // its cooldown or trigger is not ready. The legacy FSM must not cast a
    // second copy in that gap; movement can still proceed for a ranged slot.
    pub(super) fn sm_component_owns_slot(&self, uid: Uid, path: &str) -> bool {
        let Some(t)=self.comp_tpl(uid) else{return false;};
        (0..self.comp_n(t)).any(|i| self.comp_active(uid,t,i)
            && self.comp_ability(t,i).path==path
            && matches!(&self.comp_ability(t,i).kind,crate::component::CKind::CastingComponent{plan}
                if plan.enabled && plan.attack_triggered))
    }

    /// The update slot of an enemy under the state machine (after its
    /// talents, components and skill cooldowns, `enemy_update`).
    pub(crate) fn enemy_fsm_update(&mut self, uid: Uid) {
        self.world.esm[uid as usize].tick_observed = true;
        self.sm_group_sync(uid);
        {
            self.enemy_fsm_update_c13(uid);
        }
    }

    /// Ability phase only; the caller owns FSM and the common Entity boundary.
    pub(crate) fn enemy_ability_tick(&mut self, uid: Uid) {
        {
            self.enemy_ability_tick_c13(uid);
        }
        // Entity.OnTick ability loop: the owner's native HP checker
        // is the owning ability's OnTick and ticks once per frame from here.
        self.native_hp_tail(uid);
    }

    /// C13: the update slot with COMBAT / STUN per the rule-spec bodies.
    fn enemy_fsm_update_c13(&mut self, uid: Uid) {
        let u = uid as usize;
        let stunned = self.world.abnormal[u] & crate::buff::ABN_STUNNED != 0;
        let frozen = self.world.abnormal[u] & crate::buff::ABN_FROZEN != 0;
        let state = self.world.esm[u].state;
        if state == crate::enemy_sm::DISAPPEAR {
            // C14: DisappearState.OnTick / the cursor (movement.rs); the
            // ability loop below runs as in every state.
            self.enemy_hidden_tick(uid);
        } else if stunned {
            // MoveState / AttackState / CombatState.OnTick -> 4 at the
            // frame head; StunState.OnTick does nothing while stunned.
            if state != STUN {
                self.sm_switch(uid, STUN);
            }
        } else if frozen {
            // T07b A-7004: MoveState / AttackState switch to
            // state 0xd (FreezeState) while `Entity.get_isFrozen` holds; a
            // still-stunned unit stays in STUN (StunState.OnTick
            // returns before its isFrozen test).
            if state != crate::enemy_sm::FREEZE {
                self.sm_switch(uid, crate::enemy_sm::FREEZE);
            }
        } else if state == STUN {
            // StunState.OnTick: not stunned -> SwitchState(0) = MOVE; MOVE's
            // OnTick waits for the next frame.
            self.sm_switch(uid, MOVE);
        } else if state == crate::enemy_sm::FREEZE {
            // 假设： FreezeState.OnTick (body missing): the same
            // shape as StunState.OnTick -- no longer frozen -> MOVE.
            self.sm_switch(uid, MOVE);
        } else {
            if self.world.abnormal[u] & crate::buff::ABN_BLOCK_FREE != 0 && self.world.blocked_by[u].is_some() {
                self.release_block(uid);
            }
            // C23: a held enemy that lost `hasCombat` (DISABLE_COMBAT) is no
            // longer blockable (CheckBlockableWithoutCheckRange virtual hook)
            // and is let go as a BLOCK_FREE one 假设：
            //.
            if self.world.abnormal[u] & crate::buff::ABN_DISABLE_COMBAT != 0 && self.world.blocked_by[u].is_some() {
                self.release_block(uid);
            }
            if self.world.blocked_by[u].is_none() {
                self.try_block(uid);
            }
            match state {
                MOVE => {
                    if self.world.blocked_by[u].is_some() {
                        self.sm_switch(uid, COMBAT);
                        self.combat_on_enter(uid);
                    } else if !self.sm_try_attack(uid) && self.world.mover[u].is_some() && self.world.abnormal[u] & crate::buff::ABN_UNMOVABLE_ANY == 0 {
                        if self.move_enemy(uid) {
                            if self.entity_tick_order_enabled() { self.entity_after_fsm(uid); }
                            return;
                        }
                        self.try_block(uid);
                    }
                }
                ATTACK => {
                    let c = self.world.esm[u].cast_left;
                    if (self.world.esm[u].zero_clip_wait == ZeroClipWait::None || self.world.esm[u].casting == 0)
                        && (c <= Fp::ZERO || enemy_sm::is_zero(c)) {
                        self.sm_switch(uid, MOVE);
                    }
                }
                COMBAT => self.combat_on_tick(uid),
                _ => {}
            }
        }
        if self.entity_tick_order_enabled() && !self.entity_after_fsm(uid) {
            return;
        }
        if !self.world.alive[u] {
            return;
        }
        self.enemy_ability_tick(uid);
    }

    fn enemy_ability_tick_c13(&mut self, uid: Uid) {
        let u = uid as usize;
        // The ability loop (no stun gate): each ability's cooldown, then the
        // running cast; a COMBAT cast that ends runs CombatFinishCallback.
        // Only the ability on its first cast frame is skipped.
        let dt = self.dt;
        let tick = |r: Fp| crate::systems::scheduler::attack_remaining_after_tick(r, dt);
        let managed = self.enemy_slot_timer_tick(uid, if self.world.esm[u].first_frame { self.world.esm[u].first_slot } else { 0 });
        let sm = &mut self.world.esm[u];
        let skip = if sm.first_frame { sm.first_slot } else { 0 };
        sm.first_frame = false;
        if skip != COMBAT && !managed[1] {
            sm.combat_cd = tick(sm.combat_cd);
        }
        if skip != ATTACK && !managed[0] {
            if let Some(a) = self.world.attack[u].as_mut() {
                a.timer.remaining = tick(a.timer.remaining);
            }
        }
        self.sm_group_tick(uid, skip);
        let sm = &mut self.world.esm[u];
        if sm.casting == 0 || skip != 0 {
            return;
        }
        sm.cast_left = if sm.skill.is_none() && sm.zero_clip_wait == ZeroClipWait::None { crate::systems::scheduler::fixed_wait_after_tick(sm.cast_left, dt) } else { tick(sm.cast_left) };
        if sm.skill.is_some() {
            self.skill_cast_tick(uid);
            return;
        }
        // Native CoroutineSimulator advances after unit/map/input phases.
        // A yield is not a promise to wait for the next Entity ability tick.
        if sm.zero_clip_wait != ZeroClipWait::None { return; }
        let sm = &mut self.world.esm[u];
        // C17 (`2`): the strike at the pre-delay
        // (OnWaitForPreDelay d__16 ), before the cast end.
        if sm.pending.is_some() && !sm.strike_due {
            sm.hit_left -= dt;
            let due = sm.hit_left <= Fp::ZERO || enemy_sm::is_zero(sm.hit_left) || sm.cast_left <= Fp::ZERO;
            // P3 D14: a strike due while the cast still runs resumes in the
            // FIFO coroutine phase after every unit (see operator_strike_tick).
            if due && sm.strike_co.is_some() && !(sm.cast_left <= Fp::ZERO || enemy_sm::is_zero(sm.cast_left)) {
                sm.strike_due = true;
            } else if due {
                let h = sm.pending.take().expect("pending strike");
                if !match self.enemy_deliver(uid, h) {Ok(success)=>success,Err(())=>return} {
                    // OnSpellStart: no valid target -> FinishIfNot(2).
                    self.world.esm[u].cast_left = Fp::ZERO;
                }
                if !self.world.alive[u] || self.world.esm[u].casting == 0 {
                    return;
                }
            }
        }
        let sm = &mut self.world.esm[u];
        if !(sm.cast_left <= Fp::ZERO || enemy_sm::is_zero(sm.cast_left)) {
            return;
        }
        self.sm_finish_cast(uid);
    }

    pub(crate) fn sm_finish_cast(&mut self, uid: Uid) {
        let u = uid as usize;
        let slot = self.world.esm[u].casting;
        if slot == 0 { return; }
        self.enemy_slot_sync_remaining(uid, slot == COMBAT);
        self.world.esm[u].casting = 0;
        // EasyToStartAbility._DoCast finishes immediately when its target
        // check fails. AttackState observes the finished ability, not the
        // unexpired cached animation duration. Retire that duration for every
        // finish, including a PRE wait that ended before the nominal clip.
        self.world.esm[u].cast_left = Fp::ZERO;
        self.world.esm[u].native_coroutine_id = None;
        if !self.sm_cast_end_host(uid, slot, None, true) { return; }
        // [STUB ON_AFTER_ATTACK] Only a completed ordinary cast spends an attack.
        if self.world.esm[u].skill.is_none(){self.run_owner_event(uid,crate::nodes::Ev::AfterAttack,None);}
        if slot == COMBAT {
            self.world.esm[u].cast_left = Fp::ZERO;
            self.combat_finish(uid);
        }
    }

    /// P3 D14: the ordinary cast's pre-delay coroutine resumes its due strike
    /// in the FIFO phase; no valid target ends the cast (FinishIfNot(2)).
    pub(crate) fn enemy_strike_tick(&mut self, id: u64, uid: Uid) {
        let u = uid as usize;
        if !self.world.alive[u] || self.world.esm[u].casting == 0 || self.world.esm[u].strike_co != Some(id) || !self.world.esm[u].strike_due { return; }
        self.world.esm[u].strike_due = false;
        let Some(h) = self.world.esm[u].pending.take() else { return };
        let success = match self.enemy_deliver(uid, h) { Ok(success) => success, Err(()) => return };
        if !self.world.alive[u] || self.world.esm[u].casting == 0 { return; }
        if !success {
            self.world.esm[u].cast_left = Fp::ZERO;
            self.sm_finish_cast(uid);
        }
    }

    /// One RuntimeHandler.MoveNext from the native global cached snapshot.
    pub(crate) fn sm_native_coroutine_tick(&mut self, uid: Uid, id: u64) {
        let u = uid as usize;
        if !self.world.alive[u] || self.world.esm[u].casting == 0 || self.world.esm[u].native_coroutine_id != Some(id) { return; }
        if self.enemy_slot_resume(uid) { return; }
        match self.world.esm[u].zero_clip_wait {
            ZeroClipWait::Pre => {
                self.world.esm[u].zero_clip_wait = ZeroClipWait::Post;
                let Some(h) = self.world.esm[u].pending.take() else {
                    self.refuse(crate::backend::Mech::EnemyHitTiming, "native PRE has no translated spell".into());
                    self.interrupt_cast(uid);
                    return;
                };
                let success = match self.enemy_deliver(uid,h) {Ok(success)=>success,Err(())=>return};
                if !self.world.alive[u] || self.world.esm[u].casting == 0 || self.world.esm[u].native_coroutine_id != Some(id) { return; }
                if success { return; } // the new POST wait yields once
                self.world.esm[u].zero_clip_wait = ZeroClipWait::None;
                self.sm_finish_cast(uid);
            }
            ZeroClipWait::Post => {
                self.world.esm[u].zero_clip_wait = ZeroClipWait::None;
                self.sm_finish_cast(uid);
            }
            ZeroClipWait::None => {}
        }
    }

    /// The C12-E update slot (`1` switched back).
    fn enemy_fsm_update_c12(&mut self, uid: Uid) {
        let u = uid as usize;
        if self.world.abnormal[u] & crate::buff::ABN_STUNNED != 0 {
            // MoveState / AttackState.OnTick -> 4 on stun (an unfinished
            // cast is interrupted by AttackState.OnExit).
            self.sm_switch(uid, STUN);
            if self.entity_tick_order_enabled() { self.entity_after_fsm(uid); }
            return;
        }
        if self.world.esm[u].state == STUN {
            self.sm_switch(uid, MOVE);
        }
        // T07b A-7004: the same freeze transition on the C12-E slot.
        {
            let frozen = self.world.abnormal[u] & crate::buff::ABN_FROZEN != 0;
            let state = self.world.esm[u].state;
            if frozen && state != crate::enemy_sm::FREEZE {
                self.sm_switch(uid, crate::enemy_sm::FREEZE);
                if self.entity_tick_order_enabled() { self.entity_after_fsm(uid); }
                return;
            }
            if !frozen && state == crate::enemy_sm::FREEZE {
                self.sm_switch(uid, MOVE);
            }
        }
        if self.world.abnormal[u] & crate::buff::ABN_BLOCK_FREE != 0 && self.world.blocked_by[u].is_some() {
            self.release_block(uid);
        }
        if self.world.blocked_by[u].is_none() {
            // A blocker may have been deployed onto the enemy's tile.
            self.try_block(uid);
        }
        match self.world.esm[u].state {
            MOVE => {
                if self.world.blocked_by[u].is_some() {
                    self.sm_switch(uid, COMBAT);
                    self.sm_combat(uid);
                } else if !self.sm_try_attack(uid) && self.world.mover[u].is_some() && self.world.abnormal[u] & crate::buff::ABN_UNMOVABLE_ANY == 0 {
                    if self.move_enemy(uid) {
                        if self.entity_tick_order_enabled() { self.entity_after_fsm(uid); }
                        return;
                    }
                    self.try_block(uid);
                }
            }
            ATTACK => {
                let c = self.world.esm[u].cast_left;
                if c <= Fp::ZERO || enemy_sm::is_zero(c) {
                    self.sm_switch(uid, MOVE);
                }
            }
            COMBAT => {
                if self.world.blocked_by[u].is_none() {
                    self.sm_switch(uid, MOVE);
                } else {
                    self.sm_combat(uid);
                }
            }
            _ => {}
        }
        if self.entity_tick_order_enabled() && !self.entity_after_fsm(uid) {
            return;
        }
        if !self.world.alive[u] {
            return;
        }
        self.enemy_ability_tick(uid);
    }

    fn enemy_ability_tick_c12(&mut self, uid: Uid) {
        let u = uid as usize;
        let dt = self.dt;
        // The ability loop: cooldown and cast count down, except on the
        // cast's first frame.
        let sm = &mut self.world.esm[u];
        if sm.first_frame {
            sm.first_frame = false;
        } else {
            sm.cast_left = crate::systems::scheduler::fixed_wait_after_tick(sm.cast_left, dt);
            if let Some(a) = self.world.attack[u].as_mut() {
                a.timer.remaining = { crate::systems::scheduler::attack_remaining_after_tick(a.timer.remaining, dt) };
            }
        }
    }

    fn sm_switch(&mut self, uid: Uid, to: u8) {
        let u = uid as usize;
        let from = self.world.esm[u].state;
        if from == to {
            return;
        }
        // AttackState.OnExit: the cast ends (an unfinished one is
        // interrupted, virtual hook). C13 CombatState.OnExit:
        // `combatAbilityCasted.InterruptIfNot` (FinishIfNot(INTERRUPTED,
        // resetCd=false)): the cast ends, the cooldown stays.
        if from == ATTACK || (from == COMBAT && self.world.esm[u].casting == COMBAT) {
            let was = self.world.esm[u].casting;
            self.world.esm[u].cast_left = Fp::ZERO;
            self.world.esm[u].casting = 0;
            // C17: an interrupted cast does not strike.
            self.world.esm[u].pending = None;
            self.world.esm[u].zero_clip_wait = ZeroClipWait::None;
            self.world.esm[u].native_coroutine_id = None;
            let skill = self.world.esm[u].skill.take();
            if skill.is_some() { self.world.esm[u].skill_hit = false; }
            let events = was != 0;
            if !self.sm_cast_end_host(uid, was, skill, events) { return; }
        }
        if from==9&&to!=9 {self.route_lifecycle_unbalance_finished(uid,true);}
        if to==9 {self.enemy_route_movement.unbalanced.insert(uid);}
        self.world.esm[u].state = to;
        if from!=to && to==9 {self.lifecycle_signal(uid,super::relic_buff_lifecycle::Signal::Unbalance);}
        let r = self.world.uref(uid);
        self.emit(Kind::StateChange, Some(r), None, || Payload::State { from, to });
    }

    // Native wrapper validity uses the mode ability reference and
    // canUseAtkOrCbt (//), not the enemy database
    // damage apply-way. Action-only slots must reach program validation.
    /// MOVE: `_SearchAttackTarget` -> ATTACK and its cast (OnEnter).
    fn sm_try_attack(&mut self, uid: Uid) -> bool {
        let u = uid as usize;
        let Some(e) = self.world.enemy[u] else { return false };
        // (copied out without the slot's path string: this runs every MOVE frame)
        let Some(parent) = self.sm_mode(uid).and_then(|m| m.attack.as_ref()).cloned() else { return false };
        if self.sm_component_owns_slot(uid,&parent.path) {return false;}
        let kind = parent.kind;
        if matches!(kind, SlotKind::Refused(_)) || self.world.abnormal[u] & crate::buff::ABN_DISARMED_ANY != 0 || self.mode_self_disarmed(uid) || !self.sm_ready(uid) {
            return false;
        }
        let Some((extra_hits, split)) = self.enemy_mode_hits(uid) else { return false };
        // A6 g9b: AlwaysTrigger.Search a82240 is true and get_target a823c0
        // is null -- AttackWrapper.SearchTarget ad3d50 does no range search.
        // The null target is carried as the owner itself (OnSpellStart f40070
        // L42-43 rebinds target = source = owner); sm_cast skips facing and
        // TargetSelect for it.
        let always = self.sm_mode(uid).is_some_and(|m| m.attack_always);
        // Enemy.AttackWrapper.SearchTarget ad3d50 calls the mode's
        // SelectorTrigger.Search(false) a95730 once `_attack` is ready: it
        // returns without searching unless the find-target ticker is ready,
        // else Next (nextReadyFrame = frame + 3, CompoundPeriodicTicker
        // ) re-arms it before FindTargets, as for operators
        // (`op_trigger_search_ready`). Period 3 (SelectorTrigger ctor): no
        // mode `_attackTrigger` overrides `_overrideSearchTargetTick`
        // (rule-spec bindings: 1796 mode triggers, the 8 overrides are
        // enemy_2157_shadvr skill selectors). Device: P3 trace
        // 20261117-192616 (c6-ardign), enemy_1028_mocock has Ardign in range
        // from 3104 but enters ATTACK at 3106, born 2672 (search frames
        // 2674 + 3k).
        if !always {
            let key = (uid, self.world.comp[u].as_ref().map_or(0, |c| c.mode as usize));
            if self.frame < self.enemy_search_next.get(&key).copied().unwrap_or(0) { return false; }
            self.enemy_search_next.insert(key, self.frame + 3);
        }
        let (target, selector, candidates) = if always { (Some(uid), "always_trigger", 0) } else { self.enemy_range_target(uid) };
        let Some(target) = target else { return false };
        // An unavailable normal attack is a refused ability, not a successful
        // attack attempt. Leave MOVE available for the FSM's movement branch.
        if parent.group.is_none() && !self.sm_require_program(uid, &parent) { return false; }
        // A6 g5b: RangedHeal CastToTarget 5fbe40 -> UpdateTargets 600720 with
        // `_allowNoTarget` 0: no selector target, no cast.
        if parent.group.is_none() && parent.kind == SlotKind::RangedHeal {
            match self.ranged_heal_update_targets(uid, &parent.path) {
                Some(t) if t.n > 0 => self.world.esm[u].heal_cast_targets = t,
                _ => return false,
            }
        }
        self.sm_switch(uid, ATTACK);
        // rule engine C L108-130 / ARM L19-57:
        // the config Host invokes the actual leaf cast, once.
        if let Some(g)=parent.group.as_ref().filter(|g|g.selection==enemy_sm::GroupSelection::Selectable) {
            let cast=crate::selectable_group::EnemyCast{selector,candidates,extra_hits,split,combat:false,first:true};
            let started=match self.selectable_enemy_cast(uid,g,target,cast) {
                Ok(started)=>started,
                Err(why)=>{self.refuse(crate::backend::Mech::EnemyStateMachine,why);false},
            };
            if !started {self.sm_switch(uid,MOVE);}
            return true;
        }
        let Some(slot) = self.sm_group_select(uid, parent, false, target) else {
            self.sm_switch(uid, MOVE);
            return true;
        };
        if !self.sm_require_program(uid, &slot) {
            self.sm_switch(uid, MOVE);
            return false;
        }
        let (kind, dtype, clip, max_scale) = (slot.kind, slot.damage_type, slot.clip, slot.max_anim_scale);
        let period = self.enemy_slot_period(uid, false).unwrap_or_else(|_| self.world.attack[u].expect("attack comp").timer.period);
        self.world.esm[u].cast_left = match clip {
            Some(c) => enemy_sm::cast_length(period, c, max_scale),
            Some(_) => Fp::ZERO,
            None => self.noclip_cast_length(uid, false, period),
        };
        self.world.esm[u].casting = ATTACK;
        self.sm_cast(uid, target, selector, candidates, extra_hits, split, kind, dtype, false, true);
        true
    }

    /// COMBAT: the `_combat` ability on the blocker when ready [HISTORICAL A-0242].
    fn sm_combat(&mut self, uid: Uid) {
        let u = uid as usize;
        let Some(e) = self.world.enemy[u] else { return };
        let Some((kind, dtype)) = self.sm_mode(uid).and_then(|m| m.combat.as_ref()).map(|s| (s.kind, s.damage_type)) else { return };
        // C23: FORCE_DISARMED (isDisarmed) and DISABLE_COMBAT (Enemy.hasCombat
        // ) keep the `_combat` slot off 假设：.
        // [STUB CombatWrapper] 战栗 blocks combat attacks without losing
        // the blocker or the independent ranged slot (buff_table flag31).
        if matches!(kind, SlotKind::None | SlotKind::Refused(_)) || e.apply_way == 0 || self.world.abnormal[u] & (crate::buff::ABN_DISARMED_ANY | crate::buff::ABN_DISABLE_COMBAT | crate::buff::ABN_DISARMED_COMBAT) != 0 || !self.sm_ready(uid) {
            return;
        }
        let Some((extra_hits, split)) = self.enemy_mode_hits(uid) else { return };
        let (free_blocked, _) = self.enemy_target_free_masks(uid);
        let Some(target) = self.world.blocked_by[u].filter(|&b| self.world.abnormal[b as usize] & free_blocked == 0) else { return };
        self.sm_cast(uid, target, "blocker", 1, extra_hits, split, kind, dtype, false, false);
    }

    /// C17 #2 (`4`): the cast length of a slot without
    /// a clip whose timing compiles -- m_attackTime = the cooldown
    /// (UpdatePlaybackSpeed skips the scaling when
    /// GetAnimationTime fails); 0 otherwise (refused at spawn).
    fn noclip_cast_length(&self, uid: Uid, combat_slot: bool, period: Fp) -> Fp {
        {}
        match self.sm_cast_slot(uid, combat_slot).and_then(|s| s.timing) {
            Some(tm) => tm.times(period).0,
            // A6 g9d: a clip-less native-clock slot casts for its attached
            // m_attackTime (UpdatePlaybackSpeed f91530 L68: get_cooldown,
            // no scaling when GetAnimationTime L77 fails), which is also
            // m_cachedDuration (GetDuration f908f0). No clock: 0 as before.
            None => self.sm_cast_slot(uid, combat_slot)
                .and_then(|s| self.enemy_slot_times(uid, s, false).ok())
                .map(|(duration, _)| duration)
                .unwrap_or(Fp::ZERO),
        }
    }

    /// BlockManager.TryGetCombatTarget: first alive,
    /// non-invincible Enemy in the actual blocked-list insertion order.
    /// The reverse blocking index covers every registered owner, including
    /// enemy-derived owners; no owner-side or own-blocker shortcut.
    pub(crate) fn blocked_enemy_combat_target(&self, owner: Uid) -> Option<Uid> {
        let mut best: Option<(u32, Uid)> = None;
        for (u, enemy) in self.world.enemy.iter().enumerate() {
            if enemy.is_none() || self.world.blocked_by[u] != Some(owner) || !self.world.alive[u]
                || self.world.abnormal[u] & crate::buff::ABN_INVINCIBLE != 0 { continue; }
            let seq = self.world.block_seq[u];
            if best.is_none_or(|(old, _)| seq < old) { best = Some((seq, u as Uid)); }
        }
        best.map(|(_, target)| target)
    }

    /// CombatWrapper.GetTarget: the owner's blocker has
    /// precedence; otherwise ask its own BlockManager for a combat target.
    pub(crate) fn sm_combat_target(&self, uid: Uid) -> Option<Uid> {
        self.world.blocked_by[uid as usize].or_else(|| {
            true.then(|| self.blocked_enemy_combat_target(uid)).flatten()
        })
    }

    /// C13 `CombatState.OnEnter` (after the switch): target =
    /// GetTarget (none -> MOVE); PickCombatAbility -> NextCombatOrExit(true).
    fn combat_on_enter(&mut self, uid: Uid) {
        if self.sm_combat_target(uid).is_none() {
            self.sm_switch(uid, MOVE);
            return;
        }
        if self.combat_pick(uid, false) {
            self.combat_next_or_exit(uid, true);
        }
    }

    /// C13 `CombatState.OnTick` after the abnormal checks: wait
    /// while the `_combat` cast runs; no target -> MOVE once fixedPlayTime
    /// >= escape_end; PickCombatAbility -> NextCombatOrExit(false).
    fn combat_on_tick(&mut self, uid: Uid) {
        let u = uid as usize;
        if self.world.esm[u].casting == COMBAT {
            return;
        }
        if self.sm_combat_target(uid).is_none() {
            if self.play_time >= self.world.esm[u].escape_end {
                self.sm_switch(uid, MOVE);
            }
            return;
        }
        if self.combat_pick(uid, false) {
            self.combat_next_or_exit(uid, false);
        }
    }

    /// C13 `CombatWrapper.PickCombatAbility`: isValid (`_combat`
    /// present, canUseAtkOrCbt = !disarmed) && mainCombat.isReady (cooled
    /// down, not casting). An Empty* `_combat` casts nothing in M1.
    fn combat_pick(&self, uid: Uid, after_tick: bool) -> bool {
        let u = uid as usize;
        let Some(e) = self.world.enemy[u] else { return false };
        let Some(kind) = self.sm_mode(uid).and_then(|m| m.combat_own.as_ref()).map(|s| s.kind) else { return false };
        if matches!(kind, SlotKind::None | SlotKind::Refused(_)) || self.world.abnormal[u] & (crate::buff::ABN_DISARMED_ANY | crate::buff::ABN_DISABLE_COMBAT | crate::buff::ABN_DISARMED_COMBAT) != 0 || self.mode_self_disarmed(uid) {
            return false;
        }
        self.world.esm[u].casting == 0 && self.normal_attack_ready(uid, true, after_tick)
    }

    /// C13 `CombatWrapper.NextCombatOrExit`: StartCombat on the
    /// target; when that does not cast, MOVE once fixedPlayTime >= escape_end.
    fn combat_next_or_exit(&mut self, uid: Uid, first: bool) {
        if self.combat_start(uid, first) {
            return;
        }
        if self.play_time >= self.world.esm[uid as usize].escape_end {
            self.sm_switch(uid, MOVE);
        }
    }

    /// C13 `StartCombat` -> `CastToTarget` ->
    /// `_PickAbility` / `_DoCast`.
    fn combat_start(&mut self, uid: Uid, first: bool) -> bool {
        let u = uid as usize;
        let Some(target) = self.sm_combat_target(uid) else { return false };
        let (free_blocked, _) = self.enemy_target_free_masks(uid);
        // C11 TargetFree: an INVINCIBLE blocker is not cast on (M1 rule);
        // COMBAT stays (no exit while the blocker holds the enemy).
        if self.world.abnormal[target as usize] & free_blocked != 0 {
            return true;
        }
        let Some(parent) = self.sm_mode(uid).and_then(|m| m.combat_own.as_ref()).cloned() else { return false };
        if self.sm_component_owns_slot(uid,&parent.path) {return true;}
        let Some((extra_hits, split)) = self.enemy_mode_hits(uid) else { return false };
        // `_PickAbility`: the charged next-attack skills are the family-1
        // candidates; one randomImp draw when there is any.
        let n = self.enemy_charged_next_attack_skills(uid);
        if n > 0 {
            let _ = self.roll_index(n);
        }
        // rule engine C L108-130 / ARM L19-57:
        // retain the wrapper's supplied firstAttack and child cast result.
        if let Some(g)=parent.group.as_ref().filter(|g|g.selection==enemy_sm::GroupSelection::Selectable) {
            let cast=crate::selectable_group::EnemyCast{selector:"blocker",candidates:1,extra_hits,split,combat:true,first};
            let started=match self.selectable_enemy_cast(uid,g,target,cast) {
                Ok(started)=>started,
                Err(why)=>{self.refuse(crate::backend::Mech::EnemyStateMachine,why);false},
            };
            if started && self.world.esm[u].cast_left<=Fp::ZERO && self.world.esm[u].casting==COMBAT
                && self.world.esm[u].zero_clip_wait==ZeroClipWait::None {
                self.world.esm[u].casting=0;
                self.comp_cast_event(uid,2,3);
            }
            return started;
        }
        let Some(slot) = self.sm_group_select(uid, parent, true, target) else { return false };
        if !self.sm_require_program(uid, &slot) { return false; }
        // A6 g5b: RangedHeal CastToTarget(blocker) 5fbe40: UpdateTargets
        // 600720 selects with `_selector.FindTargets(owner)` (source 1) and
        // `_alwaysIncludeTarget` 0, so the blocker is not a heal target; no
        // target -> no cast. [猜想] The facing target is the first cast
        // target, not the blocker.
        let target = if slot.kind == SlotKind::RangedHeal {
            match self.ranged_heal_update_targets(uid, &slot.path) {
                Some(t) if t.n > 0 => { self.world.esm[u].heal_cast_targets = t; t.ids[0] }
                _ => return false,
            }
        } else { target };
        let (kind, dtype, clip, max_scale) = (slot.kind, slot.damage_type, slot.clip, slot.max_anim_scale);
        let period = self.enemy_slot_period(uid, true).unwrap_or_else(|_| self.world.attack[u].expect("attack comp").timer.period);
        self.world.esm[u].cast_left = match clip {
            Some(c) => enemy_sm::cast_length(period, c, max_scale),
            Some(_) => Fp::ZERO,
            None => self.noclip_cast_length(uid, true, period),
        };
        self.world.esm[u].casting = COMBAT;
        self.sm_cast(uid, target, "blocker", 1, extra_hits, split, kind, dtype, true, first);
        if self.world.esm[u].cast_left <= Fp::ZERO && self.world.esm[u].casting == COMBAT
            && self.world.esm[u].zero_clip_wait == ZeroClipWait::None {
            // no clip (refused at spawn): the cast ends at once
            self.world.esm[u].casting = 0;
            self.comp_cast_event(uid, 2, 3);
        }
        true
    }

    /// C13 `CombatWrapper.CombatFinishCallback` for a cast that
    /// ended normally: escape_end = fixedPlayTime + `_escapeTime`; ready ->
    /// NextCombatOrExit(false) in the same callback (the new cast has had
    /// this frame's ability tick).
    fn combat_finish(&mut self, uid: Uid) {
        let u = uid as usize;
        let esc = self.sm_mode(uid).and_then(|m| m.combat_own.as_ref()).map(|s| s.escape_time).unwrap_or(Fp::ZERO);
        self.world.esm[u].escape_end = self.play_time + esc;
        if self.world.esm[u].state == COMBAT && self.combat_pick(uid, true) {
            self.combat_next_or_exit(uid, false);
            self.world.esm[u].first_frame = false;
        }
    }

    /// rule engine ARM L36-57 -> actual child CastToTarget;
    ///  C L124-130 may publish the parent's index only on true.
    /// The existing ordinary enemy child animation/event/payload Host is
    /// reused here, with its real selected receiver bound before callbacks.
    pub(crate) fn sm_cast_selectable_child(&mut self, uid:Uid, index:usize,
        slot:&enemy_sm::Slot, target:Uid, cast:crate::selectable_group::EnemyCast)->Result<bool,String> {
        let u=uid as usize;
        if !self.sm_require_program(uid,slot) {
            return Err(format!("{}: actual selectable child program unavailable",slot.path));
        }
        let period=self.world.attack[u].ok_or("selectable child attack timer Host missing")?.timer.period;
        // `current` is the translated active child receiver, not the native
        // group's accepted-config field (last/loop_index below the caller).
        let rt=&mut self.world.esm[u].groups[usize::from(cast.combat)];
        rt.current=Some(index as u8);rt.cooldowns[index]=period;
        self.world.esm[u].cast_left=match slot.clip {
            Some(c)=>enemy_sm::cast_length(period,c,slot.max_anim_scale),
            Some(_)=>Fp::ZERO,
            None=>self.noclip_cast_length(uid,cast.combat,period),
        };
        self.world.esm[u].casting=if cast.combat {COMBAT} else {ATTACK};
        let epoch=self.node_refusal_epoch;
        self.sm_cast(uid,target,cast.selector,cast.candidates,cast.extra_hits,cast.split,
            slot.kind,slot.damage_type,cast.combat,cast.first);
        if self.node_refusal_epoch!=epoch {
            return Err(format!("{}: real child CastToTarget dependency failed; group result unavailable",slot.path));
        }
        Ok(true)
    }

    #[allow(clippy::too_many_arguments)]
    fn sm_cast(&mut self, uid: Uid, target: Uid, selector: &'static str, candidates: u32, extra_hits: u32, split: bool, kind: SlotKind, slot_dtype: Option<i64>, combat_slot: bool, first: bool) {
        let path=self.sm_cast_slot(uid,combat_slot).map(|s|s.path.clone());
        let is_custom_enemy = self.world.enemy[uid as usize]
            .is_some_and(|e| self.custom_profiles.enemy(&self.level.enemies[e.template as usize].prefab).is_some());
        let strategy = if is_custom_enemy {
            Ok(Some(1))
        } else {
            path.ok_or("actual enemy cast Ability reference missing".to_string()).and_then(|p|crate::ability_cooldown::strategy_at_path(&p))
        };
        match strategy {
            Ok(strategy)=>{let state=&mut self.world.esm[uid as usize];state.cached_duration=state.cast_left;state.reset_cd_strategy=strategy;},
            Err(why)=>{self.refuse(crate::backend::Mech::EnemyHitTiming,why);self.sm_drop_refused_child_work(uid);return;}
        }
        if self.world.esm[uid as usize].skill.is_none()&&!owner_kind(kind)&&self.element_palsy_interrupt(uid){
            let u=uid as usize;let period=self.world.attack[u].unwrap().timer.period;
            if combat_slot{self.world.esm[u].combat_cd=period;}else{self.world.attack[u].as_mut().unwrap().timer.next();}
            self.world.esm[u].casting=0;self.world.esm[u].pending=None;return;
        }
        // rule engine C L45-70 -> C L62-154:
        // an unavailable facing dependency cannot return to later child
        // cast events or damage.
        let face_epoch=self.node_refusal_epoch;
        // A6 g9b: the AlwaysTrigger null target (carried as the owner): no
        // face-to-target and no target selection event.
        let no_target = target == uid && kind == SlotKind::OwnerActionList;
        // A6 g5b: InstantActionToOwnerAbility is an EmptyAbility, not an
        // AbstractAnimatedAbility: it has no facing options (the
        // attack_timing facing table has no record for it).
        if !no_target && kind != SlotKind::InstantOwnerActions { self.face_attack_for_slot(uid, target, combat_slot); }
        if self.node_refusal_epoch!=face_epoch {self.sm_drop_refused_child_work(uid);return;}
        let u = uid as usize;
        let cast_mode = self.world.comp[u].as_ref().map(|s| s.mode).unwrap_or(0);
        self.world.esm[u].cast_mode = cast_mode;
        let (src, dst) = (self.world.uref(uid), self.world.uref(target));
        if !no_target { self.emit(Kind::TargetSelect, Some(src), Some(dst), || Payload::Target { selector, candidates, key: Fp::ZERO, blocked_by_self: selector == "blocker" }); }
        let mut atk = self.world.attack[u].expect("attack comp");
        if combat_slot {
            // A6 g5b: EmptyAbility.get_cooldown 60a6c0 is FP(0).
            self.world.esm[u].combat_cd = if kind == SlotKind::InstantOwnerActions { Fp::ZERO } else { atk.timer.period };
        } else {
            atk.timer.next();
        }
        self.world.esm[u].first_slot = if combat_slot { COMBAT } else { ATTACK };
        self.world.attack[u] = Some(atk);
        self.world.esm[u].first_frame = true;
        self.world.esm[u].zero_clip_wait = ZeroClipWait::None;
        self.world.esm[u].native_coroutine_id = None;
        // C18: the behaviours' OnCastStart, then ON_CAST_START 2 (`_DoCast`).
        let c13 = true;
        {
            let epoch=self.node_refusal_epoch;
            self.comp_cast_event(uid, if combat_slot { 2 } else { 1 }, 2);
            if self.node_refusal_epoch!=epoch {self.sm_drop_refused_child_work(uid);return;}
        }
        if (!self.world.alive[u] || self.world.esm[u].casting == 0) { return; }
        let dtype = match slot_dtype {
            Some(2) => crate::data::DamageType::Magical,
            Some(3) => crate::data::DamageType::True,
            Some(1) => crate::data::DamageType::Physical,
            _ => atk.damage_type,
        };
        let proj = match kind {
            SlotKind::Ranged(k) => EnemyProj::Key(k),
            _ => EnemyProj::Key(None),
        };
        // C17 (`2`, with the C13 COMBAT rules): the
        // strike waits for the slot's pre-delay (attack_timing.rs); a slot
        // without a determined hit point refuses and strikes at once.
        {

            let tm = self.sm_cast_slot(uid, combat_slot).map(|s| {
                { s.timing.filter(|t| true) }
            });
            match tm {
                Some(Some(tm)) => {
                    // C17 #2: the first cast of a state entry is the
                    // firstAttack one (`_StartAttack(true)`).
                    let first = first;
                    // P3 D20 (operators only): the ThreePart begin-clip wait is
                    // not applied here -- no enemy device evidence for the
                    // oneshot event frame yet (pending capture).
                    let (_, pre) = self.sm_cast_slot(uid, combat_slot)
                        .and_then(|s| self.enemy_slot_times(uid, s, first).ok())
                        .unwrap_or_else(|| tm.times_first(atk.timer.period, first));
                    let cast_targets = std::mem::take(&mut self.world.esm[u].heal_cast_targets);
                    let h = enemy_sm::EnemyHit { target, mode: cast_mode, extra_hits, split, dtype, proj, reselect: tm.reselect, owner_actions: owner_kind(kind), cast_targets };
                    if !owner_kind(kind) {
                        self.enemy_strike_begin(uid, target, extra_hits);
                    }
                    // P3 D5: the cast clip and its clock at the strike, as the
                    // operators' (combat.rs): an enemy BoneFollower muzzle is
                    // posed by them (projectile.rs mount_offset).
                    let anim = self.sm_cast_slot(uid, combat_slot).and_then(|s| crate::attack_timing::lookup_path(&s.path))
                        .filter(|r| r.three.is_none()).map(|r| r.anim_key.as_str());
                    match anim { Some(a) => { self.op_cast_anim.insert(uid, a); } None => { self.op_cast_anim.remove(&uid); } }
                    match tm.simple_anim_scale(atk.timer.period).filter(|s| pre > Fp::ZERO && *s > Fp::ZERO) {
                        Some(s) => {
                            let wait = crate::systems::scheduler::cast_pre_delay_wait(pre, self.dt, tm.wait_event);
                            let frames = crate::g3f::round_fp_to_i32(wait.div(self.dt)).max(0) as u32;
                            self.op_cast_clip_time.insert(uid, (wait.div(s).as_f32(), self.frame + frames, self.dt.div(s).as_f32()));
                        }
                        None => { self.op_cast_clip_time.remove(&uid); }
                    }
                    if tm.has_zero_clip() {
                        self.world.esm[u].zero_clip_wait = ZeroClipWait::Pre;
                        self.world.esm[u].strike_co = None;
                        self.world.esm[u].strike_due = false;
                        self.queue_native_coroutine(uid);
                        self.world.esm[u].hit_left = pre;
                        self.world.esm[u].pending = Some(h);
                    } else if pre <= Fp::ZERO || enemy_sm::is_zero(pre) {
                        // 假设： a zero pre-delay strikes in the cast frame.
                        if !match self.enemy_deliver(uid, h) {Ok(success)=>success,Err(())=>return} {
                            self.world.esm[u].cast_left = Fp::ZERO;
                        }
                    } else {
                        // EasyToStartAbility._OnWaitForPreDelay d__16:
                        // the attack event, or WaitForFixedSeconds (see
                        // scheduler::cast_pre_delay_wait; P3 tb10 hound 0.6 s:
                        // cast 506 -> hit 525). No IsZero tolerance.
                        self.world.esm[u].hit_left = crate::systems::scheduler::cast_pre_delay_wait(pre, self.dt, tm.wait_event);
                        self.world.esm[u].pending = Some(h);
                        // P3 D14: StartCoroutine order of the pre-delay wait.
                        self.world.esm[u].strike_due = false;
                        self.world.esm[u].strike_co = Some(self.queue_strike_coroutine(crate::common_ability::NativeCoroutineTarget::EnemyStrike(uid)));
                    }
                    return;
                }
                Some(None) => {
                    // `_timeMode 1` rows have no legacy `Timing` record; the
                    // source-traced enemy slot clock is their gameplay Host.
                    if let Some(native_slot) = self
                        .sm_cast_slot(uid, combat_slot)
                        .cloned()
                        .and_then(|s| self.enemy_slot_resolve_clock(uid, &s).ok().flatten().map(|_| s))
                    {
                        let h = enemy_sm::EnemyHit {
                            target,
                            mode: cast_mode,
                            extra_hits,
                            split,
                            dtype,
                            proj,
                            reselect: self.enemy_slot_reselect(&native_slot),
                            owner_actions: owner_kind(kind),
                            cast_targets: std::mem::take(&mut self.world.esm[u].heal_cast_targets),
                        };
                        if !owner_kind(kind) {
                            self.enemy_strike_begin(uid, target, extra_hits);
                        }
                        self.world.esm[u].pending = Some(h);
                        match self.enemy_slot_begin_wait(uid, combat_slot) {
                            Ok(true) => {}
                            Ok(false) => self.refuse(crate::backend::Mech::EnemyHitTiming, format!("{}: attached native clock missing", native_slot.path)),
                            Err(why) => self.refuse(crate::backend::Mech::EnemyHitTiming, why),
                        }
                        return;
                    }
                    let path = self.sm_mode(uid).and_then(|m| if combat_slot { m.combat_own.as_ref() } else { m.attack.as_ref() }).map(|s| s.path.clone()).unwrap_or_default();
                    let rec = crate::attack_timing::lookup_path(&path);
                    let why = crate::attack_timing::compile_enemy(rec).err().unwrap_or_default();
                    self.refuse(crate::backend::Mech::EnemyHitTiming, format!("{path}: {why}"));
                }
                None => {}
            }
        }
        // C18: the spell -- ON_SPELL_ON 4 (target valid), ON_SPELL_END 5.
        let slot = if combat_slot { 2 } else { 1 };
        {
            if !self.world.alive[target as usize] {
                return;
            }
            let epoch=self.node_refusal_epoch;
            self.comp_cast_event(uid, slot, 4);
            if self.node_refusal_epoch!=epoch {self.sm_drop_refused_child_work(uid);return;}
        }
        if !owner_kind(kind) {
            self.enemy_strike(uid, target, extra_hits, split, dtype, proj, combat_slot);
        }
        {
            self.comp_cast_event(uid, slot, 5);
        }
    }

    /// C22: cast event `ev` of the enemy skill ability `i`.
    fn skill_event(&mut self, uid: Uid, i: u16, ev: u8) {
        let Some(t) = self.comp_tpl(uid) else { return };
        let path = self.comp_ability(t, i as usize).path.clone();
        let epoch=self.node_refusal_epoch;
        self.comp_skill_cast_event(uid, &path, ev);
        if self.node_refusal_epoch!=epoch {self.sm_drop_refused_child_work(uid);}
    }

    /// C22: interrupt the running cast (the node's `_interruptCurAbility`:
    /// the last attack / combat ability, virtual hook = FinishIfNot
    /// (INTERRUPTED)); the state stays, the cooldowns stay.
    pub(crate) fn interrupt_cast(&mut self, uid: Uid) {
        self.enemy_casting_interrupt_action(uid);
        let u = uid as usize;
        let was = self.world.esm[u].casting;
        if was == 0 {
            return;
        }
        self.world.esm[u].cast_left = Fp::ZERO;
        self.world.esm[u].casting = 0;
        self.world.esm[u].pending = None;
        self.world.esm[u].zero_clip_wait = ZeroClipWait::None;
        self.world.esm[u].native_coroutine_id = None;
        let skill = self.world.esm[u].skill.take();
        if skill.is_some() { self.world.esm[u].skill_hit = false; }
        self.sm_cast_end_host(uid, was, skill, true);
    }

    /// rule engine Ability.FinishIfNot C44-64 invokes the
    /// child's OnCastEnd before UpdateCooldownWhenFinish and both finish
    /// delegates. Standard.OnCastEnd C131 emits event3 before it
    /// returns; only then can Random C44 / Selectable C71
    /// reach parent completion. Keep the actual child receiver bound across
    /// that event. This is the existing bounded M1 slot Host, not the full
    /// Standard/native EH contract. A missing leaf aborts parent completion.
    fn sm_cast_end_host(&mut self, uid: Uid, slot: u8, skill: Option<u16>, emit_slot_event: bool) -> bool {
        let native=self.world.esm[uid as usize];
        let epoch = self.node_refusal_epoch;
        if let Some(i) = skill { self.skill_event(uid, i, 3); }
        else if emit_slot_event { self.comp_cast_event(uid, cast_slot(slot), 3); }
        if self.node_refusal_epoch != epoch {
            self.sm_drop_refused_child_work_in_slot(uid, slot);
            return false;
        }
        if skill.is_none() && self.world.comp[uid as usize].as_ref().is_some_and(|s|s.mode==native.cast_mode){
            if let (Some(strategy),Some(attack))=(native.reset_cd_strategy,self.world.attack[uid as usize]){
                let period=attack.timer.period;
                let state=&mut self.world.esm[uid as usize];
                let group=&mut state.groups[usize::from(slot==COMBAT)];
                if let Some(child)=group.current {
                    let left=&mut group.cooldowns[child as usize];
                    if crate::ability_cooldown::needs_reset(strategy,native.cached_duration,period,*left,self.dt){*left=Fp::ZERO;}
                }else{
                    let left=if slot==COMBAT{&mut state.combat_cd}else{&mut self.world.attack[uid as usize].as_mut().unwrap().timer.remaining};
                    if crate::ability_cooldown::needs_reset(strategy,native.cached_duration,period,*left,self.dt){*left=Fp::ZERO;}
                }
            }
        }
        self.sm_group_finish(uid, slot);
        true
    }

    /// C22 (`1`) Enemy.TriggerEnemySkill for the
    /// owner's skill ability `i` (component index), after the node's
    /// interruption (`interrupt` 1 `_interruptCurAbility`, 2 unless the
    /// running cast is this skill):
    /// * attacking (virtual hook, M1: state ATTACK) and CheckFamilyMask(0) ->
    ///   AttackWrapper.AssignAbility + Cast: the skill casts in the ATTACK
    ///   slot;
    /// * in combat (virtual hook, M1: state COMBAT) and CheckFamilyMask(1) ->
    ///   CombatWrapper.CastWithAssignedSkill: the skill casts in the COMBAT
    ///   slot;
    /// * else CheckFamilyMask(0) and the current state can switch to ATTACK
    ///   (func (state, 2); 假设： MOVE only) ->
    ///   AssignAbility + SwitchState(ATTACK), whose OnEnter casts it.
    /// The cast (AbilityStandard._DoCast, C17/C18): ON_CAST_START 2, the
    /// pre-delay, ON_SPELL_ON 4 / ON_SPELL_END 5, the cast end ON_CAST_END
    /// 3; the slot abilities' cooldowns are not reset. The node path does
    /// not check readiness, the trigger count or DISARMED (the hp listener
    /// of dslntc runs DISARMED).
    pub(crate) fn trigger_enemy_skill(&mut self, uid: Uid, i: usize, interrupt: u8) -> bool {
        self.trigger_enemy_skill_targeted(uid,i,interrupt,self.world.blocked_by[uid as usize])
    }

    /// [STUB TriggerEnemySkill] Preserve the node's actual target for ordinary
    /// literal casts; self-directed area skills must not turn into blocker hits.
    pub(crate) fn trigger_enemy_skill_targeted(&mut self, uid: Uid, i: usize, interrupt: u8, target: Option<Uid>) -> bool {
        let u = uid as usize;
        if !self.sm_enabled(uid) {
            return false;
        }
        let Some(t) = self.comp_tpl(uid) else { return false };
        let path=self.comp_ability(t,i).path.clone();
        if let Some(skill)=self.level.enemies[t].skills.iter().position(|s|matches!(s,crate::enemy_skill::EnemySkillImpl::CastingBuff{plan} if plan.path==path)) {
            if interrupt!=0 {self.interrupt_cast(uid);}
            return self.casting_start(uid,skill,target);
        }
        let crate::component::CKind::SkillCast { family, timing, cooldown, .. } = self.comp_ability(t, i).kind.clone() else { return false };
        let running_this = self.world.esm[u].skill == Some(i as u16);
        // rule engine C52-64: abort caller on failed end.
        if interrupt == 1 || (interrupt == 2 && !running_this) {
            let epoch = self.node_refusal_epoch;
            self.interrupt_cast(uid);
            if self.node_refusal_epoch != epoch { return false; }
        }
        let state = self.world.esm[u].state;
        let slot = if state == ATTACK && family & 1 != 0 {
            ATTACK
        } else if state == COMBAT && family & 2 != 0 {
            COMBAT
        } else if family & 1 != 0 && state == MOVE {
            self.sm_switch(uid, ATTACK);
            ATTACK
        } else {
            return false;
        };
        // 假设： a cast still running without the interrupt flag ends
        // as interrupted (Ability.Cast of the assigned ability).
        // rule engine C52-64: failed old-child completion cannot start a
        // replacement skill after the source call would have aborted.
        let epoch = self.node_refusal_epoch;
        self.interrupt_cast(uid);
        if self.node_refusal_epoch != epoch { return false; }
        let period = cooldown.unwrap_or_else(|| self.world.attack[u].map(|a| a.timer.period).unwrap_or(Fp::ZERO));
        let (dur, pre) = timing.times(period);
        let sm = &mut self.world.esm[u];
        sm.casting = slot;
        sm.cast_left = dur;
        sm.zero_clip_wait = ZeroClipWait::None;
        sm.native_coroutine_id = None;
        sm.first_frame = true;
        sm.first_slot = enemy_sm::SKILL_SLOT;
        sm.skill = Some(i as u16);
        sm.skill_hit = true;
        sm.skill_hit_left = pre;
        let epoch=self.node_refusal_epoch;
        self.skill_event(uid, i as u16, 2);
        if self.node_refusal_epoch!=epoch {return false;}
        // [STUB EnemySkill] Emit once for the owning skill after its real
        // start callbacks succeed; child spell callbacks do not emit starts.
        let me=self.world.uref(uid);
        let target=self.world.blocked_by[u].map(|u|self.world.uref(u));
        let skill_id=self.comp_ability(t,i).path.rsplit('/').next().unwrap_or("").to_string();
        self.emit(Kind::SkillStart,Some(me),target,||Payload::Skill {skill_id,family:"enemy_triggered_cast",trigger:"trigger",sp_pre:Fp::ZERO,sp_post:Fp::ZERO,charges:0,duration:dur,anim:None,cast_ticks:0});
        if self.world.esm[u].skill == Some(i as u16) && (pre <= Fp::ZERO || enemy_sm::is_zero(pre)) {
            // 假设： a zero pre-delay spells in the cast frame.
            self.enemy_skill_spell(uid);
        }
        true
    }

    /// C22: the skill's spell (OnSpellStart 4, the last spell 5).
    fn enemy_skill_spell(&mut self, uid: Uid) {
        let u = uid as usize;
        let Some(i) = self.world.esm[u].skill else { return };
        self.world.esm[u].skill_hit = false;
        self.skill_event(uid, i, 4);
        if self.world.alive[u] && self.world.esm[u].skill == Some(i) {
            self.skill_event(uid, i, 5);
        }
    }

    /// C22: the ability-loop countdown of a running skill cast (cast_left
    /// already counted down): the spell at the pre-delay, then the cast end
    /// (ON_CAST_END 3; a COMBAT-slot cast runs CombatFinishCallback).
    fn skill_cast_tick(&mut self, uid: Uid) {
        let u = uid as usize;
        let dt = self.dt;
        if self.world.esm[u].skill_hit {
            let sm = &mut self.world.esm[u];
            sm.skill_hit_left -= dt;
            if sm.skill_hit_left <= Fp::ZERO || enemy_sm::is_zero(sm.skill_hit_left) {
                self.enemy_skill_spell(uid);
                if !self.world.alive[u] || self.world.esm[u].skill.is_none() {
                    return;
                }
            }
        }
        let sm = &mut self.world.esm[u];
        if !(sm.cast_left <= Fp::ZERO || enemy_sm::is_zero(sm.cast_left)) {
            return;
        }
        let slot = sm.casting;
        sm.casting = 0;
        let Some(i) = sm.skill.take() else { return };
        let epoch=self.node_refusal_epoch;
        self.skill_event(uid, i, 3);
        if self.node_refusal_epoch!=epoch {return;}
        if slot == COMBAT {
            self.world.esm[u].cast_left = Fp::ZERO;
            self.combat_finish(uid);
        }
    }

    /// Host failure propagation for AbilityStandard / BuffToOwner
    ///  (rule engine): no native false/success/finish is
    /// fabricated. Retire translated pending work after a recorded refusal.
    fn sm_drop_refused_child_work(&mut self, uid: Uid) {
        let slot = self.world.esm[uid as usize].casting;
        self.sm_drop_refused_child_work_in_slot(uid, slot);
    }

    /// rule engine FinishIfNot C47-53 already deactivated the child before
    /// OnCastEnd. Use the caller's captured slot, not that cleared casting
    /// field, to retire failed translated work. This is refusal bookkeeping,
    /// not native success: parent/child cooldowns and accepted indices stay.
    fn sm_drop_refused_child_work_in_slot(&mut self, uid: Uid, slot: u8) {
        let sm=&mut self.world.esm[uid as usize];
        sm.pending=None; sm.skill_hit=false; sm.skill=None;
        sm.native_coroutine_id=None; sm.zero_clip_wait=ZeroClipWait::None;
        sm.casting=0; sm.first_frame=false; sm.first_slot=0;
        if slot==ATTACK || slot==COMBAT {sm.groups[usize::from(slot==COMBAT)].current=None;}
    }

    /// C17: the strike of a cast at its pre-delay. False when the target
    /// is not valid any more (dead; `_selectTargetTiming` 1: a new search --
    /// the range target for `_attack`, the blocker for `_combat` -- finds
    /// none): no strike.
    pub(crate) fn enemy_deliver(&mut self, uid: Uid, h: enemy_sm::EnemyHit) -> Result<bool, ()> {
        let u = uid as usize;
        // A6 g9b: AnimatedActionToOwnerAbility with a compiled `_actions` list.
        if let Some(ops) = self.sm_owner_program(uid, h.mode, self.world.esm[u].casting == COMBAT) {
            return self.enemy_deliver_owner_actions(uid, ops);
        }
        // A6 g5b: InstantActionToOwnerAbility / RangedHeal receivers.
        if let Some(ops) = self.sm_instant_owner_program(uid, h.mode, self.world.esm[u].casting == COMBAT) {
            return self.enemy_deliver_instant_owner_actions(uid, ops);
        }
        if let Some(plan) = self.sm_ranged_heal_plan(uid, h.mode, self.world.esm[u].casting == COMBAT) {
            return self.enemy_deliver_ranged_heal(uid, plan, h.cast_targets);
        }
        let target = if h.reselect {
            if self.world.esm[u].casting == COMBAT { self.sm_combat_target(uid) } else { self.enemy_range_target(uid).0 }
        } else {
            Some(h.target).filter(|&t| self.world.alive[t as usize]||self.attack_expands_without_input(uid,h.mode,self.world.esm[u].casting==COMBAT))
        };
        let Some(target) = target else { return Ok(false) };
        // [STUB AbilityStandard.UpdateTargets] The mode trigger is only a
        // readiness query. Cast the selected ability's real target list.
        let targets=match self.enemy_attack_payload_targets(uid,target,h.mode,self.world.esm[u].casting==COMBAT){
            Ok(targets) if !targets.is_empty()=>targets,
            Ok(_)=>return Ok(false),
            Err(why)=>{self.refuse(crate::backend::Mech::Component,why);self.sm_drop_refused_child_work(uid);return Err(());}
        };
        // OnSpellStart:100 captures this ability's list before
        // OnEvent(4) and owner callbacks can change the current mode.
        let normal_buffs = {
            self.enemy_cast_receiver(uid,h.mode,self.world.esm[u].casting == COMBAT)
                // Review round 4: a RangedAttack slot's own list too (its
                // projectile carries it, Payload::Packet own_buffs).
                .filter(|s| matches!(s.kind, SlotKind::Melee | SlotKind::Ranged(_)))
                .map(|s| self.comp_normal_attack_buffs(uid, &s.path))
        };
        // C18: OnSpellStart -> ON_SPELL_ON 4; the last spell -> ON_SPELL_END 5.
        let slot = cast_slot(self.world.esm[u].casting);
        let epoch=self.node_refusal_epoch;
        self.comp_cast_event(uid, slot, 4);
        if self.node_refusal_epoch!=epoch {self.sm_drop_refused_child_work(uid);return Err(());}
        if !self.world.alive[u] {return Ok(true);}
        // AnimatedActionToOwnerAbility.OnSpellStart calls the
        // base spell, then runs _actions on source/target=owner. An explicit
        // empty/null list is a real successful cast with no damage action.
        if !h.owner_actions {
            let combat_cast = self.world.esm[u].casting == COMBAT;
            self.enemy_strike_targets_with_buffs(uid, &targets, h.extra_hits, h.split, h.dtype, h.proj, combat_cast, normal_buffs);
        }
        let epoch=self.node_refusal_epoch;
        self.comp_cast_event(uid, slot, 5);
        if self.node_refusal_epoch!=epoch {self.sm_drop_refused_child_work(uid);return Err(());}
        Ok(true)
    }

    /// A6 g9b: the compiled `_actions` of the cast's actual receiver when it is
    /// an admitted AnimatedActionToOwnerAbility slot.
    fn sm_owner_program(&self, uid: Uid, mode: u8, combat: bool) -> Option<std::sync::Arc<Vec<crate::nodes::Op>>> {
        let slot = self.enemy_cast_receiver(uid, mode, combat).filter(|s| s.kind == SlotKind::OwnerActionList)?;
        let t = self.world.enemy[uid as usize]?.template as usize;
        self.level.enemies[t].comp.owner_action_programs.get(&slot.path)?.as_ref().ok().cloned()
    }

    /// A6 g9b: AnimatedActionToOwnerAbility.OnSpellStart f40070 at the
    /// cast's spell point. L31-35 AbilityStandard.OnSpellStart 5ffc20: the
    /// admitted profile has `_allowNoTarget` 1, `_selectTargetTiming` 0 and
    /// `_interuptIfTargetDead` 0, so no target re-validation applies (the
    /// owner is alive: this runs from its own ability tick). C18 events 4 / 5
    /// keep the order of the empty OwnerActions path. L36-43: ability /
    /// target / source = owner. L88-90: RunActions(_actions, 2, blackboard);
    /// its result is discarded and the spell returns true (L93).
    fn enemy_deliver_owner_actions(&mut self, uid: Uid, ops: std::sync::Arc<Vec<crate::nodes::Op>>) -> Result<bool, ()> {
        let u = uid as usize;
        let slot = cast_slot(self.world.esm[u].casting);
        let epoch = self.node_refusal_epoch;
        self.comp_cast_event(uid, slot, 4);
        if self.node_refusal_epoch != epoch { self.sm_drop_refused_child_work(uid); return Err(()); }
        if !self.world.alive[u] { return Ok(true); }
        let cx = crate::systems::nodes::Ctx { source: Some(uid), target: Some(uid), ..Default::default() };
        let epoch = self.node_refusal_epoch;
        self.run_list(&cx, &ops);
        if self.node_refusal_epoch != epoch { self.sm_drop_refused_child_work(uid); return Err(()); }
        let epoch = self.node_refusal_epoch;
        self.comp_cast_event(uid, slot, 5);
        if self.node_refusal_epoch != epoch { self.sm_drop_refused_child_work(uid); return Err(()); }
        Ok(true)
    }

    /// A6 g5b: the compiled `_actions` of an admitted
    /// InstantActionToOwnerAbility receiver.
    fn sm_instant_owner_program(&self, uid: Uid, mode: u8, combat: bool) -> Option<std::sync::Arc<Vec<crate::nodes::Op>>> {
        let slot = self.enemy_cast_receiver(uid, mode, combat).filter(|s| s.kind == SlotKind::InstantOwnerActions)?;
        let t = self.world.enemy[uid as usize]?.template as usize;
        self.level.enemies[t].comp.instant_owner_action_programs.get(&slot.path)?.as_ref().ok().cloned()
    }

    /// A6 g5b: AbilityStandard.<_DoCast>d__86.MoveNext 6113b0 state 1 after
    /// the EmptyAbility pre-delay step: OnSpellStart (slot 81) =
    /// InstantActionToOwnerAbility.OnSpellStart f4d990 -- ChangeGuard
    /// ability / target / source = owner, RunActions(_actions, 2, blackboard),
    /// returns true -- then ExecuteSpell 5fd3d0 OnEvent(4) and the coroutine's
    /// OnEvent(5). The actions run BEFORE event 4 (unlike the animated
    /// AnimatedActionToOwnerAbility path). The admitted slot has no
    /// behaviour sibling, so events 4 / 5 have no Host on a dead owner
    /// [猜想: m_behaviours is empty for it].
    fn enemy_deliver_instant_owner_actions(&mut self, uid: Uid, ops: std::sync::Arc<Vec<crate::nodes::Op>>) -> Result<bool, ()> {
        let u = uid as usize;
        let slot = cast_slot(self.world.esm[u].casting);
        let cx = crate::systems::nodes::Ctx { source: Some(uid), target: Some(uid), ..Default::default() };
        let epoch = self.node_refusal_epoch;
        self.run_list(&cx, &ops);
        if self.node_refusal_epoch != epoch { self.sm_drop_refused_child_work(uid); return Err(()); }
        if !self.world.alive[u] { return Ok(true); }
        let epoch = self.node_refusal_epoch;
        self.comp_cast_event(uid, slot, 4);
        if self.node_refusal_epoch != epoch { self.sm_drop_refused_child_work(uid); return Err(()); }
        if !self.world.alive[u] { return Ok(true); }
        let epoch = self.node_refusal_epoch;
        self.comp_cast_event(uid, slot, 5);
        if self.node_refusal_epoch != epoch { self.sm_drop_refused_child_work(uid); return Err(()); }
        Ok(true)
    }

    /// A6 g5b: the compiled plan of an admitted RangedHeal receiver.
    fn sm_ranged_heal_plan(&self, uid: Uid, mode: u8, combat: bool) -> Option<std::sync::Arc<crate::enemy_ranged_heal_slot::Plan>> {
        let slot = self.enemy_cast_receiver(uid, mode, combat).filter(|s| s.kind == SlotKind::RangedHeal)?;
        let t = self.world.enemy[uid as usize]?.template as usize;
        self.level.enemies[t].comp.ranged_heal_plans.get(&slot.path)?.as_ref().ok().cloned()
    }

    /// A6 g5b: AbilityStandard.UpdateTargets 600720 for a RangedHeal slot:
    /// `_selectTargetSource` 1 -> `_selector.FindTargets(owner)` (the ability's
    /// own selector; post filter 3 = lowest HP ratio first, injured only;
    /// maxNum from `max_target` / `_maxNum`). None on a selector refusal.
    pub(crate) fn ranged_heal_update_targets(&mut self, uid: Uid, path: &str) -> Option<crate::enemy_ranged_heal_slot::CastTargets> {
        let t = self.world.enemy[uid as usize]?.template as usize;
        let plan = self.level.enemies[t].comp.ranged_heal_plans.get(path)?.as_ref().ok().cloned()?;
        let epoch = self.node_refusal_epoch;
        match self.find_selector_targets_rng(uid, uid, &plan.selector, &[]) {
            Ok(v) if self.node_refusal_epoch == epoch => match crate::enemy_ranged_heal_slot::CastTargets::from_slice(&v) {
                Some(t) => Some(t),
                None => { self.refuse(crate::backend::Mech::EnemyStateMachine, format!("{path}: RangedHeal cast list above {}", crate::enemy_ranged_heal_slot::MAX_CAST_TARGETS)); None }
            },
            Ok(_) => None,
            Err(why) => { self.refuse(crate::backend::Mech::Component, format!("{path}: RangedHeal UpdateTargets: {why}")); None }
        }
    }

    /// A6 g5b: RangedHeal spell (AbilityStandard.ExecuteSpell 5fd3d0):
    /// OnEvent(4); DoCastOnTargets 5fc6a0 over the cast-start m_castTargets
    /// that are still valid -> RangedHeal.OnCastOnTarget f6bfa0 per target
    /// (the base cast-on-target event, then CreateProjectile from the owner);
    /// m_isDmgOrHealAbility -> OnOutputAttackOrHeal (SP bit 2 and the casting
    /// output event, as the ordinary ranged packet); OnEvent(5) (_DoCast).
    /// GetEventActions f6bc80 is null: nothing heals at the spell itself.
    /// [猜想] A cast whose targets all became invalid before the spell ends
    /// without its spell events (AbilityStandard.OnSpellStart 5ffc20 target
    /// check with `_allowNoTarget` 0), like the ordinary empty-target spell.
    fn enemy_deliver_ranged_heal(&mut self, uid: Uid, plan: std::sync::Arc<crate::enemy_ranged_heal_slot::Plan>, cast: crate::enemy_ranged_heal_slot::CastTargets) -> Result<bool, ()> {
        let u = uid as usize;
        let targets: Vec<Uid> = cast.as_slice().iter().copied().filter(|&x| self.world.alive[x as usize]).collect();
        if targets.is_empty() { return Ok(false); }
        let Some(spec) = self.projectile_spec(&plan.projectile) else {
            self.refuse(crate::backend::Mech::EnemyHitTiming, format!("RangedHeal projectile {} speed source missing", plan.projectile));
            self.sm_drop_refused_child_work(uid);
            return Err(());
        };
        let slot = cast_slot(self.world.esm[u].casting);
        let epoch = self.node_refusal_epoch;
        self.comp_cast_event(uid, slot, 4);
        if self.node_refusal_epoch != epoch { self.sm_drop_refused_child_work(uid); return Err(()); }
        if !self.world.alive[u] { return Ok(true); }
        let mut cast_any = false;
        for target in targets {
            if !self.world.alive[u] { break; }
            if !self.world.alive[target as usize] { continue; }
            self.ability_cast_target_event(uid, target, Some(target));
            if !self.world.alive[u] { break; }
            if !self.world.alive[target as usize] { continue; }
            // ApplyHeal.PreprocessForProjectile 11571d0: launch-time atk cache.
            let cached_atk = self.world.stats[u].atk;
            self.spawn_projectile(spec.clone(), Some(uid), target, self.world.pos[u],
                crate::systems::projectile::Payload::EnemyRangedHeal { scale: plan.heal_scale, cached_atk });
            cast_any = true;
        }
        if cast_any && self.world.alive[u] {
            self.enemy_recover_sp(uid, 2);
            self.casting_output_event(uid);
        }
        let epoch = self.node_refusal_epoch;
        self.comp_cast_event(uid, slot, 5);
        if self.node_refusal_epoch != epoch { self.sm_drop_refused_child_work(uid); return Err(()); }
        Ok(true)
    }
}

impl<S: Sink> Battle<S> {
    /// C12-E refusals of an enemy template's state-machine slots: no
    /// UnitMode (the C11 slot runs instead), a slot of a class M1 does not
    /// cast, an ATTACK slot without a Spine clip (its cast length -- the
    /// ranged stop -- is unknown).
    pub(crate) fn sm_refusals(&self, t: usize) -> Vec<String> {
        let key = &self.level.enemies[t].key;
        let Some(modes) = self.sm_modes.get(t) else { return Vec::new() };
        if modes.is_empty() {
            return vec![format!("{key}: no UnitMode (C11 attack slot)")];
        }
        let mut out = Vec::new();
        // C17 #2: a slot without a clip casts for the cooldown when its
        // timing compiles (`4`).
        let noclip = true;
        let clip_ready = |s: &enemy_sm::Slot| s.clip.is_some_and(|c| c != Fp::ZERO || (s.timing.is_some()));
        let timing_ready = |s: &enemy_sm::Slot| s.timing.is_some_and(|t| true);
        // A6 g9d: the mode's attached native clock (enemy_slot_clock::for_slot,
        // `_timeMode` 1 / 2) determines the cast length and hit point of a
        // clip-less slot: m_attackTime = get_cooldown f91d60 when
        // GetAnimationTime fails (UpdatePlaybackSpeed f91530 L68-77).
        let clock_ready = |s: &enemy_sm::Slot, mode: usize| crate::enemy_slot_clock::for_slot(&s.path, s.class, mode).ok().flatten().is_some();
        // A6 g9b: an admitted owner-action slot whose `_actions` did not
        // compile (CompPlan::owner_action_programs) is refused here, once.
        let program_err = |s: &enemy_sm::Slot| match self.level.enemies[t].comp.owner_action_programs.get(&s.path) {
            Some(Ok(_)) => None,
            Some(Err(why)) => Some(why.clone()),
            None => Some("_actions program not compiled".to_string()),
        };
        // A6 g5b: the InstantActionToOwnerAbility program / RangedHeal plan.
        let instant_err = |s: &enemy_sm::Slot| match self.level.enemies[t].comp.instant_owner_action_programs.get(&s.path) {
            Some(Ok(_)) => None,
            Some(Err(why)) => Some(why.clone()),
            None => Some("_actions program not compiled".to_string()),
        };
        let heal_err = |s: &enemy_sm::Slot| match self.level.enemies[t].comp.ranged_heal_plans.get(&s.path) {
            Some(Ok(_)) => None,
            Some(Err(why)) => Some(why.clone()),
            None => Some("RangedHeal plan not compiled".to_string()),
        };
        for (i, m) in modes.iter().enumerate() {
            // C14: a self-disarmed mode never casts its slots -- no cast
            // length is needed (an unknown slot class still refuses).
            let never = m.self_disarmed;
            if let Some(a) = &m.attack {
                // A fully compiled literal ordinary cast owns this exact
                // attack path; the older FSM slot is no second producer.
                let literal = self.level.enemies[t].comp.abilities.iter().any(|ability|
                    ability.path == a.path && ability.mode == Some(i as u8)
                    && matches!(&ability.kind, crate::component::CKind::CastingComponent { plan }
                        if plan.attack_triggered && plan.enabled));
                if !literal { match &a.kind {
                    SlotKind::Refused(c) => out.push(match &a.group_refusal { Some(why) => format!("{key}: mode {i} _attack {c}: {why}"), None => format!("{key}: mode {i} _attack {c}") }),
                    SlotKind::RandomGroup => {},
                    SlotKind::OwnerActionList if program_err(a).is_some() => out.push(format!("{key}: mode {i} _attack {}: {}", a.class, program_err(a).unwrap_or_default())),
                    SlotKind::RangedHeal if heal_err(a).is_some() => out.push(format!("{key}: mode {i} _attack {}: {}", a.class, heal_err(a).unwrap_or_default())),
                    _ if !clip_ready(a) && !never && !(timing_ready(a)) && !clock_ready(a, i) => out.push(format!("{key}: mode {i} _attack {} no Spine clip (cast length)", a.path)),
                    _ => {}
                } }
            }
            {
                // C13: `_combat` only; a casting slot needs its clip (the
                // cast length gates the next pick and the escape).
                match m.combat_own.as_ref() {
                    Some(c) if self.level.enemies[t].comp.abilities.iter().any(|ability|
                        ability.path == c.path && ability.mode == Some(i as u8)
                        && matches!(&ability.kind,crate::component::CKind::CastingComponent {plan}
                            if plan.attack_triggered && plan.enabled)) => {},
                    Some(c) => match &c.kind {
                        SlotKind::Refused(k) => out.push(match &c.group_refusal { Some(why) => format!("{key}: mode {i} _combat {k}: {why}"), None => format!("{key}: mode {i} _combat {k}") }),
                        SlotKind::OwnerActionList if program_err(c).is_some() => out.push(format!("{key}: mode {i} _combat {}: {}", c.class, program_err(c).unwrap_or_default())),
                        SlotKind::InstantOwnerActions if instant_err(c).is_some() => out.push(format!("{key}: mode {i} _combat {}: {}", c.class, instant_err(c).unwrap_or_default())),
                        SlotKind::RangedHeal if heal_err(c).is_some() => out.push(format!("{key}: mode {i} _combat {}: {}", c.class, heal_err(c).unwrap_or_default())),
                        SlotKind::Melee | SlotKind::Ranged(_) | SlotKind::OwnerActions | SlotKind::OwnerActionList if !clip_ready(c) && !never && !(timing_ready(c)) && !clock_ready(c, i) => out.push(format!("{key}: mode {i} _combat {} no Spine clip (cast length)", c.path)),
                        _ => {}
                    },
                    None => {}
                }
            }
        }
        out
    }
}
