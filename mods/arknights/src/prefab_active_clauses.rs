//! [STUB ActiveBuffAbility] Literal compound clauses from rendered prose and
//! selected-level blackboards. Dispatch is by effect, never operator identity.
use crate::{
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Dodge,
    Undead,
    UndeadRetreat,
    Camouflage,
    Barrier,
    SlowTalent,
    Regeneration,
    Peak,
    StackAttack,
    Cycle,
    WarmVolley,
    Neural,
    Apoptosis,
    AttackHeal,
    Lifesteal,
    HpCompare,
    Pull,
    Chain,
    GlobalRange,
    Tornado,
    ColdDrones,
    InvisSteal,
    DuelDot,
    DelayDamage,
    MedicSp,
    ElementMedic,
    LinkedDef,
    AirborneRadius,
    WeakAura,
    Reflect,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub magical_dodge: bool,
    pub talents: Vec<BTreeMap<String, Fp>>,
    pub unblocked_only: bool,
    pub blocked_first: bool,
}
impl Plan {
    pub fn v(&self, key: &str) -> Fp {
        self.values.get(key).copied().unwrap_or(Fp::ZERO)
    }
    pub fn t(&self, key: &str) -> Fp {
        self.talents
            .iter()
            .find_map(|t| t.get(key))
            .copied()
            .unwrap_or(Fp::ZERO)
    }
}
pub fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() {
        return None;
    }
    let (kind, keys): (Kind, &[&str]) =
        if text.contains("物理和法术闪避") || text.contains("的物理闪避") {
            (Kind::Dodge, &["prob"])
        } else if text.contains("技能结束后视为被击倒") {
            (Kind::UndeadRetreat, &["atk", "attack_speed"])
        } else if text.contains("生命值始终不会低于1") {
            (Kind::Undead, &["atk", "stun"])
        } else if text.contains("并获得迷彩") {
            (Kind::Camouflage, &["atk"])
        } else if text.contains("立即获得相当于生命上限") && text.contains("屏障") {
            (
                Kind::Barrier,
                &["hp_ratio", "taunt_level", "atk", "base_attack_time"],
            )
        } else if text.contains("天赋停顿的持续时间提升至") {
            (Kind::SlowTalent, &["attack_speed", "talent_scale"])
        } else if text.contains("每秒额外恢复最大生命的") {
            (
                Kind::Regeneration,
                &["block_cnt", "def", "hp_recovery_per_sec_by_max_hp_ratio"],
            )
        } else if text.contains("精力充沛") && text.contains("效果翻倍") {
            (Kind::Peak, &["block_cnt"])
        } else if text.contains("每次攻击后攻击力") && text.contains("最多叠加") {
            (
                Kind::StackAttack,
                &["base_attack_time", "atk", "max_stack_cnt"],
            )
        } else if text.contains("依次并且循环") {
            (
                Kind::Cycle,
                &[
                    "base_attack_time",
                    "atk",
                    "attack@unmoveable",
                    "attack@sluggish",
                    "attack@stun",
                ],
            )
        } else if text.contains("击中目标") && text.contains("4连射") {
            (
                Kind::WarmVolley,
                &["base_attack_time", "attack@max_stack_count"],
            )
        } else if text.contains("攻击附带造成伤害") && text.contains("神经损伤") {
            (Kind::Neural, &["attack@atk_scale", "ep_damage_ratio"])
        } else if text.contains("凋亡损伤") && text.contains("元素伤害") {
            (Kind::Apoptosis, &["attack@extra_ep_damage_scale"])
        } else if text.contains("每次攻击恢复自身最大生命值的") {
            (
                Kind::AttackHeal,
                &["atk", "block_cnt", "base_attack_time", "hp_ratio"],
            )
        } else if text.contains("每次攻击治疗自身相当于造成伤害") {
            (Kind::Lifesteal, &["atk", "heal_scale"])
        } else if text.contains("攻击生命比例高于或等于自身") {
            (
                Kind::HpCompare,
                &[
                    "atk",
                    "max_hp",
                    "base_attack_time",
                    "attack@atk_scale_ex",
                    "attack@hp_ratio",
                ],
            )
        } else if text.contains("拖拽至") {
            (Kind::Pull, &["attack@force"])
        } else if text.contains("攻击可在敌人间重复跳跃") {
            (
                Kind::Chain,
                &["atk", "attack@chain.max_target", "attack@projectile_range"],
            )
        } else if text.contains("扩大至整个战场") && text.contains("攻击前摇") {
            (Kind::GlobalRange, &["atk", "base_attack_time"])
        } else if text.contains("平行的旋风") {
            (
                Kind::Tornado,
                &[
                    "base_attack_time",
                    "attack@min_atk_scale",
                    "attack@max_atk_scale",
                    "attack@levitate",
                ],
            )
        } else if text.contains("浮游单元锁敌后") && text.contains("寒冷") {
            (
                Kind::ColdDrones,
                &["atk", "attack@cnt", "attack@prob", "attack@cold"],
            )
        } else if text.contains("偷取") && text.contains("攻击速度") && text.contains("部署费用")
        {
            (
                Kind::InvisSteal,
                &[
                    "atk",
                    "cost",
                    "attack@steal_atk_speed",
                    "attack@steal_atk_speed_max",
                ],
            )
        } else if text.contains("自身攻击过和攻击过自身的敌人") {
            (
                Kind::DuelDot,
                &[
                    "atk",
                    "max_hp",
                    "attack@value",
                    "attack@damage",
                    "attack@hp_ratio",
                    "attack@buff_prob",
                    "attack@stun",
                ],
            )
        } else if text.contains("其余伤害延后至技能结束") {
            (
                Kind::DelayDamage,
                &[
                    "atk",
                    "block_cnt",
                    "attack_speed",
                    "damage_resistance",
                    "final_duration",
                    "interval",
                ],
            )
        } else if text.contains("停止攻击并专心") && text.contains("技力") {
            (Kind::MedicSp, &["atk", "def", "base_attack_time", "sp"])
        } else if text.contains("优先治疗元素损伤最严重") {
            (Kind::ElementMedic, &["attack_speed", "trait_scale"])
        } else if text.contains("自身和Mon3tr的防御力") {
            (Kind::LinkedDef, &["def", "attack@def", "prob"])
        } else if text.contains("起飞的友方干员阻挡范围扩大") {
            (
                Kind::AirborneRadius,
                &["atk", "attack_speed", "attack@block_radius_scale"],
            )
        } else if text.contains("非精英和领袖敌人移动速度") {
            (
                Kind::WeakAura,
                &[
                    "atk",
                    "attack@move_speed",
                    "attack@talent_up",
                    "attack@max_talent_up",
                    "attack@max_target",
                ],
            )
        } else if text.contains("每次受到攻击时对目标造成") {
            (Kind::Reflect, &["atk", "def", "atk_scale"])
        } else {
            return None;
        };
    if keys.iter().any(|k| !bb.contains_key(*k)) || bb.values().any(|v| !v.is_finite()) {
        return None;
    }
    let mut values: BTreeMap<_, _> = bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect();
    values.insert(
        "skill_duration".into(),
        Fp::from_data(lv["duration"].as_f64()?),
    );
    if kind == Kind::Peak {
        let mut tiers: Vec<_> = values
            .iter()
            .filter(|(k, _)| k.ends_with(".peak_performance.hp_ratio"))
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        tiers.sort_by_key(|(_, v)| *v);
        if tiers.len() != 2 {
            return None;
        }
        for (i, (k, hp)) in tiers.into_iter().enumerate() {
            let atk = *values.get(&k.replace(".hp_ratio", ".atk"))?;
            values.insert(format!("peak_hp_{i}"), hp);
            values.insert(format!("peak_atk_{i}"), atk);
        }
    }
    Some(Plan {
        kind,
        unblocked_only: text.contains("攻击到未被阻挡"),
        blocked_first: text.contains("优先对被阻挡"),
        magical_dodge: text.contains("物理和法术闪避"),
        values,
        talents: vec![],
    })
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn missing_probability_refuses() {
        assert!(super::compile(
            &serde_json::json!({"description":"获得75%的物理和法术闪避", "blackboard":[]})
        )
        .is_none());
    }
}
