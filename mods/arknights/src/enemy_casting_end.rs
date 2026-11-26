//! [STUB FinishManagedProjectiles/FilterByAbilityFinishReason]
//! FilterByAbilityFinishReason reads the actual ability's natural/interrupted
//! result. FinishManagedProjectiles (token, RVA ) reads
//! no ability: it interrupts the target unit's own managedProjectiles list,
//! which Projectile.Init (token, RVA L288-310) fills with
//! every projectile whose prefab sets _managedBySource, whichever ability
//! emitted it.
use crate::nodes::Role;
use serde_json::Value;
/// Projectile prefab keys with `_managedBySource` (generated from the
/// device-bundle bindings; the data file names its own source).
pub(crate) fn managed_by_source(key: &str) -> bool {
    static KEYS: std::sync::OnceLock<std::collections::BTreeSet<String>> =
        std::sync::OnceLock::new();
    KEYS.get_or_init(|| {
        let v: Value = serde_json::from_str(crate::rule_data_str!("projectile_managed_by_source.json"))
        .expect("projectile_managed_by_source.json");
        v["keys"]
            .as_array()
            .expect("managed projectile keys")
            .iter()
            .map(|k| k.as_str().expect("managed projectile key").to_string())
            .collect()
    })
    .contains(key)
}
pub(crate) const NODE_KINDS: &[&str] = &[
    "FinishManagedProjectiles",
    "FilterByAbilityFinishReason",
    "AssignBuffBlackboardFromAbility",
    "UpdateAbilityCoolDown",
];
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Plan {
    FinishProjectiles {
        owner: Role,
    },
    NaturalEnd,
    ReadAbility {
        owner: Role,
        name: String,
        input: String,
        output: u8,
    },
    Period {
        owner: Role,
        name: String,
        value: crate::nodes::BbRef,
        wait_first: bool,
    },
}
pub(crate) fn compile(
    class: &str,
    v: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Plan, String> {
    match class {
        "FinishManagedProjectiles" => Ok(Plan::FinishProjectiles {
            owner: crate::nodes::role(&v["_targetType"], "managed projectiles owner")?,
        }),
        "FilterByAbilityFinishReason" => {
            if v["_finishReason"] != "NORMAL_EXIT" {
                return Err(
                    "casting finish reason alternate enum/buff ability branch unavailable".into(),
                );
            }
            Ok(Plan::NaturalEnd)
        }
        "AssignBuffBlackboardFromAbility" => {
            if v["_useTargetHost"] == true {
                return Err("ability board alternate host unavailable".into());
            }
            let name = v["_abilityName"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("ability name missing")?
                .to_string();
            let input = v["_blackboardKeyInAbility"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("ability input key missing")?
                .to_string();
            let output = crate::nodes::rt_index(
                v["_assignedBlackboardKey"]
                    .as_str()
                    .ok_or("ability output key missing")?,
            )
            .ok_or("ability output slot missing")?;
            Ok(Plan::ReadAbility {
                owner: crate::nodes::role(&v["_targetType"], "ability board owner")?,
                name,
                input,
                output,
            })
        }
        "UpdateAbilityCoolDown" => {
            for key in [
                "_loadAbilityFromBlackboard",
                "_useAbilityBlackboard",
                "_keepPassedTime",
                "_useOriginalCooldown",
            ] {
                if v[key] == true {
                    return Err(format!("end ability cooldown {key} branch unavailable"));
                }
            }
            if v["_useNewPeriod"] != true {
                return Err("end ability cooldown requires its authored blackboard period".into());
            }
            // [STUB UpdateAbilityCoolDown] The serialized zero is the actual
            // default when this node selects an empty blackboard key.
            let key=v["_coolDownKey"].as_str().unwrap_or("");
            let fallback=v["_newPeriod"].as_f64().filter(|n|n.is_finite()).ok_or("cooldown literal missing")? as f32;
            let value=if v["_loadFromBlackboard"]==true {crate::nodes::rt_index(key).map(crate::nodes::BbRef::Rt).unwrap_or_else(||crate::nodes::BbRef::Lit(Some(bb(key).map(|n|n as f32).unwrap_or(fallback))))}else{crate::nodes::BbRef::Lit(Some(fallback))};
            Ok(Plan::Period {
                owner: crate::nodes::role(&v["_ownerType"], "period owner")?,
                name: v["_abilityName"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or("period ability name missing")?
                    .into(),
                value,
                wait_first:v["_waitFirstPeriod"]==true,
            })
        }
        _ => Err(format!("casting end node {class} unsupported")),
    }
}
