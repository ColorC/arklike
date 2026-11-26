//! [STUB BslimeTalent_1] Literal projectile talent events. BuffData owns the
//! event/lifetime; the emitted projectile retains the ability's own payload.
use crate::{
    component::{CKind, TargetFilter},
    data::DamageType,
    fp::Fp,
    nodes::{Ev, Graph, Op},
};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

fn assets() -> &'static Value {
    static A: OnceLock<Value> = OnceLock::new();
    A.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_projectile_talents.json")).unwrap()
    })
}
/// Authored recipient mode definitions, used by the ordinary Character mode host.
pub(crate) fn device(key: &str) -> Option<&'static Value> {
    assets()["devices"].get(key)
}

fn projectile_buff(
    b: &crate::prefab::PrefabBuff,
    bb: &dyn Fn(&str) -> Option<f64>,
    known: bool,
) -> Result<Option<crate::component::CBuff>, String> {
    if b.template != "tower_t_3[be_enemy_instant]" {
        return crate::enemy_casting_buff::bind_literal(b, bb, true, known);
    }
    // [STUB tower_t_3[be_enemy_instant]] Handbook: instantly take control of
    // a gramophone. Keep the authored tag, SP, marks and mode; the named
    // transition's literal gameplay effect is the ordinary SwitchSide node.
    let mut body = template_info(&b.template)
        .and_then(|t| t.body.clone())
        .ok_or("capture template missing")?;
    fn translate(v: &mut Value) {
        if class(v) == "TriggerAbility" {
            *v = json!({"$type":"Torappu.Battle.Action.Nodes+SwitchSide","_targetType":"BUFF_OWNER","_sideType":"ENEMY","_alwaysShowEnemyHp":false,"_markEnemyKilled":false});
            return;
        }
        match v {
            Value::Object(m) => {
                for value in m.values_mut() {
                    translate(value);
                }
            }
            Value::Array(a) => {
                for value in a {
                    translate(value);
                }
            }
            _ => {}
        }
    }
    translate(&mut body);
    let mut plain = b.clone();
    plain.template = "empty".into();
    // Bind the attributes/stack rules before installing the literal event graph.
    // Restore the original immediate lifetime on the resulting ordinary Buff.
    if plain.life_type == 0 {
        plain.life_type = 2;
    }
    let mut bound = crate::enemy_casting_buff::bind_literal(&plain, bb, true, known)?
        .ok_or("capture buff missing")?;
    if b.life_type == 0 {
        bound.life = Some(Fp::ZERO);
        bound.limited_zero = false;
    }
    bound.graph = Some(Arc::new(crate::nodes::compile(
        &b.template,
        &body,
        bb,
        &|k| crate::component::ability_bb_str(k),
    )?));
    Ok(Some(bound))
}
pub(crate) fn template_info(key: &str) -> Option<&'static crate::prefab::TemplateInfo> {
    static T: OnceLock<BTreeMap<String, crate::prefab::TemplateInfo>> = OnceLock::new();
    T.get_or_init(|| {
        assets()["templates"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| {
                let mut kinds = vec![];
                crate::prefab::node_kinds(v, &mut kinds);
                (
                    k.clone(),
                    crate::prefab::TemplateInfo {
                        kinds,
                        body: Some(v.clone()),
                        on_event_priority: v.get("onEventPriority").cloned(),
                    },
                )
            })
            .collect()
    })
    .get(key)
}
fn class(v: &Value) -> &str {
    v["$type"]
        .as_str()
        .unwrap_or("")
        .split('+')
        .next_back()
        .unwrap_or("")
        .split(',')
        .next()
        .unwrap_or("")
}
fn yes(v: &Value) -> bool {
    v == true || v == 1
}
fn value(bb: &dyn Fn(&str) -> Option<f64>, key: &str) -> Result<Fp, String> {
    bb(key)
        .filter(|v| v.is_finite())
        .map(Fp::from_data)
        .ok_or_else(|| format!("BslimeTalent_1 missing {key}"))
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Node(Op),
    Damage {
        dtype: DamageType,
        scale: Fp,
        cached: bool,
    },
    Element {
        element: u8,
        ratio: Fp,
        cached: bool,
    },
    TileSide(bool),
    /// [STUB enemy_krgrg_boom] Handbook cold/freeze uses the ordinary status host.
    Cold {
        life: Fp,
        freeze: Fp,
    },
}
#[derive(Clone, Debug, PartialEq)]
pub struct Emission {
    pub path: String,
    pub key: String,
    /// None for a contact field whose enclosing Node supplies its position.
    /// Literal EmitProjectile nodes retain their own snapshot roles.
    pub node_roles: Option<NodeRoles>,
    pub actions: Vec<Action>,
    pub reached: Vec<Op>,
    pub filter: Option<TargetFilter>,
    /// None with a HitBehaviour means every matching unit in the map.
    pub radius: Option<Fp>,
    pub profession: i64,
    pub tile: bool,
    pub lifetime: Fp,
    pub persistent: bool,
    /// A reach-only burst with no movement reaches when its lifetime ends:
    /// Projectile.OnTick adds dt to currentTime and, once
    /// currentTime >= m_lifeTime, StopMe -> OnProjectileStop runs
    /// DealProjectileReached when `_alwaysReachInTheEnd` (needLifeTime
    /// = `_lifeTimeType` 1). Device: 06-08 trace 20261118-232745, every
    /// projectile_snslime (`_lifeTime` 1) hits 31 frames after it is born.
    pub reach_at_end: bool,
    pub interval: Fp,
    pub detach_leave: bool,
    pub detach_stop: bool,
    pub ignore_hit: bool,
    pub ignore_reach: bool,
    pub ignore_tile: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeRoles {
    pub source: crate::nodes::Role,
    /// EmitProjectileOnSourceRootTile has an intrinsic source-tile target.
    pub target: Option<crate::nodes::Role>,
    /// Default Init916cb0 uses Ability.owner; Init915f60 uses node source.
    pub use_source_as_projectile_source: bool,
}
impl NodeRoles {
    pub(crate) fn projectile_source(self, ability_owner: crate::world::Uid, node_source: crate::world::Uid) -> crate::world::Uid {
        if self.use_source_as_projectile_source {node_source} else {ability_owner}
    }
}

fn actions(
    raw: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Vec<Action>, String> {
    raw.as_array()
        .ok_or("BslimeTalent_1 action list missing")?
        .iter()
        .filter(|v| !crate::component::is_inert_node(class(v)))
        .map(|v| {
            Ok(match class(v) {
                "AdvancedApplyDamage" => {
                    // Handbook explosion attack multipliers; cache is the emission snapshot.
                    for key in [
                        "_baseOnHostAtk",
                        "_emitSourceOnCalculateDamage",
                        "_ignoreForSp",
                        "_assignRealDamageToBB",
                        "_assignFinalDamageToBB",
                        "_skipModifierEvent",
                        "_noSource",
                        "_onlyUseSourceOnCalculateDamage",
                        "_getCachedAtkFromBlackboard",
                        "_useSourceWhenUseCachedAtk",
                        "_setSharedFlag",
                    ] {
                        if yes(&v[key]) {
                            return Err(format!("BslimeTalent_1 damage {key}"));
                        }
                    }
                    if v["_sourceType"] != "SOURCE"
                        || v["_targetType"] != "TARGET"
                        || v["_applyWay"] != "NONE"
                        || v["_ignoreMissFlag"] != "NONE"
                        || v["_ignoreCancelReasonMask"] != "NONE"
                    {
                        return Err("BslimeTalent_1 damage roles/options".into());
                    }
                    let dtype = match v["_damageType"].as_str() {
                        Some("PHYSICAL") => DamageType::Physical,
                        Some("MAGICAL") => DamageType::Magical,
                        Some("PURE") => DamageType::True,
                        _ => return Err("BslimeTalent_1 damage type".into()),
                    };
                    let key = v["_atkScaleVar"].as_str().unwrap_or("");
                    let scale = bb(key)
                        .or_else(|| v["_defaultAtkScale"].as_f64())
                        .ok_or("BslimeTalent_1 attack scale")?;
                    Action::Damage {
                        dtype,
                        scale: Fp::from_data(scale),
                        cached: yes(&v["_forceUseProjectileCachedAtk"]),
                    }
                }
                "ApplyElementDamage" => {
                    let element = match v["_elementDamageType"].as_str() {
                        Some("SANITY") => 1,
                        Some("WATER" | "EROSION") => 2,
                        Some("FIRE" | "BURN") => 3,
                        Some("DARK" | "APOPTOSIS") => 4,
                        Some("NEUROTIC") => 5,
                        _ => return Err("BslimeTalent_1 element type".into()),
                    };
                    if yes(&v["_isFixedEpDamage"])
                        || yes(&v["_baseOnHostAtk"])
                        || yes(&v["_baseOnEnemyHostAtk"])
                        || v["_sourceType"] != "SOURCE"
                        || v["_targetType"] != "TARGET"
                    {
                        return Err("BslimeTalent_1 element options".into());
                    }
                    Action::Element {
                        element,
                        ratio: value(bb, v["_epDamageScale"].as_str().ok_or("element scale key")?)?,
                        cached: yes(&v["_forceUseProjectileCachedAtk"]),
                    }
                }
                "Act27sideModifyTileCachedSideType"
                    if !yes(&v["_useRangeId"]) && yes(&v["_useTileInSnapShot"]) =>
                {
                    Action::TileSide(match v["_sideType"].as_str() {
                        Some("ENEMY") => true,
                        Some("ALLY") => false,
                        _ => return Err("projectile tile side".into()),
                    })
                }
                _ => Action::Node(crate::nodes::compile_op(v, bb, strings)?),
            })
        })
        .collect()
}

fn emission(
    path: &str,
    key: &str,
    raw_actions: &Value,
    emit: &Value,
    ignored: &[Value],
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Emission, String> {
    if yes(&emit["_useSnapshotAbilityWhenFromBuff"]) || yes(&emit["_useAbilityFromOther"]) {
        return Err("talent projectile alternate ability producer Host missing".into());
    }
    if yes(&emit["_cacheAtkToActions"]) {
        return Err("talent projectile registered-action cache override Host missing".into());
    }
    let comps = assets()["projectiles"][key]
        .as_array()
        .ok_or_else(|| format!("projectile {key} source unavailable"))?;
    let projectile = comps
        .iter()
        .find(|c| c["class"] == "SimpleProjectile")
        .ok_or("projectile SimpleProjectile source missing")?;
    let f = &projectile["fields"];
    let hit = comps.iter().find(|c| c["class"] == "HitBehaviour");
    let tile = comps
        .iter()
        .any(|c| c["class"] == "TileSelectorHitBehaviour");
    let filter = if let Some(hit) = hit {
        let o = &hit["fields"]["_targetOptions"];
        let n = |k: &str| o[k].as_i64().unwrap_or(0);
        for k in [
            "ignoreMotionMode",
            "ignoreTargetSide",
            "excludeSomeAbnormalFlags",
            "containSomeAbnormalFlags",
            "checkUnitType",
            "onlyIgnoreSomeOfTargetFreeCase",
        ] {
            if n(k) != 0 {
                return Err(format!("projectile option {k}"));
            }
        }
        if !matches!(n("targetSide"), 1..=3) {
            return Err("projectile target side".into());
        }
        Some(TargetFilter {
            same_side: n("targetSide") == 1,
            side_any: n("targetSide") == 3,
            motion: n("targetMotion"),
            category: n("targetCategory"),
            tf: n("enableAdvancedOptions") != 0 && n("ignoreTargetFree") == 0,
            atf: n("enableAdvancedOptions") != 0 && n("ignoreAllyTargetFree") == 0,
         selective: None, })
    } else {
        None
    };
    let persistent = hit.is_some_and(|h| !yes(&h["fields"]["_onlyCheckHitWhenReachTarget"]));
    let lifetime = if yes(&f["_getLifeTimeFromBB"]) {
        value(bb, "projectile_life_time")?
    } else {
        Fp::from_data(
            f["_lifeTime"]
                .as_f64()
                .ok_or("projectile lifetime missing")?,
        )
    };
    let radius = bb("projectile_range").map(Fp::from_data).or_else(|| {
        crate::prefab::get()
            .projectiles
            .get(key)
            .and_then(|p| p.radius)
            .map(Fp::from_data)
    });
    if hit.is_some_and(|h| !h["fields"]["_rangeToLoad"].is_null()) && radius.is_none() {
        return Err(format!("projectile {key} range radius missing"));
    }
    let is_reach = emit["_ev"] == "ON_REACHED_TARGET";
    let overwrite = yes(&emit["_overwriteActions"]);
    let own = if overwrite && !is_reach {
        json!([])
    } else {
        raw_actions.clone()
    };
    let mut action = actions(&own, bb, strings)?;
    if !is_reach {
        if let Some(extra) = emit["_actions"].as_array() {
            action.extend(actions(&Value::Array(extra.clone()), bb, strings)?);
        }
    }
    let reached = if is_reach {
        crate::nodes::compile_list(&emit["_actions"], bb, strings)?
    } else {
        vec![]
    };
    Ok(Emission {
        path: path.into(),
        key: key.into(),
        node_roles: Some(NodeRoles {
            source: crate::nodes::role(&emit["_sourceType"], "talent projectile source")?,
            target: if class(emit) == "EmitProjectileOnSourceRootTile" {
                None
            } else {
                Some(crate::nodes::role(&emit["_targetType"], "talent projectile target")?)
            },
            use_source_as_projectile_source: if class(emit) == "EmitProjectileOnSourceRootTile" {
                false // Execute1172ac0 always calls ordinary CreateProjectile.
            } else {
                emit["_useSourceAsProjectileSource"].as_bool()
                    .ok_or("talent projectile source selection flag missing")?
            },
        }),
        actions: action,
        reached,
        filter,
        radius,
        profession: hit
            .and_then(|h| h["fields"]["_targetOptions"]["professionMask"].as_i64())
            .unwrap_or(0),
        tile,
        lifetime,
        persistent,
        reach_at_end: !persistent
            && f["_lifeTimeType"] == 1
            && yes(&f["_alwaysReachInTheEnd"])
            && !comps.iter().any(|c| {
                c["class"].as_str().is_some_and(|s| s.ends_with("Movement") || s == "AttachToTarget")
            }),
        interval: Fp::from_data(f["_keepAlreadyHitTime"].as_f64().unwrap_or(-1.)).max(Fp::ZERO),
        detach_leave: yes(&f["_actionController"]["_detachBuffsWhenTargetLeave"]),
        detach_stop: yes(&f["_actionController"]["_detachAllBuffsWhenStopped"]),
        ignore_hit: ignored.contains(&json!(0)),
        ignore_reach: ignored.contains(&json!(1)),
        ignore_tile: ignored.contains(&json!(2)),
    })
}

/// The owning ability supplies GetProjectileActions at every nesting depth.
/// IfElse changes control flow, never the Buff's ability or its payload source.
fn compile_owner_node(
    node: &Value,
    emit: &mut dyn FnMut(&Value) -> Result<Op, String>,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Op, String> {
    match class(node) {
        "EmitProjectile" | "EmitProjectileOnSourceRootTile" => emit(node),
        "IfElse" => {
            let cond = node
                .get("_conditionNode")
                .filter(|v| !v.is_null())
                .ok_or("IfElse without _conditionNode")?;
            let cond = Box::new(compile_owner_node(cond, emit, bb, strings)?);
            let mut branch = |key: &str| -> Result<Vec<Op>, String> {
                let Some(list) = node[key].as_array() else {
                    if node[key].is_null() {
                        return Ok(vec![]);
                    }
                    return Err(format!("IfElse {key} action list missing"));
                };
                list.iter()
                    .filter(|v| !crate::component::is_inert_node(class(v)))
                    .map(|v| compile_owner_node(v, emit, bb, strings))
                    .collect()
            };
            Ok(Op::IfElse {
                cond,
                then: branch("_succeedNodes")?,
                els: branch("_failNodes")?,
            })
        }
        _ => crate::nodes::compile_op(node, bb, strings),
    }
}

pub(crate) fn compile(
    p: &crate::prefab::EnemyPrefab,
    a: &crate::prefab::Comp,
    bb: &dyn Fn(&str) -> Option<f64>,
    known: bool,
) -> Result<CKind, String> {
    let owner = a.path.split('/').next().ok_or("projectile owner")?;
    let f = &assets()["enemies"][owner][&a.path];
    if f.is_null() {
        return Err("BslimeTalent_1 original fields missing".into());
    }
    if !f["_selector"].is_null()
        || yes(&f["_ignoreIfOwnerDead"])
        || yes(&f["_forceAsDmgOrHealAbility"])
    {
        return Err("BslimeTalent_1 selector/owner lifetime options unsupported".into());
    }
    let raw_actions: Value = serde_json::from_str(
        f["_projectileActions"]["SerializedState"]
            .as_str()
            .unwrap_or("[]"),
    )
    .map_err(|e| e.to_string())?;
    let raw_actions = if raw_actions.is_null() {
        json!([])
    } else {
        raw_actions
    };
    let ignored = f["_ignoredProjectileEvents"]
        .as_array()
        .ok_or("projectile event exclusions missing")?;
    if ignored.iter().any(|v| !matches!(v.as_i64(), Some(0..=2))) {
        return Err("unknown ignored projectile event".into());
    }
    let strings = |k: &str| crate::component::ability_bb_str(k);
    let mut buffs = vec![];
    let mut statuses = vec![];
    for b in a.buffs.get("_projectileBuffs").into_iter().flatten() {
        if b.template == "enemy_krgrg_boom" {
            // [STUB enemy_krgrg_boom] Text: apply cold to nearby units;
            // cold and freeze are the authored duration keys, no enemy ID dispatch.
            let freeze = value(bb, "freeze")?;
            statuses.push(Action::Cold {
                life: bb("cold").map(Fp::from_data).unwrap_or(freeze),
                freeze,
            });
        } else {
            buffs.extend(projectile_buff(b, bb, known)?);
        }
    }
    let mut owner_buffs = vec![];
    let mut example = None;
    for b in a.buffs.get("_buffs").into_iter().flatten() {
        let body = template_info(&b.template)
            .and_then(|v| v.body.as_ref())
            .ok_or_else(|| format!("projectile template {} missing", b.template))?;
        let own_bb = |k: &str| {
            b.bb.iter()
                .find(|x| x.0.eq_ignore_ascii_case(k))
                .map(|x| x.1)
                .or_else(|| bb(k))
        };
        let own_str = |k: &str| {
            b.bb.iter()
                .find(|x| x.0.eq_ignore_ascii_case(k))
                .and_then(|x| x.2.clone())
                .or_else(|| strings(k))
        };
        let mut graph = Graph::default();
        for (event, list) in body["eventToActions"]
            .as_object()
            .ok_or("projectile template events")?
        {
            let ev = match event.as_str() {
                "ON_BUFF_START" => Ev::BuffStart,
                "ON_OWNER_KILLED" => Ev::OwnerKilled,
                "ON_BUFF_FINISH" => Ev::BuffFinish,
                _ => return Err(format!("projectile event {event}")),
            };
            let mut ops = vec![];
            let mut compile_emit = |node: &Value| -> Result<Op, String> {
                let key = own_str("projectile")
                    .or_else(|| {
                        node["_projectileKey"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned)
                    })
                    .ok_or("projectile key missing")?;
                let mut emit = emission(
                    &a.path,
                    &key,
                    &raw_actions,
                    node,
                    ignored,
                    &own_bb,
                    &own_str,
                )?;
                // [STUB HitBehaviour] "死亡时对周围所有单位造成法术伤害、施加寒冷":
                // the handbook's all-unit footprint includes the source's own side.
                if crate::enemy_attack_spatial_timing_payload_hosts::assets()["projectiles"][&key]
                    ["text_all_sides"]
                    == true
                {
                    if let Some(filter) = &mut emit.filter {
                        filter.side_any = true;
                        filter.motion = 3;
                    }
                }
                // [STUB tower_t_3[be_enemy_instant]] "directly take control"
                // includes neutral/allied gramophones; their category,
                // profession and authored tower tag still select recipients.
                if a.buffs
                    .get("_projectileBuffs")
                    .into_iter()
                    .flatten()
                    .any(|b| b.template == "tower_t_3[be_enemy_instant]")
                {
                    if let Some(filter) = &mut emit.filter {
                        filter.side_any = true;
                    }
                }
                if !statuses.is_empty() {
                    emit.actions.push(Action::Node(Op::AlwaysNext));
                }
                emit.actions.extend(statuses.clone());
                let emit = Arc::new(emit);
                example = Some(emit.clone());
                Ok(Op::EnemyProjectileTalent(emit))
            };
            for node in list.as_array().ok_or("projectile event list")? {
                if !crate::component::is_inert_node(class(node)) {
                    ops.push(compile_owner_node(
                        node,
                        &mut compile_emit,
                        &own_bb,
                        &own_str,
                    )?);
                }
            }
            graph.events.push((ev, ops));
        }
        let mut data = b.clone();
        data.template = "empty".into();
        let mut bound = crate::enemy_casting_buff::bind_literal(&data, bb, true, known)?
            .ok_or("projectile event buff empty")?;
        bound.graph = Some(Arc::new(graph));
        owner_buffs.push(bound);
    }
    let Some(e) = example else {
        // [STUB BslimeTalent_1] Explicitly empty projectile payloads still
        // attach their authored owner Buffs, including a visual marker key.
        if buffs.is_empty()
            && statuses.is_empty()
            && raw_actions.as_array().is_some_and(|a| a.is_empty())
            && !owner_buffs.is_empty()
        {
            return Ok(CKind::Passive { buffs: owner_buffs });
        }
        return Err("BslimeTalent_1 has no projectile event".into());
    };
    if buffs.is_empty() && e.actions.is_empty() && e.reached.is_empty() {
        return Err("BslimeTalent_1 without a gameplay payload".into());
    }
    let damage = e.actions.iter().find_map(|a| {
        if let Action::Damage { dtype, scale, .. } = a {
            Some((*dtype, *scale))
        } else {
            None
        }
    });
    let element = e.actions.iter().find_map(|a| {
        if let Action::Element { element, ratio, .. } = a {
            Some((*element, *ratio))
        } else {
            None
        }
    });
    let _ = p;
    Ok(CKind::DeathBurst {
        buffs,
        owner_buffs,
        damage,
        element,
        radius: e.radius.unwrap_or(Fp::ZERO),
        filter: e.filter.unwrap_or(TargetFilter {
            same_side: false,
            side_any: false,
            motion: 3,
            category: 1,
            tf: false,
            atf: false,
         selective: None, }),
        projectile: e.key.clone(),
        speed: None,
    })
}

#[cfg(all(test, feature = "repo-tests"))]
mod r1_tests {
    use super::*;
    #[test]
    fn r1_bslime_emission_retains_main_target_role_in_nested_node() {
        let body = template_info("enemy_dybgzd_projectile_on_killed").unwrap().body.as_ref().unwrap();
        let mut node = body["eventToActions"]["ON_OWNER_KILLED"][1]["_failNodes"][0].clone();
        node["_targetType"] = json!("MAIN_TARGET");
        assert!(emission("owner/ability", "projectile_enemy_dybgzd_boom_bright", &json!([]),
            &node, &[], &|_|None, &|_|None).is_err(),"MAIN_TARGET needs its real context producer");
        let plan = crate::nodes::with_cx(crate::nodes::Cx {main_target:true,..crate::nodes::Cx::BUFF},||
            emission("owner/ability", "projectile_enemy_dybgzd_boom_bright", &json!([]),
                &node, &[], &|_|None, &|_|None)).unwrap();
        assert_eq!(plan.node_roles, Some(NodeRoles { source: crate::nodes::Role::BuffOwner,
            target: Some(crate::nodes::Role::MainTarget), use_source_as_projectile_source:false }));
        let roles=plan.node_roles.unwrap();
        assert_eq!(roles.projectile_source(11,22),11,"ordinary Init916cb0 uses Ability.owner even with a distinct node source");
        assert_eq!(NodeRoles{use_source_as_projectile_source:true,..roles}.projectile_source(11,22),22,
            "CreateProjectileUseSourceAsProjectileSource64ff40 selects Init915f60");
    }
    #[test]
    fn r1_bslime_nested_emission_keeps_owner_actions_and_both_authored_projectile_keys() {
        let body = template_info("enemy_dybgzd_projectile_on_killed")
            .unwrap()
            .body
            .as_ref()
            .unwrap();
        let branch = &body["eventToActions"]["ON_OWNER_KILLED"][1];
        let mut keys = vec![];
        let mut emit = |v: &Value| {
            keys.push(v["_projectileKey"].as_str().unwrap().to_owned());
            Ok(Op::AlwaysNext)
        };
        let op = compile_owner_node(branch, &mut emit, &|_| None, &|_| None).unwrap();
        assert!(matches!(op, Op::IfElse { .. }));
        assert_eq!(
            keys,
            vec![
                "projectile_enemy_dybgzd_boom_dark",
                "projectile_enemy_dybgzd_boom_bright"
            ]
        );
        for key in keys {
            assert!(
                assets()["projectiles"][key].is_array(),
                "inline _projectileKey must be extracted"
            );
        }
    }
    #[test]
    fn r1_bslime_all_dybgzd_component_paths_compile_and_aura_resolves_post_switch_ability() {
        let snapshot =
            crate::c13_tests::level_snap("Obt/Roguelike/RO5/level_rogue5_b-4", "rogue_5");
        let level =
            crate::data::Level::load(crate::c10e_tests::data().unwrap(), &snapshot).unwrap();
        let t = level
            .enemies
            .iter()
            .find(|t| t.prefab == "enemy_2122_dybgzd")
            .unwrap();
        let wanted = assets()["enemies"][&t.prefab].as_object().unwrap();
        for mode in [3, 4] {
            assert!(t.comp.abilities.iter().any(|a|a.alias=="KillSelf" && a.mode==Some(mode)
                && a.class=="ActiveBuffAbility" && matches!(a.kind,CKind::CastingComponent{..})),
                "source SwitchMode {mode} must name an actual compiled ability: {:?}",t.comp.refused);
        }
        for path in wanted.keys() {
            assert!(
                t.comp
                    .abilities
                    .iter()
                    .any(|a| a.path == *path && matches!(a.kind, CKind::DeathBurst { .. })),
                "{path}: {:?}",
                t.comp.refused
            );
        }
        assert!(
            !t.comp
                .refused
                .iter()
                .any(|s| s.contains("BoomAura[YinYang]")),
            "{:?}",
            t.comp.refused
        );
    }
}
