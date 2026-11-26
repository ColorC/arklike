//! P3 mystic casters: the charge action and the charge release
//! (crate::mystic_charge for the spec references).
use super::combat::OP_ATTACK;
use crate::{battle::Battle, event::Sink, fp::Fp, world::{OpCast, OpHit, Uid}};
use std::sync::Arc;

impl<S: Sink> Battle<S> {
    /// The hosted MultiChargeRangedAttack of the operator's current mode and
    /// the group's max charges (blackboard "times", else `_maxChargeTimes`).
    pub(crate) fn mystic_slot(&self, o: Uid) -> Option<(&'static crate::mystic_charge::Slot, u32)> {
        let m = self.character_attack_mode(o).ok()?;
        let s = m.slot("_attack").ok()??;
        if m.slot("_attackTrigger").ok()??.class != "SelectorOrAlwaysTrigger" { return None; }
        let op = self.world.op[o as usize].as_ref()?;
        let char_id = &self.ops[op.template as usize].char_id;
        let path = match s.class.as_str() {
            "MultiChargeRangedAttack" => s.path.as_str(),
            // veen: crate::mystic_charge::merge_select. The merged-ball
            // config wins while charges >= the listener's threshold (its
            // buff is held); without a target its trigger fails and the
            // base config (SelectorOrAlwaysTrigger) charges, so the charge
            // action is the same either way.
            "AbilitySelectableGroup" => {
                let (merged, base, l) = crate::mystic_charge::merge_select(char_id, &s.path)?;
                let thr = self.mystic_listener_threshold(o, l)?;
                if self.trait_charge_count(o) >= thr { merged } else { base }
            }
            _ => return None,
        };
        let slot = crate::mystic_charge::slot(char_id, path)?;
        if !slot.hosted() { return None; }
        // [STUB] module doc: a talent feeding the charge abilities (stored
        // energy damage, ex charges "times_2") is not read; those operators
        // keep their literal talent hosts (talent_small_a EnergyDamage,
        // talent_misc EliteEnergy / StoredSarkaz).
        if crate::mystic_charge::talent_fed(&self.ops[op.template as usize]) { return None; }
        // Group: DoSetData f70060; direct: the ability's DoSetData f44710.
        let fallback = if slot.use_group == Some(1) { slot.group.as_ref()?.max_charge_times } else { slot.charge.as_ref()?.max_charge_times };
        let max = self.trait_charge_max(o).or_else(|| fallback.map(|n| n.max(0) as u32))?;
        Some((slot, max))
    }

    /// veen: the AbilitySelectableGroup config the mystic host casts (0 the
    /// merged-ball slot while charges >= the listener threshold, else 1 the
    /// base slot; crate::mystic_charge::merge_select).
    pub(crate) fn mystic_group_child(&self, o: Uid) -> Option<usize> {
        self.mystic_slot(o)?;
        let s = self.character_attack_mode(o).ok()?.slot("_attack").ok()??;
        if s.class != "AbilitySelectableGroup" { return None; }
        let op = self.world.op[o as usize].as_ref()?;
        let (_, _, l) = crate::mystic_charge::merge_select(&self.ops[op.template as usize].char_id, &s.path)?;
        Some(if self.trait_charge_count(o) >= self.mystic_listener_threshold(o, l)? { 0 } else { 1 })
    }

    /// ChargeTimeListener threshold (_CheckCondition 100b400): the group
    /// blackboard's `_chargeTimeBlackboardKey` (the trait blackboard fed by
    /// `_feedData`; only "merge_cnt" is read here) or `_chargeTimeThreshold`.
    fn mystic_listener_threshold(&self, o: Uid, l: &crate::mystic_charge::Listener) -> Option<u32> {
        match l.bb_key.as_deref() {
            Some("merge_cnt") => self.trait_charge_merge(o).or_else(|| l.threshold.map(|n| n.max(0) as u32)),
            Some("" | "_") | None => l.threshold.map(|n| n.max(0) as u32),
            Some(_) => None,
        }
    }

