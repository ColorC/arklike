//! [STUB PassiveBuffAbility/GlobalAuraAbility] Literal selected module clauses.
use crate::{
    equipment_talent_hosts::{Kind as H, Plan},
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;

#[derive(Clone, Debug)]
pub enum Kind {
    DotRecovery {
        ratio: Fp,
        duration: Fp,
    },
    BlockedSp {
        value: Fp,
    },
    FloatingSlow {
        attack: Fp,
        chance: f64,
        duration: Fp,
    },
    PuppetAttack {
        attack: Fp,
    },
    AirRefund {
        sp: Fp,
    },
    DollResistance {
        value: Fp,
    },
    BonusTrap {
        chance: f64,
        count: u32,
    },
    Rebirth {
        max_hp: Fp,
        hp: Fp,
        speed: Fp,
        defense: Fp,
        pre_speed: Fp,
        pre_defense: Fp,
    },
    EvadeFear {
        defense: Fp,
        chance: f64,
        duration: Fp,
    },
    BurnOutput {
        ratio: Fp,
        reduction: Fp,
        output: Fp,
        boost: Fp,
    },
    DeployReward {
        cost: i64,
        speed: Fp,
        duration: Fp,
    },
    IdleReflect {
        scale: Fp,
    },
    BurstSlow {
        attack: Fp,
        speed: Fp,
        duration: Fp,
    },
    StoredSpeed {
        speed: Fp,
    },
    UnblockedSpeed {
        speed: Fp,
    },
    ElementFragile {
        scale: Fp,
    },
    NecrosisAura {
        scale: Fp,
        damage: Fp,
        interval: Fp,
    },
    FirstBlockStun {
        duration: Fp,
    },
}
pub fn plan(k: Kind) -> Plan {
    wrap(H::Wave53(k))
}
fn wrap(kind: H) -> Plan {
    Plan {
        kind,
        profession: String::new(),
        tag: String::new(),
        members: Default::default(),
        skill_index: 0,
        heal_received: Fp::ONE,
        range_override: None,
    }
}
pub fn talent(c: &Value) -> Option<Plan> {
    let b = blackboard(&c["blackboard"]);
    if b.values().any(|v| !v.is_finite()) {
        return None;
    }
    let t = render(c["description"].as_str().unwrap_or(""), &b).0;
    let phase = c["$equipmentPhaseText"].as_str().unwrap_or(&t);
    let v = |k: &str| b.get(k).copied().map(Fp::from_data);
    let k = if c["$module53Supplement"] == "dot_recovery" && b.len() == 2 {
        Kind::DotRecovery {
            ratio: v("hp_recovery_per_sec_by_max_hp_ratio")?,
            duration: v("dot_duration")?,
        }
    } else if t.starts_with("阻挡敌人时技力回复速度+") && b.len() == 1 {
        Kind::BlockedSp {
            value: v("sp_recovery_per_sec")?,
        }
    } else if t.contains("浮游单元攻击时有") && b.len() == 3 && b.contains_key("sluggish") {
        Kind::FloatingSlow {
            attack: v("atk")?,
            chance: *b.get("prob")?,
            duration: v("sluggish")?,
        }
    } else if c["$module53Supplement"] == "puppet_attack" && b.len() == 1 {
        Kind::PuppetAttack { attack: v("atk")? }
    } else if c["$module53Supplement"] == "air_refund" && b.len() == 1 {
        Kind::AirRefund { sp: v("sp")? }
    } else if c["$module53Supplement"] == "doll_resistance" && b.len() == 1 {
        Kind::DollResistance {
            value: v("magic_resistance")?,
        }
    } else if b.len() == 2
        && b.contains_key("prob")
        && b.contains_key("max_cnt")
        && phase.contains("部署共振装置时有")
        && phase.contains("额外召唤一个共振装置")
    {
        let count = *b.get("max_cnt")?;
        if count < 1. || count.fract() != 0. || !(0.0..=1.).contains(b.get("prob")?) {
            return None;
        }
        Kind::BonusTrap {
            chance: *b.get("prob")?,
            count: count as u32,
        }
    } else if t.contains("触发闪避时下次攻击使目标战栗") && b.len() == 3 {
        Kind::EvadeFear {
            defense: v("def")?,
            chance: *b.get("prob")?,
            duration: v("not_combat")?,
        }
    } else if t.contains("攻击速度改为+") && t.contains("防御力改为+") {
        Kind::Rebirth {
            max_hp: v("max_hp")?,
            hp: v("hp_ratio")?,
            speed: v("attack_speed")?,
            defense: v("def")?,
            pre_speed: v("$pre_speed")?,
            pre_defense: v("$pre_defense")?,
        }
    } else if t.contains("攻击附带相当于")
        && t.contains("灼燃损伤")
        && b.len() == 4
        && b.contains_key("ep_damage_ratio_m")
    {
        Kind::BurnOutput {
            ratio: v("ep_damage_ratio_m")?,
            reduction: v("damage_resistance_pm")?,
            output: v("damage_scale_m")?,
            boost: v("super_scale")?,
        }
    } else if t.starts_with("部署时，若周围4格没有其他干员")
        && t.contains("攻击速度+")
        && b.len() == 3
    {
        Kind::DeployReward {
            cost: b.get("cost")?.floor() as i64,
            speed: v("attack_speed")?,
            duration: v("attack_speed_up_duration")?,
        }
    } else if t.contains("技能未开启时每次自身和身后一名单位受到攻击") && b.len() == 1
    {
        Kind::IdleReflect {
            scale: v("atk_scale")?,
        }
    } else if t.starts_with("攻击力+")
        && t.contains("攻击速度+")
        && t.contains("凋亡损伤爆发期间的目标")
        && b.len() == 3
    {
        Kind::BurstSlow {
            attack: v("atk")?,
            speed: v("attack_speed")?,
            duration: v("sluggish")?,
        }
    } else if b.len() == 1
        && b.contains_key("attack_speed")
        && phase.contains("拥有已储存的攻击能量时")
    {
        Kind::StoredSpeed {
            speed: v("attack_speed")?,
        }
    } else if b.len() == 1
        && b.contains_key("attack_speed")
        && phase.contains("不阻挡敌人时优先远程群体物理攻击且攻击速度+")
    {
        Kind::UnblockedSpeed {
            speed: v("attack_speed")?,
        }
    } else if b.len() == 1
        && b.contains_key("damage_scale")
        && phase.contains("攻击范围内敌人受到")
        && phase.contains("元素脆弱")
    {
        Kind::ElementFragile {
            scale: v("damage_scale")?,
        }
    } else if b.len() == 3
        && t.contains("全场敌人受到的凋亡损伤提高")
        && t.contains("爆发期间每秒受到")
    {
        if v("interval")? <= Fp::ZERO {
            return None;
        }
        Kind::NecrosisAura {
            scale: v("ep_damage_scale")?,
            damage: v("damage_value")?,
            interval: v("interval")?,
        }
    } else if b.len() == 1 && b.contains_key("stun") && phase.contains("对阻挡的敌人首次造成伤害")
    {
        Kind::FirstBlockStun {
            duration: v("stun")?,
        }
    } else if b.len() == 1
        && b.contains_key("sp_recovery_per_sec")
        && phase.contains("场上存在炼金单元时，技力自然恢复速度+")
    {
        return Some(wrap(H::Extension(
            crate::equipment_talent_extensions::Kind::AlchemySp {
                value: v("sp_recovery_per_sec")?,
            },
        )));
    } else {
        return None;
    };
    Some(plan(k))
}

/// Exact selected prose may reuse an existing literal compiler; base objects
/// supply only family metadata. None of their old operands or abilities run.
pub fn route(c: &Value, id: &str) -> Option<crate::opcomp::Route> {
    if !c["$equipmentResource"].is_string() {
        return None;
    }
    let t = render(c["description"].as_str()?, &blackboard(&c["blackboard"])).0;
    let complete = t.contains("被动技能持续时间内攻击力+") && t.contains("首次击倒敌人")
        || t.contains("技能期间及技能结束后的")
        || t.contains("自身可以攻击沉睡的敌人")
        || t.contains("使自身炼金单元影响范围内地面敌人受到的持续伤害")
        || t.contains("每次受到伤害时，治疗自身")
        || t.contains("攻击变为物理伤害") && t.contains("攻击范围小幅缩小")
        || t.contains("每次攻击敌人时偷取")
        || t.contains("原地生成一个属性更强的木偶舞者")
        || t.contains("概率无视其") && t.contains("对空中单位");
    if !complete {
        return None;
    }
    let objects = crate::opcomp::data().ops.get(id)?;
    let o = objects.get(c["prefabKey"].as_str()?).or_else(|| {
        t.contains("原地生成一个属性更强的木偶舞者")
            .then(|| {
                c["$equipmentBaseCandidate"]["prefabKey"]
                    .as_str()
                    .and_then(|key| objects.get(key))
            })
            .flatten()
    })?;
    if t.contains("原地生成一个属性更强的木偶舞者") {
        return crate::talent_aura::compile(c, o).map(crate::opcomp::Route::AuraText);
    }
    if let Some(p) = crate::talent_small_a::compile(c, Some(o)) {
        return Some(crate::opcomp::Route::SmallAText(p));
    }
    if let Some(p) = crate::equipment_attack_hosts::compile(c, o) {
        return Some(crate::opcomp::Route::AttackText(p));
    }
    if let Some(p) = crate::talent_small_b::compile(c, o) {
        return Some(crate::opcomp::Route::SmallBText(p));
    }
    if let Some(p) = crate::talent_small_c::compile(c, Some(o)) {
        return Some(crate::opcomp::Route::SmallCText(p));
    }
    if let Some(p) = crate::talent_misc::compile(c, Some(o)) {
        return Some(crate::opcomp::Route::MiscText(p));
    }
    None
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn incomplete_birth_reward_and_unknown_text_refuse() {
        let c = serde_json::json!({"description":"部署时，若周围4格没有其他干员，获得2点部署费用，攻击速度+15（持续10秒）","blackboard":[{"key":"cost","value":2},{"key":"attack_speed","value":15}]});
        assert!(talent(&c).is_none());
        assert!(talent(&serde_json::json!({"description":"未知效果","blackboard":[]})).is_none());
    }
}

/// [STUB EquipmentData] Independent extra clauses accompany the selected
/// ordinary talent. Each operand has exactly one runtime reader.
pub fn project_supplements(ch: &mut Value, sc: &crate::snapshot::SquadChar) -> Result<(), String> {
    let mut additions: Vec<(&str, Vec<(&str, f64)>)> = vec![];
    for group in ch["talents"].as_array().into_iter().flatten() {
        let Some(c) = crate::optalent::active_candidate(
            group,
            sc.evolve_phase as i64,
            sc.level,
            sc.potential_rank,
        ) else {
            continue;
        };
        let b = blackboard(&c["blackboard"]);
        let t = render(c["description"].as_str().unwrap_or(""), &b).0;
        if t.contains("原地生成一个属性更强的木偶舞者")
            && t.contains("木偶舞者存在时自身攻击力+")
            && b.contains_key("atk")
        {
            additions.push(("puppet_attack", vec![("atk", b["atk"])]));
        }
        if t.contains("技能期间若击倒空中单位")
            && t.contains("技能结束时获得")
            && b.contains_key("sp")
            && b.contains_key("def_penetrate")
        {
            additions.push(("air_refund", vec![("sp", b["sp"])]));
        }
        if t.contains("替身")
            && t.contains("法术抗性+")
            && b.contains_key("hp_recovery_per_sec_by_max_hp_ratio")
            && b.contains_key("magic_resistance")
        {
            additions.push((
                "doll_resistance",
                vec![("magic_resistance", b["magic_resistance"])],
            ));
        }
        if t.contains("场上存在该法术伤害效果时")
            && b.contains_key("hp_recovery_per_sec_by_max_hp_ratio")
            && b.contains_key("dot_duration")
        {
            additions.push((
                "dot_recovery",
                vec![
                    (
                        "hp_recovery_per_sec_by_max_hp_ratio",
                        b["hp_recovery_per_sec_by_max_hp_ratio"],
                    ),
                    ("dot_duration", b["dot_duration"]),
                ],
            ));
        }
    }
    if additions.is_empty() {
        return Ok(());
    }
    let ts = ch["talents"]
        .as_array_mut()
        .ok_or("module supplementary talents missing")?;
    for (kind, values) in additions {
        if values.iter().any(|(_, v)| !v.is_finite()) {
            return Err("module supplementary operand nonfinite".into());
        }
        ts.push(serde_json::json!({"candidates":[{"prefabKey":format!("module53_{kind}"),"$module53Supplement":kind,"isHideTalent":true,"description":kind,"blackboard":values.into_iter().map(|(key,value)|serde_json::json!({"key":key,"value":value})).collect::<Vec<_>>(),"unlockCondition":{"phase":sc.evolve_phase,"level":sc.level},"requiredPotentialRank":sc.potential_rank}]}));
    }
    Ok(())
}
