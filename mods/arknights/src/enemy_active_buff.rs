//! [STUB ActiveBuffAbility] Literal owner Buffs use their authored lifetime.
//! Waiting locks the cast; a non-waiting ability keeps affecting independently.
use crate::fp::Fp;
use crate::nodes::{BbRef, Role};
pub(crate) const NODE_KINDS: &[&str] = &[
    "TriggerSpecifiedAbility",
    "CheckEnemySkillAffecting",
    "SwitchDynamicBuffTileModeUseAbilitySelector",
    "SummonEnemiesFollowBranchRouteWithRowExpansion",
    "SwitchDynamicBuffTileModeInRange",
];

pub(crate) fn bind_skill_handles(
    t: &crate::data::EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
    out: &mut crate::component::CompPlan,
) -> std::collections::BTreeSet<String> {
    let mut paths = std::collections::BTreeSet::new();
    let dependencies = dependencies(t, p);
    for object in crate::enemy_skill_objects::catalog()
        .enemies
        .get(&t.prefab)
        .into_iter()
        .flatten()
    {
        if !p.at(&object.path).any(|a| a.class == "ActiveBuffAbility")
            && !dependencies
                .iter()
                .any(|key| key.eq_ignore_ascii_case(&object.skill_key))
        {
            continue;
        }
        let Some(row) = t.skills_raw.iter().find(|r| {
            r["prefabKey"]
                .as_str()
                .is_some_and(|key| key.eq_ignore_ascii_case(&object.skill_key))
        }) else {
            continue;
        };
        if let Ok(plan) = crate::enemy_casting_buff::compile_skill(t, row, object) {
            if !out.abilities.iter().any(|a| {
                a.path == plan.path && matches!(a.kind, crate::component::CKind::SkillCast { .. })
            }) {
                out.abilities.push(crate::enemy_casting_buff::component(
                    &plan,
                    plan.family_mask,
                ));
            }
            paths.insert(plan.path);
        }
    }
    paths
}

