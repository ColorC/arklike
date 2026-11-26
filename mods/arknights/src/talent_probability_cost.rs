//! [STUB BasicSkill/ReplacementSkill] Literal talent, probability and cost skills.
//! Complete prose shapes select an effect; selected-level blackboards supply
//! every operand. No operator or skill identifier is used for dispatch.
use crate::{
    data::DamageType,
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    CostBurst,
    CostNext,
    CostNextDot,
    CostNextExtraMagic,
    CriticalInfinite,
    AllyMagicEvade,
    AllyPhysicalEvade,
    RootProbability,
    RandomVolleyLevitate,
    ToggleBlockedEvade,
    RandomStance,
    SuccessFailureBurst,
    NextPhysicalDodge,
    RepeatCostDuration,
    PioneerCostAura,
    DeathHealEvade,
    StealDefenseCost,
    TacticalSleepCost,
    TacticalSleepBurst,
    RefreshReinforcementCost,
    CrabCostAura,
    WolfStockCost,
    WolfNextCost,
    DeckDiscountShield,
    RallyCompoundCost,
    EquipmentCombo,
    EquipmentAdapt,
    EquipmentExtend,
    CopyAttackMode,
    CopyControlMode,
    TalentAuraHitrate,
    RootDotTalent,
    RegenTalent,
    ShieldResetTalent,
    JumpHealTalent,
    TalentNextProbability,
    LethalProtectTalent,
    SleepCascadeTalent,
    ProtectHealTalent,
    RepeatTalentVolley,
    BatteryTalent,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub duration: Fp,
    pub dtype: DamageType,
    pub values: BTreeMap<String, Fp>,
    pub talent: BTreeMap<String, Fp>,
    pub talent_second: BTreeMap<String, Fp>,
}

impl Plan {
    pub fn value(&self, key: &str) -> Fp {
        self.values.get(key).copied().unwrap_or(Fp::ZERO)
    }

    pub fn talent_value(&self, key: &str) -> Fp {
        self.talent.get(key).copied().unwrap_or(Fp::ZERO)
    }

    pub fn talent_second_value(&self, key: &str) -> Fp {
        self.talent_second.get(key).copied().unwrap_or(Fp::ZERO)
    }

    pub fn count(&self, key: &str) -> usize {
        self.value(key).floor_int().max(0) as usize
    }

    pub fn next_attack(&self) -> bool {
        matches!(self.kind, Kind::CostNext | Kind::CostNextDot | Kind::CostNextExtraMagic | Kind::TalentNextProbability)
    }

    pub fn instant(&self) -> bool {
        matches!(self.kind, Kind::CostBurst | Kind::CostNext | Kind::CostNextDot | Kind::CostNextExtraMagic | Kind::TalentNextProbability | Kind::SuccessFailureBurst | Kind::NextPhysicalDodge | Kind::RefreshReinforcementCost | Kind::WolfStockCost | Kind::DeckDiscountShield)
    }

    pub fn infinite(&self) -> bool {
        if matches!(self.kind, Kind::WolfNextCost | Kind::TacticalSleepBurst) {
            return true;
        }
        self.duration <= Fp::ZERO && !self.instant()
    }

    pub fn needs_summon_plan(&self) -> bool {
        matches!(self.kind, Kind::TacticalSleepCost | Kind::TacticalSleepBurst | Kind::RefreshReinforcementCost | Kind::CrabCostAura | Kind::WolfStockCost | Kind::WolfNextCost | Kind::DeckDiscountShield | Kind::RallyCompoundCost | Kind::CopyAttackMode | Kind::CopyControlMode | Kind::JumpHealTalent | Kind::BatteryTalent)
    }

    pub fn required_cost(&self) -> Option<i64> {
        matches!(self.kind, Kind::EquipmentCombo | Kind::EquipmentAdapt | Kind::EquipmentExtend).then(|| self.value("cost").floor_int())
    }

    pub fn manual_close(&self) -> bool {
        matches!(self.kind, Kind::ToggleBlockedEvade | Kind::RandomStance | Kind::ShieldResetTalent | Kind::LethalProtectTalent | Kind::SleepCascadeTalent)
    }
}

