//! [STUB AppearSkill/BasicSkill] Literal passive clauses, selected by prose and blackboard.
use crate::{
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::collections::BTreeMap;

impl Kind {
    /// P3 D19: a passive skill that only adds attributes, a shield or an HP
    /// change. The native normal attack is the mode's attack Ability
    /// whatever the skill (Gravel S1 skchr_gravel_1 is an ActiveBuffAbility
    /// beside the MultiMeleeAttack `_attack`), so these owners attack through
    /// the ordinary cast, not the literal passive attack.
    pub fn attack_neutral(self) -> bool {
        matches!(self, Kind::Stats | Kind::DecayDefense | Kind::DecayBarrier | Kind::PhysicalBarrier | Kind::LoseCurrentHp | Kind::LoseMaxHp)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Stats,
    Evade,
    Camouflage,
    DecayDefense,
    DecayBarrier,
    PhysicalBarrier,
    LoseCurrentHp,
    LoseMaxHp,
    AttackStacks,
    Poison,
    Slow,
    AttackDebuff,
    SilenceDot,
    MissingHp,
    Reflect,
    AllBlocked,
    CostAttack,
    Burst,
    PullBurst,
    RandomPush,
    SleepBurst,
    TileMagic,
    MagicDouble,
    SwordRain,
    Flying,
    FlyingDouble,
    TripleAttack,
    Sixteen,
    Dash,
    SmokeBurst,
    SmokeAmbush,
    CritEvade,
    TalentDouble,
    Peak,
    Substitute,
    Sentinel,
    Slotless,
    HealBoost,
    BarrierDevice,
    SpeedDevice,
    CoinHeal,
    CoinBomb,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub duration: Option<Fp>,
    pub talent: BTreeMap<String, Fp>,
    pub second_talent: BTreeMap<String, Fp>,
    pub trait_board: BTreeMap<String, Fp>,
    pub device: Option<Device>,
}
impl Plan {
    pub fn v(&self, key: &str) -> Fp {
        self.values.get(key).copied().unwrap_or(Fp::ZERO)
    }
}

pub fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, unresolved) = render(lv["description"].as_str()?, &bb);
    if !unresolved.is_empty() || bb.values().any(|v| !v.is_finite()) {
        return None;
    }
    let kind = if text.contains("精力充沛") {
        Kind::Peak
    } else if text.contains("全息幻影") {
        Kind::Substitute
    } else if text.contains("影哨") {
        Kind::Sentinel
    } else if text.contains("不消耗部署位") {
        Kind::Slotless
    } else if text.contains("每次治疗使目标") {
        Kind::HealBoost
    } else if text.contains("自身和拥有装置屏障") {
        Kind::BarrierDevice
    } else if text.contains("支援装置持续时间") {
        Kind::SpeedDevice
    } else if text.contains("金币") && text.contains("恢复相当于攻击力") {
        Kind::CoinHeal
    } else if text.contains("金币") && text.contains("香槟炸弹") {
        Kind::CoinBomb
    } else if text.contains("第一天赋触发概率提升至") {
        Kind::CritEvade
    } else if text.contains("每次攻击时获得") && text.contains("部署费用") {
        Kind::CostAttack
    } else if text.contains("立刻起飞") {
        if text.contains("同时攻击两个目标") {
            Kind::FlyingDouble
        } else {
            Kind::Flying
        }
    } else if text.contains("同一目标的第三次攻击") {
        Kind::TripleAttack
    } else if text.contains("16次斩击") {
        Kind::Sixteen
    } else if text.contains("向前突进2格") {
        Kind::Dash
    } else if text.contains("烟雾") && text.contains("每") && text.contains("现身") {
        Kind::SmokeAmbush
    } else if text.contains("烟雾") && text.contains("停止攻击") {
        Kind::SmokeBurst
    } else if text.contains("陷入沉睡") {
        Kind::SleepBurst
    } else if text.contains("目标格") && text.contains("地面单体") {
        Kind::TileMagic
    } else if text.contains("剑雨") {
        Kind::SwordRain
    } else if text.contains("法术抗性-") && text.contains("攻击变为二连击") {
        Kind::MagicDouble
    } else if text.contains("随机施加以下任意一个状态") {
        Kind::RandomPush
    } else if text.contains("空间源石技艺") {
        Kind::PullBurst
    } else if text.contains("部署后立即对周围所有敌人造成") {
        Kind::Burst
    } else if text.contains("第一天赋效果提升至") && text.contains("连击") {
        Kind::TalentDouble
    } else if text.contains("防御力") && text.contains("持续衰减") && !text.contains("屏障")
    {
        Kind::DecayDefense
    } else if text.contains("屏障") && text.contains("持续衰减") {
        if text.contains("流失") {
            Kind::LoseMaxHp
        } else {
            Kind::DecayBarrier
        }
    } else if text.contains("物理伤害的屏障") {
        Kind::PhysicalBarrier
    } else if text.contains("当前生命") && text.contains("流失") {
        Kind::LoseCurrentHp
    } else if text.contains("每攻击一次消耗一层") {
        Kind::AttackStacks
    } else if text.contains("普通攻击时对击中目标额外造成每秒") {
        Kind::Poison
    } else if text.starts_with("每次攻击会在") && text.contains("移动速度") {
        Kind::Slow
    } else if text.contains("被攻击目标") && text.contains("攻击力-") {
        Kind::AttackDebuff
    } else if text.contains("攻击使命中目标失去特殊能力") && text.contains("每秒受到")
    {
        Kind::SilenceDot
    } else if text.starts_with("目标敌人的生命") {
        Kind::MissingHp
    } else if text.contains("每次受到攻击时对目标造成") {
        Kind::Reflect
    } else if text.contains("同时攻击阻挡的所有敌人") {
        Kind::AllBlocked
    } else if text.contains("迷彩") {
        Kind::Camouflage
    } else if text.contains("闪避") && !text.contains("第一天赋") && !text.contains("起飞")
    {
        Kind::Evade
    } else {
        // Complete scalar descriptions only; compound clauses remain uncompiled.
        let scalar = text.split('，').all(|c| {
            [
                "部署后",
                "攻击力+",
                "防御力+",
                "攻击速度+",
                "最大生命值+",
                "法术抗性+",
            ]
            .iter()
            .any(|p| c.starts_with(p))
                && !c.contains('并')
                && !c.contains('每')
                && !c.contains("天赋")
        });
        if !scalar
            || !bb.keys().all(|k| {
                matches!(
                    k.as_str(),
                    "atk" | "def" | "attack_speed" | "max_hp" | "magic_resistance" | "duration"
                )
            })
        {
            return None;
        }
        Kind::Stats
    };
    let duration = match kind {
        Kind::Slow
        | Kind::Poison
        | Kind::MissingHp
        | Kind::Reflect
        | Kind::Substitute
        | Kind::Peak => None,
        _ => bb
            .get("duration")
            .copied()
            .or_else(|| lv["duration"].as_f64().filter(|v| *v > 0.0))
            .map(Fp::from_data),
    };
    let required: &[&str] = match kind {
        Kind::DecayDefense => &["def", "duration"],
        Kind::DecayBarrier | Kind::PhysicalBarrier => &["hp_ratio", "duration"],
        Kind::LoseCurrentHp => &["atk", "hp_ratio", "duration"],
        Kind::LoseMaxHp => &[
            "morgan_s_2.hp_ratio",
            "hp_ratio",
            "shield_duration",
            "attack@atk_scale",
        ],
        Kind::AttackStacks => &["atk", "times"],
        Kind::Poison => &["attack@poison_damage", "attack@duration"],
        Kind::Slow => &["move_speed", "duration"],
        Kind::AttackDebuff => &[
            "waaifu_s_1[self].atk",
            "attack@waaifu_s_1[debuff].atk",
            "attack@waaifu_s_1[debuff].duration",
        ],
        Kind::SilenceDot => &[
            "attack@silence",
            "attack@texas2_s_1[dot].dot_damage",
            "attack@texas2_s_1[dot].duration",
        ],
        Kind::MissingHp => &["hp_ratio_drop", "atk_scale_up"],
        Kind::Reflect => &["def", "atk_scale"],
        Kind::CostAttack => &["atk", "cost"],
        Kind::Burst | Kind::PullBurst | Kind::RandomPush => &["atk_scale"],
        Kind::SleepBurst | Kind::TileMagic => &["atk_scale", "duration"],
        Kind::MagicDouble => &["atk", "atk_scale", "magic_resistance", "debuff_duration"],
        Kind::SwordRain => &[
            "appear.atk_scale",
            "appear.stun",
            "atk_scale",
            "stun",
            "max_target",
            "texas2_s_3[sword].interval",
        ],
        Kind::Sixteen => &["atk_scale", "talent_scale_display", "taunt_level"],
        Kind::Dash => &[
            "atk_scale",
            "min_dist",
            "max_dist",
            "dist_unit",
            "dist_interval",
        ],
        Kind::Peak => &["peak_performance.atk", "peak_performance.hp_ratio"],
        Kind::CoinHeal => &["sp", "attack@heal_scale"],
        Kind::CoinBomb => &["sp", "atk_scale", "sluggish"],
        _ => &[],
    };
    if required.iter().any(|key| !bb.contains_key(*key)) {
        return None;
    }
    Some(Plan {
        kind,
        values: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
        duration,
        talent: BTreeMap::new(),
        second_talent: BTreeMap::new(),
        trait_board: BTreeMap::new(),
        device: None,
    })
}

