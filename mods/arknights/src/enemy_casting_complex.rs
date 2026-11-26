//! [STUB AssignHpRatioToBB/HpRatioTrigger/InterruptEnemyAbility/
//! SummonEnemiesWithRuntimeNearestEndPointRoute/SummonEnemyByAbilitySelector/
//! HostKillSummonedApopsisEnemy] Literal blackboard, selector and scheduler adapters.
use crate::{
    fp::Fp,
    nodes::{BbRef, ChildBuff, Cmp, Role, RuntimeSummonSpec},
};
use serde_json::{json, Value};
use std::{collections::BTreeMap, sync::Arc};
pub(crate) const NODE_KINDS: &[&str] = &[
    "AssignHpRatioToBB",
    "HpRatioTrigger",
    "InterruptEnemyAbility",
    "SummonEnemiesWithRuntimeNearestEndPointRoute",
    "SummonEnemyByAbilitySelector",
    "HostKillSummonedApopsisEnemy",
];
#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    pub cursor: BTreeMap<(u32, String), usize>,
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Plan {
    HpSnapshot {
        at: Role,
        out: u8,
    },
    HpTrigger {
        at: Role,
        cmp: Cmp,
        step: BbRef,
        fallback: Fp,
        count: u8,
        start: BbRef,
        min: Option<BbRef>,
    },
    Interrupt {
        at: Role,
        reset: bool,
        buff_only: bool,
    },
    KillApopsis {
        source: Role,
    },
    Summon {
        end_at_owner:bool,
        source: Role,
        selector: Option<(Role, String)>,
        inline: Option<Arc<crate::selector_runtime::SelectorSpec>>,
        specs: Vec<Arc<RuntimeSummonSpec>>,
        count: u32,
        nearest_passable: bool,
        ignore_missing_end: bool,
        managed: bool,
    },
}
impl Plan {
    pub(crate) fn buffs(&self) -> Vec<&ChildBuff> {
        match self {
            Self::Summon { specs, .. } => specs.iter().flat_map(|s| s.buffs.iter()).collect(),
            _ => vec![],
        }
    }
}
fn key<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v[k].as_str().filter(|s| !s.is_empty())
}
fn val(k: &str, bb: &dyn Fn(&str) -> Option<f64>) -> BbRef {
    crate::nodes::rt_index(k)
        .map(BbRef::Rt)
        .unwrap_or_else(|| BbRef::Lit(bb(k).map(|v| v as f32)))
}
fn slot(k: &str) -> Result<u8, String> {
    crate::nodes::rt_index(k)
        .ok_or_else(|| format!("casting complex output {k} has no runtime slot"))
}
fn role(v: &Value, k: &str) -> Result<Role, String> {
    crate::nodes::role(&v[k], k)
}
fn cmp(v: &Value) -> Result<Cmp, String> {
    match v["_condType"].as_str() {
        Some("LT") => Ok(Cmp::Lt),
        Some("LE") => Ok(Cmp::Le),
        Some("GT") => Ok(Cmp::Gt),
        Some("GE") => Ok(Cmp::Ge),
        Some("EQ") => Ok(Cmp::Eq),
        _ => Err("HpRatioTrigger comparison missing".into()),
    }
}
pub(crate) fn compile(
    c: &str,
    v: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Plan, String> {
    match c {
        "AssignHpRatioToBB" => Ok(Plan::HpSnapshot {
            at: role(v, "_targetType")?,
            out: slot(key(v, "_blackboardKey").ok_or("HP snapshot output key missing")?)?,
        }),
        "HpRatioTrigger" => Ok(Plan::HpTrigger {
            at: role(v, "_targetType")?,
            cmp: cmp(v)?,
            step: val("hp_ratio", bb),
            fallback: Fp::from_data(
                v["_hpRatioEachTime"]
                    .as_f64()
                    .ok_or("HP ratio step missing")?,
            ),
            // [STUB HpRatioTrigger] Threshold progress is private node state;
            // it must not overwrite the Buff board's authored summon count.
            count: slot("hp_ratio_trigger_count")?,
            start: val("max_hp_ratio", bb),
            min: if v["_useMinHpRatio"] == true {
                Some(val(
                    key(v, "_minHpKey").ok_or("HP minimum key missing")?,
                    bb,
                ))
            } else {
                None
            },
        }),
        "InterruptEnemyAbility" => Ok(Plan::Interrupt {
            at: role(v, "_enemyFrom")?,
            reset: v["_resetCooldown"] == true,
            buff_only: v["_checkBuffAbility"] == true,
        }),
        "HostKillSummonedApopsisEnemy" => Ok(Plan::KillApopsis {
            source: role(v, "_source")?,
        }),
        "SummonEnemiesWithRuntimeNearestEndPointRoute" | "SummonEnemyByAbilitySelector" => {
            let selector = (c == "SummonEnemyByAbilitySelector")
                .then(|| {
                    Ok::<_, String>((
                        role(
                            v,
                            if v["_useTargetAbilitySelector"] == true {
                                "_target"
                            } else {
                                "_source"
                            },
                        )?,
                        key(v, "_abilityName")
                            .ok_or("summon selector alias missing")?
                            .to_string(),
                    ))
                })
                .transpose()?;
            let keys = if c == "SummonEnemyByAbilitySelector" {
                if let Some(k) = key(v, "_getEnemyKeysFromBB") {
                    strings(k)
                        .ok_or_else(|| format!("summon enemy list {k} missing"))?
                        .split('|')
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect::<Vec<_>>()
                } else {
                    v["_enemyKeys"]
                        .as_array()
                        .ok_or("summon enemyKeys missing")?
                        .iter()
                        .map(|v| {
                            v.as_str()
                                .map(str::to_owned)
                                .ok_or("summon enemy key must be string")
                        })
                        .collect::<Result<Vec<_>, _>>()?
                }
            } else {
                vec![strings("enemy_key")
                    .or_else(|| key(v, "_enemyKey").map(str::to_owned))
                    .ok_or("nearest endpoint summon enemy_key missing")?]
            };
            if keys.is_empty() {
                return Err("summon enemy list empty".into());
            }
            if key(v, "_listAccessMode").is_some_and(|s| s != "Loop") {
                return Err("summon non-Loop selection requires its authored random branch".into());
            }
            if v["_useSnapshotTile"] == true
                || v["_limitTilesInRange"] == true
                || v["_autoMotionMode"] == true
                || v["_noCheckPoint"] == true
            {
                return Err(
                    "nearest endpoint alternate serialized route branch unsupported".into(),
                );
            }
            let mut specs = Vec::new();
            for enemy in keys {
                let raw = json!({"$type":"Torappu.Battle.Action.Nodes+SummonEnemyWithRuntimeRoute","_source":v["_source"],"_target":v["_source"],"_enemyKey":enemy,"_motionMode":v["_motionMode"],"_unharmful":v["_unharmful"],"_alwaysCountAsKilled":v["_alwaysCountAsKilled"],"_waitTime":v["_waitTime"],"_spawnOffset":v["_spawnOffset"],"_noEndPosition":v["_noEndPosition"]==true,"_buffs":v["_buffs"],"_addBuffsSource":"BUFF_OWNER"});
                // The native key-list node owns enemy selection; do not let an unrelated
                // enclosing enemy_key override each explicit member of that list.
                let OpHolder(spec) =
                    match crate::nodes::compile_runtime_summon(&raw, bb, &|_| None)? {
                        crate::nodes::Op::RuntimeSummon(s) => OpHolder(s),
                        _ => unreachable!(),
                    };
                specs.push(spec);
            }
            Ok(Plan::Summon {
                end_at_owner:false,
                source: role(v, "_source")?,
                selector,
                inline: None,
                specs,
                count: bb("cnt")
                    .unwrap_or(v["_summonCount"].as_i64().unwrap_or(1) as f64)
                    .max(0.) as u32,
                nearest_passable: v["_summonOnNearestPassableTile"] == true,
                ignore_missing_end: v["_ignoreMissEndPoint"] == true,
                managed: v["_managedByScheduler"] != false,
            })
        }
        _ => Err(format!("complex casting node {c} unsupported")),
    }
}
struct OpHolder(Arc<RuntimeSummonSpec>);

/// Literal SummonEnemyToTileAbility produces one normal scheduler summon on
/// each real source-selector target tile. Blackboard values remain the skill's.
pub(crate) fn compile_ability(
    p: &crate::prefab::EnemyPrefab,
    a: &crate::prefab::Comp,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<crate::nodes::Op, String> {
    let mut carrier = a.clone();
    carrier.opts.insert(
        "_selector".into(),
        a.opts
            .get("_sourceSelector")
            .cloned()
            .ok_or("SummonEnemyToTileAbility source selector missing")?,
    );
    let mut selector = crate::selector_runtime::compile_selector(p, &carrier, bb)?;
    // [STUB TileSelector] The written 1/3-note summons bind max_cnt from
    // the skill board; every selected cell receives exactly one note.
    if selector.tile_only {if let Some(count)=bb("max_cnt") {if !count.is_finite()||count<0.{return Err("tile summon max_cnt invalid".into())}selector.max=count as usize;}}
    let motion = match a.opt_i64("_motionMode") {
        0 => "WALK",
        1 => "FLY",
        _ => return Err("tile summon motion enum unsupported".into()),
    };
    let raw = json!({"$type":"Torappu.Battle.Action.Nodes+SummonEnemyWithRuntimeRoute","_source":"SOURCE","_target":"SOURCE","_enemyKey":a.opt_str("_enemyKey"),"_motionMode":motion,"_unharmful":a.opt_i64("_unharmful")!=0,"_alwaysCountAsKilled":a.opt_i64("_alwaysCountAsKilled")!=0,"_waitTime":a.opt_f64("_waitTime"),"_spawnOffset":a.opt_f64("_offset"),"_noEndPosition":a.opt_i64("_noEndPosition")!=0,"_buffs":[],"_addBuffsSource":"SOURCE"});
    let crate::nodes::Op::RuntimeSummon(spec) =
        crate::nodes::compile_runtime_summon(&raw, bb, strings)?
    else {
        unreachable!()
    };
    let mut spec=(*spec).clone();
    spec.buffs=a.buffs.get("_buffsToEnemy").into_iter().flatten().map(|b|crate::enemy_casting_buff::bind_literal(b,bb,true,true)?.map(|c|crate::nodes::ChildBuff(Arc::new(c))).ok_or("tile summon buff missing".into())).collect::<Result<Vec<_>,String>>()?;
    let spec=Arc::new(spec);
    Ok(crate::nodes::Op::CastingComplex(Box::new(Plan::Summon {
        end_at_owner:true,
        source: Role::Source,
        selector: None,
        inline: Some(Arc::new(selector)),
        specs: vec![spec],
        count: if a.opt_i64("_summonToAllTile") != 0 {
            u32::MAX
        } else {
            1
        },
        nearest_passable: false,
        ignore_missing_end: false,
        // SummonEnemyToTileAbility._DoSummonEnemy passes literal
        // managedByScheduler=false to SpawnSummonedEnemyWithRuntimeRoute.
        // These tile occupants must not keep the current wave alive.
        managed: false,
    })))
}
