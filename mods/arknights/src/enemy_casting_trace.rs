//! [STUB AssignGridPositionToBlackboard/AssignMapPositionToBlackboard/
//! AssignTraceTargetPosToBBBySelector/EnemyForceTracePosition]
//! Runtime operands and real selected units are retained across fly/return.
use crate::{
    fp::Fp,
    nodes::{BbRef, ChildBuff, Role},
    world::Uid,
};
use serde_json::Value;
use std::collections::BTreeMap;
pub(crate) const NODE_KINDS: &[&str] = &[
    "AssignGridPositionToBlackboard",
    "AssignMapPositionToBlackboard",
    "AssignTraceTargetPosToBBBySelector",
    "EnemyForceTracePosition",
    "CheckEnemyIsTracingTarget",
    "CheckTargetGridPositionWithBlackboard",
    "FinishBuffsOfEveryCharacterById",
];
#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    pub active: BTreeMap<Uid, Trace>,
}
#[derive(Clone, Debug)]
pub(crate) struct Trace {
    pub end: (Fp, Fp),
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Plan {
    Assign {
        at: Role,
        x: u8,
        y: u8,
        map: bool,
    },
    Select {
        owner: Role,
        row: u8,
        col: u8,
        mark: Option<ChildBuff>,
        derived: bool,
        finish: bool,
    },
    /// [STUB EnemyForceTracePosition] Literal selector target positions,
    /// sharing the ordinary enemy range query and trace movement consumer.
    SelectorPosition {source:Role,offset:(Fp,Fp),stop_if_empty:bool},
    TargetPosition {anchor:Role,owner:Role,offset:(Fp,Fp),stop_if_empty:bool},
    Begin {
        source: Role,
        target: Role,
        first: BbRef,
        second: BbRef,
        map: bool,
        offset: (Fp, Fp),
    },
    Check {
        at: Role,
        first: BbRef,
        second: BbRef,
        map: bool,
        center: bool,
        tolerance: Fp,
    },
    IsTracing {
        at: Role,
    },
    FinishEveryCharacter {
        key: String,
        source: Option<Role>,
        decrement: bool,
    },
    TriggerSkill {
        owner: Role,
        target: Role,
        name: String,
        active: bool,
        ready: bool,
        force_selector: bool,
        interrupt: u8,
        clear_palsy: bool,
        direct: bool,
    },
}
fn role(v: &Value, k: &str) -> Result<Role, String> {
    crate::nodes::role(&v[k], k)
}
fn key<'a>(v: &'a Value, k: &str) -> Result<&'a str, String> {
    v[k].as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("trace required key {k} missing"))
}
fn slot(v: &Value, k: &str) -> Result<u8, String> {
    let k = key(v, k)?;
    crate::nodes::rt_index(k).ok_or_else(|| format!("trace output {k} has no runtime slot"))
}
fn read(v: &Value, k: &str, bb: &dyn Fn(&str) -> Option<f64>) -> Result<BbRef, String> {
    let k = key(v, k)?;
    Ok(crate::nodes::rt_index(k)
        .map(BbRef::Rt)
        .unwrap_or_else(|| BbRef::Lit(bb(k).map(|v| v as f32))))
}
pub(crate) fn compile(
    c: &str,
    v: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Plan, String> {
    match c {
        "AssignGridPositionToBlackboard" => Ok(Plan::Assign {
            at: role(v, "_targetType")?,
            x: slot(v, "_gridRowKey")?,
            y: slot(v, "_gridColKey")?,
            map: false,
        }),
        "AssignMapPositionToBlackboard" => Ok(Plan::Assign {
            at: role(v, "_targetType")?,
            x: slot(v, "_XKey")?,
            y: slot(v, "_YKey")?,
            map: true,
        }),
        "AssignTraceTargetPosToBBBySelector" => {
            let mark = if v["_createBuffToTraceTarget"] == true {
                if !v["_buffToTraceTarget"].is_object() {return Err("trace target buff data missing".into());}
                let raw = crate::nodes::prefab_buff_of_template_json(&v["_buffToTraceTarget"])?;
                crate::component::bind_buff(&raw, bb, false, true)?
                    .map(|b| ChildBuff(std::sync::Arc::new(b)))
            } else {
                None
            };
            Ok(Plan::Select {
                owner: role(v, "_searchAnchor")?,
                row: slot(v, "_traceTargetRowKey")?,
                col: slot(v, "_traceTargetColKey")?,
                mark,
                derived: v["_isTraceTargetBuffDerived"] == true,
                finish: v["_finishTraceTargetBuffIfParentFinish"] == true,
            })
        }
        "EnemyForceTracePosition" => {
            if v["_useSelectorPosition"]==true {
                if v["_randomOffset"]==true||v["_traceFarthestTile"]==true{return Err("selector trace random/farthest branch unavailable".into());}
                return Ok(Plan::SelectorPosition{source:role(v,"_source")?,
                    offset:(Fp::from_data(v["_reachOffset"]["x"].as_f64().ok_or("trace offset.x")?),Fp::from_data(v["_reachOffset"]["y"].as_f64().ok_or("trace offset.y")?)),stop_if_empty:v["_stopTraceWhenNoTarget"]==true});
            }
            let map = v["_loadMapPosFromBlackboard"] == true;
            if !map && v["_loadPosFromBlackboard"] != true {
                if ["_randomOffset","_traceFarthestTile","_createBuffToTraceTarget","_assignTraceTargetPosToBlackboard"].iter().any(|k|v[*k]==true)
                    || v["_maxTraceDist"].as_f64().is_none_or(|v|v>=0.) || v["_endPosOffsetAlongDirection"].as_f64()!=Some(0.) {
                    return Err("direct-target trace alternate branch unsupported".into());
                }
                // [STUB EnemyForceTracePosition] "前方有我方单位时发起冲锋":
                // source supplies the position, target is the enemy being
                // directed. No blackboard coordinates are required in this branch.
                return Ok(Plan::TargetPosition {anchor:role(v,"_source")?,owner:role(v,"_target")?,
                    offset:(Fp::from_data(v["_reachOffset"]["x"].as_f64().ok_or("trace offset.x")?),Fp::from_data(v["_reachOffset"]["y"].as_f64().ok_or("trace offset.y")?)),stop_if_empty:v["_stopTraceWhenNoTarget"]==true});
            }
            for k in [
                "_randomOffset",
                "_useSelectorPosition",
                "_traceFarthestTile",
            ] {
                if v[k] == true {
                    return Err(format!("trace {k} alternate branch unavailable"));
                }
            }
            Ok(Plan::Begin {
                source: role(v, "_source")?,
                target: role(v, "_target")?,
                first: read(
                    v,
                    if map {
                        "_loadMapPosXKey"
                    } else {
                        "_loadPosRowKey"
                    },
                    bb,
                )?,
                second: read(
                    v,
                    if map {
                        "_loadMapPosYKey"
                    } else {
                        "_loadPosColKey"
                    },
                    bb,
                )?,
                map,
                offset: (
                    Fp::from_data(
                        v["_reachOffset"]["x"]
                            .as_f64()
                            .ok_or("trace offset.x missing")?,
                    ),
                    Fp::from_data(
                        v["_reachOffset"]["y"]
                            .as_f64()
                            .ok_or("trace offset.y missing")?,
                    ),
                ),
            })
        }
        "CheckTargetGridPositionWithBlackboard" => {
            let map = v["_useMapPos"] == true;
            Ok(Plan::Check {
                at: role(v, "_target")?,
                first: read(v, if map { "_mapPosXKey" } else { "_rowKey" }, bb)?,
                second: read(v, if map { "_mapPosYKey" } else { "_colKey" }, bb)?,
                map,
                center: v["_checkReachCenter"] == true,
                tolerance: Fp::from_data(v["_centerTolerance"].as_f64().unwrap_or(0.1)),
            })
        }
        "CheckEnemyIsTracingTarget" => Ok(Plan::IsTracing {
            at: role(v, "_ownerType")?,
        }),
        "FinishBuffsOfEveryCharacterById" => Ok(Plan::FinishEveryCharacter {
            key: if v["_loadFromBlackboard"] == true {
                strings("buff_key").ok_or("trace finish buff_key missing")?
            } else {
                key(v, "_buffKey")?.to_string()
            },
            source: if v["_checkBuffSource"] == true {
                Some(role(v, "_sourceType")?)
            } else {
                None
            },
            decrement: v["_decCntIfStack"] == true,
        }),
        "TriggerEnemySkill" => {
            // [STUB TriggerEnemySkill] The ordinary held cast is the owning
            // controller's active action slot, including native assignCombat.
            Ok(Plan::TriggerSkill {
                owner: role(v, "_ownerType")?,
                target: role(v, "_targetType")?,
                name: strings("skill_name").unwrap_or(key(v, "_skillName")?.to_string()),
                active: v["_checkSkillActive"] == true,
                ready: v["_checkSkillReady"] == true,
                force_selector: v["_forceFindTargetBySkillSelector"] == true,
                interrupt: if v["_interruptCurAbility"] == true {
                    1
                } else if v["_interruptCurAbilityUnlessItIsExpectedAbility"] == true {
                    2
                } else {
                    0
                },
                clear_palsy: v["_clearPalsyingBuffBeforeTrigger"] == true,
                direct: v["_tryCastDirectlyWhenNoTarget"] == true,
            })
        }
        _ => Err(format!("trace node {c} unsupported")),
    }
}
