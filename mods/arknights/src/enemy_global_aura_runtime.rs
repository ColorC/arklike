//! [STUB GlobalAuraAbility] Authored whole-map recipients and lifecycle options.
use crate::prefab::{Comp, TemplateInfo};
use std::{collections::BTreeMap, sync::OnceLock};

pub(crate) fn template_info(key: &str) -> Option<&'static TemplateInfo> {
    static DATA: OnceLock<BTreeMap<String, TemplateInfo>> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_global_aura_templates.json"))
            .expect("global aura templates")
    })
    .get(key)
}

pub(crate) fn enriched(c: &Comp) -> Comp {
    static DATA: OnceLock<BTreeMap<String, BTreeMap<String, serde_json::Value>>> = OnceLock::new();
    let data = DATA.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_global_aura_fields.json"))
            .expect("global aura validators")
    });
    let mut out = c.clone();
    if let Some(fields) = data.get(&format!("{}#{}", c.path, c.class)) {
        for (key, value) in fields {
            out.opts.entry(key.clone()).or_insert_with(|| value.clone());
        }
    }
    out
}

/// [STUB GlobalAuraAbility] Late-restored passive boards may switch modes
/// after the original compiler's reachability pass. Keep declared global
/// abilities in their authored mode; normal attachment still gates execution.
pub(crate) fn bind_declared(
    t: &crate::data::EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
    out: &mut crate::component::CompPlan,
) {
    let modes = p
        .comps
        .iter()
        .find(|c| c.kind == "unit")
        .and_then(|c| c.opts.get("_modes"))
        .and_then(|v| v.as_array());
    for a in p.comps.iter().filter(|c| c.class == "GlobalAuraAbility") {
        if out
            .abilities
            .iter()
            .any(|b| b.path == a.path && b.class == a.class)
            || out
                .refused
                .iter()
                .any(|r| r.starts_with(&format!("{}:", a.path)))
        {
            continue;
        }
        let mode = modes
            .and_then(|m| {
                m.iter().position(|r| {
                    r["$ref"]
                        .as_str()
                        .and_then(|s| s.split('#').next())
                        .is_some_and(|root| a.path.starts_with(&format!("{root}/")))
                })
            })
            .map(|i| i as u8);
        if mode.is_none_or(|m| m == 0) {
            continue;
        }
        let board = crate::enemy_casting_buff::board(t, &a.path);
        let _strings = crate::component::AbilityBbStr::set(
            crate::enemy_casting_buff::board_strings(t, &a.path),
        );
        let bb = |k: &str| {
            board
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(k))
                .map(|(_, v)| *v)
        };
        let result = crate::toggle_group::binding(p, a).and_then(|binding| {
            crate::component::bind_global_aura(p, a, &bb, true, true).map(|kind| (kind, binding))
        });
        match result {
            Ok((kind, binding)) => {
                out.refused
                    .retain(|r| !r.starts_with(&format!("{}:GlobalAuraAbility (", a.path)));
                out.abilities.push(crate::component::CAbility {
                    skill_inactive: false,
                    toggle_group: binding,
                    alias: a.alias.clone().unwrap_or_default(),
                    selector: None,
                    path: a.path.clone(),
                    class: a.class.clone(),
                    kind,
                    talent: true,
                    mode,
                });
                if let Some(family) = crate::component::talent_name(&a.path) {
                    out.owned_families.insert(family.to_ascii_lowercase());
                }
            }
            Err(e) => {
                let r = format!("{}:GlobalAuraAbility ({e})", a.path);
                if !out.refused.contains(&r) {
                    out.refused.push(r);
                }
            }
        }
    }
}

pub(crate) const NODE_KINDS: &[&str] = &[
    "FixedValueHeal",
    "CheckUnitRootTileInTargetAttackRange",
    "InsertCheckPointInRuntimeRoute",
    "SpawnTokenOnRangeTile",
];
#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    InAttackRange {
        unit: crate::nodes::Role,
        target: crate::nodes::Role,
    },
    Heal {
        target: crate::nodes::Role,
        source: crate::nodes::Role,
        value: crate::nodes::BbRef,
        scale: crate::fp::Fp,
        ignore_free: bool,
    },
    InsertRoute {
        source: crate::nodes::Role,
        target: crate::nodes::Role,
    },
    SpawnRange {
        passable:Option<i64>,
        source: crate::nodes::Role,
        target: crate::nodes::Role,
        key: String,
        range: String,
        count: usize,
        random: bool,
        buildable: bool,
    },
}
pub(crate) fn compile(
    class: &str,
    v: &serde_json::Value,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Plan, String> {
    let role = |k: &str| crate::nodes::role(&v[k], k);
    Ok(match class {
        // [STUB FixedValueHeal] The medical recipient writes its current
        // ATK into value; the talent's heal_scale is the literal recovery ratio.
        "FixedValueHeal" => Plan::Heal {
            target: role("_targetType")?,
            source: role("_sourceType")?,
            value: crate::nodes::bbref(v["_healValueKey"].as_str().ok_or("heal value key")?, bb),
            scale: crate::fp::Fp::from_data(bb("heal_scale").unwrap_or(1.)),
            ignore_free: v["_ignoreHealFree"] == true,
        },
        "CheckUnitRootTileInTargetAttackRange" => Plan::InAttackRange {
            unit: role("_ownerType")?,
            target: role("_targetType")?,
        },
        "InsertCheckPointInRuntimeRoute" => {
            for key in [
                "_clearRouteBeforeInsert",
                "_randomizeReachOffset",
                "_addIntoRuntimeRoute",
                "_toMapPosition",
                "_checkReachable",
                "_manuallySpecifyInsertIndex",
                "_manuallySpecifyReassignIndex",
            ] {
                if v[key] == true {
                    return Err(format!("InsertCheckPointInRuntimeRoute {key}"));
                }
            }
            if v["_type"] != "MOVE"
                || v["_time"].as_f64() != Some(0.)
                || v["_reachOffset"]["x"].as_f64() != Some(0.)
                || v["_reachOffset"]["y"].as_f64() != Some(0.)
            {
                return Err("InsertCheckPointInRuntimeRoute non-move checkpoint".into());
            }
            Plan::InsertRoute {
                source: role("_source")?,
                target: role("_target")?,
            }
        }
        "SpawnTokenOnRangeTile" => {
            if v["_force"] == true
                || !(v["_buffToToken"].is_null()||v["_buffToToken"].as_array().is_some_and(|v|v.is_empty()))
            {
                return Err("SpawnTokenOnRangeTile alternate placement/buff branch".into());
            }
            Plan::SpawnRange {
                passable:if v["_checkPassableMask"]==true{Some(match v["_passableMask"].as_str(){Some("WALK_ONLY")=>1,Some("FLY_ONLY")=>2,Some("ALL")=>3,_=>return Err("SpawnTokenOnRangeTile passable mask missing/unsupported".into())})}else{None},
                source: role("_sourceType")?,
                target: role("_targetType")?,
                key: v["_tokenToSpawn"]["inst"]["characterKey"]
                    .as_str()
                    .ok_or("spawn token key")?
                    .into(),
                range: v["_rangeId"].as_str().ok_or("spawn token range")?.into(),
                count: v["_spawnCnt"].as_u64().ok_or("spawn token count")? as usize,
                random: v["_spawnOnRandomTiles"] == true,
                buildable: v["_checkBuildableType"] == true,
            }
        }
        _ => return Err(format!("global aura node {class}")),
    })
}
