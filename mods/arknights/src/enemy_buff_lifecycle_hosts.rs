//! [STUB PassiveBuffAbility] Authored lifecycle actions use ordinary Buff
//! instances, their live blackboards and the existing damage/cast paths.
use crate::{
    attributes::{Attr, FormulaItem},
    fp::Fp,
    nodes::{BbRef, Op, Role},
    prefab::TemplateInfo,
};
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};

pub const NODE_KINDS: &[&str] = &[
    "Evade",
    "AttributeModifierWithBB",
    "CheckCanUseAtkOrCbt",
    "CheckEnemyIsStayStill",
    "CheckEnemyRouteCheckpoint",
    "CheckEnemyWhetherReachedSomeCheckPoint",
    "CheckTileInRange",
    "FetchHpToBlackboard",
    "AssignGiantBossColRangeToBB",
    "SetDisappear",
    "AssignModifierValueIntoBlackboard",
    "ClearAllBuffs",
    "DywqgsCheckChessSiege",
    "DywqgsSpawnTokenOnExceptCharacterSurroundedTiles",
    "SummonEnemiesOnTileSurroundedByTrapsWithRuntimeNearestEndPointRoute",
];

pub(crate) fn template_info(key: &str) -> Option<&'static TemplateInfo> {
    static T: OnceLock<BTreeMap<String, TemplateInfo>> = OnceLock::new();
    T.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_buff_lifecycle_hosts.json"))
            .expect("lifecycle templates")
    })
    .get(key)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    Evade {
        mask: crate::template::DamageMask,
        prob: BbRef,
    },
    Attribute {
        at: Role,
        attr: Attr,
        formula: FormulaItem,
        value: BbRef,
    },
    CanAttack {
        at: Role,
    },
    Stationary {
        at: Role,
    },
    RouteMove {
        at: Role,
    },
    Reached {
        at: Role,
        back: bool,
        index: BbRef,
    },
    Hole {
        at: Role,
        radius: Fp,
        keys: Vec<String>,
    },
    ModifierValue {
        out: u8,
        filter_cancelled: bool,
    },
    Disappear {
        at: Role,
        hidden: bool,
    },
    Clear {
        at: Role,
        durable: bool,
        retained: Vec<Option<String>>,
    },
    SaveHp {
        at: Role,
        key: String,
        always: bool,
    },
    FetchHp {
        at: Role,
        key: String,
        value: String,
        ratio: bool,
    },
    BossColumns {
        at: Role,
        min: u8,
        max: u8,
    },
    Siege {
        at: Role,
        buffs: Vec<crate::nodes::ChildBuff>,
    },
    ChessSpawn {
        at: Role,
        key: String,
        range: String,
        count: usize,
        random: bool,
    },
    Between {
        at: Role,
        trap: String,
        enemy: String,
        count: usize,
        motion: i64,
        offset: Fp,
        unharmful: bool,
        wait: Fp,
    },
}

