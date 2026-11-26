//! [STUB DecklikeRuntimeCostTalent/OnAttack/ironmn_e_003_t] Literal
//! complete module clauses are selected before unrelated broad text hosts.
use crate::{
    equipment_talent_hosts::{Kind as H, Plan},
    equipment_token_hosts::Effect,
    fp::Fp,
    skill::{blackboard, render},
    snapshot::SquadChar,
};
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};
#[derive(Clone, Debug)]
pub enum Kind {
    FirstCost { delta: i64 },
    FirstCamouflage,
    TagDamage { reduction: Fp, output: Fp },
    TargetStacks { each: Fp, cap: u32 },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub speed: Fp,
    pub range_id: String,
}
fn plan(kind: Kind) -> Plan {
    Plan {
        kind: H::Wave54Remaining(kind),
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
    let (t, _, missing) = render(c["description"].as_str().unwrap_or(""), &b);
    if !missing.is_empty() {
        return None;
    }
    let phase = c["$equipmentPhaseText"].as_str().unwrap_or(&t);
    let kind = if b.len() == 1
        && b.contains_key("runtime_cost")
        && t == "首次部署时部署费用-4"
        && b["runtime_cost"].fract() == 0.
    {
        Kind::FirstCost {
            delta: b["runtime_cost"] as i64,
        }
    } else if b.is_empty()
        && c["$equipmentResource"].is_string()
        && phase.contains("首次部署后获得迷彩直至开启技能")
    {
        Kind::FirstCamouflage
    } else if b.len() == 2
        && b.contains_key("damage_resistance")
        && b.contains_key("damage_scale")
        && t.starts_with("受到来自【萨卡兹】敌人的伤害降低")
        && t.contains("对非【萨卡兹】敌人造成的伤害提升")
    {
        Kind::TagDamage {
            reduction: Fp::from_data(b["damage_resistance"]),
            output: Fp::from_data(b["damage_scale"]),
        }
    } else if c["$equipmentPhaseText"].is_string()
        && b.len() == 2
        && b.contains_key("atk")
        && b.contains_key("max_stack_cnt")
        && t.starts_with("攻击相同目标时每次攻击提高自身攻击力")
        && b["max_stack_cnt"] > 0.
        && b["max_stack_cnt"].fract() == 0.
    {
        Kind::TargetStacks {
            each: Fp::from_data(b["atk"]),
            cap: b["max_stack_cnt"] as u32,
        }
    } else {
        return None;
    };
    Some(plan(kind))
}
pub fn token_effect(part: &Value, c: &Value, phase: &Value, sc: &SquadChar) -> Option<Vec<Effect>> {
    if part["isToken"] != true || part["target"] != "TALENT" {
        return None;
    }
    let prose = crate::equipment_token_hosts::phase_text(phase, sc);
    if !prose.contains("自身装置天赋生效的干员攻击速度+") || !prose.contains("此效果不受技能影响")
    {
        return None;
    }
    let b = blackboard(&c["blackboard"]);
    if b.len() != 1 || !b.contains_key("attack_speed") || b.values().any(|v| !v.is_finite()) {
        return None;
    }
    static B: OnceLock<BTreeMap<String, Vec<Value>>> = OnceLock::new();
    let parts = B
        .get_or_init(|| {
            serde_json::from_str(crate::rule_data_str!("equipment_bindings.json"))
                .expect("equipment bindings")
        })
        .get(part["resKey"].as_str()?)?;
    let talent = parts.iter().find(|p| p["class"] == "Talent")?;
    let indices = talent["fields"]["_checkValidBySkillIndex"].as_array()?;
    if !indices.is_empty()
        && !indices
            .iter()
            .any(|v| v.as_u64() == Some(sc.skill_index as u64))
    {
        return Some(vec![]);
    }
    let range =
        parts.iter().find(|p| p["class"] == "ConstBoxRange")?["fields"]["_rangeId"].as_str()?;
    Some(vec![Effect::Wave54Remaining(Token {
        speed: Fp::from_data(b["attack_speed"]),
        range_id: range.into(),
    })])
}
