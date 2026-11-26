//! [STUB CheckSpecificEnemyCount/UnitSummonApopsisEnemy] Literal summon
//! predicates and ordinary entity creation from authored template fields.
use crate::{
    fp::Fp,
    nodes::{BbRef, Cmp, Op, Role},
};
use serde_json::{json, Value};

pub const NODE_KINDS: &[&str] = &[
    "CheckSpecificEnemyCount",
    "UnitSummonApopsisEnemy",
    "EnemySkipWaitCheckPoint",
    "FaceToTarget",
    "RemoveTileBindingGlobalBuff",
    "CheckGlobalBuffExistByKey",
];
pub(crate) fn fixed_grid(id: &str) -> Option<&'static Vec<(i32, i32)>> {
    static DATA: std::sync::OnceLock<std::collections::BTreeMap<String, Vec<(i32, i32)>>> =
        std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_template_summon_action_ranges.json"))
        .expect("summon ranges")
    })
    .get(id)
}

pub(crate) fn removable_tile_prefab(v: &Value) -> bool {
    v["_globalBuffPrefabKey"]
        .as_str()
        .and_then(|key| crate::template::prefabs().globals.get(key))
        .is_some_and(|p| {
            p.classes
                .iter()
                .any(|c| c == "RemovableSharedRandomTileGlobalBuff")
        })
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// [STUB RemovableSharedRandomTileGlobalBuff] The authored selector picks
    /// one tile in range_id; its original Buff template supplies the effect.
    TileBinding {
        source: Role,
        at: Role,
        key: String,
        target_side: i64,
        add: bool,
        range: Option<String>,
        buff: Option<crate::nodes::ChildBuff>,
    },
    /// [STUB CheckGlobalBuffExistByKey] Query the actual installed global key.
    GlobalExists(String),
    /// [STUB ApplyElementDamage] Fixed DARK damage uses element_damage from
    /// the blackboard, without attributing the packet to an invented actor.
    FreeElement {
        at: Role,
        element: u8,
        value: BbRef,
        fallback: Fp,
    },
    Apopsis(std::sync::Arc<crate::nodes::RuntimeSummonSpec>),
    Devour,
    ReleaseDevour,
    Count {
        owner: Role,
        enemy: String,
        limit: BbRef,
        fallback: Fp,
        cmp: Cmp,
    },
    SkipWait {
        target: Role,
    },
    /// [STUB FaceToTarget] Serialized source/target positions and force flag
    /// drive the ordinary native facing host.
    Face {
        target: Role,
        source: Role,
        force: bool,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct Held {
    pub card: usize,
    pub direction: crate::snapshot::Direction,
}
#[derive(Default, Debug)]
pub(crate) struct State {
    pub held: std::collections::BTreeMap<u32, Held>,
    pub tiles: std::collections::BTreeMap<(String, u32), Vec<crate::data::Cell>>,
}

/// [STUB enemy_dyrnge_devour[holder]] The literal holder consumes the
/// first blocker, locks its real card, and holds it until this host finishes.
/// The original nested bodies remain available in the extracted field data.
pub(crate) fn bind_holder(
    b: &crate::prefab::PrefabBuff,
    bb: &dyn Fn(&str) -> Option<f64>,
    enemy: bool,
    known: bool,
) -> Option<Result<Option<crate::component::CBuff>, String>> {
    if b.template != "enemy_dyrnge_devour[holder]" {
        return None;
    }
    Some((|| {
        let mut base = b.clone();
        base.template = "empty".into();
        base.life_type = 2;
        let mut bound =
            crate::component::bind_buff(&base, bb, enemy, known)?.ok_or("devour holder missing")?;
        bound.life = Some(Fp::ZERO);
        bound.graph = Some(std::sync::Arc::new(crate::nodes::Graph {
            events: vec![(
                crate::nodes::Ev::BuffStart,
                vec![Op::TemplateSummon(Box::new(Node::Devour))],
            )],
            ..Default::default()
        }));
        Ok(Some(bound))
    })())
}

pub(crate) fn compile(
    class: &str,
    v: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Op, String> {
    Ok(match class {
        "CreateTileBindingGlobalBuff" | "RemoveTileBindingGlobalBuff" => {
            if v["_useSnapshotTile"] == true {
                return Err("tile binding snapshot branch unsupported".into());
            }
            if !removable_tile_prefab(v) {
                return Err(
                    "removable tile global prefab requires its authored effect Host".into(),
                );
            }
            let add = class == "CreateTileBindingGlobalBuff";
            let prefab = &crate::template::prefabs().globals
                [v["_globalBuffPrefabKey"].as_str().unwrap()];
            if prefab.parts.len() != 1 || !(1..=7).contains(&prefab.parts[0].target_side) {
                return Err("removable tile global target side missing/unsupported".into());
            }
            let target_side = prefab.parts[0].target_side;
            let buff = if add {
                let prefab = &crate::template::prefabs().globals
                    [v["_globalBuffPrefabKey"].as_str().unwrap()];
                if prefab.parts.len() != 1 || prefab.parts[0].buffs.len() != 1 {
                    return Err("removable tile global requires one authored buff part".into());
                }
                let b = &prefab.parts[0].buffs[0];
                if !b.mods.is_empty() || b.abnormal != 0 || b.life_type != 2 {
                    return Err("removable tile global non-template payload unsupported".into());
                }
                let data = crate::prefab::PrefabBuff {
                    key: b.buff_key.clone(),
                    template: b.template.clone(),
                    life_type: b.life_type,
                    life: b.life,
                    max_stack: b.max_stack,
                    max_valid_stack: -1,
                    override_type: b.override_type,
                    override_key: b.override_key.clone(),
                    disable_override: b.disable_override,
                    override_on_event_priority: Some(false),
                    ..Default::default()
                };
                Some(crate::nodes::ChildBuff(std::sync::Arc::new(
                    crate::enemy_passive_blackboard::bind_buff(&data, bb, true, true)?
                        .ok_or("removable tile global payload empty")?,
                )))
            } else {
                None
            };
            Op::TemplateSummon(Box::new(Node::TileBinding {
                source: crate::nodes::role(&v["_abilitySource"], "tile source")?,
                at: crate::nodes::role(&v["_selectorTarget"], "tile target")?,
                key: v["_globalBuffKey"]
                    .as_str()
                    .ok_or("tile key missing")?
                    .into(),
                target_side,
                add,
                range: strings("range_id"),
                buff,
            }))
        }
        "CheckGlobalBuffExistByKey" => Op::TemplateSummon(Box::new(Node::GlobalExists(
            v["_globalBuffKey"]
                .as_str()
                .ok_or("global buff key missing")?
                .into(),
        ))),
        "ApplyElementDamage" => {
            // PC91 ApplyElementDamage.Execute 10f7c20 / modifier factory
            // 10f76d0: _noSource does not restrict the elemental type. The
            // original DARK-only admission omitted other callers of this class.
            let element=match v["_elementDamageType"].as_str() {
                Some("SANITY")=>1,Some("WATER")=>2,Some("FIRE")=>3,Some("DARK")=>4,
                other=>return Err(format!("source-free elemental type {other:?} unsupported")),
            };
            if v["_isFixedEpDamage"] != true
                || v["_noSource"] != true
                || v["_isEnvElementDamage"] == true
            {
                return Err("source-free elemental branch unsupported".into());
            }
            if [
                "_baseOnHostAtk",
                "_baseOnEnemyHostAtk",
                "_forceUseProjectileCachedAtk",
                "_multiplyWithBuffValidStackCnt",
                "_loadElementTypeFromBb",
            ]
            .iter()
            .any(|k| v[*k] == true)
                || v["_fixedEpDamageScale"]
                    .as_str()
                    .is_some_and(|s| !s.is_empty())
            {
                return Err("source-free elemental alternate scaling unsupported".into());
            }
            Op::TemplateSummon(Box::new(Node::FreeElement {
                at: crate::nodes::role(&v["_targetType"], "element target")?,
                element,
                value: crate::nodes::bbref(
                    v["_fixedEpDamageKey"]
                        .as_str()
                        .ok_or("element key missing")?,
                    bb,
                ),
                fallback: Fp::from_data(
                    v["_fixedEpDamage"]
                        .as_f64()
                        .ok_or("element value missing")?,
                ),
            }))
        }
        "EnemySkipWaitCheckPoint" => Op::TemplateSummon(Box::new(Node::SkipWait {
            target: crate::nodes::role(&v["_targetType"], "skip wait target")?,
        })),
        "FaceToTarget" => Op::TemplateSummon(Box::new(Node::Face {
            target: crate::nodes::role(&v["_target"], "face target")?,
            source: crate::nodes::role(&v["_source"], "face source")?,
            force: v["_force"] == true,
        })),
        "CheckSpecificEnemyCount" => Op::TemplateSummon(Box::new(Node::Count {
            owner: crate::nodes::role(&v["_targetType"], "specific count owner")?,
            enemy: v["_enemyId"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("specific count enemy ID missing")?
                .into(),
            limit: crate::nodes::bbref(
                v["_limitAmountKey"]
                    .as_str()
                    .ok_or("specific count limit key missing")?,
                bb,
            ),
            fallback: Fp::from_data(
                v["_limitAmount"]
                    .as_f64()
                    .ok_or("specific count limit missing")?,
            ),
            cmp: match v["_condType"].as_str() {
                Some("LT") => Cmp::Lt,
                Some("LE") => Cmp::Le,
                Some("GT") => Cmp::Gt,
                Some("GE") => Cmp::Ge,
                Some("EQ") => Cmp::Eq,
                _ => return Err("specific count comparison unavailable".into()),
            },
        })),
        "UnitSummonApopsisEnemy" => {
            // Text: summon an apoptosis creation beside its host; it belongs
            // to this host and is removed by HostKillSummonedApopsisEnemy.
            // Native Execute chooses the first passable cardinal
            // neighbour, then creates its own route from the host tile.
            let raw = json!({"$type":"Torappu.Battle.Action.Nodes+SummonEnemyWithRuntimeRoute", "_source":v["_source"],"_target":v["_source"],"_enemyKey":v["_enemyKey"],"_motionMode":v["_motionMode"],"_unharmful":v["_unharmful"],"_alwaysCountAsKilled":v["_alwaysCountAsKilled"],"_waitTime":0.,"_spawnOffset":0.,"_noEndPosition":false,"_buffs":if v["_addBuffToEnemy"]==true{json!([v["_buffToEnemy"]])}else{json!([])},"_addBuffsSource":v["_source"]});
            let Op::RuntimeSummon(spec) = crate::nodes::compile_runtime_summon(&raw, bb, strings)?
            else {
                unreachable!()
            };
            Op::TemplateSummon(Box::new(Node::Apopsis(spec)))
        }
        _ => return Err(format!("template summon node {class} unsupported")),
    })
}
