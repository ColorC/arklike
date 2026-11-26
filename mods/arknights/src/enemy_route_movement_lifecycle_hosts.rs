//! [STUB route movement lifecycle] Authored route/target actions on ordinary
//! Buff callbacks. Values come from the ability and template blackboards.
use crate::{
    fp::Fp,
    nodes::{Op, Role},
    prefab::TemplateInfo,
};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

pub(crate) fn template_info(key: &str) -> Option<&'static TemplateInfo> {
    static DATA: OnceLock<BTreeMap<String, TemplateInfo>> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_route_movement_lifecycle_hosts.json"))
        .expect("route lifecycle templates")
    })
    .get(key)
}
pub(crate) fn parse_cell(text: &str) -> Result<crate::data::Cell, String> {
    let text = text.trim().trim_start_matches('(').trim_end_matches(')');
    let (r, c) = text
        .split_once(',')
        .ok_or("route position must be (row,col)")?;
    Ok(crate::data::Cell {
        row: r.trim().parse().map_err(|_| "route row invalid")?,
        col: c.trim().parse().map_err(|_| "route col invalid")?,
    })
}
pub const NODE_KINDS: &[&str] = &[
    "IsBlackboardEqualWithFloat",
    "SandboxEnableTraceTarget",
    "SandboxSetEnemyTraceTarget",
    "SandboxMarkTraceReached",
    "AssignSpecificPositionAmongPositionListToBlackboard",
    "IsBlackboardEqualWithString",
    "ModifyRuntimeRouteUseBranchRoute",
    "HpNoLessThanCertainPercentModifier",
    "AssignNearestReachableTileToBB",
    "InsertCheckPointInRuntimeRoute",
];
#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    FloatEqual {
        value: crate::nodes::BbRef,
        expected: Fp,
    },
    TriggerAlias {
        owner: Role,
        target: Role,
        name: String,
    },
    EndGoal,
    TraceAttach(Arc<TraceDef>),
    TraceTick,
    TraceDetach,
    TraceEnable {
        at: Role,
        enabled: bool,
    },
    TraceTarget {
        source: Role,
        target: Role,
    },
    TraceReached {
        at: Role,
    },
    Positions {
        at: Role,
        cells: Vec<crate::data::Cell>,
        key: String,
        reachable: bool,
    },
    RootString {
        at: Role,
        key: String,
    },
    StringEqual {
        left: String,
        right: String,
    },
    Branch {
        at: Role,
        key: String,
    },
    HpFloor {
        ratio: Fp,
    },
    Insert {
        source: Role,
        target: Role,
        wait: Option<Fp>,
        clear: bool,
        map: bool,
        reachable: bool,
        offset: (Fp, Fp),
    },
    Nearest {
        source: Role,
        target: Role,
        same: bool,
        excluded: String,
        row: u8,
        col: u8,
    },
}
pub(crate) fn compile(
    class: &str,
    v: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Option<Result<Op, String>> {
    // Existing bridge Host owns named cross-Buff string comparisons.
    if class=="IsBlackboardEqualWithString" && v["_useBuffBlackboard"]==true {return None;}
    let alias = class == "TriggerEnemySkill"
        && v["_assignCombatAbility"] == true
        && v["_skillName"].is_null()
        && strings("ability_name").is_some();
    if alias {
        return Some((|| {
            Ok(Op::RouteMovement(Box::new(Plan::TriggerAlias {
                owner: crate::nodes::role(&v["_ownerType"], class)?,
                target: crate::nodes::role(&v["_targetType"], class)?,
                name: strings("ability_name")
                    .filter(|v| !v.is_empty())
                    .ok_or("assigned combat ability name missing")?,
            })))
        })());
    }
    if !NODE_KINDS.contains(&class)
        && !(class == "AssignRootTileToBB" && v["_assignAsString"] == true)
    {
        return None;
    }
    if !matches!(
        class,
        "InsertCheckPointInRuntimeRoute" | "AssignNearestReachableTileToBB"
    ) {
        return Some((|| {
            let role = |key: &str| crate::nodes::role(&v[key], class);
            let text = |key: &str| {
                v[key]
                    .as_str()
                    .filter(|v| !v.is_empty())
                    .map(str::to_string)
                    .ok_or_else(|| format!("{class} {key} missing"))
            };
            let plan = match class {
                "IsBlackboardEqualWithFloat" => Plan::FloatEqual {
                    value: crate::nodes::bbref_live(&text("_var")?, bb),
                    expected: Fp::from_data(
                        v["_compareValue"]
                            .as_f64()
                            .filter(|n| n.is_finite())
                            .ok_or("float comparison value missing")?,
                    ),
                },
                "SandboxEnableTraceTarget" => Plan::TraceEnable {
                    at: role("_target")?,
                    enabled: v["_enabled"].as_bool().ok_or("trace enabled missing")?,
                },
                "SandboxSetEnemyTraceTarget" => Plan::TraceTarget {
                    source: role("_sourceType")?,
                    target: role("_targetType")?,
                },
                "SandboxMarkTraceReached" => Plan::TraceReached {
                    at: role("_target")?,
                },
                "AssignSpecificPositionAmongPositionListToBlackboard" => {
                    if v["_filterType"] != "NEAREST_TO_TARGET" {
                        return Err("position list filter unsupported".into());
                    }
                    let value =
                        strings(&text("_positionListKey")?).ok_or("position list missing")?;
                    let cells = value
                        .split('|')
                        .map(parse_cell)
                        .collect::<Result<Vec<_>, _>>()?;
                    if cells.is_empty() {
                        return Err("position list empty".into());
                    }
                    Plan::Positions {
                        at: role("_targetType")?,
                        cells,
                        key: text("_blackboardKey")?,
                        reachable: v["_checkReachable"] == true,
                    }
                }
                "AssignRootTileToBB" => Plan::RootString {
                    at: role("_targetType")?,
                    key: text("_bbKey")?,
                },
                "IsBlackboardEqualWithString" => {
                    if v["_useBuffBlackboard"] == true || !v["_compareValue"].is_null() {
                        return Err("cross-Buff/literal string comparison unsupported".into());
                    }
                    Plan::StringEqual {
                        left: text("_var")?,
                        right: text("_compareBBKey")?,
                    }
                }
                "ModifyRuntimeRouteUseBranchRoute" => {
                    if v["_addIntoExtraRuntimeRouteStartPointAsKey"] == true {
                        return Err("branch route keyed start unsupported".into());
                    }
                    Plan::Branch {
                        at: role("_target")?,
                        key: strings("branch_id")
                            .filter(|v| !v.is_empty())
                            .ok_or("branch route id missing")?,
                    }
                }
                "HpNoLessThanCertainPercentModifier" => Plan::HpFloor {
                    ratio: Fp::from_data(
                        bb("min_hp_ratio")
                            .filter(|n| n.is_finite() && (0.0..=1.0).contains(n))
                            .ok_or("HP floor min_hp_ratio missing")?,
                    ),
                },
                _ => return Err(format!("route node {class} unavailable")),
            };
            Ok(Op::RouteMovement(Box::new(plan)))
        })());
    }
    if class == "InsertCheckPointInRuntimeRoute" {
        if v["_clearRouteBeforeInsert"] != true
            && v["_type"] == "MOVE"
            && v["_toMapPosition"] != true
        {
            return None;
        }
        return Some((|| {
            if v["_clearRouteBeforeInsert"] != true {
                return Err("non-clearing wait insertion not hosted".into());
            }
            for key in [
                "_randomizeReachOffset",
                "_addIntoRuntimeRoute",
                "_manuallySpecifyInsertIndex",
                "_manuallySpecifyReassignIndex",
            ] {
                if v[key] == true {
                    return Err(format!("route insertion {key} unsupported"));
                }
            }
            let wait = match v["_type"].as_str() {
                Some("WAIT_FOR_SECONDS") => Some(Fp::from_data(
                    v["_time"]
                        .as_f64()
                        .filter(|n| n.is_finite() && *n >= 0.)
                        .ok_or("checkpoint wait missing")?,
                )),
                Some("MOVE") => None,
                _ => return Err("checkpoint type unsupported".into()),
            };
            let number = |key: &str| {
                v["_reachOffset"][key]
                    .as_f64()
                    .filter(|n| n.is_finite())
                    .map(Fp::from_data)
                    .ok_or_else(|| format!("checkpoint offset {key} missing"))
            };
            Ok(Op::RouteMovement(Box::new(Plan::Insert {
                source: crate::nodes::role(&v["_source"], class)?,
                target: crate::nodes::role(&v["_target"], class)?,
                wait,
                clear: v["_clearRouteBeforeInsert"] == true,
                map: v["_toMapPosition"] == true,
                reachable: v["_checkReachable"] == true,
                offset: (number("x")?, number("y")?),
            })))
        })());
    }
    Some((|| {
        Ok(Op::RouteMovement(Box::new(Plan::Nearest {
            source: crate::nodes::role(&v["_sourceType"], class)?,
            target: crate::nodes::role(&v["_targetType"], class)?,
            same: v["_checkOnSameTile"] == true,
            excluded: v["_excludedTileKey"]
                .as_str()
                .ok_or("nearest tile exclusion missing")?
                .into(),
            row: crate::nodes::rt_index("row").ok_or("nearest tile row slot missing")?,
            col: crate::nodes::rt_index("col").ok_or("nearest tile col slot missing")?,
        })))
    })())
}

#[derive(Clone, Debug, PartialEq)]
pub struct TraceDef {
    pub selector: Arc<crate::selector_runtime::SelectorSpec>,
    pub interval: Fp,
    pub epsilon_squared: Fp,
    pub reached: Fp,
}
#[derive(Clone, Debug)]
pub(crate) struct Trace {
    pub buff: u32,
    pub definition: Arc<TraceDef>,
    pub original: Option<crate::world::Mover>,
    pub original_cursor: Option<crate::route::CursorState>,
    pub temporary: Option<u16>,
    pub target: Option<u32>,
    pub target_position: Option<(Fp, Fp)>,
    pub enabled: bool,
    pub reached: bool,
}
#[derive(Default, Debug)]
pub(crate) struct State {
    pub unbalanced: std::collections::BTreeSet<u32>,
    pub ending_unbalance: std::collections::BTreeSet<u32>,
    pub goals: BTreeMap<u32, Goal>,
    pub traces: BTreeMap<u32, Trace>,
    pub targets: BTreeMap<u32, u32>,
    pub enabled: BTreeMap<u32, bool>,
    pub reached: std::collections::BTreeSet<u32>,
}
#[derive(Clone, Debug)]
pub(crate) struct Goal {
    pub buff: u32,
    pub plan: u16,
    pub original: crate::world::Mover,
    pub cursor: Option<crate::route::CursorState>,
}
pub(crate) fn decorate_graph(graph: &mut crate::nodes::Graph) {
    fn owns(ops: &[Op]) -> bool {
        ops.iter().any(|op| match op {
            Op::RouteMovement(p) => matches!(
                &**p,
                Plan::Insert {
                    map: true,
                    wait: None,
                    ..
                }
            ),
            Op::IfElse { then, els, .. } => owns(then) || owns(els),
            _ => false,
        })
    }
    if !graph.events.iter().any(|(_, ops)| owns(ops)) {
        return;
    }
    let cleanup = Op::RouteMovement(Box::new(Plan::EndGoal));
    if let Some((_, ops)) = graph
        .events
        .iter_mut()
        .find(|(event, _)| *event == crate::nodes::Ev::BuffFinish)
    {
        ops.insert(0, cleanup);
    } else {
        graph
            .events
            .push((crate::nodes::Ev::BuffFinish, vec![cleanup]));
    }
}

/// [STUB SimpleTraceTargetAbility/TraceTargetAbility] Autonomous pursuit is
/// an ordinary attached passive Buff, with the asset's search period and
/// a finish callback that restores the owner's original route.
pub(crate) fn bind_declared(
    t: &crate::data::EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
    out: &mut crate::component::CompPlan,
) {
    let Ok(p) = crate::enemy_casting_buff::with_fields(p, &t.prefab) else {
        return;
    };
    for ability in p.comps.iter().filter(|a| {
        matches!(
            a.class.as_str(),
            "SimpleTraceTargetAbility" | "TraceTargetAbility" | "EnemyTraceEnemyAbility"
        )
    }) {
        let result = (|| -> Result<crate::component::CAbility, String> {
            // A7: EnemyTraceEnemyAbility ( OnTick,
            // _UpdateTraceTarget, _SearchTraceTarget): on each
            // _searchCoolDown the first selector target becomes the trace
            // target and the owner routes to it. 假设：the
            // _traceRandomOffset scatter and the in-attack-range stop
            // (_CheckCurrentTraceTarget ) are not modelled; the
            // pursuit ends at the target's nearest tile.
            if ability.class == "EnemyTraceEnemyAbility" && (ability.opt_i64("_enableTraceTarget") == 0 || ability.opt_i64("_forceTraceTarget") != 0) {
                return Err("enemy trace disabled/forced-target branch not hosted".into());
            }
            for key in ["_enableForceTraceTile", "_useHostTarget"] {
                if ability.opt_i64(key) != 0 {
                    return Err(format!("trace {key} unsupported"));
                }
            }
            for key in ["_reachedBuffs", "_buffsWhenReachedTarget"] {
                if ability
                    .opts
                    .get(key)
                    .and_then(Value::as_array)
                    .is_some_and(|v| !v.is_empty())
                {
                    return Err("trace reached payload not hosted".into());
                }
            }
            let interval = ability
                .opts
                .get("_searchCoolDown")
                .and_then(Value::as_f64)
                .filter(|n| n.is_finite() && *n > 0.)
                .ok_or("trace search cooldown missing")?;
            let board = crate::enemy_casting_buff::board(t, &ability.path);
            let bb = |key: &str| {
                board
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(key))
                    .map(|(_, v)| *v)
            };
            // [STUB TraceTargetAbility] Before any damage source has been
            // recorded, the description leaves target priority unspecified.
            // Use the nearest eligible unit; damage callbacks override it.
            let mut selection_prefab = p.clone();
            if ability.class == "TraceTargetAbility" {
                if let Some(reference) = ability
                    .opts
                    .get("_selector")
                    .and_then(|v| v["$ref"].as_str())
                {
                    if let Some((path, class)) = reference.rsplit_once('#') {
                        for c in &mut selection_prefab.comps {
                            if c.path == path && c.class == class && c.opt_i64("_postFilter") == 47
                            {
                                c.opts.insert("_postFilter".into(), serde_json::json!(11));
                            }
                        }
                    }
                }
            }
            let selector =
                crate::selector_runtime::compile_selector(&selection_prefab, ability, &bb)?;
            let simple = ability.class == "SimpleTraceTargetAbility";
            let threshold = if simple {
                ability.opt_f64("_reachedThreshold")
            } else {
                ability.opt_f64("_minTargetSeletorRange")
            };
            let definition = Arc::new(TraceDef {
                selector: Arc::new(selector),
                interval: Fp::from_data(interval),
                epsilon_squared: if simple {
                    Fp::from_data(ability.opt_f64("_updateDistSqrEps"))
                } else {
                    Fp::ZERO
                },
                reached: Fp::from_data(threshold),
            });
            let live_selector=definition.selector.clone();
            let pb = crate::prefab::PrefabBuff {
                key: format!("route_trace:{}", ability.path),
                template: "empty".into(),
                life_type: 2,
                max_stack: 1,
                max_valid_stack: -1,
                override_on_event_priority: Some(false),
                on_event_priority: Some(serde_json::json!(0)),
                ..Default::default()
            };
            let mut buff = crate::component::bind_buff(&pb, &bb, true, true)?
                .ok_or("trace lifetime carrier missing")?;
            buff.trigger_actions_known_empty = false;
            buff.trigger_count = Ok(-1);
            buff.graph = Some(Arc::new(crate::nodes::Graph {
                ability_events_hosted: true,
                trigger: Some((Fp::ZERO, definition.interval)),
                events: vec![
                    (
                        crate::nodes::Ev::BuffStart,
                        vec![Op::RouteMovement(Box::new(Plan::TraceAttach(definition)))],
                    ),
                    (
                        crate::nodes::Ev::BuffTrigger,
                        vec![Op::RouteMovement(Box::new(Plan::TraceTick))],
                    ),
                    (
                        crate::nodes::Ev::BuffFinish,
                        vec![Op::RouteMovement(Box::new(Plan::TraceDetach))],
                    ),
                ],
                ..Default::default()
            }));
            let mode = p
                .comps
                .iter()
                .find(|c| c.kind == "unit")
                .and_then(|c| c.opts.get("_modes"))
                .and_then(Value::as_array)
                .and_then(|m| {
                    m.iter().position(|m| {
                        m["$ref"]
                            .as_str()
                            .and_then(|r| r.split('#').next())
                            .is_some_and(|path| ability.path.starts_with(&format!("{path}/")))
                    })
                })
                .map(|m| m as u8);
            Ok(crate::component::CAbility {
                skill_inactive: false,
                toggle_group: None,
                alias: ability
                    .alias
                    .clone()
                    .unwrap_or_else(|| ability.path.rsplit('/').next().unwrap().into()),
                selector: Some(live_selector),
                path: ability.path.clone(),
                class: ability.class.clone(),
                kind: crate::component::CKind::Passive { buffs: vec![buff] },
                talent: true,
                mode,
            })
        })();
        let prefix = format!("{}:{} (", ability.path, ability.class);
        match result {
            Ok(bound) => {
                out.refused.retain(|r| !r.starts_with(&prefix));
                if let Some(selector)=&bound.selector {
                    let range=format!("{}:PhysicsRange (outside an AuraAbility or a melee normal attack)",selector.range_path);
                    out.refused.retain(|r|*r!=range);
                }
                out.abilities
                    .retain(|a| !(a.path == ability.path && a.class == ability.class));
                out.abilities.push(bound);
            }
            Err(reason) => {
                out.refused.push(format!("{prefix}{reason})"));
            }
        }
    }
}
