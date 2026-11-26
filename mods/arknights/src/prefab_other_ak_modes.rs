//! [STUB BuffDuringSkill/ActiveOneOfBuffAbility/RetriggerableCastSkillWithCost]
//! Charged, overdrive, repeated-use and equipment clauses from selected text.
use crate::{
    attributes::FormulaItem,
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    ChargedDefense,
    ChargedRamp,
    Overdrive,
    SecondPermanent,
    Stealth,
    Equipment,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub trait_values: BTreeMap<String, Fp>,
    pub talent: BTreeMap<String, Fp>,
    pub duration: Fp,
    pub interval_formula: Option<FormulaItem>,
    pub mode: Option<u8>,
}
impl Plan {
    pub fn v(&self, k: &str) -> Fp {
        self.values[k]
    }
    pub fn tr(&self, k: &str) -> Fp {
        self.trait_values[k]
    }
    pub fn t(&self, k: &str) -> Fp {
        self.talent[k]
    }
    /// [STUB Overload] The description supplies the final loss rate and
    /// ramp length; use a linear ramp over that length, without observations.
    pub fn overdrive_ratio(&self, elapsed: Fp) -> Fp {
        (elapsed - self.duration.div(Fp::from_int(2)))
            .div(self.v("horn_s_3[overload_start].damage_duration"))
            .clamp(Fp::ZERO, Fp::ONE)
    }
}

pub(crate) fn compile(level: &Value, source: &[Value]) -> Option<Result<Plan, String>> {
    let bb = blackboard(&level["blackboard"]);
    let (text, _, missing) = render(level["description"].as_str()?, &bb);
    let (kind, keys): (Kind, &[&str]) = if text.contains("特性效果在技能期间继续生效")
    {
        (Kind::ChargedDefense, &["atk", "def"])
    } else if text.contains("攻击力逐渐增至")
        && text.contains("最多叠加5次")
        && text.contains("蓄力")
    {
        (Kind::ChargedRamp, &["atk", "attack@damage_scale"])
    } else if text.contains("过载") && text.contains("逐渐流失生命") {
        (
            Kind::Overdrive,
            &[
                "atk",
                "base_attack_time",
                "horn_s_3[overload_start].atk",
                "horn_s_3[overload_start].interval",
                "horn_s_3[overload_start].hp_ratio",
                "horn_s_3[overload_start].damage_duration",
            ],
        )
    } else if text.contains("每次有高台触发第一天赋") && text.contains("第二次及以后")
    {
        (
            Kind::SecondPermanent,
            &[
                "atk",
                "def",
                "headb2_s_2[second].atk",
                "headb2_s_2[second].def",
                "sp_per_highland",
            ],
        )
    } else if text.contains("立即使周围的敌人")
        && text.contains("隐匿效果失效")
        && text.contains("攻击速度")
    {
        (Kind::Stealth, &["attack_speed", "anti_invisible_duration"])
    } else if text.contains("装备应变")
        && text.contains("持续到技能结束")
        && bb.contains_key("extra.atk")
    {
        (Kind::Equipment, &["def", "extra.atk", "retrigger_cost"])
    } else {
        return None;
    };
    Some((|| {
        if !missing.is_empty()
            || keys
                .iter()
                .any(|k| bb.get(*k).is_none_or(|v| !v.is_finite()))
        {
            return Err("literal mode operand missing".into());
        }
        let duration = level["duration"]
            .as_f64()
            .filter(|d| *d > 0.)
            .ok_or("mode duration missing")?;
        let interval_formula = if kind == Kind::Overdrive {
            Some(FormulaItem::from_native(
                source
                    .iter()
                    .flat_map(|c| c["fields"]["_buffs"].as_array().into_iter().flatten())
                    .flat_map(|b| {
                        b["attributes"]["attributeModifiers"]
                            .as_array()
                            .into_iter()
                            .flatten()
                    })
                    .find(|m| m["attributeType"] == 8)
                    .and_then(|m| m["formulaItem"].as_i64())
                    .ok_or("overdrive interval formula missing")?,
            ))
        } else {
            None
        };
        let mode = if matches!(kind, Kind::Stealth | Kind::SecondPermanent) {
            source
                .iter()
                .filter(|c| {
                    if kind == Kind::Stealth {
                        c["class"] == "BuffAfterAffecting"
                    } else {
                        c["class"] == "ActiveOneOfBuffAbility"
                    }
                })
                .flat_map(|c| c["fields"]["_buffs"].as_array().into_iter().flatten())
                .flat_map(|b| b["blackboard"].as_array().into_iter().flatten())
                .find(|b| b["key"] == "mode")
                .and_then(|b| b["value"].as_f64())
                .map(|n| n as u8)
                .ok_or("literal skill mode source missing")
                .map(Some)?
        } else {
            None
        };
        Ok(Plan {
            kind,
            duration: Fp::from_data(duration),
            interval_formula,
            mode,
            values: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
            trait_values: BTreeMap::new(),
            talent: BTreeMap::new(),
        })
    })())
}

pub(crate) fn bind(
    plan: &mut Plan,
    c: &Value,
    sc: &crate::snapshot::SquadChar,
) -> Result<(), String> {
    if matches!(
        plan.kind,
        Kind::ChargedDefense | Kind::ChargedRamp | Kind::SecondPermanent
    ) {
        let candidate = crate::optalent::active_candidate(
            &c["trait"],
            sc.evolve_phase as i64,
            sc.level,
            sc.potential_rank,
        )
        .ok_or("literal mode trait missing")?;
        let bb = blackboard(&candidate["blackboard"]);
        let keys: &[&str] = if plan.kind == Kind::SecondPermanent {
            &["attack@ability_range_radius", "attack@atk_scale_2"]
        } else {
            &["def", "magic_resistance"]
        };
        if keys.iter().any(|k| !bb.contains_key(*k)) {
            return Err("literal mode trait operand missing".into());
        }
        plan.trait_values = bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect();
    }
    if plan.kind == Kind::SecondPermanent {
        let candidate = crate::optalent::active_candidate(
            &c["talents"][0],
            sc.evolve_phase as i64,
            sc.level,
            sc.potential_rank,
        )
        .ok_or("highland SP requires first talent")?;
        let bb = blackboard(&candidate["blackboard"]);
        if ["damage_scale", "attack@splash_atk_scale", "attack@sluggish"]
            .iter()
            .any(|k| !bb.contains_key(*k))
        {
            return Err("highland talent operand missing".into());
        }
        plan.talent = bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect();
    }
    Ok(())
}

pub(crate) fn owns_trait(p: &Plan) -> bool {
    matches!(
        p.kind,
        Kind::ChargedDefense | Kind::ChargedRamp | Kind::SecondPermanent
    )
}
pub(crate) fn owns_first_talent(p: &Plan) -> bool {
    p.kind == Kind::SecondPermanent
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn unknown_prose_is_not_a_mode() {
        assert!(super::compile(
            &serde_json::json!({"description":"未知效果","blackboard":[]}),
            &[]
        )
        .is_none());
    }
    #[test]
    fn selected_values_are_required() {
        let lv = serde_json::json!({"description":"特性效果在技能期间继续生效","duration":20,"blackboard":[]});
        assert!(super::compile(&lv, &[]).unwrap().is_err());
    }
}