    /// MultiChargeRangedAttack.CastToTarget f5f330 without a valid target:
    /// CanAlwaysTrigger (the group not full, f70d00) -> a charge action at
    /// the owner, playing `_chargeAnimKey` (GetAnimKey f5f7e0) with the
    /// slot's timing (attack_timing `charge`); the attack cooldown restarts
    /// as for any cast.
    pub(crate) fn mystic_charge_start(&mut self, uid: Uid) -> bool {
        let Some((_, max)) = self.mystic_slot(uid) else { return false };
        if self.trait_charge_count(uid) >= max { return false; }
        let u = uid as usize;
        let ti = self.world.op[u].as_ref().expect("op").template as usize;
        let char_id = self.ops[ti].char_id.clone();
        let mode = self.world.comp[u].as_ref().filter(|c| c.mode_present && c.mode_known).map(|c| c.mode as usize);
        let rec = match mode.ok_or_else(|| format!("{char_id}: native current mode source unknown"))
            .and_then(|m| crate::attack_timing::record_for_slot(&char_id, m, false)) {
            Ok(Some(r)) => r,
            Ok(None) => return false,
            Err(why) => { self.refuse(crate::backend::Mech::OperatorHitTiming, why); return false; }
        };
        let (Some(charge), Some(cast_rec)) = (rec.charge.as_ref(), rec.charge_cast()) else {
            self.refuse(crate::backend::Mech::AttackCastTiming, format!("{char_id}: MultiChargeRangedAttack charge clip missing (attack_timing charge)"));
            return false;
        };
        let source = match self.character_attack_mode(uid).and_then(|m| m.slot("_attack")).and_then(|s| s.ok_or("actual casting Ability reference missing".into())) {
            Ok(s) => s,
            Err(why) => { self.refuse(crate::backend::Mech::AttackCastTiming, why); return false; }
        };
        let strategy = match crate::ability_cooldown::strategy(&source.path, &source.class) {
            Ok(s) => s,
            Err(why) => { self.refuse(crate::backend::Mech::AttackCastTiming, why); return false; }
        };
        let allow_no_target = crate::ability_cooldown::allow_no_target(&source.path, &source.class);
        let up = self.world.op[u].as_ref().is_some_and(|o| o.range_dir == crate::snapshot::Direction::Up);
        let body_down = self.world.native_facing[u].body_direction == crate::facing::Direction::Down;
        let tm = match crate::attack_timing::compile_directions(Some(&cast_rec), up, None, Some(body_down)) {
            Ok(tm) => tm,
            Err(why) => { self.refuse(crate::backend::Mech::OperatorHitTiming, format!("{char_id}: charge action: {why}")); return false; }
        };
        // AttackState.OnEnter -> _StartAttack(true) on a state entry (C17).
        let first_attack = self.world.op_state[u] != OP_ATTACK;
        self.world.op_state[u] = OP_ATTACK;
        let mut atk = self.world.attack[u].expect("attack comp");
        let interval = atk.timer.period;
        let (dur, pre) = tm.times_first(interval, first_attack);
        atk.timer.next();
        self.world.attack[u] = Some(atk);
        if self.op_attack_start_frame.len() <= u { self.op_attack_start_frame.resize(u + 1, None); }
        self.op_attack_start_frame[u] = Some(self.frame);
        self.op_cast_anim.insert(uid, charge.anim_key.as_str());
        self.op_cast_clip_time.remove(&uid);
        // The charge action's target is the owner; its spell has no damage
        // packet (CreateProjectile f5f500 returns null).
        let hit = OpHit { recover_sp: false, selector: None, replacement_targets: None, input_target: uid, targets: vec![uid], times: 0, scale: Fp::ONE, dtype: atk.damage_type, healer: false, cc: vec![], proj: None, reselect: None, area: None };
        let mut c = OpCast { cached_duration: dur, reset_cd_strategy: strategy, cast_mode: self.world.comp[u].as_ref().map(|s| s.mode), state: OP_ATTACK, slot: 1, replacement: None, spells_done: 0, allow_no_target, finish_reason: 0, cast_left: dur, hit_left: if pre > Fp::ZERO { tm.pre_wait(interval, first_attack, pre, self.dt) } else { pre }, escape: tm.escape, hit: Some(hit), more: vec![], again: None, strike_co: None, strike_due: false, end_due: false, charge: true };
        if pre <= Fp::ZERO {
            self.mystic_charge_spell(uid);
            c.hit = None;
            c.spells_done = 1;
        }
        if c.cast_left > Fp::ZERO {
            c.strike_co = Some(self.queue_strike_coroutine(crate::common_ability::NativeCoroutineTarget::OperatorStrike(uid)));
            self.world.op_cast[u] = Some(c);
        } else {
            let reason = c.finish_reason;
            self.finish_replacement_cast(uid, &mut c, reason);
        }
        true
    }

    /// OnCastOnTarget f5fbb0 of a charge action: AbilityChargeableGroup.
    /// Charge(1) f6fe50 (m_chargeTimes += 1; the action only starts below max).
    pub(crate) fn mystic_charge_spell(&mut self, uid: Uid) {
        let n = self.trait_charge_count(uid);
        self.trait_charge_set(uid, n + 1);
    }

