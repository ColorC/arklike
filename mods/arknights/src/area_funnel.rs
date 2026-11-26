//! [STUB FunnelTrait/FunnelSkill] Literal floating-unit skills and trait ramps.
use crate::{
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Gdglow1,
    Gdglow2,
    Rockr,
    Tmslot,
    Whitw2,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub atk: Fp,
    pub attack_speed: Fp,
    pub drones: usize,
    pub init: Fp,
    pub delta: Fp,
    pub max: Fp,
    pub max_hits: u32,
    pub overdrive_scale: Fp,
}

pub fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() || lv["durationType"].as_i64()? != 0 {
        return None;
    }
    let kind = if text.contains("特性浮游单元伤害上限提升") {
        Kind::Rockr
    } else if text.starts_with("浮游单元") && text.contains("自身停止攻击") {
        Kind::Tmslot
    } else if text.starts_with("被动效果：浮游单元") && text.contains("随机锁定整个战场")
    {
        Kind::Whitw2
    } else if text.starts_with("浮游单元") && text.contains("持续时间无限") {
        Kind::Gdglow2
    } else if text.starts_with("浮游单元") && text.contains("攻击力") && text.contains("攻击速度")
    {
        Kind::Gdglow1
    } else {
        return None;
    };
    // Whitw2 writes the extra unit as the literal text +1; its attack@cnt is 0.
    let extra_drones = bb.get("attack@cnt").copied().unwrap_or(0.0) as usize;
    let extra_drones = if extra_drones == 0 && text.contains("浮游单元+1") {
        1
    } else {
        extra_drones
    };
    Some(Plan {
        kind,
        atk: Fp::from_data(bb["atk"]),
        attack_speed: Fp::from_data(bb.get("attack_speed").copied().unwrap_or(0.0)),
        drones: crate::trait_summon::BASE_FLOATING_UNIT_COUNT + extra_drones,
        init: Fp::ZERO,
        delta: Fp::ZERO,
        max: Fp::ZERO,
        max_hits: 0,
        overdrive_scale: Fp::from_data(bb.get("scale").copied().unwrap_or(1.0)),
    })
}

pub(crate) fn bind(
    skill: &mut crate::skill::SkillDef,
    character: &Value,
    squad: &crate::snapshot::SquadChar,
) {
    if skill
        .prefab
        .as_ref()
        .and_then(|p| p.area_funnel.as_ref())
        .is_none()
    {
        return;
    }
    let Some(candidate) = crate::optalent::active_candidate(
        &character["trait"],
        squad.evolve_phase as i64,
        squad.level,
        squad.potential_rank,
    ) else {
        return;
    };
    let bb = blackboard(&candidate["blackboard"]);
    let plan = std::sync::Arc::make_mut(
        std::sync::Arc::make_mut(skill.prefab.as_mut().unwrap())
            .area_funnel
            .as_mut()
            .unwrap(),
    );
    // [STUB MultiFunnelExtraActiveCntAbility] compile retained the skill's
    // explicit +N above the shared one-unit trait; child slots do not add units.
    plan.init = Fp::from_data(bb["init_atk_scale"]);
    plan.delta = Fp::from_data(bb["delta_atk_scale"]);
    plan.max = Fp::from_data(bb["max_atk_scale"]);
    plan.max_hits = bb["max_stack_cnt"] as u32;
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn duration_and_extra_drone_are_read_from_text() {
        let lv = serde_json::json!({"description":"浮游单元+1，释放浮游单元锁定敌人攻击，攻击力+60%\n持续时间无限","durationType":0,"blackboard":[{"key":"atk","value":0.6},{"key":"attack@cnt","value":1.0}]});
        let plan = compile(&lv).unwrap();
        assert_eq!(plan.kind, Kind::Gdglow2);
        assert_eq!(plan.drones, 2);
    }
}
