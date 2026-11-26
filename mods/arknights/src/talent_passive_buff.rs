//! [STUB PassiveBuffAbility] Literal talent clauses, selected by text and board.
use crate::{
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    TokenAccess,
    FinishSp,
    SkillAttackTail,
    FirstSkillTarget,
    LaterSkillDamage,
    KillFinishSp,
    FinishHeal,
    HitKillSp,
    UnharmedGround,
    ElementAura,
    DroneBonus,
    OutsideSkillSpeed,
    HitSp,
    TagProtect,
    EnvironmentProtect,
    IdleCamouflage,
    TrapStacks,
    BornKillBarrier,
    TakeHitSp,
    AttackStackDot,
    BurstElementDot,
    FirstSilence,
    MarkedErosion,
    SpUntilCasts,
    AttackCombo,
    HighSplash,
    HighestDefense,
    ChargedAttack,
    StealStats,
    IdleHeal,
}
#[derive(Clone, Debug)]
pub struct Plan {
    /// Original selected talent slot, not the index in the compiled plan table.
    pub source_talent: Option<usize>,
    pub kind: Kind,
    pub bb: BTreeMap<String, Fp>,
    pub tag: String,
    pub attack_modes: Vec<i64>,
    pub priority_name: String,
    pub trait_bb: BTreeMap<String, Fp>,
    pub token: Option<crate::talent_passive_tokens::Spec>,
}
impl Plan {
    pub fn v(&self, k: &str) -> Fp {
        self.bb[k]
    }
}
pub fn compile(cand: &Value, objects: &crate::opcomp::TalentObjs) -> Option<Plan> {
    if !objects
        .comps
        .iter()
        .any(|c| c.class == "PassiveBuffAbility")
    {
        return None;
    }
    if let Some(token) = crate::talent_passive_tokens::compile(cand, objects) {
        return Some(Plan {
            source_talent: None,
            kind: Kind::TokenAccess,
            bb: blackboard(&cand["blackboard"])
                .into_iter()
                .map(|(k, v)| (k, Fp::from_data(v)))
                .collect(),
            tag: String::new(),
            attack_modes: vec![],
            priority_name: String::new(),
            trait_bb: BTreeMap::new(),
            token: Some(token),
        });
    }
    let mut bb = blackboard(&cand["blackboard"]);
    let (text, _, missing) = render(cand["description"].as_str()?, &bb);
    if !missing.is_empty() || bb.values().any(|v| !v.is_finite()) {
        return None;
    }
    // Talent board keys include asset prefixes; normalize the two SP readers.
    for (suffix, key) in [("[atk].sp", "hit_sp"), ("[kill].sp", "kill_sp")] {
        if let Some(v) = bb
            .iter()
            .find(|(k, _)| k.ends_with(suffix))
            .map(|(_, v)| *v)
        {
            bb.insert(key.into(), v);
        }
    }
    let tag = objects
        .comps
        .iter()
        .flat_map(|c| c.buffs.values().flatten())
        .flat_map(|b| b.bb.iter())
        .find(|(k, _, _)| k == "tag")
        .and_then(|(_, _, s)| s.clone())
        .unwrap_or_default();
    let (kind, keys): (Kind, &[&str]) = if text.contains("技能结束后")
        && text.contains("几率立即回复")
        && text.contains("最大技力")
    {
        (Kind::FinishSp, &["prob", "sp"])
    } else if text.contains("技能期间及技能结束后的") && text.contains("攻击力+") {
        (Kind::SkillAttackTail, &["atk", "duration"])
    } else if text.contains("技能期间对每个敌人首次造成伤害时") {
        (Kind::FirstSkillTarget, &["atk_scale", "sluggish"])
    } else if text.contains("首次释放技能后，后续技能期间造成的伤害提升") {
        (Kind::LaterSkillDamage, &["damage_scale"])
    } else if text.contains("技能期间每击倒1名敌人") && text.contains("技能结束时获得")
    {
        (Kind::KillFinishSp, &["sp", "max_sp"])
    } else if text.contains("技能结束时恢复自身") && text.contains("最大生命值") {
        (Kind::FinishHeal, &["hp_ratio"])
    } else if text.contains("攻击敌人时额外回复") && text.contains("消灭敌人后额外获得")
    {
        (Kind::HitKillSp, &["hit_sp", "kill_sp"])
    } else if text.contains("对未伤害过自身的地面敌人造成的物理伤害提升") {
        (Kind::UnharmedGround, &["damage_scale"])
    } else if text.contains("使攻击范围内敌人每秒受到") && text.contains("凋亡损伤")
    {
        (Kind::ElementAura, &["ep_damage_ratio", "sluggish"])
    } else if text.contains("优先攻击【无人机】单位") {
        (Kind::DroneBonus, &["atk_scale"])
    } else if text.contains("技能持续期间外，攻击速度+") {
        (Kind::OutsideSkillSpeed, &["attack_speed"])
    } else if text.contains("造成伤害时有") && text.contains("几率额外回复") {
        (Kind::HitSp, &["prob", "sp"])
    } else if text.contains("受到来自【萨卡兹】敌人的伤害降低") {
        (Kind::TagProtect, &["damage_resistance"])
    } else if text.contains("拥有抵抗") && bb.contains_key("damage_scale") {
        (
            Kind::EnvironmentProtect,
            &["one_minus_status_resistance", "damage_scale"],
        )
    } else if text.contains("未开启技能时，获得迷彩") {
        (Kind::IdleCamouflage, &["base_attack_time"])
    } else if text.contains("陷阱触发后") && text.contains("攻击力") && text.contains("最多叠加")
    {
        (Kind::TrapStacks, &["atk", "max_stack_cnt"])
    } else if text.contains("部署后立即获得相当于生命上限") && bb.contains_key("born_hp_ratio")
    {
        (
            Kind::BornKillBarrier,
            &["born_hp_ratio", "kill_hp_ratio", "max_hp_ratio"],
        )
    } else if text.contains("受到攻击时，有") && text.contains("几率回复") {
        (Kind::TakeHitSp, &["prob", "sp"])
    } else if text.contains("攻击对敌人施加效果") && text.contains("效果最多叠加三层")
    {
        (
            Kind::AttackStackDot,
            &[
                "move_speed",
                "atk_ratio",
                "max_stack_cnt",
                "debuff_duration",
                "interval",
            ],
        )
    } else if text.contains("攻击处于凋亡损伤爆发期间的敌人") {
        (Kind::BurstElementDot, &["element_atk_scale"])
    } else if text.contains("对每个敌人首次造成伤害后") && text.contains("特殊能力失效")
    {
        (Kind::FirstSilence, &["silence"])
    } else if text.contains("受到过来自")
        && text.contains("侵蚀损伤爆发时")
        && text.contains("屏障")
    {
        (
            Kind::MarkedErosion,
            &["def", "shield_value", "max_stack_cnt", "scale"],
        )
    } else if text.contains("部署后第2次开启技能之前，技力自然回复速度") {
        (Kind::SpUntilCasts, &["sp_recovery_per_sec", "cnt"])
    } else if text.contains("非技能期间，连续攻击") && text.contains("最多3层") {
        (
            Kind::AttackCombo,
            &["atk", "hit_num", "attack@clear_attackcount_time"],
        )
    } else if text.contains("特性溅射造成的物理伤害提升") && text.contains("每个高台")
    {
        (
            Kind::HighSplash,
            &["damage_scale", "attack@splash_atk_scale", "attack@sluggish"],
        )
    } else if text.contains("优先攻击防御力最高的敌人") {
        (Kind::HighestDefense, &["atk"])
    } else if text.contains("如果2秒内没有主动攻击过") {
        (Kind::ChargedAttack, &["atk_scale", "attack@delay"])
    } else if text.contains("在场时，每次攻击到敌人偷取") && text.contains("点防御力")
    {
        (
            Kind::StealStats,
            &[
                "attack@steal_atk",
                "attack@steal_atk_max",
                "attack@steal_def",
                "attack@steal_def_max",
            ],
        )
    } else if text.contains("技能未开启时每")
        && text.contains("生命最低的友方单位")
        && text.contains("作为治疗目标")
    {
        (Kind::IdleHeal, &["attack@heal_cd", "attack@heal_scale"])
    } else {
        return None;
    };
    if matches!(kind, Kind::DroneBonus | Kind::TagProtect) && tag.is_empty() {
        return None;
    }
    if keys.iter().any(|k| !bb.contains_key(*k)) {
        return None;
    }
    Some(Plan {
        source_talent: None,
        kind,
        tag,
        attack_modes: objects
            .comps
            .iter()
            .filter(|c| c.kind == "talent")
            .flat_map(|c| {
                std::iter::once(
                    c.opts
                        .get("_attackBlackboardModeIndex")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0),
                )
                .chain(
                    c.opts
                        .get("_extraAttackBlackboardModeIndices")
                        .and_then(|v| v.as_array())
                        .into_iter()
                        .flatten()
                        .filter_map(|v| v.as_i64()),
                )
            })
            .collect(),
        priority_name: text
            .split_once("优先选择")
            .and_then(|(_, t)| t.split_once("作为治疗目标"))
            .map_or(String::new(), |(t, _)| t.into()),
        trait_bb: BTreeMap::new(),
        token: None,
        bb: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
    })
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn literal_clauses_require_their_operands() {
        let objects = crate::opcomp::TalentObjs {
            comps: vec![crate::prefab::Comp {
                class: "PassiveBuffAbility".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut candidate = serde_json::json!({"description":"技能结束后，50%几率立即回复50%的最大技力","blackboard":[]});
        assert!(compile(&candidate, &objects).is_none());
        candidate["blackboard"] =
            serde_json::json!([{"key":"prob","value":0.5},{"key":"sp","value":0.5}]);
        assert_eq!(compile(&candidate, &objects).unwrap().kind, Kind::FinishSp);
        candidate["description"] = serde_json::json!("未实现的额外效果");
        assert!(compile(&candidate, &objects).is_none());
    }
}

pub(crate) fn bind(
    p: &mut Plan,
    c: &Value,
    sc: &crate::snapshot::SquadChar,
    data: &crate::data::GameData,
) -> Result<(), String> {
    if let Some(token) = p.token.as_mut() {
        crate::talent_passive_tokens::bind(token, data, c, sc)?;
    }
    if p.kind == Kind::HighSplash {
        let t = crate::optalent::active_candidate(
            &c["trait"],
            sc.evolve_phase as i64,
            sc.level,
            sc.potential_rank,
        )
        .ok_or("splash trait board absent")?;
        p.trait_bb = blackboard(&t["blackboard"])
            .into_iter()
            .map(|(k, v)| (k, Fp::from_data(v)))
            .collect();
        for k in ["attack@ability_range_radius", "attack@atk_scale_2"] {
            if !p.trait_bb.contains_key(k) {
                return Err(format!("splash trait {k} absent"));
            }
        }
    }
    Ok(())
}
