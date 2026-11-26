//! [STUB EquipmentData/PassiveBuffAbility] Literal text and selected blackboards.
//! Conditions use ordinary conditional buffs and normal damage consumers.
use crate::{
    attributes::{Attr, FormulaItem as F},
    cond::{Cond, CondPart},
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
fn f(v: f64) -> Fp {
    Fp::from_data(v)
}
fn n(v: f64) -> String {
    format!("{v:.4}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}
pub fn initial_wolves(text: &str) -> Option<u32> {
    let s = text.split_once("初始")?.1;
    let x = s
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>();
    x.parse().ok().or_else(|| match s.chars().next()? {
        '二' | '两' => Some(2),
        '三' => Some(3),
        _ => None,
    })
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Token {
    SelectedTacticalBoard(std::collections::BTreeMap<String, Fp>),
    BlockDefense { defense: Fp, taunt: Fp },
    BlockedTaken { scale: Fp },
    FirstHostSp { sp: Fp },
    WolfDodge { probability: Fp, duration: Fp },
    WolfLoss,
}
pub fn token(
    c: &Value,
    prose: &str,
    is_token: bool,
    target: &str,
) -> Option<Vec<crate::equipment_token_hosts::Effect>> {
    if !is_token {
        return None;
    }
    let b = blackboard(&c["blackboard"]);
    if b.values().any(|v| !v.is_finite()) {
        return None;
    }
    let v = |k: &str| b.get(k).copied().map(f);
    let mut effects = vec![];
    if target == "TALENT_DATA_ONLY"
        && b.contains_key("block_cnt")
        && b.contains_key("interval")
        && (prose.contains("战术点") || prose.contains("可召唤流形"))
    {
        // [STUB RechargeToken/Copy/Wolf/TacticalPoint] This board is read
        // by the ordinary selected-token producer, not by a second lifecycle.
        effects.push(Token::SelectedTacticalBoard(
            b.into_iter().map(|(k, v)| (k, f(v))).collect(),
        ));
    } else if target == "TALENT"
        && b.contains_key("taunt_level")
        && b.keys()
            .all(|k| matches!(k.as_str(), "taunt_level" | "def"))
        && prose.contains("援军阻挡的敌人更容易受到我方的攻击")
    {
        effects.push(Token::BlockDefense {
            defense: v("def").unwrap_or(Fp::ZERO),
            taunt: v("taunt_level")?,
        });
    } else if target == "TALENT"
        && b.contains_key("damage_scale")
        && b.keys()
            .all(|k| matches!(k.as_str(), "damage_scale" | "evade_duration" | "prob"))
        && prose.contains("援军受到来自自身阻挡单位的伤害降低")
    {
        effects.push(Token::BlockedTaken {
            scale: v("damage_scale")?,
        });
        if b.contains_key("prob") {
            effects.push(Token::WolfDodge {
                probability: v("prob")?,
                duration: v("evade_duration")?,
            });
        }
    } else if target == "TALENT"
        && b.len() == 1
        && b.contains_key("sp")
        && (prose.contains("首次部署后立即获得") || b["sp"] == 0.0 && prose.contains("战术点"))
    {
        effects.push(Token::FirstHostSp { sp: v("sp")? });
    } else if target == "TALENT" && b.is_empty() && prose.contains("每次“狼影”损失时") {
        effects.push(Token::WolfLoss);
    } else {
        return None;
    }
    Some(
        effects
            .into_iter()
            .map(crate::equipment_token_hosts::Effect::Wave47)
            .collect(),
    )
}
#[derive(Clone, Debug)]
pub enum Kind {
    CountDamage { each: Fp, cap: usize },
    AppearFlash { stun: Fp, duration: Fp, scale: Fp },
    ControlArts { attack: Fp, both: Fp },
    SleepingPairAttack { value: Fp },
    TimedAttack { interval: Fp, each: Fp, cap: u32 },
    GroundSidesAttack { normal: Fp, high: Fp },
    PullDistance { radius: Fp, force: Fp },
    ChargedTaunt { value: Fp },
    LonelyElement { attack: Fp, radius: Fp, element: Fp },
    QuietRegen { delay: Fp, regen: Fp },
    RangeStats { count: usize, attr: Attr, value: Fp },
    FullStacksSpeed { delay: Fp, speed: Fp },
    LowHpDamage { ratio: Fp, scale: Fp },
    ArtsInjury { ratio: Fp },
    LowHpDefense { ratio: Fp, value: Fp },
    BlockedNeighborSpeed { value: Fp },
    NearbyResistance { value: Fp },
    LowHpArtsFragile { ratio: Fp, scale: Fp },
}
pub fn talent(c: &Value) -> Option<crate::equipment_talent_hosts::Plan> {
    let b = blackboard(&c["blackboard"]);
    if b.values().any(|v| !v.is_finite()) {
        return None;
    }
    let (t, _, missing) = render(c["description"].as_str().unwrap_or(""), &b);
    if !missing.is_empty() {
        return None;
    }
    let rest = b.len() == 2
        && b.contains_key("delay")
        && b.contains_key("hp_recovery_per_sec_by_max_hp_ratio")
        && t.starts_with("如果")
        && t.contains("秒内没有主动攻击过，每秒恢复最大生命");
    let timed = b.len() == 3
        && ["interval", "atk", "max_stack_cnt"]
            .iter()
            .all(|k| b.contains_key(*k))
        && t.starts_with("每在场上停留")
        && t.contains("秒，攻击力+")
        && t.contains("最多可以叠加")
        && b["interval"] > 0.0
        && b["max_stack_cnt"] >= 1.0;
    if !rest && !timed && !c["$equipmentResource"].is_string() {
        return None;
    }
    let phase = c["$equipmentPhaseText"].as_str().unwrap_or(&t);
    let v = |k: &str| b.get(k).copied().map(f);
    let k = if b.len() == 2
        && b.contains_key("damage_scale")
        && b.contains_key("max_valid_stack_cnt")
        && t.contains("范围内敌人越多造成的伤害越高")
        && b["max_valid_stack_cnt"] >= 1.0
    {
        Kind::CountDamage {
            each: v("damage_scale")?,
            cap: b["max_valid_stack_cnt"] as usize,
        }
    } else if b.len() == 3
        && ["stun", "scale_duration", "damage_scale"]
            .iter()
            .all(|k| b.contains_key(*k))
        && t.starts_with("部署后立即对攻击范围内一个敌人投掷闪光弹")
        && t.contains("对这些敌人造成的物理伤害提升")
    {
        Kind::AppearFlash {
            stun: v("stun")?,
            duration: v("scale_duration")?,
            scale: v("damage_scale")?,
        }
    } else if b.len() == 2
        && b.contains_key("atk_scale_t")
        && b.contains_key("value")
        && t.starts_with("攻击处于停顿、束缚的敌人时")
        && t.contains("目标同时处于停顿和束缚时该伤害提升至原本的")
    {
        Kind::ControlArts {
            attack: v("atk_scale_t")?,
            both: v("value")?,
        }
    } else if b.len() == 1
        && b.contains_key("atk")
        && t == format!(
            "攻击范围内存在处于沉睡状态的敌人时，自身和眠兽攻击力+{}%",
            n(b["atk"] * 100.0)
        )
    {
        Kind::SleepingPairAttack { value: v("atk")? }
    } else if timed {
        Kind::TimedAttack {
            interval: v("interval")?,
            each: v("atk")?,
            cap: b["max_stack_cnt"] as u32,
        }
    } else if t.starts_with("攻击力+")
        && t.contains("前后两格为地面时改为攻击力+")
        && b.len() == 3
        && b.get("cnt") == Some(&2.0)
    {
        Kind::GroundSidesAttack {
            normal: v("atk")?,
            high: f(*b.iter().find(|(k, _)| k.ends_with(".atk"))?.1),
        }
    } else if b.len() == 4
        && b.get("skill@delta_force") == b.get("attack@delta_force")
        && b.get("skill@range_radius") == b.get("attack@range_radius")
        && phase.contains("向自身拖拽较远的敌人时力度提升一个等级")
    {
        Kind::PullDistance {
            radius: v("skill@range_radius")?,
            force: v("skill@delta_force")?,
        }
    } else if b.len() == 1
        && b.contains_key("taunt_level")
        && phase.contains("蓄力状态开启技能时，更不容易受到敌人攻击")
    {
        Kind::ChargedTaunt {
            value: v("taunt_level")?,
        }
    } else if b.len() == 4
        && ["atk_scale", "cnt", "range_radius", "element_atk_scale"]
            .iter()
            .all(|k| b.contains_key(*k))
        && t.starts_with("若攻击目标周围没有其他敌人")
        && t.contains("凋亡损伤爆发期间")
    {
        Kind::LonelyElement {
            attack: v("atk_scale")?,
            radius: v("range_radius")?,
            element: v("element_atk_scale")?,
        }
    } else if rest {
        Kind::QuietRegen {
            delay: v("delay")?,
            regen: v("hp_recovery_per_sec_by_max_hp_ratio")?,
        }
    } else if b.len() == 2
        && b.contains_key("cnt")
        && b.contains_key("attack_speed")
        && t == format!(
            "攻击范围内存在{}名及以上敌人时攻击速度+{}",
            n(b["cnt"]),
            n(b["attack_speed"])
        )
    {
        Kind::RangeStats {
            count: b["cnt"] as usize,
            attr: Attr::AttackSpeed,
            value: v("attack_speed")?,
        }
    } else if b.len() == 1
        && b.contains_key("sp_recovery_per_sec")
        && t == format!(
            "攻击范围内存在敌人时技力自然恢复速度+{}/秒",
            n(b["sp_recovery_per_sec"])
        )
    {
        Kind::RangeStats {
            count: 1,
            attr: Attr::SpRecoveryPerSec,
            value: v("sp_recovery_per_sec")?,
        }
    } else if b.len() == 2
        && b.contains_key("max_stack_cnt")
        && b.contains_key("attack_speed")
        && phase.contains("叠满后攻击速度+")
    {
        let seconds = phase
            .split_once("每在场上停留")?
            .1
            .split_once('秒')?
            .0
            .parse::<f64>()
            .ok()?;
        Kind::FullStacksSpeed {
            delay: f(seconds * b["max_stack_cnt"]),
            speed: v("attack_speed")?,
        }
    } else if b.len() == 2
        && b.contains_key("hp_ratio")
        && b.contains_key("damage_scale")
        && phase.contains("对生命值低于一半的单位造成的伤害提升")
    {
        Kind::LowHpDamage {
            ratio: v("hp_ratio")?,
            scale: v("damage_scale")?,
        }
    } else if b.len() == 1
        && b.contains_key("ep_damage_ratio")
        && t == format!(
            "造成法术伤害时附带相当于{}%伤害的凋亡损伤",
            n(b["ep_damage_ratio"] * 100.0)
        )
    {
        Kind::ArtsInjury {
            ratio: v("ep_damage_ratio")?,
        }
    } else if b.len() == 2
        && b.contains_key("hp_ratio")
        && b.contains_key("def")
        && phase.contains("攻击范围内的友军生命少于")
        && phase.contains("防御力+")
    {
        Kind::LowHpDefense {
            ratio: v("hp_ratio")?,
            value: v("def")?,
        }
    } else if b.len() == 1
        && b.contains_key("attack_speed")
        && phase.contains("其中阻挡敌人的友军攻速额外+")
    {
        Kind::BlockedNeighborSpeed {
            value: v("attack_speed")?,
        }
    } else if b.len() == 1
        && b.contains_key("magic_resistance")
        && phase.contains("周围8格有友方干员时，自身与其法术抗性额外+")
    {
        Kind::NearbyResistance {
            value: v("magic_resistance")?,
        }
    } else if b.len() == 2
        && b.contains_key("hp_ratio")
        && b.contains_key("damage_scale")
        && phase.contains("生命值低于50%的敌人获得")
        && phase.contains("法术脆弱")
    {
        Kind::LowHpArtsFragile {
            ratio: v("hp_ratio")?,
            scale: v("damage_scale")?,
        }
    } else {
        return None;
    };
    Some(crate::equipment_talent_hosts::Plan {
        kind: crate::equipment_talent_hosts::Kind::Wave47(k),
        profession: String::new(),
        tag: String::new(),
        members: Default::default(),
        skill_index: 0,
        heal_received: Fp::ONE,
        range_override: None,
    })
}
pub fn parts(c: &Value) -> Option<Vec<CondPart>> {
    let b = blackboard(&c["blackboard"]);
    let raw = c["additionalDescription"]
        .as_str()
        .or_else(|| c["overrideDescripton"].as_str())
        .or_else(|| c["description"].as_str())?;
    let (t, _, missing) = render(raw, &b);
    let t = t.replace('％', "%");
    if !missing.is_empty() || b.values().any(|v| !v.is_finite()) {
        return None;
    }
    let v = |k: &str| b.get(k).copied().map(f);
    let p = if b.len() == 2
        && b.contains_key("atk")
        && b.contains_key("def")
        && t == format!(
            "能够阻挡两个敌人，阻挡敌人时攻击力和防御力各+{}%",
            n(b["atk"] * 100.0)
        )
        && b["atk"] == b["def"]
    {
        CondPart::AttrWhile {
            cond: Some(Cond::SelfBlockingAtLeast(1)),
            mods: vec![
                (Attr::Atk, F::Multiplier, v("atk")?),
                (Attr::Def, F::Multiplier, v("def")?),
            ],
        }
    } else if b.len() == 2
        && b.contains_key("atk")
        && b.contains_key("def")
        && t == format!(
            "周围8格没有友方干员时攻击力和防御力+{}%",
            n(b["atk"] * 100.0)
        )
        && b["atk"] == b["def"]
    {
        CondPart::AttrWhile {
            cond: Some(Cond::SelfNoNearbyAllies),
            mods: vec![
                (Attr::Atk, F::Multiplier, v("atk")?),
                (Attr::Def, F::Multiplier, v("def")?),
            ],
        }
    } else if b.len() == 1
        && b.contains_key("attack_speed")
        && t == format!(
            "能够阻挡一个敌人，生命值高于50%时攻击速度+{}",
            n(b["attack_speed"])
        )
    {
        CondPart::AttrWhile {
            cond: Some(Cond::SelfHpAbove(f(0.5))),
            mods: vec![(Attr::AttackSpeed, F::Addition, v("attack_speed")?)],
        }
    } else if b.len() == 1
        && b.contains_key("atk_scale")
        && t == format!(
            "攻击被阻挡的敌人时攻击力提升至{}%",
            n(b["atk_scale"] * 100.0)
        )
    {
        CondPart::AtkScaleVs {
            cond: Cond::TargetBlocked,
            scale: v("atk_scale")?,
        }
    } else {
        return None;
    };
    Some(vec![p])
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn operand_and_full_clause_are_required() {
        let c = serde_json::json!({"additionalDescription":"攻击被阻挡的敌人时攻击力提升至110%","blackboard":[{"key":"atk_scale","value":1.1}]});
        assert!(parts(&c).is_some());
        let mut bad = c;
        bad["blackboard"][0]["value"] = serde_json::json!(1.15);
        assert!(parts(&bad).is_none());
    }
}
