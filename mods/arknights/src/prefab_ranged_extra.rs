//! [STUB RangedAttackWithExtraActions] Literal attack, explosion and neural
//! clauses. Event selection and source identity come from the existing inputs;
//! values come from the selected level, including token skill levels.
use crate::{data::DamageType, fp::Fp, opskill::SkillPlan};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Launcher,
    Burst,
    NextAttack,
}
#[derive(Clone, Debug)]
pub enum Action {
    Damage(String, DamageType, bool),
    Neural(String),
    DuringNeural(String),
    Explosion { normal: String, wall: String },
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub input: crate::extra_projectile_inputs::Plan,
    pub values: BTreeMap<String, Fp>,
    pub actions: Vec<Action>,
    pub projectile: String,
    pub speed: Fp,
    pub radius: Fp,
    pub lifetime: Fp,
    pub base_dtype: DamageType,
}
impl Plan {
    pub fn v(&self, key: &str) -> Fp {
        self.values[key]
    }
}
fn assets() -> &'static Value {
    static A: OnceLock<Value> = OnceLock::new();
    A.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("prefab_ranged_extra.json")).unwrap()
    })
}

// ActionArray object references are shared nodes, not extra damage defaults.
fn decode_actions(raw: &Value) -> Result<Vec<Action>, String> {
    let raw: Value = serde_json::from_str(
        raw["SerializedState"]
            .as_str()
            .ok_or("RangedExtra missing ActionArray state")?,
    )
    .map_err(|e| format!("RangedExtra ActionArray {e}"))?;
    let list = raw.as_array().ok_or("RangedExtra missing action list")?;
    let refs: BTreeMap<_, _> = list
        .iter()
        .filter_map(|v| Some((v["$id"].as_str()?, v)))
        .collect();
    let mut out = vec![];
    for v in list {
        let v = if let Some(k) = v["$ref"].as_str() {
            *refs
                .get(k)
                .ok_or("RangedExtra unresolved action reference")?
        } else {
            v
        };
        let class = v["$type"]
            .as_str()
            .ok_or("RangedExtra missing action type")?
            .split('+')
            .next_back()
            .unwrap()
            .split(',')
            .next()
            .unwrap();
        match class {
            "AlwaysNext" => {}
            "AdvancedApplyDamage" => {
                let dtype = match v["_damageType"].as_str() {
                    Some("PHYSICAL") => DamageType::Physical,
                    Some("MAGICAL") => DamageType::Magical,
                    _ => return Err("RangedExtra damage type".into()),
                };
                out.push(Action::Damage(
                    v["_atkScaleVar"]
                        .as_str()
                        .ok_or("RangedExtra damage scale key")?
                        .into(),
                    dtype,
                    match v["_attackType"].as_str() {
                        Some("NORMAL") => true,
                        Some("BUFF") => false,
                        _ => return Err("RangedExtra packet attack type".into()),
                    },
                ));
            }
            "ApplyElementDamage"
                if v["_elementDamageType"] == "SANITY" && v["_isFixedEpDamage"] == true =>
            {
                out.push(Action::Neural(
                    v["_fixedEpDamageScale"]
                        .as_str()
                        .ok_or("RangedExtra neural ratio")?
                        .into(),
                ));
            }
            "IfElse"
                if v["_conditionNode"]["$type"]
                    .as_str()
                    .is_some_and(|s| s.ends_with("+IsTargetInEPBreakRecovery"))
                    && v["_conditionNode"]["_elementType"] == "SANITY" =>
            {
                let damage = v["_succeedNodes"]
                    .as_array()
                    .and_then(|a| a.iter().find(|n| n["_damageType"] == "ELEMENT"))
                    .ok_or("RangedExtra conditional elemental packet")?;
                out.push(Action::DuringNeural(
                    damage["_atkScaleVar"]
                        .as_str()
                        .ok_or("RangedExtra elemental scale")?
                        .into(),
                ));
            }
            "AOEDamageFromProjectile" if v["_conditionActions"]["_var"] == "hit_wall_flag" => {
                out.push(Action::Explosion {
                    normal: v["_succScaleKey"]
                        .as_str()
                        .ok_or("RangedExtra ordinary explosion scale")?
                        .into(),
                    wall: v["_failScaleKey"]
                        .as_str()
                        .ok_or("RangedExtra wall explosion scale")?
                        .into(),
                });
            }
            _ => return Err(format!("RangedExtra action Host missing: {class}")),
        }
    }
    Ok(out)
}