pub fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    if bb.values().any(|v| !v.is_finite()) || lv["durationType"].as_i64()? != 0 {
        return None;
    }
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() {
        return None;
    }
    let kind = if text.starts_with("立即获得") && text.contains("闪避下次物理攻击") {
        Kind::NextPhysicalDodge
    } else if text.contains("当次攻击的攻击力提升") && text.contains("持续时间无限") {
        Kind::CriticalInfinite
    } else if text.contains("攻击范围内的友方单位法术抗性") && text.contains("法术闪避") {
        Kind::AllyMagicEvade
    } else if text.contains("攻击范围内的友方单位获得") && text.contains("物理闪避") {
        Kind::AllyPhysicalEvade
    } else if text.contains("每次攻击使命中目标移动速度") && text.contains("束缚") {
        Kind::RootProbability
    } else if text.contains("9连发") && text.contains("随机攻击范围内的目标") && text.contains("浮空") {
        Kind::RandomVolleyLevitate
    } else if text.contains("可以在下列状态和初始状态间切换") && text.contains("同时攻击阻挡的所有敌人") {
        Kind::ToggleBlockedEvade
    } else if text.contains("以下三种效果中随机获得一种") {
        Kind::RandomStance
    } else if text.contains("的几率失败") && text.contains("失去特殊能力") {
        Kind::SuccessFailureBurst
    } else if text.contains("第二次及以后使用时") && text.contains("额外获得") && text.contains("持续时间无限") {
        Kind::RepeatCostDuration
    } else if text.contains("所有先锋干员攻击力和防御力") && text.contains("击杀敌人时额外获得") {
        Kind::PioneerCostAura
    } else if text.contains("攻击范围内有敌人倒下时") && text.contains("物理闪避") {
        Kind::DeathHealEvade
    } else if text.contains("偷取") && text.contains("防御力") && text.contains("每次攻击获得") {
        Kind::StealDefenseCost
    } else if text.contains("眠兽进入休眠") && text.contains("受到伤害时醒来") {
        Kind::TacticalSleepCost
    } else if text.contains("战术点周围") && text.contains("眠兽的攻击变为群体法术攻击") {
        Kind::TacticalSleepBurst
    } else if text.contains("立刻刷新援军") {
        Kind::RefreshReinforcementCost
    } else if text.contains("临时召唤磐蟹") && text.contains("所有磐蟹的防御力") {
        Kind::CrabCostAura
    } else if text.contains("增加一只") && text.contains("狼影") {
        Kind::WolfStockCost
    } else if text.contains("狼群下次攻击") && text.contains("若狼群击倒敌人") {
        Kind::WolfNextCost
    } else if text.contains("风雪之眼") && text.contains("屏障") && text.starts_with("立刻获得") {
        Kind::DeckDiscountShield
    } else if text.contains("自身的援军防御力") && text.contains("返还部署费用") {
        Kind::RallyCompoundCost
    } else if text.contains("交替使用五连击与十连击") {
        Kind::EquipmentCombo
    } else if text.contains("每消耗一层充能") && text.contains("装备应变") {
        Kind::EquipmentAdapt
    } else if text.contains("延长") && text.contains("技能持续时间") && text.contains("装备应变") {
        Kind::EquipmentExtend
    } else if text.contains("若流形为近战复制体") && text.contains("若为远程复制体") && text.contains("二连击") {
        Kind::CopyAttackMode
    } else if text.contains("若流形为近战复制体时每") && text.contains("刷新所有流形") {
        Kind::CopyControlMode
    } else if text.contains("第一天赋的效果提升至") && text.contains("脆弱") && text.contains("虚弱") {
        Kind::TalentAuraHitrate
    } else if text.contains("攻击范围内处于") && text.contains("束缚") && text.contains("每") && text.contains("法术伤害") {
        Kind::RootDotTalent
    } else if text.contains("天赋效果提升至") && text.contains("每秒相当于攻击力") && text.contains("法术伤害") {
        Kind::RegenTalent
    } else if text.contains("琉璃璧破碎的伤害阈值提升至") {
        Kind::ShieldResetTalent
    } else if text.contains("重构体每受到一次Mon3tr的治疗") {
        Kind::JumpHealTalent
    } else if text.contains("下一次攻击的攻击力提高至") && text.contains("天赋发动概率提高至") {
        Kind::TalentNextProbability
    } else if text.contains("技能期间仅一次") && text.contains("生命值在") && text.contains("不低于1") {
        Kind::LethalProtectTalent
    } else if text.contains("使自身与攻击范围内生命比例最低的干员陷入") {
        Kind::SleepCascadeTalent
    } else if text.contains("天赋的触发条件变为") && text.contains("庇护") && text.contains("每秒恢复攻击范围内友军") {
        Kind::ProtectHealTalent
    } else if text.contains("第二天赋的触发几率提升至") && text.contains("第二次及以后使用时") {
        Kind::RepeatTalentVolley
    } else if text.contains("技能结束后获得一个可靠电池") {
        Kind::BatteryTalent
    } else if text.starts_with("立即获得")
        && text.contains("费用")
        && text.contains("连续斩击")
        && text.contains("无视目标")
    {
        Kind::CostBurst
    } else if text.starts_with("立即获得")
        && text.contains("费用")
        && text.contains("法术抗性")
        && text.contains("法术伤害")
    {
        Kind::CostBurst
    } else if text.starts_with("立即获得")
        && text.contains("费用")
        && text.contains("两次")
        && text.contains("晕眩")
        && text.contains("法术伤害")
    {
        Kind::CostBurst
    } else if text.starts_with("下次攻击使目标")
        && text.contains("每秒受到")
        && text.contains("部署费用")
    {
        Kind::CostNextDot
    } else if text.starts_with("下次攻击额外造成")
        && text.contains("法术伤害")
        && text.contains("部署费用")
    {
        Kind::CostNextExtraMagic
    } else if text.starts_with("下次攻击造成相当于攻击力")
        && text.contains("物理伤害")
        && text.contains("部署费用")
    {
        Kind::CostNext
    } else {
        return None;
    };
    let required: &[&str] = match kind {
        Kind::CostBurst => &["cost", "atk_scale"],
        Kind::CostNext => &["cost", "atk_scale"],
        Kind::CostNextDot => &["cost", "bleed_atk_scale", "bleed_duration"],
        Kind::CostNextExtraMagic => &["cost", "extra_damage_ratio"],
        Kind::CriticalInfinite => &["atk", "prob", "atk_scale"],
        Kind::AllyMagicEvade => &["atk", "magic_resistance", "prob"],
        Kind::AllyPhysicalEvade => &["prob"],
        Kind::RootProbability => &["attack_speed", "move_speed", "prob", "debuff"],
        Kind::RandomVolleyLevitate => &["attack@atk_scale", "attack@prob", "attack@levitate"],
        Kind::ToggleBlockedEvade => &["attack_speed", "prob"],
        Kind::RandomStance => &["atk", "nothin_s_2[a][attack_speed_down].attack_speed", "nothin_s_2[a][attack_speed_down].duration", "attack_speed", "prob", "block_cnt"],
        Kind::SuccessFailureBurst => &["prob", "success.atk_scale", "success.silence", "failure.stun"],
        Kind::NextPhysicalDodge => &["cost"],
        Kind::RepeatCostDuration => &["cost", "duration", "atk", "def", "buildr_s_2[b].cost", "buildr_s_2[b].interval"],
        Kind::PioneerCostAura => &["value", "interval", "cost", "atk", "def"],
        Kind::DeathHealEvade => &["atk", "prob", "hp_ratio"],
        Kind::StealDefenseCost => &["attack_speed", "cost", "def_steal", "def_steal_max"],
        Kind::TacticalSleepCost => &["cost", "hp_recovery_per_sec_by_max_hp_ratio", "blkngt_hypnos_s_1[rage].atk", "blkngt_hypnos_s_1[rage].attack_speed", "blkngt_hypnos_s_1[rage].duration"],
        Kind::TacticalSleepBurst => &["blkngt_s_2.atk_scale", "cost", "blkngt_s_2.duration"],
        Kind::RefreshReinforcementCost => &["cost"],
        Kind::CrabCostAura => &["value", "attack@def", "interval", "cost"],
        Kind::WolfStockCost => &["cost"],
        Kind::WolfNextCost => &["cost", "vigil_wolf_s_2.atk_scale", "vigil_wolf_s_2.hp_ratio", "vigil_wolf_s_2.cost"],
        Kind::DeckDiscountShield => &["cost", "svash2_s_1[deck].cost", "svash2_s_1[deck].shield"],
        Kind::RallyCompoundCost => &["cost", "cost_return", "block_cnt", "def", "atk", "attack@max_target", "cost_period", "closur_s_2[add_cost_period].cost", "closur_s_2[add_cost_period].interval"],
        Kind::EquipmentCombo => &["cost", "attack@atk_magic", "base_attack_time", "atk_magic"],
        Kind::EquipmentAdapt => &["atk", "def", "cost", "attack@extra_physic_atk_scale", "attack@extra_magic_atk_scale", "retrigger_cost"],
        Kind::EquipmentExtend => &["atk", "attack@max_target", "cost", "retrigger_cost", "extra.duration"],
        Kind::CopyAttackMode => &["cost", "atk", "damage_resistance", "hp_recovery_per_sec_by_max_hp_ratio"],
        Kind::CopyControlMode => &["cost", "atk", "mlyss_s_3[token_melee_trigger].interval", "mlyss_s_3[unmoveable].duration"],
        Kind::TalentAuraHitrate => &["acsupo_s_3.atk", "talent_scale", "damage_scale", "atk"],
        Kind::RootDotTalent => &["base_attack_time", "talent_scale", "indigo_s_2[damage].atk_scale", "indigo_s_2[damage].interval"],
        Kind::RegenTalent => &["talent_scale", "attack@atk_scale", "attack@duration"],
        Kind::ShieldResetTalent => &["atk", "talent_scale"],
        Kind::JumpHealTalent => &["talent_scale"],
        Kind::TalentNextProbability => &["atk_scale", "talent@prob"],
        Kind::LethalProtectTalent => &["atk", "talent_scale", "grave_duration", "skill_max_trigger_time"],
        Kind::SleepCascadeTalent => &["talent_scale", "atk"],
        Kind::ProtectHealTalent => &["talent@hp_ratio", "talent_scale", "attack@atk_to_hp_recovery_ratio"],
        Kind::RepeatTalentVolley => &["base_attack_time", "atk", "def", "magic_resistance", "enhance_duration", "talent_scale", "duration_plus"],
        Kind::BatteryTalent => &["atk", "talent_scale", "base_attack_time", "windft_s_2_recharge.cnt"],
    };
    if required.iter().any(|key| !bb.contains_key(*key)) {
        return None;
    }
    if kind == Kind::CostBurst
        && (text.contains("连续斩击") && !bb.contains_key("times")
            || text.contains("无视目标") && !bb.contains_key("def_penetrate")
            || text.contains("法术抗性") && (!bb.contains_key("magic_resistance") || !bb.contains_key("duration"))
            || text.contains("晕眩") && !bb.contains_key("stun"))
    {
        return None;
    }
    let dtype = if text.contains("法术伤害") && kind == Kind::CostBurst {
        DamageType::Magical
    } else {
        DamageType::Physical
    };
    let mut values: BTreeMap<_, _> = bb.into_iter().map(|(key, value)| (key, Fp::from_data(value))).collect();
    if kind == Kind::CostBurst && text.contains("两次") {
        values.insert("times".into(), Fp::from_int(2));
    }
    Some(Plan {
        kind,
        duration: Fp::from_data(lv["duration"].as_f64()?),
        dtype,
        values,
        talent: Default::default(),
        talent_second: Default::default(),
    })
}

