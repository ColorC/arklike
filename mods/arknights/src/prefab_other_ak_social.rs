//! [STUB AuraAbility/EmptyAbility/MultiRangedAttack] Literal ally selection,
//! linked enemies, bard HP sharing, floating bubbles and barrier acquisition.
use crate::{
    attributes::{Attr, FormulaItem},
    fp::Fp,
    skill::{blackboard, render},
    snapshot::SquadChar,
};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    AllyDefense,
    AllyAttack,
    Link,
    ElementShare,
    Highest,
    BardShare,
    BardDust,
    Bubbles,
    Judge,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub mods: Vec<(Attr, FormulaItem, Fp)>,
    pub duration: Fp,
    pub shot_interval: Fp,
    pub shots: u32,
    pub trait_: BTreeMap<String, Fp>,
    pub talents: Vec<Option<BTreeMap<String, Fp>>>,
}
impl Plan {
    pub fn v(&self, k: &str) -> Fp {
        self.values
            .get(k)
            .copied()
            .unwrap_or_else(|| panic!("social {:?}: required skill key {k} missing", self.kind))
    }
    pub fn tr(&self, k: &str) -> Fp {
        self.trait_[k]
    }
    pub fn t(&self, index: usize, k: &str) -> Fp {
        self.talents[index].as_ref().expect("bound social talent")[k]
    }
    pub fn element_scale(&self) -> Fp {
        // S2 is available at E1, before the second talent unlocks. None is
        // that explicit locked candidate, distinct from a missing table row.
        self.talents[1]
            .as_ref()
            .map_or(Fp::ONE, |t| t["ep_damage_scale"])
    }
}
pub(crate) fn compile(lv: &Value, source: &[Value]) -> Option<Result<Plan, String>> {
    let bb = blackboard(&lv["blackboard"]);
    let (t, _, missing) = render(lv["description"].as_str()?, &bb);
    let (kind, keys): (Kind, &[&str]) = if t.contains("攻击15次") && t.contains("防御力和生命上限")
    {
        (Kind::AllyDefense, &["damage", "def", "max_hp"])
    } else if t.contains("攻击15次") && t.contains("自身和目标攻击力") {
        (Kind::AllyAttack, &["damage", "atk", "attack_speed"])
    } else if t.contains("被锁定的敌人会互相链接") {
        (
            Kind::Link,
            &[
                "atk",
                "base_attack_time",
                "attack@max_target",
                "attack@atk_share",
            ],
        )
    } else if t.contains("攻击力最高的另一名友方干员") && t.contains("凋亡损伤") {
        (Kind::ElementShare, &["attack_speed", "ep_damage_ratio"])
    } else if t.contains("第二天赋效果提升至") && t.contains("生命上限最高") {
        (
            Kind::Highest,
            &[
                "atk",
                "scale_delta_to_one",
                "cello_s_3[max_hp].max_hp",
                "cello_s_3[atk].atk",
                "cello_s_3[def].def",
            ],
        )
    } else if t.contains("自身特性效果提高至") && t.contains("“微尘”的重生速度加快") {
        (Kind::BardDust, &["attack@atk_to_hp_recovery_ratio", "talent_cool_down"])
    } else if t.contains("“微尘”不再消失") && t.contains("重新分配") {
        (
            Kind::BardShare,
            &[
                "attack@atk_to_hp_recovery_ratio",
                "max_hp",
                "attack@cetsyr_s_3[cal_hp_ratio].interval",
                "attack@cetsyr_s_3[collect_hp_ratio].interval",
            ],
        )
    } else if t.contains("浮泡提供的庇护提升至") {
        (
            Kind::Bubbles,
            &[
                "atk",
                "base_attack_time",
                "damage_resistance_scale",
                "levitate_duration",
                "interval",
                "atk_scale",
            ],
        )
    } else if t.contains("第一天赋的屏障获取效果提升") {
        (
            Kind::Judge,
            &["damage_resistance", "atk_scale", "shield_scale"],
        )
    } else {
        return None;
    };
    Some((|| {
        if !missing.is_empty()
            || keys
                .iter()
                .any(|k| bb.get(*k).is_none_or(|v| !v.is_finite()))
        {
            return Err("social text operand missing".into());
        }
        let mut mods = vec![];
        if !matches!(kind, Kind::AllyDefense | Kind::AllyAttack | Kind::BardShare) {
            for (k, a, f) in [
                ("atk", Attr::Atk, FormulaItem::Multiplier),
                ("attack_speed", Attr::AttackSpeed, FormulaItem::Addition),
            ] {
                if let Some(&v) = bb.get(k) {
                    mods.push((a, f, Fp::from_data(v)));
                }
            }
        }
        if matches!(kind, Kind::Link | Kind::Bubbles) {
            let f = source
                .iter()
                .flat_map(|c| {
                    ["_buffs", "_passiveBuffs"]
                        .into_iter()
                        .flat_map(move |k| c["fields"][k].as_array().into_iter().flatten())
                })
                .flat_map(|b| {
                    b["attributes"]["attributeModifiers"]
                        .as_array()
                        .into_iter()
                        .flatten()
                })
                .find(|m| m["attributeType"] == 8)
                .and_then(|m| m["formulaItem"].as_i64())
                .ok_or("social attack interval formula missing")?;
            mods.push((
                Attr::BaseAttackTime,
                FormulaItem::from_native(f),
                Fp::from_data(bb["base_attack_time"]),
            ));
        }
        let (interval, shots) = if matches!(kind, Kind::AllyDefense | Kind::AllyAttack) {
            let attack = source
                .iter()
                .find(|c| c["class"] == "MultiRangedAttack")
                .ok_or("ally burst attack missing")?;
            let f = &attack["fields"];
            (
                Fp::from_data(
                    f["_triggerDelta"]
                        .as_f64()
                        .ok_or("ally burst interval missing")?,
                ),
                1 + f["_additionalTimes"]
                    .as_u64()
                    .ok_or("ally burst count missing")? as u32,
            )
        } else {
            (Fp::ZERO, 0)
        };
        if matches!(kind, Kind::AllyDefense | Kind::AllyAttack)
            && (shots != 15 || interval <= Fp::ZERO)
        {
            return Err("ally burst source disagrees with fifteen attacks".into());
        }
        Ok(Plan {
            kind,
            mods,
            duration: Fp::from_data(lv["duration"].as_f64().ok_or("social duration missing")?),
            shot_interval: interval,
            shots,
            values: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
            trait_: BTreeMap::new(),
            talents: vec![],
        })
    })())
}
pub(crate) fn bind(p: &mut Plan, c: &Value, sc: &SquadChar) -> Result<(), String> {
    fn active<'a>(v: &'a Value, sc: &SquadChar) -> Option<&'a Value> {
        crate::optalent::active_candidate(v, sc.evolve_phase as i64, sc.level, sc.potential_rank)
    }
    p.trait_ = active(&c["trait"], sc)
        .map(|t| {
            blackboard(&t["blackboard"])
                .into_iter()
                .map(|(k, v)| (k, Fp::from_data(v)))
                .collect()
        })
        .unwrap_or_default();
    p.talents = c["talents"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            active(t, sc).map(|t| {
                blackboard(&t["blackboard"])
                    .into_iter()
                    .map(|(k, v)| (k, Fp::from_data(v)))
                    .collect()
            })
        })
        .collect();
    let require_trait = |keys: &[&str]| keys.iter().all(|k| p.trait_.contains_key(*k));
    let require_talent = |i: usize, keys: &[&str]| {
        p.talents
            .get(i)
            .and_then(|t| t.as_ref())
            .is_some_and(|t| keys.iter().all(|k| t.contains_key(*k)))
    };
    let ok = match p.kind {
        Kind::Link => require_trait(&["sluggish"]),
        Kind::Highest => {
            require_talent(0, &["ep_damage_ratio", "sluggish"])
                && require_talent(1, &["ep_damage_scale"])
        }
        Kind::ElementShare => {
            require_talent(0, &["ep_damage_ratio", "sluggish"])
                // [STUB EquipmentData] Extra hidden module talents have their
                // own consumers; they do not change the two visible slots.
                && p.talents.len() >= 2
                && c["talents"].as_array().is_some_and(|ts|ts.iter().skip(2).all(|t|active(t,sc).is_some_and(|a|a["isHideTalent"]==true)))
                && p.talents[1]
                    .as_ref()
                    .is_none_or(|t| t.contains_key("ep_damage_scale"))
        }
        Kind::BardShare | Kind::BardDust => {
            require_trait(&["attack@atk_to_hp_recovery_ratio"])
                && require_talent(
                    0,
                    &[
                        "cnt",
                        "range_radius",
                        "cooldown",
                        "dynamic_spd",
                        "talent_duration",
                        "attack@trait_mul",
                    ],
                )
        }
        Kind::Bubbles => {
            require_trait(&["heal_scale"])
                && require_talent(0, &["interval", "damage_resistance", "max_target_shield"])
        }
        Kind::Judge => require_talent(0, &["max_hp_ratio", "kill_hp_ratio", "born_hp_ratio"]),
        _ => true,
    };
    if !ok {
        return Err("social selected trait/talent operands missing".into());
    }
    Ok(())
}
pub(crate) fn owns_talent(p: &Plan, i: usize) -> bool {
    match p.kind {
        Kind::ElementShare | Kind::Highest | Kind::Bubbles | Kind::Judge => i < 2,
        Kind::BardShare | Kind::BardDust => i == 0,
        _ => false,
    }
}
pub(crate) fn owns_trait(p: &Plan) -> bool {
    matches!(p.kind, Kind::BardShare | Kind::BardDust | Kind::Bubbles | Kind::Link)
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn unknown_text_stays_unhandled() {
        assert!(super::compile(
            &serde_json::json!({"description":"未知效果","blackboard":[]}),
            &[]
        )
        .is_none());
    }
    #[test]
    fn pair_skill_distinguishes_a_locked_second_talent_from_missing_operands() {
        use serde_json::json;
        let level = json!({"description":"攻击速度+{attack_speed}，额外攻击1个目标，自身和攻击范围内攻击力最高的另一名友方干员对敌人造成伤害时附带自身{ep_damage_ratio:0%}攻击力的凋亡损伤","duration":20,"blackboard":[{"key":"attack_speed","value":60},{"key":"ep_damage_ratio","value":0.25}]});
        let mut p = super::compile(&level, &[]).unwrap().unwrap();
        let mut c = json!({"trait":null,"talents":[{"candidates":[{"unlockCondition":{"phase":1,"level":1},"requiredPotentialRank":0,"blackboard":[{"key":"ep_damage_ratio","value":0.1},{"key":"sluggish","value":0.2}]}]},{"candidates":[{"unlockCondition":{"phase":2,"level":1},"requiredPotentialRank":0,"blackboard":[{"key":"ep_damage_scale","value":1.2}]}]}]});
        let mut sc:crate::snapshot::SquadChar=serde_json::from_value(json!({"charId":"test","evolvePhase":1,"level":1,"mainSkillLvl":1,"skillIndex":1,"potentialRank":0,"favorPoint":0})).unwrap();
        super::bind(&mut p, &c, &sc).unwrap();
        assert!(p.talents[1].is_none());
        assert_eq!(p.element_scale(), crate::fp::Fp::ONE);
        sc.evolve_phase = 2;
        super::bind(&mut p, &c, &sc).unwrap();
        assert_eq!(p.element_scale(), crate::fp::Fp::from_data(1.2));
        c["talents"][1]["candidates"][0]["blackboard"] = json!([]);
        assert!(super::bind(&mut p, &c, &sc).is_err());
    }
}