pub(crate) fn compile(id: &str, lv: &Value) -> Option<Result<SkillPlan, String>> {
    let entry = assets()["skills"].get(id)?;
    Some((|| {
        let components = entry["components"]
            .as_array()
            .ok_or("RangedExtra components missing")?;
        let ability = components
            .iter()
            .find(|c| c["class"] == crate::extra_projectile_inputs::CLASS)
            .ok_or("RangedExtra ability missing")?;
        let path = ability["go_path"]
            .as_str()
            .ok_or("RangedExtra source path missing")?;
        let input = crate::extra_projectile_inputs::load_skill(id)?
            .remove(path)
            .ok_or("RangedExtra exact ability input missing")?;
        let selected = input.input.select_event(input.input.action_event)?;
        let actions = decode_actions(
            selected
                .extra_array
                .as_deref()
                .ok_or("RangedExtra actions missing")?,
        )?;
        let bb = crate::skill::blackboard(&lv["blackboard"]);
        let (text, _, missing) =
            crate::skill::render(lv["description"].as_str().unwrap_or(""), &bb);
        if !missing.is_empty() {
            return Err("RangedExtra unresolved description".into());
        }
        let kind = if actions
            .iter()
            .any(|a| matches!(a, Action::Explosion { .. }))
        {
            if !text.contains("低地撞到高台") || !text.contains("每次部署只能释放2次")
            {
                return Err("RangedExtra launcher description".into());
            }
            Kind::Launcher
        } else if actions.iter().any(|a| matches!(a, Action::Neural(_))) {
            if !text.contains("下次攻击") || !text.contains("神经损伤") {
                return Err("RangedExtra next attack description".into());
            }
            Kind::NextAttack
        } else {
            // The internal token has no description; its same three-packet
            // ActionArray is the dependency of the host's stated skill.
            if !text.is_empty() && !(text.contains("3次攻击") && text.contains("再部署时间"))
            {
                return Err("RangedExtra burst description".into());
            }
            if actions.len() != 2
                || !actions
                    .iter()
                    .all(|a| matches!(a, Action::Damage(_, DamageType::Physical, _)))
            {
                return Err("RangedExtra burst actions".into());
            }
            Kind::Burst
        };
        let mut keys = vec!["atk_scale"];
        match kind {
            Kind::Launcher => keys.extend([
                "force",
                "range_radius",
                "not_hitwall_scale",
                "hitwall_scale",
            ]),
            Kind::Burst => keys.push("respawn_time"),
            Kind::NextAttack => keys.extend(["ep_damage_ratio", "element_atk_scale"]),
        }
        if keys
            .iter()
            .any(|k| bb.get(*k).is_none_or(|v| !v.is_finite()))
            || bb.keys().any(|k| !keys.contains(&k.as_str()))
        {
            return Err("RangedExtra selected level operands missing/unknown".into());
        }
        let fields = &ability["fields"];
        let projectile = fields["_projectileKey"]
            .as_str()
            .ok_or("RangedExtra projectile key missing")?
            .to_owned();
        let source = &assets()["projectiles"][&projectile];
        let movement = source["components"]
            .as_array()
            .and_then(|cs| cs.iter().find(|c| c["fields"]["_speed"].is_number()))
            .ok_or("RangedExtra projectile movement missing")?;
        let speed = movement["fields"]["_speed"]
            .as_f64()
            .filter(|v| *v > 0.0)
            .ok_or("RangedExtra projectile speed")?;
        let base_dtype = match fields["_damageType"].as_i64() {
            Some(1) => DamageType::Physical,
            Some(2) => DamageType::Magical,
            _ => return Err("RangedExtra base damage type".into()),
        };
        let radius = crate::prefab::get()
            .projectiles
            .get(&projectile)
            .and_then(|p| p.radius)
            .map(Fp::from_data)
            .unwrap_or(Fp::ZERO);
        let lifetime = source["components"]
            .as_array()
            .and_then(|cs| cs.iter().find(|c| c["class"] == "SimpleProjectile"))
            .and_then(|c| c["fields"]["_lifeTime"].as_f64())
            .map(Fp::from_data)
            .ok_or("RangedExtra projectile lifetime")?;
        let p = Plan {
            kind,
            input,
            values: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
            actions,
            projectile,
            speed: Fp::from_data(speed),
            radius,
            lifetime,
            base_dtype,
        };
        let cast = components
            .iter()
            .find(|c| {
                matches!(
                    c["class"].as_str(),
                    Some("CastSkill" | "ReplacementSkillFixed")
                )
            })
            .ok_or("RangedExtra skill controller missing")?;
        let limit = cast["fields"]["_maxTriggerTime"]
            .as_i64()
            .ok_or("RangedExtra use limit missing")?;
        let global = cast["fields"]["_limitGlobalTriggerTime"]
            .as_i64()
            .ok_or("RangedExtra limit lifetime missing")?
            != 0;
        Ok(SkillPlan {
            ranged_extra: Some(Arc::new(p)),
            infinite: kind == Kind::NextAttack,
            trigger_limit: (limit >= 0).then_some((limit as u32, global)),
            summons: (kind == Kind::Burst && !text.is_empty()).then(|| {
                Arc::new(crate::crowd_summons::Plan {
                    kind: crate::crowd_summons::Kind::Typewriter,
                    ..Default::default()
                })
            }),
            recover_sp_when_affecting: Some(false),
            ..Default::default()
        })
    })())
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn action_references_append_and_overwrite_are_preserved() {
        let a = crate::extra_projectile_inputs::load_skill("skchr_bgsnow_2")
            .unwrap()
            .remove("skchr_bgsnow_2")
            .unwrap();
        assert!(a.input.select_event(0).unwrap().include_base_actions);
        assert_eq!(
            decode_actions(a.input.actions.as_deref().unwrap())
                .unwrap()
                .len(),
            2
        );
        assert!(a.input.select_event(1).unwrap().extra_array.is_none());
        let a = crate::extra_projectile_inputs::load_skill("skchr_mantra_1")
            .unwrap()
            .remove("skchr_mantra_1")
            .unwrap();
        assert!(!a.input.select_event(0).unwrap().include_base_actions);
        assert_eq!(
            decode_actions(a.input.actions.as_deref().unwrap())
                .unwrap()
                .len(),
            3
        );
    }
}