    /// ChargeRangedAttack.CreateProjectile f443f0 at the attack's event: one
    /// projectile per stored charge from `_mountPointForProjectiles[i]` at the
    /// main projectile's target, when the count <= the list's length; then
    /// SetChargeTimes(0). The projectile is the charge ability's
    /// `_projectileKey`; the payload is the main projectile's (attack scale 1
    /// merged with the slot's 1, MergeAtkScale f44b70).
    /// 猜想： the charge projectiles are created after the main one (both wait
    /// for the same attack event; the dispatch order is not read).
    pub(crate) fn mystic_charge_release(&mut self, uid: Uid, spec: &Arc<crate::nodes::ProjSpec>, target: Uid, payload: crate::systems::projectile::Payload, cc: &[crate::buff::SpecId], force: Option<Fp>) {
        let Some((slot, _)) = self.mystic_slot(uid) else { return };
        let n = self.trait_charge_count(uid) as usize;
        let charge = slot.charge.as_ref().expect("hosted charge ability");
        let points = &charge.special_points;
        // MergeableChargeRangeAttack.CreateProjectile f50cd0: n / m merged
        // projectiles, then n % m single ones, from consecutive mount points
        // (m = blackboard "merge_cnt" or `_mergeSize`, at least 1; DoSetData
        // f51130). A merged one is `_mergeProjectileKey` (GetProjectileKey
        // f514f0) with attack scale m in place of the ability's
        // (GetProjectileActions f513d0); `_mergedActiveBuffs` (GetActiveBuffs
        // f51360) are not hosted (veen_t_2_merged has no modifiers at E0).
        let merge = (charge.class == "MergeableChargeRangeAttack")
            .then(|| self.trait_charge_merge(uid).map(|m| m as usize).or(charge.merge_size.map(|m| m.max(0) as usize)).unwrap_or(1).max(1));
        let (merged, single) = merge.map_or((0, n), |m| (n / m, n % m));
        if merged + single == 0 || merged + single > points.len() { return; }
        let mut specs = Vec::new();
        for (k, count) in [(charge.merge_projectile_key.as_deref(), merged), (charge.projectile_key.as_deref(), single)] {
            if count == 0 { continue; }
            let key = k.expect("hosted charge projectile");
            let s = if key == spec.key { spec.clone() } else {
                match self.mystic_charge_spec(uid, key) {
                    Some(s) => s,
                    None => { self.refuse(crate::backend::Mech::OperatorHitTiming, format!("{key}: charge projectile speed missing")); return; }
                }
            };
            specs.push((s, count, specs.is_empty() && merged > 0));
        }
        self.small_c_note_charge_release(uid, n as u32);
        let mut points = points.iter();
        for (s, count, is_merged) in specs {
            let pl = if is_merged { mystic_scaled(&payload, Fp::from_int(merge.unwrap_or(1) as i64)) } else { payload.clone() };
            for p in points.by_ref().take(count) {
                self.spawn_unit_projectile_from(s.clone(), uid, target, pl.clone(), *p);
                self.tag_projectile_cc(cc);
                self.small_c_tag_projectile(force);
            }
        }
        self.trait_charge_set(uid, 0);
    }

    /// The charge ability's own projectile (prefab speed, the operator's
    /// projectile hit plan when it is for this key), cached as attack_projectile.
    fn mystic_charge_spec(&mut self, uid: Uid, key: &str) -> Option<Arc<crate::nodes::ProjSpec>> {
        let t = self.world.op[uid as usize].as_ref()?.template as usize;
        let cache = format!("{key}#op{t}");
        if let Some(s) = self.proj_specs.get(&cache) { return s.clone(); }
        let hits = self.ops[t].attack_hits.clone().filter(|h| h.key == key);
        let spec = crate::prefab::get().projectiles.get(key).and_then(|x| x.speed).filter(|v| *v > 0.0)
            .map(|v| Arc::new(crate::nodes::ProjSpec { key: key.to_string(), speed: Fp::from_data(v), area: None, actions: Vec::new(), reached_actions: Vec::new(), hits }));
        self.proj_specs.insert(cache, spec.clone());
        spec
    }
}

/// A merged projectile's packet: the release payload with its attack times
/// the merge size (GetProjectileActions f513d0 ApplyAtkScale(m)).
fn mystic_scaled(p: &crate::systems::projectile::Payload, k: Fp) -> crate::systems::projectile::Payload {
    use crate::systems::projectile::{PacketAtk, Payload};
    let mut p = p.clone();
    if let Payload::Packet { atk, .. } = &mut p {
        *atk = match *atk { PacketAtk::Cached(a) => PacketAtk::Cached(a.mul(k)), PacketAtk::Live { scale } => PacketAtk::Live { scale: scale.mul(k) } };
    }
    p
}
