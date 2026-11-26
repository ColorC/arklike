//! [STUB EquipmentData/PassiveBuffAbility] Selected text and board operands
//! feed ordinary conditional and talent consumers, without executing base assets.
use crate::{
    attributes::{Attr, FormulaItem as F},
    cond::{Cond, CondPart},
    equipment_trait_hosts::Plan,
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;

pub fn trait_plan(c: &Value) -> Option<Plan> {
    let b = blackboard(&c["blackboard"]);
    if b.values().any(|v| !v.is_finite()) {
        return None;
    }
    let text = render(c["additionalDescription"].as_str()?, &b).0;
    if b.len() == 1
        && b.contains_key("ep_damage_ratio")
        && text.starts_with("攻击灼燃损伤爆发期间的目标时额外造成攻击力")
    {
        return Some(Plan {
            effects: vec![crate::equipment_trait_hosts::Effect::BurstElement {
                element: 3,
                scale: Fp::from_data(b["ep_damage_ratio"]),
            }],
            ..Default::default()
        });
    }
    let parts = if b.len() == 1
        && b.contains_key("attack_speed")
        && text.starts_with("未阻挡敌人时攻击速度+")
    {
        vec![CondPart::AttrWhile {
            cond: Some(Cond::SelfNotBlocking),
            mods: vec![(
                Attr::AttackSpeed,
                F::Addition,
                Fp::from_data(b["attack_speed"]),
            )],
        }]
    } else if b.len() == 1
        && b.contains_key("damage_scale")
        && text.starts_with("对被阻挡的敌人伤害提升至")
    {
        vec![CondPart::DamageScaleVs {
            cond: Cond::TargetBlocked,
            scale: Fp::from_data(b["damage_scale"]),
        }]
    } else if b.len() == 3
        && b.get("cnt").is_some_and(|n| *n >= 1. && n.fract() == 0.)
        && b.contains_key("value")
        && b.contains_key("attack_speed")
        && text.starts_with(&format!(
            "攻击范围内存在{}名及以上敌人时攻击速度+",
            b["cnt"]
        ))
    {
        // The inherited value is still consumed by the ordinary Reaper heal trait.
        return Some(Plan {
            effects: vec![crate::equipment_trait_hosts::Effect::Wave48C(
                crate::equipment_wave48_c::Trait::CrowdSpeed {
                    count: b["cnt"] as usize,
                    speed: Fp::from_data(b["attack_speed"]),
                },
            )],
            ..Default::default()
        });
    } else {
        return None;
    };
    Some(Plan {
        parts,
        ..Default::default()
    })
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn unknown_trait_and_missing_operand_refuse() {
        assert!(trait_plan(
            &serde_json::json!({"additionalDescription":"未阻挡敌人时攻击速度+8","blackboard":[]})
        )
        .is_none());
        assert!(trait_plan(&serde_json::json!({"additionalDescription":"未知效果","blackboard":[{"key":"attack_speed","value":8}]})).is_none());
    }
}
