//! [STUB rosmon_e_003_trait/SpawnTokenInCharacterRangeById]
//! Selected module prose and linked token data drive ordinary combat hosts.
use crate::{
    equipment_talent_hosts::{Kind as H, Plan},
    equipment_token_hosts::Effect,
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub enum Kind {
    Attack {
        scale: Fp,
        enabled: bool,
    },
    Summon {
        token: String,
        atk: Fp,
        enabled: bool,
    },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub defense: Fp,
    pub resistance: Fp,
    pub stun: Fp,
    pub hp: Fp,
    pub own_defense: Fp,
    pub own_resistance: Fp,
    pub enabled: bool,
}
fn plan(kind: Kind) -> Plan {
    Plan {
        kind: H::Wave54Rosmon(kind),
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
    let (text, _, missing) = render(c["description"].as_str().unwrap_or(""), &b);
    if !missing.is_empty() {
        return None;
    }
    let phase = c["$equipmentPhaseText"].as_str().unwrap_or(&text);
    let enabled = c["$equipmentGameTag"].as_str()? == "roguelike";
    if b.len() == 1
        && b.contains_key("equip_atk_scale")
        && phase.contains("攻击额外造成一次攻击力100%的法术伤害")
        && b["equip_atk_scale"] > 0.
    {
        return Some(plan(Kind::Attack {
            scale: Fp::from_data(b["equip_atk_scale"]),
            enabled,
        }));
    }
    if text.contains("部署后随机选择一名在场的【术师】干员")
        && text.contains("自身和其的攻击力+8%")
        && phase.contains("部署【狙击】【术师】干员时")
        && phase.contains("战术装备")
    {
        let base = blackboard(&c["$equipmentBaseCandidate"]["blackboard"]);
        let atk = b.get("atk").or_else(|| base.get("atk"))?;
        if !atk.is_finite() || *atk < 0. {
            return None;
        }
        return Some(plan(Kind::Summon {
            token: c["tokenKey"].as_str()?.into(),
            atk: Fp::from_data(*atk),
            enabled,
        }));
    }
    None
}
pub fn summon_plan(t: &crate::data::OperatorTemplate) -> Option<Arc<crate::crowd_summons::Plan>> {
    t.equipment_talent_hosts
        .iter()
        .any(|p| matches!(p.kind, H::Wave54Rosmon(Kind::Summon { enabled: true, .. })))
        .then(|| {
            Arc::new(crate::crowd_summons::Plan {
                kind: crate::crowd_summons::Kind::Equipment,
                ..Default::default()
            })
        })
}
pub fn token_effect(part: &Value, c: &Value, game_tag: Option<&str>) -> Option<Effect> {
    if part["isToken"] != true || part["target"] != "TRAIT" {
        return None;
    }
    let text = render(
        c["overrideDescripton"].as_str()?,
        &blackboard(&c["blackboard"]),
    )
    .0;
    if !text.contains("出现造成的晕眩时间延长至5秒")
        || !text.contains("使周围8格的地面敌人防御力")
        || !text.contains("（不叠加）")
    {
        return None;
    }
    let b = blackboard(&c["blackboard"]);
    let keys = [
        "def",
        "magic_resistance",
        "stun",
        "rosmon_e_003_token[passive].max_hp",
        "rosmon_e_003_token[passive].def",
        "rosmon_e_003_token[passive].magic_resistance",
    ];
    if b.len() != keys.len()
        || keys.iter().any(|k| !b.contains_key(*k))
        || b.values().any(|v| !v.is_finite())
    {
        return None;
    }
    let enabled = game_tag? == "roguelike";
    Some(Effect::Wave54Rosmon(Token {
        defense: Fp::from_data(b["def"]),
        resistance: Fp::from_data(b["magic_resistance"]),
        stun: Fp::from_data(b["stun"]),
        hp: Fp::from_data(b[keys[3]]),
        own_defense: Fp::from_data(b[keys[4]]),
        own_resistance: Fp::from_data(b[keys[5]]),
        enabled,
    }))
}