pub(crate) fn compile(
    class: &str,
    a: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Option<Result<Op, String>> {
    if !NODE_KINDS.contains(&class) && !(class == "SaveHpToDynamicVar" && a["_saveType"] == "HP") {
        return None;
    }
    Some((|| {
        let role = |key: &str| crate::nodes::role(&a[key], class);
        let slot = |key: &str| {
            crate::nodes::rt_index(a[key].as_str().ok_or("lifecycle output key missing")?)
                .ok_or_else(|| "lifecycle output slot missing".to_string())
        };
        let plan = match class {
            "DywqgsCheckChessSiege" => {
                let mut buffs = vec![];
                for raw in std::iter::once(&a["_flagBuff"])
                    .chain(a["_buffs"].as_array().into_iter().flatten())
                {
                    let data = crate::nodes::prefab_buff_of_template_json(raw)?;
                    let cb = crate::enemy_casting_buff::bind_literal(&data, bb, false, true)?
                        .ok_or("siege payload missing")?;
                    buffs.push(crate::nodes::ChildBuff(std::sync::Arc::new(cb)));
                }
                Plan::Siege {
                    at: role("_source")?,
                    buffs,
                }
            }
            "DywqgsSpawnTokenOnExceptCharacterSurroundedTiles" => {
                if a["_force"] == true {
                    return Err("forced chess placement unsupported".into());
                }
                Plan::ChessSpawn {
                    at: role("_sourceType")?,
                    key: a["_tokenToSpawn"]["inst"]["characterKey"]
                        .as_str()
                        .ok_or("chess token missing")?
                        .into(),
                    range: a["_rangeId"].as_str().ok_or("chess range missing")?.into(),
                    count: a["_spawnCnt"].as_u64().ok_or("chess count missing")? as usize,
                    random: a["_spawnOnRandomTiles"] == true,
                }
            }
            "SummonEnemiesOnTileSurroundedByTrapsWithRuntimeNearestEndPointRoute" => {
                if a["_alwaysCountAsKilled"] == true || a["_managedByScheduler"] == true {
                    return Err("chess summon scheduler branch unsupported".into());
                }
                let enemy = a["_enemyKey"]
                    .as_str()
                    .ok_or("summon key missing")?
                    .to_owned();
                crate::nodes::record_summon_key(enemy.clone());
                Plan::Between {
                    at: role("_source")?,
                    trap: a["_trapKey"]
                        .as_str()
                        .ok_or("surrounding trap key missing")?
                        .into(),
                    enemy,
                    count: a["_summonCount"].as_u64().ok_or("summon count missing")? as usize,
                    motion: match a["_motionMode"].as_str() {
                        Some("FLY") => 1,
                        Some("WALK") => 0,
                        _ => return Err("summon motion missing".into()),
                    },
                    offset: Fp::from_data(
                        a["_randomOffsetBound"]
                            .as_f64()
                            .ok_or("summon offset missing")?,
                    ),
                    unharmful: a["_unharmful"] == true,
                    wait: Fp::from_data(a["_waitTime"].as_f64().ok_or("summon wait missing")?),
                }
            }
            "AssignModifierValueIntoBlackboard" => {
                if !crate::nodes::current_cx().modifier {
                    return Err("modifier value requires packet context".into());
                }
                Plan::ModifierValue {
                    out: slot("_blackboardKey")?,
                    filter_cancelled: a["_filterModifierCancelled"] == true,
                }
            }
            "SetDisappear" => Plan::Disappear {
                at: role("_targetType")?,
                hidden: a["_isDisappear"]
                    .as_bool()
                    .ok_or("disappear flag missing")?,
            },
            "ClearAllBuffs" => Plan::Clear {
                at: role("_targetType")?,
                durable: a["_alsoRemoveDurableBuff"]
                    .as_bool()
                    .ok_or("clear durable flag missing")?,
                retained: match a.get("_retainedBuffsWhenClear") {
                    Some(Value::Null) => Vec::new(),
                    Some(Value::Array(_)) => serde_json::from_value(a["_retainedBuffsWhenClear"].clone())
                        .map_err(|_|"ClearAllBuffs retained list contains a non-string value")?,
                    _ => return Err("ClearAllBuffs serialized retained list missing/invalid".into()),
                },
            },
            "SaveHpToDynamicVar" => Plan::SaveHp {
                at: role("_targetType")?,
                key: a["_buffNameOfBlackboard"]
                    .as_str()
                    .ok_or("HP donor missing")?
                    .into(),
                always: a["_alwaysAssign"] == true,
            },
            "FetchHpToBlackboard" => {
                if a["_damageType"] != "PURE" || a["_skipModifierEvent"] == true {
                    return Err("HP fetch damage branch unsupported".into());
                }
                Plan::FetchHp {
                    at: role("_targetType")?,
                    key: a["_buffNameOfBlackboard"]
                        .as_str()
                        .ok_or("HP donor missing")?
                        .into(),
                    value: a["_blackboardStr"]
                        .as_str()
                        .ok_or("HP value key missing")?
                        .into(),
                    ratio: a["_isHpRatio"] == true,
                }
            }
            "AssignGiantBossColRangeToBB" => Plan::BossColumns {
                at: role("_sourceType")?,
                min: slot("_minColKey")?,
                max: slot("_maxColKey")?,
            },
            "Evade" => {
                if !crate::nodes::current_cx().active_modifier || a["_applyWayFilter"] != "ALL" {
                    return Err(
                        "Evade requires an active damage modifier and ALL apply ways".into(),
                    );
                }
                Plan::Evade {
                    mask: crate::template::DamageMask::parse(
                        true,
                        a["_damageMask"].as_str().unwrap_or(""),
                    )
                    .ok_or("Evade damage mask missing")?,
                    prob: crate::nodes::bbref_live("prob", bb),
                }
            }
            "AttributeModifierWithBB" => Plan::Attribute {
                at: role("_targetType")?,
                attr: Attr::from_bb_key(
                    &a["_attributeType"]
                        .as_str()
                        .ok_or("attribute missing")?
                        .to_ascii_lowercase(),
                )
                .ok_or("unsupported attribute")?,
                formula: match a["_formulaType"].as_str() {
                    Some("ADDITION") => FormulaItem::Addition,
                    Some("MULTIPLIER") => FormulaItem::Multiplier,
                    Some("FINAL_ADDITION") => FormulaItem::FinalAddition,
                    Some("FINAL_SCALER") => FormulaItem::FinalScaler,
                    _ => return Err("attribute formula missing".into()),
                },
                value: crate::nodes::bbref_live(
                    a["_valueKey"]
                        .as_str()
                        .ok_or("attribute value key missing")?,
                    bb,
                ),
            },
            "CheckCanUseAtkOrCbt" => Plan::CanAttack {
                at: role("_targetType")?,
            },
            "CheckEnemyIsStayStill" => Plan::Stationary {
                at: role("_target")?,
            },
            "CheckEnemyRouteCheckpoint" => {
                if a["_routeCheckpointMask"] != "MOVE" {
                    return Err("route checkpoint mask unsupported".into());
                }
                Plan::RouteMove {
                    at: role("_target")?,
                }
            }
            "CheckEnemyWhetherReachedSomeCheckPoint" => Plan::Reached {
                at: role("_targetType")?,
                back: a["_backToFront"] == true,
                index: a["_indexBbKey"]
                    .as_str()
                    .filter(|k| !k.is_empty())
                    .and_then(|k| bb(k))
                    .map(|v| BbRef::Lit(Some(v as f32)))
                    .unwrap_or(BbRef::Lit(a["_checkPointIndex"].as_f64().map(|v| v as f32))),
            },
            "CheckTileInRange" => {
                if a["_useCircle"] != true {
                    return Err("CheckTileInRange noncircular range not hosted".into());
                }
                Plan::Hole {
                    at: role("_sourceType")?,
                    radius: Fp::from_data(
                        bb("range_radius")
                            .or_else(|| a["_radius"].as_f64())
                            .ok_or("tile radius missing")?,
                    ),
                    keys: a["_tileKeys"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect(),
                }
            }
            _ => return Err(format!("lifecycle node {class} not yet hosted")),
        };
        Ok(Op::BuffLifecycle(Box::new(plan)))
    })())
}

impl Plan {
    pub(crate) fn buffs(&self) -> Vec<&crate::nodes::ChildBuff> {
        match self {
            Self::Siege { buffs, .. } => buffs.iter().collect(),
            _ => vec![],
        }
    }
}

/// [STUB CreateBuffUseAbilitySelector] A NeverTrigger attack can expose its
/// selector without ever casting. Retain that ordinary named ability slot;
/// the requesting graph supplies its own real child-Buff damage payload.
pub(crate) fn bind_selector_hosts(
    t: &crate::data::EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
    out: &mut crate::component::CompPlan,
) {
    fn names(op: &Op, v: &mut Vec<String>) {
        if let Op::BuffViaSelector { name, .. } = op {
            v.push(name.clone());
        }
        if let Op::IfElse { cond, then, els } = op {
            names(cond, v);
            for op in then.iter().chain(els) {
                names(op, v);
            }
        }
        for b in op.child_buffs() {
            if let Some(g) = &b.0.graph {
                for (_, ops) in &g.events {
                    for op in ops {
                        names(op, v);
                    }
                }
            }
        }
    }
    let mut requests = vec![];
    for a in &out.abilities {
        for b in a.kind.buffs().iter().chain(a.kind.passive_buffs()) {
            if let Some(g) = &b.graph {
                for (_, ops) in &g.events {
                    for op in ops {
                        let mut found = vec![];
                        names(op, &mut found);
                        for name in found {
                            requests.push((a.path.clone(), name));
                        }
                    }
                }
            }
        }
    }
    requests.sort();
    requests.dedup();
    for (caller, name) in requests {
        if out
            .abilities
            .iter()
            .any(|a| a.alias == name && a.selector.is_some())
        {
            continue;
        }
        let result = (|| {
            let a = p
                .comps
                .iter()
                .find(|a| {
                    a.kind == "ability"
                        && (a.alias.as_deref() == Some(&name)
                            || a.opts
                                .get("_metadata")
                                .is_some_and(|v| v["namedAsAlias"] == name)
                            || a.path.rsplit('/').next() == Some(&name))
                })
                .ok_or_else(|| format!("named selector {name} missing"))?;
            let board = crate::enemy_casting_buff::board(t, &a.path);
            let selector = crate::selector_runtime::compile_selector(p, a, &|k| {
                board
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(k))
                    .map(|(_, v)| *v)
            })?;
            let mode = p
                .comps
                .iter()
                .filter(|c| c.kind == "mode")
                .enumerate()
                .find(|(_, c)| a.path.starts_with(&format!("{}/", c.path)))
                .map(|(i, _)| i as u8);
            if let Some(old) = out
                .abilities
                .iter_mut()
                .find(|old| old.path == a.path && old.class == a.class)
            {
                old.selector = Some(std::sync::Arc::new(selector));
                old.alias = name.clone();
            } else {
                out.abilities.push(crate::component::CAbility {
                    skill_inactive: false,
                    toggle_group: None,
                    alias: name.clone(),
                    selector: Some(std::sync::Arc::new(selector)),
                    path: a.path.clone(),
                    class: a.class.clone(),
                    kind: crate::component::CKind::Dormant,
                    talent: false,
                    mode,
                });
            }
            let old = format!(
                "{}:PhysicsRange (outside an AuraAbility or a melee normal attack)",
                a.opts
                    .get("_selector")
                    .and_then(|v| v["$ref"].as_str())
                    .and_then(|v| v.split('#').next())
                    .unwrap_or("")
            );
            out.refused.retain(|r| r != &old);
            Ok::<_, String>(())
        })();
        if let Err(why) = result {
            out.refused.push(format!(
                "{caller}:PassiveBuffAbility (selector carrier {name}: {why})"
            ));
        }
    }
}
