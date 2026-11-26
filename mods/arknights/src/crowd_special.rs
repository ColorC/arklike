//! [STUB CastSkill/ActiveBuffAbility] Compound control skills, interpreted
//! literally from their description and the selected level blackboard.
use crate::{
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    ChargeEndBlast,
    SleepThenAttack,
    ChargeBurst,
    SecondInfinite,
    AmmoShot,
    ConditionalSlow,
    DecayingCamouflage,
    Flag,
    LevitateExtra,
    ChantMode,
    ChantBlast,
    Coins,
    SleepCascade,
    Anchor,
    StackSplash,
    LevitateFollow,
    LevitateWeight,
    LevitateBombard,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub duration: Fp,
    pub values: BTreeMap<String, Fp>,
}
impl Plan {
    pub fn value(&self, key: &str) -> Fp {
        self.values.get(key).copied().unwrap_or(Fp::ZERO)
    }
    pub fn count(&self, key: &str) -> usize {
        self.value(key).floor_int().max(0) as usize
    }
    // The compound host owns the instant/next-hit/chant/end timing. Keeping
    // the holder alive avoids an authored duration=0 erasing a pending hit.
    pub fn infinite(&self) -> bool {
        true
    }
    pub fn manual_close(&self) -> bool {
        matches!(
            self.kind,
            Kind::ChargeEndBlast | Kind::ChantMode | Kind::ChantBlast | Kind::Coins | Kind::Anchor
        )
    }
}

/// Match complete prose shapes, never an operator or skill identifier.
pub fn compile(lv: &Value) -> Option<Plan> {
    use Kind::*;
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() {
        return None;
    }
    let kind = if text.contains("攻击力逐渐增至")
        && text.contains("技能结束时")
        && text.contains("庇护")
    {
        ChargeEndBlast
    } else if text.contains("停止攻击敌人并使")
        && text.contains("之后攻击速度")
        && text.contains("沉睡")
    {
        SleepThenAttack
    } else if text.contains("发射4支")
        && text.contains("充能至最大层数")
        && bb.contains_key("atk_scale_1")
    {
        ChargeBurst
    } else if text.contains("两支") && text.contains("第二次及以后使用时持续时间无限")
    {
        SecondInfinite
    } else if text.contains("额外特殊子弹") && text.contains("下次装填") {
        AmmoShot
    } else if text.contains("若敌人已经处于") && text.contains("停顿") && text.contains("部署费用")
    {
        ConditionalSlow
    } else if text.contains("逐渐衰减至+0") && text.contains("迷彩") {
        DecayingCamouflage
    } else if text.contains("军旗掷向") && text.contains("脆弱") {
        Flag
    } else if text.contains("仅攻击到")
        && text.contains("浮空")
        && text.contains("额外攻击一个目标")
    {
        LevitateExtra
    } else if text.contains("使魔升级") && text.contains("魔力") {
        ChantMode
    } else if text.contains("追加吟唱") && text.contains("魔力") && text.contains("高台") {
        ChantBlast
    } else if text.contains("消耗")
        && text.contains("所有")
        && text.contains("金币")
        && text.contains("二连击")
    {
        Coins
    } else if text.contains("于")
        && text.contains("沉睡")
        && text.contains("致命伤害")
        && text.contains("醒来")
    {
        SleepCascade
    } else if text.contains("船锚停留的位置可以部署") && text.contains("返回到初始的位置")
    {
        Anchor
    } else if text.contains("对主目标提升至")
        && text.contains("最多叠加4层")
        && text.contains("溅射范围")
    {
        StackSplash
    } else if text.contains("浮空") && text.contains("再对其追加一次") {
        LevitateFollow
    } else if text.contains("浮空") && text.contains("重量小于等于3") {
        LevitateWeight
    } else if text.contains("浮空") && text.contains("然后快速轰击") {
        LevitateBombard
    } else {
        return None;
    };
    let required: &[&str] = match kind {
        ChargeEndBlast => &[
            "atk",
            "damage_resistance",
            "attack@atk_scale",
            "attack@stun",
        ],
        SleepThenAttack => &["max_target", "sleep", "attack_speed"],
        ChargeBurst => &["atk_scale_1", "atk_scale_2", "stun_prob", "stun"],
        SecondInfinite => &["atk", "attack@prob", "attack@stun", "first_duration"],
        AmmoShot => &["atk_scale", "cnt", "force"],
        ConditionalSlow => &["atk_scale", "cost", "sluggish", "stun", "max_target"],
        DecayingCamouflage => &["cost", "atk", "attack_speed", "attack@stun"],
        Flag => &["cost", "atk_scale", "stun", "debuff.damage_scale"],
        LevitateExtra | LevitateFollow => &["atk_scale", "levitate"],
        ChantMode => &[
            "chant_duration",
            "sp_cost",
            "atk",
            "attack@sluggish",
            "attack@stun",
            "attack_speed",
        ],
        ChantBlast => &[
            "chant_duration",
            "extra_chant_duration",
            "skill_cost_min_sp",
            "sp_cost_extra",
            "atk_scale",
            "stun",
            "interval",
        ],
        Coins => &["atk_scale", "force", "sp"],
        SleepCascade => &[
            "atk",
            "attack@sleep",
            "sleep",
            "max_atk_scale",
            "min_atk_scale",
            "range_radius",
        ],
        Anchor => &["atk", "max_hp", "atk_scale", "stun", "projectile_range"],
        StackSplash => &[
            "atk",
            "attack@atk",
            "attack@stun",
            "attack@stun_main",
            "attack@max_stack_cnt",
            "base_attack_time",
            "attack@ability_range_forward_extend",
        ],
        LevitateWeight => &["atk_scale", "levitate", "max_target", "value"],
        LevitateBombard => &[
            "atk_scale",
            "levitate",
            "multi_atk_scale",
            "multi_times",
            "multi_hit_interval",
        ],
    };
    if required.iter().any(|k| !bb.contains_key(*k)) {
        return None;
    }
    Some(Plan {
        kind,
        duration: Fp::from_data(lv["duration"].as_f64()?),
        values: {
            let mut values: BTreeMap<_, _> =
                bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect();
            values.insert(
                "can_volley_extra".into(),
                if text.contains("刚连射") {
                    Fp::ONE
                } else {
                    Fp::ZERO
                },
            );
            values
        },
    })
}

