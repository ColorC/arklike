//! [STUB AroundTargetRangedAttack] Literal orbit effects from description and
//! selected level blackboard. Source identity and compound children stay intact.
use crate::{around_target_inputs::Inputs, fp::Fp, opskill::SkillPlan};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Shield,
    Fireballs,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub input: Inputs,
    pub values: BTreeMap<String, Fp>,
    pub duration: Option<Fp>,
    pub speed: Fp,
    pub clockwise: bool,
    pub max_angle: Option<Fp>,
    pub slowdown: Fp,
    pub contact_radius: Fp,
    pub trait_scale: Option<Fp>,
}
impl Plan {
    pub fn v(&self, key: &str) -> Fp {
        self.values[key]
    }
}
#[derive(Deserialize)]
struct Entry {
    components: Vec<Value>,
}
#[derive(Deserialize)]
struct Assets {
    skills: BTreeMap<String, Entry>,
    projectiles: BTreeMap<String, Vec<Value>>,
    colliders: BTreeMap<String, Value>,
}
fn assets() -> &'static Assets {
    static A: OnceLock<Assets> = OnceLock::new();
    A.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("prefab_around_target_assets.json"))
            .expect("orbit assets")
    })
}
pub(crate) fn compile(id: &str, lv: &Value) -> Result<SkillPlan, String> {
    let inputs = crate::around_target_inputs::load_skill(id)?;
    if inputs.len() != 1 {
        return Err("orbit requires one authored ability".into());
    }
    let input = inputs.into_values().next().unwrap();
    let entry = assets()
        .skills
        .get(&input.prefab)
        .ok_or("orbit compound asset missing")?;
    let components = &entry.components;
    let cast = components
        .iter()
        .find(|c| c["class"] == "CastSkill")
        .ok_or("orbit CastSkill missing")?;
    let group = components
        .iter()
        .find(|c| c["class"] == "AbilitySequenceGroup" && c["go_path"] == cast["go_path"])
        .ok_or("orbit sequence missing")?;
    let children = group["fields"]["_abilities"]
        .as_array()
        .ok_or("orbit children missing")?;
    if children.len() != 2 {
        return Err("orbit requires projectile and duration children".into());
    }
    for (child, class) in children
        .iter()
        .zip(["AroundTargetRangedAttack", "ActiveBuffAbility"])
    {
        let (path, actual) = child["$ref"]
            .as_str()
            .and_then(|s| s.rsplit_once('#'))
            .ok_or("orbit child identity missing")?;
        if actual != class
            || !components
                .iter()
                .any(|c| c["class"] == class && c["go_path"] == path)
        {
            return Err("orbit compound child absent".into());
        }
    }
    let bb = crate::skill::blackboard(&lv["blackboard"]);
    let (text, _, missing) = crate::skill::render(
        lv["description"]
            .as_str()
            .ok_or("orbit description missing")?,
        &bb,
    );
    let (kind, keys): (Kind, &[&str]) =
        if text.contains("盾牌") && text.contains("三连击") && text.contains("一圈") {
            (
                Kind::Shield,
                &[
                    "attack@atk_scale",
                    "shield_atk_scale",
                    "sluggish",
                    "interval",
                    "heal_ratio",
                ],
            )
        } else if text.contains("三颗火球") && text.contains("仅对该干员") {
            (
                Kind::Fireballs,
                &[
                    "projectile_life_time",
                    "atk_scale",
                    "cooldown",
                    "max_target",
                ],
            )
        } else {
            return Err("orbit text shape unsupported".into());
        };
    if !missing.is_empty()
        || keys
            .iter()
            .any(|k| bb.get(*k).is_none_or(|n| !n.is_finite() || *n <= 0.))
    {
        return Err("orbit selected text operands missing".into());
    }
    if bb.keys().any(|k| !keys.contains(&k.as_str())) {
        return Err("orbit unconsumed blackboard operand".into());
    }
    let key = input
        .base_projectile_key
        .as_deref()
        .ok_or("orbit projectile missing")?;
    let projectile = assets()
        .projectiles
        .get(key)
        .ok_or("orbit projectile asset missing")?;
    let fields = |class: &str| {
        projectile
            .iter()
            .find(|c| c["class"] == class)
            .map(|c| &c["fields"])
    };
    let movement = fields("RotateAroundMovement").ok_or("orbit movement missing")?;
    let speed = movement["_aroundSpeed"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.)
        .ok_or("orbit speed missing")?;
    let radius = assets()
        .colliders
        .get(key)
        .and_then(Value::as_object)
        .and_then(|m| m.values().find_map(|c| c["radius"].as_f64()))
        .filter(|r| r.is_finite() && *r > 0.)
        .ok_or("orbit contact collider missing")?;
    let (max_angle, slowdown) = if kind == Kind::Shield {
        let f = fields("Hsgma2SlowDownBehaviour").ok_or("shield orbit angle missing")?;
        let angle = f["_MaxRotateAngle"]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 360.)
            .ok_or("shield angle invalid")?;
        let slow = f["_slowDownRatio"]
            .as_f64()
            .filter(|v| (0.0..1.0).contains(v))
            .ok_or("shield slowdown missing")?;
        (Some(Fp::from_data(angle)), Fp::from_data(slow))
    } else {
        if fields("CoolDownAfterHitBehaviour").is_none() {
            return Err("orbit hit cooldown missing".into());
        }
        // Selected `cooldown` overrides the serialized default.
        (None, Fp::ZERO)
    };
    if input.projectile_count <= 0 || input.projectile_around_radius <= 0. {
        return Err("orbit geometry invalid".into());
    }
    let duration = if kind == Kind::Fireballs {
        let d = lv["duration"].as_f64().ok_or("orbit duration missing")?;
        if Some(&d) != bb.get("projectile_life_time") {
            return Err("orbit duration children disagree".into());
        }
        Some(Fp::from_data(d))
    } else {
        None
    };
    Ok(SkillPlan {
        around_target: Some(Arc::new(Plan {
            kind,
            input,
            duration,
            speed: Fp::from_data(speed),
            max_angle,
            slowdown,
            contact_radius: Fp::from_data(radius),
            clockwise: movement["_clockwise"] == 1,
            values: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
            trait_scale: None,
        })),
        infinite: duration.is_none(),
        recover_sp_when_affecting: Some(cast["fields"]["_allowSpRecoveryWhenAffecting"] == 1),
        ..Default::default()
    })
}

pub(crate) fn bind(skill: &mut crate::skill::SkillDef, c: &Value, sc: &crate::snapshot::SquadChar) {
    let Some(p) = skill
        .prefab
        .as_mut()
        .and_then(|p| Arc::make_mut(p).around_target.as_mut())
        .map(Arc::make_mut)
    else {
        return;
    };
    if p.kind == Kind::Fireballs {
        p.trait_scale = crate::optalent::active_candidate(
            &c["trait"],
            sc.evolve_phase as i64,
            sc.level,
            sc.potential_rank,
        )
        .and_then(|t| {
            crate::skill::blackboard(&t["blackboard"])
                .get("scale")
                .copied()
        })
        .map(Fp::from_data);
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn incomplete_inputs_refuse_without_defaults() {
        assert!(compile("missing", &serde_json::json!({})).is_err());
        for id in ["skchr_hsgma2_2", "skchr_reed2_2"] {
            assert!(compile(id, &serde_json::json!({})).is_err());
        }
    }
}
