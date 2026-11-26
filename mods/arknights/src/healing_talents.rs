//! [STUB Heal] Selected, unlocked talent operands used by healing skill text.
use crate::{skill::SkillDef, snapshot::SquadChar};
use serde_json::Value;
pub(crate) fn bind(skill: &mut SkillDef, character: &Value, squad: &SquadChar) {
    let Some(prefab) = skill.prefab.as_mut() else {
        return;
    };
    let Some(healing) = std::sync::Arc::make_mut(prefab).healing.as_mut() else {
        return;
    };
    let plan = std::sync::Arc::make_mut(healing);
    let mut air_ratio = None;
    for talent in character["talents"].as_array().into_iter().flatten() {
        let Some(candidate) = crate::optalent::active_candidate(
            talent,
            squad.evolve_phase as i64,
            squad.level,
            squad.potential_rank,
        ) else {
            continue;
        };
        let bb = crate::skill::blackboard(&candidate["blackboard"]);
        let description = candidate["description"].as_str().unwrap_or("");
        if candidate["description"]
            .as_str()
            .is_some_and(|s| s.contains("屏障"))
        {
            if let (Some(&scale), Some(&life)) =
                (bb.get("attack@scale"), bb.get("attack@shield_duration"))
            {
                plan.talent_shield = Some((
                    crate::fp::Fp::from_data(scale),
                    crate::fp::Fp::from_data(life),
                ));
            }
        }
        if let Some(mode) = plan.mode.as_mut() {
            let mode = std::sync::Arc::make_mut(mode);
            if mode.bubbles > 0 && description.contains("浮泡") {
                if let Some(&v) = bb.get("damage_resistance") {
                    mode.bubble_resistance = crate::fp::Fp::from_data(v);
                }
                if let Some(&v) = bb.get("interval") {
                    mode.bubble_delay = crate::fp::Fp::from_data(v);
                }
                if let Some(&v) = bb.get("heal_scale") {
                    mode.bubble_heal = crate::fp::Fp::from_data(v);
                }
            }
            if mode.air_protect > crate::fp::Fp::ZERO && description.contains("对空庇护") {
                air_ratio = bb.get("damage_resistance").copied();
            }
        }
        if let Some(special) = plan.special.as_mut() {
            match special {
                crate::healing_special::Plan::ChainHot { self_scale, .. } => {
                    if let Some(&scale) = bb.get("attack@chain.atk_scale_2") {
                        *self_scale = crate::fp::Fp::from_data(scale);
                    }
                }
                crate::healing_special::Plan::Zone { extend, .. } => {
                    if let Some(&v) = bb.get("projectile_extend") {
                        *extend = crate::fp::Fp::from_data(v);
                    }
                }
                _ => {}
            }
        }
    }
    if let Some(mode) = plan.mode.as_mut() {
        let mode = std::sync::Arc::make_mut(mode);
        if mode.air_protect > crate::fp::Fp::ZERO {
            mode.air_protect = mode
                .air_protect
                .mul(crate::fp::Fp::from_data(air_ratio.unwrap_or(0.0)));
        }
    }
}