/// Selected first-talent operands follow the same phase/level/potential as the operator.
pub fn bind(
    skill: &mut crate::skill::SkillDef,
    character: &Value,
    squad: &crate::snapshot::SquadChar,
    table: &Value,
) {
    let Some(plan) = skill
        .prefab
        .as_mut()
        .and_then(|p| std::sync::Arc::make_mut(p).passive.as_mut())
    else {
        return;
    };
    let plan = std::sync::Arc::make_mut(plan);
    if let Some(candidate) = crate::optalent::active_candidate(
        &character["talents"][1],
        squad.evolve_phase as i64,
        squad.level,
        squad.potential_rank,
    ) {
        plan.second_talent = blackboard(&candidate["blackboard"])
            .into_iter()
            .map(|(k, v)| (k, Fp::from_data(v)))
            .collect();
    }
    if let Some(candidate) = crate::optalent::active_candidate(
        &character["trait"],
        squad.evolve_phase as i64,
        squad.level,
        squad.potential_rank,
    ) {
        plan.trait_board = blackboard(&candidate["blackboard"])
            .into_iter()
            .map(|(k, v)| (k, Fp::from_data(v)))
            .collect();
    }
    if let Some(candidate) = crate::optalent::active_candidate(
        &character["talents"][0],
        squad.evolve_phase as i64,
        squad.level,
        squad.potential_rank,
    ) {
        plan.talent = blackboard(&candidate["blackboard"])
            .into_iter()
            .map(|(k, v)| (k, Fp::from_data(v)))
            .collect();
        if let Some(token) = candidate["tokenKey"]
            .as_str()
            .filter(|_| matches!(plan.kind, Kind::BarrierDevice | Kind::SpeedDevice))
        {
            let raw = &table[token];
            if let Some(token_talent) = crate::optalent::active_candidate(
                &raw["talents"][0],
                squad.evolve_phase as i64,
                squad.level,
                squad.potential_rank,
            ) {
                let stats = &raw["phases"][0]["attributesKeyFrames"][0]["data"];
                plan.device = Some(Device {
                    token: token.into(),
                    // [STUB RechargeToken] Prose carry count is not the BB capacity.
                    count: crate::talent_passive_tokens::carry_count(&render(
                        candidate["description"].as_str().unwrap_or(""),
                        &blackboard(&candidate["blackboard"])).0).unwrap_or_else(|| plan
                        .talent
                        .get("cnt")
                        .copied()
                        .unwrap_or(Fp::ZERO)
                        .floor_int()
                        .max(0) as u32),
                    cap: stats["maxDeployCount"].as_u64().unwrap_or(2) as u32,
                    cost: stats["cost"].as_i64().unwrap_or(5),
                    board: blackboard(&token_talent["blackboard"])
                        .into_iter()
                        .map(|(k, v)| (k, Fp::from_data(v)))
                        .collect(),
                });
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Device {
    pub token: String,
    pub count: u32,
    pub cap: u32,
    pub cost: i64,
    pub board: BTreeMap<String, Fp>,
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn unknown_or_incomplete_clauses_are_not_accepted() {
        assert!(compile(&json!({"description":"部署后攻击力+{atk:0%}，并召唤未知单位", "blackboard":[{"key":"atk","value":0.5}]})).is_none());
        assert!(
            compile(&json!({"description":"部署后攻击力+{missing}", "blackboard":[]})).is_none()
        );
        assert!(compile(&json!({"description":"目标敌人的生命每降低20%，对其造成伤害时的攻击力+10%", "blackboard":[]})).is_none());
    }
    #[test]
    fn hit_duration_does_not_expire_the_passive_listener() {
        let p=compile(&json!({"description":"每次攻击会在{duration}秒内令命中目标移动速度-50%", "duration":-1,"blackboard":[{"key":"duration","value":5},{"key":"move_speed","value":-0.5}]})).unwrap();
        assert_eq!(p.kind, Kind::Slow);
        assert_eq!(p.duration, None);
    }
}