/// Bind the selected talent candidates used by literal skill effects.
pub fn bind(skill: &mut crate::skill::SkillDef, character: &Value, squad: &crate::snapshot::SquadChar) {
    let Some(kind) = skill.prefab.as_ref().and_then(|plan| plan.talent_probability_cost.as_ref().map(|plan| plan.kind)) else {
        return;
    };
    let required: &[usize] = match kind {
        Kind::TalentAuraHitrate => &[0, 1],
        Kind::RootDotTalent | Kind::RegenTalent | Kind::ShieldResetTalent | Kind::TalentNextProbability | Kind::LethalProtectTalent | Kind::SleepCascadeTalent | Kind::ProtectHealTalent | Kind::BatteryTalent => &[0],
        Kind::JumpHealTalent | Kind::RepeatTalentVolley => &[1],
        _ => return,
    };
    for &index in required {
        let talent = &character["talents"][index];
        if talent["candidates"].as_array().is_none_or(|candidates| candidates.is_empty()) {
            skill.family = crate::skill::Family::Unsupported("talent_probability_cost_operands");
            skill.refusal = Some(format!("talent {index} candidates are unavailable"));
            return;
        }
        let Some(candidate) = crate::optalent::active_candidate(talent, squad.evolve_phase as i64, squad.level, squad.potential_rank) else {
            // 天赋尚未随精英阶段解锁时，技能仍可使用；该天赋没有可提升的效果。
            continue;
        };
        let mut board: BTreeMap<_, _> = blackboard(&candidate["blackboard"]).into_iter().map(|(key, value)| (key, Fp::from_data(value))).collect();
        let keys: &[&str] = match (kind, index) {
            (Kind::TalentAuraHitrate, 0) => &["attack_speed", "acsupo_t_1[ally].attack_speed"],
            (Kind::TalentAuraHitrate, 1) => &["damage_hitrate_physical", "damage_hitrate_magical"],
            (Kind::RootDotTalent, _) => &["prob", "duration"],
            (Kind::RegenTalent, _) => &["hp_recovery_per_sec_by_max_hp_ratio", "kirara_t_2.hp_recovery_per_sec_by_max_hp_ratio"],
            (Kind::ShieldResetTalent, _) => &["value", "atk_scale", "stun", "interval"],
            (Kind::JumpHealTalent, _) => &["attack_speed", "buff_duration"],
            (Kind::TalentNextProbability, _) => &["atk_scale", "def", "defdown_duration"],
            (Kind::LethalProtectTalent, _) => &["damage_resistance_base", "min_hp_ratio"],
            (Kind::SleepCascadeTalent, _) => &["damage_atk_scale"],
            (Kind::ProtectHealTalent, _) => &["damage_resistance"],
            (Kind::RepeatTalentVolley, _) => &["prob"],
            (Kind::BatteryTalent, _) => &["atk", "duration", "cnt"],
            _ => &[],
        };
        if let Some(key) = keys.iter().find(|key| !board.contains_key(**key)) {
            skill.family = crate::skill::Family::Unsupported("talent_probability_cost_operands");
            skill.refusal = Some(format!("talent {index} operand {key} is unavailable"));
            return;
        }
        if kind == Kind::LethalProtectTalent {
            let maximum = candidate["description"].as_str().and_then(|text| text.split("最大").nth(1)).and_then(|text| text.split('%').next()).and_then(|value| value.parse::<f64>().ok()).map(|value| Fp::from_data(value / 100.0));
            let Some(maximum) = maximum else {
                skill.family = crate::skill::Family::Unsupported("talent_probability_cost_operands");
                skill.refusal = Some("selected talent maximum resistance text is unavailable".into());
                return;
            };
            board.insert("damage_resistance_max".into(), maximum);
        }
        let plan = std::sync::Arc::make_mut(std::sync::Arc::make_mut(skill.prefab.as_mut().unwrap()).talent_probability_cost.as_mut().unwrap());
        if index == 0 {
            plan.talent = board;
        } else {
            plan.talent_second = board;
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unrelated_cost_text_is_not_partially_accepted() {
        let lv = json!({"description":"立即获得{cost}点部署费用并永久改变地形","durationType":0,"duration":0,"blackboard":[{"key":"cost","value":6.0}]});
        assert!(compile(&lv).is_none());
    }

    #[test]
    fn next_dot_requires_all_text_operands() {
        let lv = json!({"description":"下次攻击使目标{bleed_duration}秒内每秒受到法术伤害，并获得{cost}点部署费用","durationType":0,"duration":0,"blackboard":[{"key":"cost","value":2.0},{"key":"bleed_duration","value":3.0}]});
        assert!(compile(&lv).is_none());
    }

    #[test]
    fn selected_talent_respects_unlock_and_potential_without_refusing_skill() {
        let data = crate::data::GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        for (phase, potential) in [(0, 0), (2, 0), (2, 5)] {
            let squad: crate::snapshot::SquadChar = serde_json::from_value(json!({
                "charId":"char_340_shwaz", "evolvePhase":phase, "level":1,
                "mainSkillLvl":1, "skillIndex":0, "potentialRank":potential, "favorPoint":0
            })).unwrap();
            let op = data.operator(&squad).unwrap();
            let skill = op.skill.unwrap();
            assert!(skill.family.supported(), "{:?}", skill.refusal);
            let plan = skill.prefab.unwrap().talent_probability_cost.clone().unwrap();
            let candidate = crate::optalent::active_candidate(&data.character_table["char_340_shwaz"]["talents"][0], phase, 1, potential).unwrap();
            let board = blackboard(&candidate["blackboard"]);
            assert_eq!(plan.talent_value("atk_scale"), Fp::from_data(board["atk_scale"]));
            assert_eq!(plan.talent_value("def"), Fp::from_data(board["def"]));
        }
        let squad: crate::snapshot::SquadChar = serde_json::from_value(json!({
            "charId":"char_614_acsupo", "evolvePhase":1, "level":1,
            "mainSkillLvl":1, "skillIndex":2, "potentialRank":0, "favorPoint":0
        })).unwrap();
        // 独立检查绑定器：技能选择是否合法由编队入口负责，此处只验证未解锁的第二天赋不被启用。
        let op = data.operator(&squad).unwrap();
        let skill = op.skill.unwrap();
        assert!(skill.family.supported(), "{:?}", skill.refusal);
        assert!(skill.prefab.unwrap().talent_probability_cost.as_ref().unwrap().talent_second.is_empty());
    }
}