pub(crate) fn dependencies(
    t: &crate::data::EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
) -> std::collections::BTreeSet<String> {
    dependency_names(t, p, true)
}
pub(crate) fn named_dependencies(
    t: &crate::data::EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
) -> std::collections::BTreeSet<String> {
    dependency_names(t, p, false)
}
fn dependency_names(
    t: &crate::data::EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
    skill: bool,
) -> std::collections::BTreeSet<String> {
    let mut names = Vec::new();
    for ability in p.comps.iter().filter(|a| a.class == "ActiveBuffAbility") {
        if let Ok(plan) = crate::enemy_casting_buff::compile_component(t, &ability.path) {
            for buff in plan
                .active
                .iter()
                .chain(plan.after_affect.iter().flat_map(|(_, _, b)| b.iter()))
            {
                if let Some(graph) = &buff.graph {
                    if skill {
                        graph.enemy_skill_names(&mut names);
                    } else {
                        graph.trigger_names(&mut names);
                    }
                }
            }
        }
    }
    names.into_iter().collect()
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Node {
    TileRange {owner:Role,radius:Fp,keys:Vec<String>,operation:String,mode:i32,empty_character:bool},
    Energy {
        owner: Role,
        name: String,
    },
    Affecting {
        owner: Role,
    },
    Tiles {
        owner: Role,
        name: String,
        mode: i32,
    },
    SummonRows {
        owner: Role,
        branch: String,
        rows: BbRef,
        default_rows: i32,
        row: BbRef,
        cap: BbRef,
        unharmful: bool,
        managed: bool,
        count_as_killed: bool,
        enemy: Option<String>,
        buff: Option<Box<crate::enemy_casting_lazy::Plan>>,
    },
}
pub(crate) fn compile_node(
    class: &str,
    v: &serde_json::Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Node, String> {
    let role = |k: &str| crate::nodes::role(&v[k], k);
    let string = |k: &str| {
        v[k].as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .ok_or_else(|| format!("{class} missing {k}"))
    };
    Ok(match class {
        "SwitchDynamicBuffTileModeInRange"=>{
            if v["_useRangeRadius"]!=true||v["_assignChangedCountToBb"]==true{return Err("tile range requires circle without count output".into());}
            let operation=string("_operation")?;
            if !matches!(operation.as_str(),"INDEX"|"FLIP_BOOL"){return Err(format!("tile range operation {operation} unsupported"));}
            Node::TileRange{owner:role("_sourceType")?,radius:Fp::from_data(v["_rangeRadiusKey"].as_str().filter(|k|!k.is_empty()).and_then(bb).or_else(||v["_rangeRadius"].as_f64()).ok_or("tile range radius missing")?),
                keys:v["_checkTileKeys"].as_array().ok_or("tile range key list missing")?.iter().map(|v|v.as_str().map(str::to_string).ok_or("tile range key malformed")).collect::<Result<_,_>>()?,
                operation,mode:v["_modeIndex"].as_i64().ok_or("tile range mode missing")? as i32,empty_character:v["_requireCharacterNotOn"]==true}
        }
        "TriggerSpecifiedAbility" => {
            if v["_triggerEnergyBuffAbility"] != true
                || v["_triggerStealAttrAbility"] == true
                || v["_triggerProjectileToTileOnceAbilityBySubSelector"] == true
            {
                return Err("specified ability requires its explicit subtype".into());
            }
            Node::Energy {
                owner: role("_ownerType")?,
                name: string("_abilityName")?,
            }
        }
        "CheckEnemySkillAffecting" => Node::Affecting {
            owner: role("_targetType")?,
        },
        "SwitchDynamicBuffTileModeUseAbilitySelector" => {
            if v["_operation"] != "INDEX" {
                return Err("tile ability selector requires INDEX operation".into());
            }
            Node::Tiles {
                owner: role("_sourceType")?,
                name: string("_abilityName")?,
                mode: v["_modeIndex"].as_i64().ok_or("tile mode missing")? as i32,
            }
        }
        "SummonEnemiesFollowBranchRouteWithRowExpansion" => {
            // PC rule-spec Execute expands branch action indices;
            // row/max_cnt are Int32 blackboard reads with default zero.
            let key = v["_rowVariationKeys"].as_str().unwrap_or("");
            let default_rows = v["_rowVariation"].as_i64().and_then(|n|i32::try_from(n).ok()).ok_or("row variation missing")?;
            let raw=&v["_buffToEnemy"];
            let buff=if raw["buffKey"].as_str().is_some_and(|s|!s.is_empty()) {
                let data=crate::nodes::prefab_buff_of_template_json(raw)?;
                Some(Box::new(crate::enemy_casting_lazy::capture(data,bb,strings,true,Role::Target,None,false,false,1)))
            }else{None};
            let enemy=strings("enemy_key").or_else(||v["_overrideEnemyKey"].as_str().map(str::to_string));
            if let Some(key)=enemy.as_ref().filter(|s|!s.is_empty()){crate::nodes::record_summon_key(key.clone());}
            Node::SummonRows {
                owner: role("_source")?,
                branch: strings("branch_id").or_else(||v["_branchId"].as_str().map(str::to_string)).unwrap_or_default(),
                rows: crate::nodes::bbref_live(key,bb),
                default_rows,
                row: crate::nodes::bbref_live("row",bb),
                cap: crate::nodes::bbref_live("max_cnt",bb),
                unharmful: v["_unharmful"] == true,
                managed: v["_managedByScheduler"] == true,
                count_as_killed: v["_alwaysCountAsKilled"] == true,
                enemy,
                buff,
            }
        }
        _ => return Err(format!("unknown active Buff node {class}")),
    })
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub life: Fp,
    pub post: Fp,
    pub wait: bool,
    pub early_finish: bool,
    pub dynamic: Option<(crate::attributes::Attr, Fp)>,
}

pub(crate) fn compile(
    prefab: &str,
    p: &crate::prefab::EnemyPrefab,
    ability: &crate::prefab::Comp,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Plan, String> {
    let input = crate::active_buff_lifetime::find("enemies", prefab, &ability.path)?;
    // The ability board has already had its creator/prefix bound by the
    // ordinary cast compiler. BuffData durationKey takes that same board.
    let mut keys = std::collections::BTreeSet::from(["duration".to_string()]);
    for buff in input
        .buffs
        .as_array()
        .ok_or("active BuffData list missing")?
    {
        if let Some(key) = buff["durationKey"].as_str() {
            keys.insert(key.into());
        }
        if buff["loadFromDB"] == true || buff["loadFromDB"] == 1 {
            if let Some(row) = buff["buffKey"]
                .as_str()
                .and_then(|k| crate::prefab::get().db_buffs.get(k))
            {
                keys.insert(row.duration_key.clone());
            }
        }
    }
    let board = serde_json::Value::Array(
        keys.into_iter()
            .filter_map(|key| bb(&key).map(|value| serde_json::json!({"key":key,"value":value})))
            .collect(),
    );
    Ok(Plan {
        life: crate::active_buff_lifetime::set_lifetime(input, Some(&board))?,
        post: Fp::from_data(ability.opt_f64("_escapeTime")).max(Fp::ZERO),
        wait: ability.opt_i64("_waitForCasting") != 0,
        early_finish: ability.opt_i64("_checkBuffEarlyFinish") != 0,
        dynamic: p
            .at(&ability.path)
            .find(|c| c.class == "SetAttributeAsDynamicVar")
            .map(|c| {
                Ok::<_, String>((
                    crate::attributes::Attr::from_native(c.opt_i64("_attributeType"))
                        .ok_or("active dynamic attribute unsupported")?,
                    Fp::from_data(
                        bb(c.opt_str("_scaleVar")).ok_or("active dynamic scale missing")?,
                    ),
                ))
            })
            .transpose()?,
    })
}

#[derive(Clone, Debug)]
pub(crate) struct Affect {
    pub end: Fp,
    pub early_finish: bool,
    pub ids: Vec<u32>,
    pub after: Vec<(usize, bool, Vec<crate::component::CBuff>)>,
}
