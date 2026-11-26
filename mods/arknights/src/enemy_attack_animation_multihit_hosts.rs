//! [STUB AbstractAnimatedAbility/MultiMeleeAttack] Authored attack clips and
//! object-local fields. Combat execution uses the ordinary casting Host.
pub(crate) fn merge_fields(fields: &mut crate::enemy_casting_buff::FieldFile) {
    let mut incoming: crate::enemy_casting_buff::FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_attack_animation_multihit_hosts_fields.json"))
    .expect("attack animation and multihit fields");
    // [STUB MultiMeleeAttack] Ordinary mode slots use the same authored
    // _animKey, _splitDamage and OnAttack list as skill-owned melee casts.
    // Sparse prefab options omit explicit zeros; restore the actual asset
    // fields rather than assigning an animation or multiplier in the Host.
    let ordinary: crate::enemy_casting_buff::FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_multi_melee_animation_hosts_fields.json"))
    .expect("ordinary multi melee fields");
    for (key, rows) in ordinary.enemies {
        incoming.enemies.entry(key).or_default().extend(rows);
    }
    incoming.templates.extend(ordinary.templates);
    for (key, clips) in ordinary.animations {
        incoming.animations.entry(key).or_default().extend(clips);
    }
    for (key, components) in incoming.enemies {
        let current = fields.enemies.entry(key).or_default();
        for component in components {
            current.retain(|old| old.component_index != component.component_index);
            current.push(component);
        }
    }
    fields.templates.extend(incoming.templates);
    for (key, clips) in incoming.animations {
        fields.animations.entry(key).or_default().extend(clips);
    }
}

/// [STUB MultiMeleeAttack.OnWaitForTriggerDelta/CheckAnotherSpell]
/// Each authored spell stays a separate attack packet. The event-list branch
/// waits for each OnAttack; the timer branch uses _triggerDelta * animScale.
/// The handbook supplies the count/scale through the ordinary skill board.
#[derive(Debug)]
pub(crate) enum MeleeSchedule {
    Events(Vec<crate::fp::Fp>),
    Timer(crate::fp::Fp),
}

pub(crate) fn melee_schedule(
    prefab: &str,
    a: &crate::prefab::Comp,
    count: u32,
    period: crate::fp::Fp,
    board_interval: Option<f64>,
) -> Result<Option<MeleeSchedule>, String> {
    use crate::fp::Fp;
    if a.class != "MultiMeleeAttack" {
        return Ok(None);
    }
    if count == 0 {
        return Err("MultiMeleeAttack zero spell count".into());
    }
    if !matches!(a.opt_i64("_timeMode"), 0 | 1 | 2 | 3) {
        return Err("MultiMeleeAttack time mode unsupported".into());
    }
    if [
        "_refreshTimesOnCastStart",
        "_refreshTimesOnCheckAnotherSpell",
        "_refreshInputTargetOnCheckSpell",
    ]
    .iter()
    .any(|key| a.opt_i64(key) != 0)
        || a.opts
            .get("_refreshInputTargetTrigger")
            .is_some_and(|v| !v.is_null())
    {
        return Err("MultiMeleeAttack dynamic count/input refresh Host unsupported".into());
    }
    let scale = if a.opt_i64("_timeMode") == 0 {
        let (clip, _) = crate::enemy_casting_buff::animation(prefab, a.opt_str("_animKey"))
            .filter(|(clip, _)| *clip > Fp::ZERO)
            .ok_or("MultiMeleeAttack scaling clip missing")?;
        let maximum = a
            .opts
            .get("_maxAnimScale")
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite())
            .ok_or("MultiMeleeAttack animation scale missing")?;
        let scale = period.div(clip).max(Fp::from_ratio(1, 10));
        if maximum >= 0. {
            scale.min(Fp::from_data(maximum))
        } else {
            scale
        }
    } else {
        Fp::ONE
    };
    if a.opt_i64("_waitAttackEventForAllAttacks") == 0 {
        // [STUB MultiMeleeAttack] Duration-bound pulls use the literal board's
        // hit_interval; ordinary attacks use their serialized trigger delta.
        // Keep timer cadence on Plan.hit_interval, independent of event lists.
        let delta = board_interval
            .or_else(|| a.opts.get("_triggerDelta").and_then(|v| v.as_f64()))
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or("MultiMeleeAttack trigger delta missing/invalid")?;
        return Ok(Some(MeleeSchedule::Timer(Fp::from_data(delta).mul(scale))));
    }
    let times = {
        if a.opt_i64("_waitForAttackEvent") == 0 {
            return Err("MultiMeleeAttack mixed first-delay/event branch unsupported".into());
        }
        let times = crate::enemy_casting_buff::animation_events(prefab, a.opt_str("_animKey"))
            .ok_or("MultiMeleeAttack attack events missing")?;
        if times.len() < count as usize {
            return Err("MultiMeleeAttack attack event count missing".into());
        }
        times
            .into_iter()
            .take(count as usize)
            .map(|at| at.mul(scale))
            .collect::<Vec<_>>()
    };
    if times.windows(2).any(|w| w[0] > w[1]) {
        return Err("MultiMeleeAttack unordered attack events".into());
    }
    Ok(Some(MeleeSchedule::Events(times)))
}

#[cfg(all(test, feature = "repo-tests"))]
#[path = "../../ak_game/tests/support/text_enemy_attack_animation_multihit_hosts_runtime.rs"]
mod tests;

#[cfg(all(test, feature = "repo-tests"))]
#[path = "../../ak_game/tests/support/text_enemy_multi_melee_animation_hosts_runtime.rs"]
mod ordinary_tests;
