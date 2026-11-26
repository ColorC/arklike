//! [STUB Summon/Trap] Token declarations carried by ammo skills.
//! Skill text supplies the operation; the selected character supplies the actual token.
use crate::{ammo::Kind, crowd_summons, data::DamageType, fp::Fp, skill::{blackboard, render}};
use serde_json::Value;
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Wisdel,
    Ela,
    Wang,
    Relay,
    Delivery,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: TokenKind,
    pub summon: Arc<crowd_summons::Plan>,
    pub talent_main_scale: Fp,
    pub talent_bomb_scale: Fp,
    pub talent_bomb_stun: Fp,
    pub talent_bomb_radius: Fp,
}

fn allowed(bb: &BTreeMap<String, f64>, keys: &[&str]) -> bool {
    bb.keys().all(|key| keys.contains(&key.as_str()))
}

pub fn compile(lv: &Value) -> Option<(Kind, Plan)> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() || !text.contains("弹药") && !text.contains("子弹") {
        return None;
    }
    let kind = if text.contains("魂灵之影") && allowed(&bb, &["atk", "max_cnt", "base_attack_time", "attack@atk_scale_3", "attack@prob", "attack@trigger_time", "sp"]) {
        TokenKind::Wisdel
    } else if text.contains("雷鸣地雷") && allowed(&bb, &["sluggish", "weak[limit]", "damage_scale", "fake_damage_scale", "projectile_range", "atk", "base_attack_time", "attack@trigger_time", "cnt"]) {
        TokenKind::Ela
    } else if text.contains("棋子") && allowed(&bb, &["cnt", "trigger_time", "atk_scale", "ammo_discard_limit_count"]) {
        TokenKind::Wang
    } else if text.contains("中继器") && allowed(&bb, &["charge_time", "atk", "attack@max_times", "mode_default", "token_recharge_cnt", "mode_down", "attack@atk_scale", "attack@origin_sluggish", "attack@extra_atk_scale", "attack@extra_sluggish", "base_attack_time", "attack@trigger_time"]) {
        TokenKind::Relay
    } else if text.contains("投递坐标") && allowed(&bb, &["attack@cannon_atk_scale", "attack@trigger_time", "max_deploy_character", "attack@atk_scale", "attack@sp", "atk"]) {
        TokenKind::Delivery
    } else {
        return None;
    };
    let value = |key: &str, default: f64| Fp::from_data(bb.get(key).copied().unwrap_or(default));
    let summon = crowd_summons::Plan {
        kind: crowd_summons::Kind::Trap,
        gain: if kind == TokenKind::Delivery { 1 } else { 0 },
        scale: value("atk_scale", 0.0),
        dtype: if kind == TokenKind::Wang { DamageType::Magical } else { DamageType::Physical },
        sluggish: value("sluggish", 0.0),
        radius: value("projectile_range", 1.7),
        trigger_radius: if kind == TokenKind::Wang { Fp::from_data(1.1) } else { Fp::from_data(0.4) },
        stone: kind == TokenKind::Wang,
        area: matches!(kind, TokenKind::Ela | TokenKind::Wang),
        deck_max_stack: match kind {
            TokenKind::Relay => 3,
            TokenKind::Delivery => 1,
            _ => 0,
        },
        range: lv["rangeId"].as_str().unwrap_or("").into(),
        ..Default::default()
    };
    Some((Kind::Token, Plan {
        kind,
        summon: Arc::new(summon),
        talent_main_scale: Fp::ONE,
        talent_bomb_scale: Fp::ZERO,
        talent_bomb_stun: Fp::ZERO,
        talent_bomb_radius: Fp::ZERO,
    }))
}
