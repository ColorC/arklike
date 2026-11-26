//! [STUB SpawnTokenOnTileAbility/SpawnTokenOnTargetTile/SelectorHitBehaviour]
//! Literal handbook effects with authored tile geometry, allegiance and timers.
use crate::{
    component::TargetFilter,
    fp::Fp,
    nodes::{ChildBuff, Role},
};
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};

pub(crate) fn assets() -> &'static Value {
    static D: OnceLock<Value> = OnceLock::new();
    D.get_or_init(|| {
        let mut assets: Value = serde_json::from_str(crate::rule_data_str!("enemy_tile_cast_deployment_assets.json"))
        .expect("tile deployment assets");
        let spatial: Value=serde_json::from_str(crate::rule_data_str!("enemy_tile_spatial_effects_assets.json")).expect("spatial assets");
        for key in ["ranges","tokens"] {assets[key].as_object_mut().unwrap().extend(spatial[key].as_object().unwrap().clone());}
        assets
    })
}
pub(crate) fn projectiles() -> &'static BTreeMap<String, Vec<Value>> {
    static D: OnceLock<BTreeMap<String, Vec<Value>>> = OnceLock::new();
    D.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_tile_cast_deployment_projectiles.json"))
        .expect("tile projectiles")
    })
}
fn n(v: &Value, k: &str) -> i64 {
    v[k].as_i64().unwrap_or_else(|| i64::from(v[k] == true))
}
fn f(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(0.)
}
#[derive(Clone, Debug)]
pub(crate) enum Area {
    Grid(Vec<(i32, i32)>),
    Circle(Fp),
    Box(Fp, Fp),
}
#[derive(Clone, Debug)]
pub(crate) struct Payload {
    pub extra: Option<std::sync::Arc<crate::projectile_stop_buffs::Plan>>,
    pub stop_hits: bool,
    pub life: Option<Fp>,
    pub first: Fp,
    pub interval: Option<Fp>,
    pub speed: Fp,
    pub filter: TargetFilter,
    pub area: Area,
    pub max: usize,
    pub stop_source: bool,
    pub once: bool,
    pub stop_after_max: bool,
    pub detach_leave: bool,
    pub detach_end: bool,
    pub lock_cost: bool,
}
pub(crate) fn payload(
    key: &str,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Option<Payload>, String> {
    let Some(cs) = projectiles().get(key) else {
        return Ok(None);
    };
    let get = |name: &str| cs.iter().find(|c| c["class"] == name).map(|c| &c["fields"]);
    let Some(simple) = get("SimpleProjectile").or_else(|| get("LassoProjectile")) else {
        return Err(format!("tile {key} missing projectile body"));
    };
    let life = if n(simple, "_getLifeTimeFromBB") != 0 {
        Some(Fp::from_data(
            bb("projectile_life_time").ok_or("tile projectile duration missing")?,
        ))
    } else if n(simple, "_lifeTimeType") == 2 {
        None
    } else {
        Some(Fp::from_data(f(simple, "_lifeTime")))
    };
    if life.is_some_and(|v| v <= Fp::ZERO) {
        return Err("tile projectile nonpositive lifetime".into());
    }
    let controller = &simple["_actionController"];
    for field in [
        "_dontAddBuffs",
        "_useSelfBlackboard",
        "_onlyAddBuffsToTraceTarget",
        "_excludeAttachments",
    ] {
        if n(controller, field) != 0 {
            return Err(format!("tile action controller {field} unsupported"));
        }
    }
    let extra=crate::projectile_stop_buffs::compile_controller(controller,bb,false)?;
    if get("LassoProjectile").is_some() {
        // Text: lock natural DP regeneration while this channel exists.
        return Ok(Some(Payload {
            extra,stop_hits:false,
            life,
            first: Fp::ZERO,
            interval: None,
            speed: Fp::ZERO,
            filter: TargetFilter {
                same_side: false,
                side_any: false,
                motion: 3,
                category: 1,
                tf: true,
                atf: true,
             selective: None, },
            area: Area::Grid(vec![]),
            max: 0,
            stop_source: true,
            once: true,
            stop_after_max: false,
            detach_leave: false,
            detach_end: false,
            lock_cost: true,
        }));
    }
    let selector = get("AdvancedSelector");
    let hit = get("SelectorHitBehaviour")
        .or_else(|| get("SelectorForceHitBehaviour"))
        .or_else(|| get("AuraHitBehaviour"))
        .or_else(|| get("HitBehaviour"))
        .ok_or("tile hit behaviour missing")?;
    let opts = get("HitBehaviour")
        .or_else(|| get("AuraHitBehaviour"))
        .map(|h| &h["_targetOptions"]);
    let number =
        |k: &str, o: &str| selector.map_or_else(|| opts.map_or(0, |v| n(v, o)), |s| n(s, k));
    let filter = TargetFilter {
        same_side: number("_targetSide", "targetSide") == 1,
        side_any: number("_targetSide", "targetSide") == 3,
        motion: number("_targetMotion", "targetMotion"),
        category: number("_targetCategory", "targetCategory"),
        tf: selector.map_or_else(
            || opts.is_none_or(|v| n(v, "ignoreTargetFree") == 0),
            |s| n(s, "_ignoreTargetFree") == 0,
        ),
        atf: selector.map_or_else(
            || opts.is_none_or(|v| n(v, "ignoreAllyTargetFree") == 0),
            |s| n(s, "_ignoreAllyTargetFree") == 0,
        ),
     selective: None, };
    let area = if let Some(r) = get("ConstBoxRange") {
        let id = r["_rangeId"].as_str().ok_or("tile range id missing")?;
        let grid = assets()["ranges"][id]
            .as_array()
            .ok_or("tile grid missing")?
            .iter()
            .map(|p| {
                Ok((
                    p[0].as_i64().ok_or("tile range row missing")? as i32,
                    p[1].as_i64().ok_or("tile range col missing")? as i32,
                ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        Area::Grid(grid)
    } else if get("AutoLoadBoxRange").is_some() {
        // The skill blackboard supplies its splash radius. Its handbook calls
        // this a splash; use a circle when the auto-generated collider is absent.
        if let Some(id) = crate::component::ability_bb_str("projectile_range") {
            let grid = assets()["ranges"][&id]
                .as_array()
                .map(|g| {
                    g.iter()
                        .map(|p| (p[0].as_i64().unwrap() as i32, p[1].as_i64().unwrap() as i32))
                        .collect()
                })
                .or_else(|| crate::replacement::fixed_grid(&id).cloned())
                .ok_or_else(|| format!("tile splash grid {id} missing"))?;
            Area::Grid(grid)
        } else {
            Area::Circle(Fp::from_data(
                bb("range")
                    .or_else(|| bb("projectile_range"))
                    .ok_or("tile splash range missing")?,
            ))
        }
    } else {
        let colliders = assets()["colliders"][key]
            .as_object()
            .filter(|o| o.len() == 1)
            .ok_or("tile collider missing/ambiguous")?;
        let c = colliders.values().next().unwrap();
        if c["offset"][0].as_f64() != Some(0.)
            || c["offset"][1].as_f64() != Some(0.)
            || c["enabled"].as_i64() != Some(1)
        {
            return Err("tile collider offset/disabled branch unsupported".into());
        }
        match c["class"].as_str() {
            Some("CircleCollider2D") => Area::Circle(Fp::from_data(
                c["radius"].as_f64().ok_or("tile circle radius missing")?,
            )),
            Some("BoxCollider2D") => Area::Box(
                Fp::from_data(c["size"][0].as_f64().ok_or("tile box width missing")? / 2.),
                Fp::from_data(c["size"][1].as_f64().ok_or("tile box height missing")? / 2.),
            ),
            _ => return Err("tile collider unsupported".into()),
        }
    };
    let movement = get("ParacurveMovement").or_else(|| get("AdvancedMovement"));
    let attach = get("AttachToTarget");
    let stop_hit = n(hit, "_onlyCheckHitWhenStop") != 0;
    let reach_hit = n(hit, "_onlyCheckHitWhenReachTarget") != 0;
    let aura = get("AuraHitBehaviour").is_some();
    let once = stop_hit || reach_hit || aura || f(simple, "_keepAlreadyHitTime") < 0.;
    let interval_value = hit["_intervalBbKey"]
        .as_str()
        .filter(|k| !k.is_empty())
        .and_then(bb)
        .unwrap_or(f(hit, "_interval"));
    let interval = (!stop_hit && !reach_hit && !aura).then(|| Fp::from_data(interval_value));
    if interval.is_some_and(|v| v <= Fp::ZERO) {
        return Err("tile hit interval must be positive".into());
    }
    let first = if stop_hit {
        attach.map_or(0., |a| f(a, "_delayTime"))
    } else if n(hit, "_waitFirstPeriod") != 0 {
        let t = f(hit, "_firstPeriod");
        if t < 0. {
            interval_value
        } else {
            t
        }
    } else {
        0.
    };
    let max = if n(simple, "_hitNumType") == 1 {
        n(simple, "_maxHitNum").max(0) as usize
    } else {
        usize::MAX
    };
    Ok(Some(Payload {
        extra,stop_hits:stop_hit,
        life,
        first: Fp::from_data(first),
        interval,
        speed: movement.map_or(Fp::ZERO, |m| Fp::from_data(f(m, "_speed"))),
        filter,
        area,
        max,
        stop_source: n(simple, "_stopWhenSourceInvalid") != 0,
        once,
        stop_after_max: n(simple, "_stopAfterMaxHit") != 0,
        detach_leave: n(controller, "_detachBuffsWhenTargetLeave") != 0,
        detach_end: n(controller, "_detachAllBuffsWhenStopped") != 0,
        lock_cost: false,
    }))
}

pub(crate) const NODE_KINDS: &[&str] = &[
    "SpawnTokenOnTargetTile",
    "RebuildCharacterOnTileInRange",
    "IsTargetGiantBoss",
    "OverwriteEnemyRoute",
];
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Node {
    Spawn(Spawn),
    Rebuild {
        target: Role,
        owner: Role,
        range: String,
    },
    Giant(Role),
    Route {
        target: Role,
        host: Role,
    },
}
impl Node {
    pub(crate) fn buffs(&self) -> Vec<&ChildBuff> {
        fn action_buffs<'a>(op:&'a crate::nodes::Op,out:&mut Vec<&'a ChildBuff>){
            out.extend(op.child_buffs());
            if let crate::nodes::Op::IfElse{cond,then,els}=op {action_buffs(cond,out);for op in then.iter().chain(els){action_buffs(op,out);}}
        }
        match self {
            Self::Spawn(p) => {let mut out=p.buffs.iter().collect();for op in &p.actions {action_buffs(op,&mut out);}out},
            _ => vec![],
        }
    }
}
pub(crate) fn node(
    class: &str,
    v: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Node, String> {
    let role = |k: &str| crate::nodes::role(&v[k], k);
    Ok(match class {
        "SpawnTokenOnTargetTile" => Node::Spawn(spawn_node(v, bb)?),
        "RebuildCharacterOnTileInRange" => {
            if v["_createBuff"] == true
                || v["_rotateBuildDirection"] == true
                || v["_randomDirection"] == true
            {
                return Err("rebuild optional buff/direction branch unsupported".into());
            }
            Node::Rebuild {
                target: role("_target")?,
                owner: role("_owner")?,
                range: v["_rangeId"]
                    .as_str()
                    .ok_or("rebuild range missing")?
                    .into(),
            }
        }
        "IsTargetGiantBoss" => Node::Giant(role("_target")?),
        "OverwriteEnemyRoute" => Node::Route {
            target: role("_target")?,
            host: role("_host")?,
        },
        _ => return Err(format!("tile node {class} unsupported")),
    })
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Spawn {
    pub source: Role,
    pub target: Role,
    pub key: String,
    pub check_buildable: bool,
    pub force: bool,
    pub buffs: Vec<ChildBuff>,
    pub actions: Vec<crate::nodes::Op>,
}
pub(crate) fn spawn_node(v: &Value, bb: &dyn Fn(&str) -> Option<f64>) -> Result<Spawn, String> {
    for k in [
        "_spawnTokenFromCards",
        "_readDataFromBlackboard",
        "_respawnSameToken",
        "_specifierSideType",
        "_specifierRelativeSideType",
        "_specifierPlayerSideType",
        "_tileFromBlackboard",
        "_tileFromSnapshot",
        "_loadTileFromCharacterSharedData",
    ] {
        if n(v, k) != 0 {
            return Err(format!("SpawnTokenOnTargetTile {k} unsupported"));
        }
    }
    let key = v["_tokenToSpawn"]["inst"]["characterKey"]
        .as_str()
        .ok_or("tile deployment token missing")?
        .to_string();
    if crate::predefined_assets::entity(&key).is_none() {
        return Err(format!("tile deployment asset {key} missing"));
    }
    let buffs = v["_buffs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|b| {
            let raw = crate::nodes::prefab_buff_of_template_json(b)?;
            let cb = crate::enemy_casting_buff::bind_literal(&raw, bb, true, true)?
                .ok_or("tile spawn buff did not bind")?;
            Ok(ChildBuff(std::sync::Arc::new(cb)))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Spawn {
        source: crate::nodes::role(&v["_sourceType"], "tile spawn source")?,
        target: crate::nodes::role(&v["_targetType"], "tile spawn target")?,
        key,
        check_buildable: n(v, "_checkBuildableType") != 0,
        force: n(v, "_forceSpawn") != 0,
        buffs,
        actions: vec![],
    })
}
pub(crate) fn spawn_ability(
    a: &crate::prefab::Comp,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<crate::nodes::Op, String> {
    if a.opt_i64("_spawnSelf") != 0 || a.opt_i64("_spawnLikePredefine") != 0 {
        return Err("tile deployment self/predefined branch unsupported".into());
    }
    let buffs = a
        .buffs
        .get("_buffsToToken")
        .into_iter()
        .flatten()
        .map(|b| {
            crate::enemy_casting_buff::bind_literal(b, bb, true, true)?
                .map(|c| ChildBuff(std::sync::Arc::new(c)))
                .ok_or("deployment buff missing".into())
        })
        .collect::<Result<Vec<_>, String>>()?;
    let key = a.opts["_tokenToSpawn"]["inst"]["characterKey"]
        .as_str()
        .ok_or("deployment token key missing")?
        .to_string();
    if crate::predefined_assets::entity(&key).is_none() {
        return Err(format!("deployment asset {key} missing"));
    }
    Ok(crate::nodes::Op::TileDeployment(Box::new(Node::Spawn(
        Spawn {
            source: Role::Source,
            target: Role::Target,
            key,
            check_buildable: a.opt_i64("_checkBuildableType") != 0,
            force: a.opt_i64("_forceSpawn") != 0,
            buffs,
            actions: a.actions.as_ref().map(|v| crate::nodes::compile_tile_actions(v, bb, &|_|None)).transpose()?.unwrap_or_default(),
        },
    ))))
}