/// Selected trait operands follow the ordinary operator compiler, including
/// phase-specific hunter magazine capacity rather than a skill-local guess.
pub fn bind(
    skill: &mut crate::skill::SkillDef,
    character: &Value,
    squad: &crate::snapshot::SquadChar,
) {
    let Some(plan) = skill.prefab.as_ref().and_then(|p| p.special_cc.as_ref()) else {
        return;
    };
    if plan.kind != Kind::AmmoShot {
        return;
    }
    let candidate = crate::optalent::active_candidate(
        &character["trait"],
        squad.evolve_phase as i64,
        squad.level,
        squad.potential_rank as i64,
    );
    let bb = candidate.map(|v| blackboard(&v["blackboard"]));
    let Some((capacity, scale)) = bb
        .as_ref()
        .and_then(|bb| Some((*bb.get("value")?, *bb.get("atk_scale")?)))
    else {
        skill.family = crate::skill::Family::Unsupported("crowd_special_operand_missing");
        skill.refusal = Some("HunterTrait selected capacity/attack scale missing".into());
        return;
    };
    let plan = std::sync::Arc::make_mut(
        std::sync::Arc::make_mut(skill.prefab.as_mut().unwrap())
            .special_cc
            .as_mut()
            .unwrap(),
    );
    plan.values
        .insert("hunter_capacity".into(), Fp::from_data(capacity));
    plan.values
        .insert("hunter_scale".into(), Fp::from_data(scale));
    // [STUB HunterBulletBarPluginTalent] The selected trait adds one round
    // only to a reload whose magazine was empty.
    plan.values.insert("hunter_empty_extra".into(),Fp::from_data(bb.as_ref().and_then(|b|b.get("extra_add")).copied().unwrap_or(0.0)));
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn unrelated_levitate_prose_is_not_silently_compiled() {
        assert!(compile(&json!({"description":"使其浮空", "duration":0, "blackboard":[{"key":"levitate","value":2}]})).is_none());
    }
}
