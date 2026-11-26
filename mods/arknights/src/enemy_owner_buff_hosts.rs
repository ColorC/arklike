//! [STUB CheckAbnormalCombo] Literal status condition for owner cast effects.
//! Sleeping, sheltering and isolation use the same enabled Buff sources and
//! immunity counters as the ordinary abnormal-state queries.
use crate::{
    nodes::{Op, Role},
    prefab::EnemyPrefab,
};

pub(crate) fn has_target_host(p: &EnemyPrefab, path: &str) -> bool {
    p.at(path)
        .any(|c| c.class == "AnimatedActionToTargetAbility")
        && p.at(path).any(|c| c.class == "BuffToOwner")
}

pub(crate) fn combo(at: Role, value: &serde_json::Value, unset: bool) -> Result<Op, String> {
    Ok(Op::CheckCombo {
        at,
        combo: crate::combo_immune::value(value)?,
        unset,
    })
}

/// [STUB AnimatedActionToTargetAbility/ThreePartChannelingAnimation]
/// "蓄力攻击": the hit is in the end clip, after the authored channel time.
/// The remaining duration is the loop, compressed only when begin+end exceeds it.
pub(crate) fn target_timing(
    p: &EnemyPrefab,
    path: &str,
    duration: crate::fp::Fp,
) -> Result<Option<(crate::fp::Fp, Option<crate::fp::Fp>)>, String> {
    use crate::fp::Fp;
    let Some(a) = p
        .at(path)
        .find(|c| matches!(c.class.as_str(),"AnimatedActionToTargetAbility"|"MeleeAttack"|"RangedAttack") && c.opt_i64("_timeMode") == 3)
    else {
        return Ok(None);
    };
    let Some(c) = p
        .at(path)
        .find(|c| c.class == "ThreePartChannelingAnimation")
    else {
        return Ok(None);
    };
    let owner = path.split('/').next().ok_or("target owner missing")?;
    let bundle = c
        .opts
        .get("_default")
        .ok_or("target channel animation bundle missing")?;
    let clip = |key: &str| -> Result<(Fp, Option<Fp>), String> {
        let key = bundle[key]
            .as_str()
            .ok_or("target channel animation key missing")?;
        if key.is_empty() {
            return Ok((Fp::ZERO, None));
        }
        crate::enemy_casting_buff::animation(owner, key)
            .ok_or_else(|| format!("target channel clip missing {key}"))
    };
    // [STUB ThreePartChannelingAnimation] A missing visual begin key in a
    // complete asset inventory adds no animation. Retain the stated logical
    // channel duration and the actual end clip's OnAttack; invent no event.
    let begin_key=bundle["beginAnim"].as_str().ok_or("target begin key missing")?;
    let begin=if crate::enemy_casting_buff::known_absent_animation(owner,begin_key){Fp::ZERO}else{clip("beginAnim")?.0};
    let (end, hit) = clip("endAnim")?;
    let scale = if begin + end > duration && begin + end > Fp::ZERO {
        duration.div(begin + end)
    } else {
        Fp::ONE
    };
    let hit = if a.opt_i64("_waitForAttackEvent") != 0 {
        hit.map(|h| duration - (end - h).mul(scale))
    } else {
        Some(Fp::from_data(a.opt_f64("_preDelay")))
    };
    Ok(Some((duration, hit)))
}

/// [STUB Talent.GenerateAttackBlackboard] Explicit extra mode indices share
/// the same attack board; they are not inferred from similar recovery modes.
pub(crate) fn talent_in_mode(c: &crate::prefab::Comp, mode: usize) -> bool {
    let primary = c
        .opts
        .get("_attackBlackboardModeIndex")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);
    primary < 0
        || primary == mode as i64
        || c.opts
            .get("_extraAttackBlackboardModeIndices")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|a| a.iter().any(|v| v.as_i64() == Some(mode as i64)))
}

pub(crate) fn cooldown_keys(
    t: &crate::data::EnemyTemplate,
    p: &EnemyPrefab,
    path: &str,
) -> Vec<String> {
    if !has_target_host(p, path) {
        return vec![];
    }
    let Some(a) = p
        .at(path)
        .find(|a| a.class == "AnimatedActionToTargetAbility")
    else {
        return vec![];
    };
    let Some(mode) = p
        .comps
        .iter()
        .find(|c| c.kind == "unit")
        .and_then(|c| c.opts.get("_modes"))
        .and_then(serde_json::Value::as_array)
        .and_then(|m| {
            m.iter().position(|r| {
                r["$ref"]
                    .as_str()
                    .and_then(|s| s.rsplit_once('#'))
                    .is_some_and(|(m, _)| path.starts_with(&format!("{m}/")))
            })
        })
    else {
        return vec![];
    };
    let key = a.opt_str("_cooldownKey");
    p.comps
        .iter()
        .filter(|c| c.kind == "talent" && talent_in_mode(c, mode))
        .flat_map(|c| {
            let family = c.opt_str("_overwriteTalentKey");
            let family = if family.is_empty() {
                c.path.rsplit('/').next().unwrap_or("")
            } else {
                family
            };
            let want = format!("{family}.attack@{key}");
            t.talent_bb
                .iter()
                .filter(move |(k, _, _)| k.eq_ignore_ascii_case(&want))
                .map(|(k, _, _)| k.clone())
        })
        .collect()
}
