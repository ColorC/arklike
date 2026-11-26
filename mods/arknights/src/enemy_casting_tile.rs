//! [STUB ProjectileToTileAbility/MultiProjectileToTileAbility/AttachListenerToTileAbility]
//! Tile endpoints retain a real cell independently of any occupant. Authored
//! projectile classes select delivery; enemy identifiers never select effects.
use crate::{
    component::{CBuff, TargetFilter},
    data::{Cell, DamageType},
    fp::Fp,
    nodes::Op,
    world::Uid,
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, OnceLock},
};

#[derive(Deserialize)]
struct Fields {
    enemies: BTreeMap<String, Vec<Field>>,
}
#[derive(Deserialize)]
struct Field {
    path: String,
    class: String,
    opts: Value,
}
#[derive(Clone, Deserialize)]
struct ProjectileField {
    class: String,
    fields: Value,
}
fn fields() -> &'static Fields {
    static DATA: OnceLock<Fields> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut fields: Fields = serde_json::from_str(crate::rule_data_str!("enemy_casting_fields.json"))
            .expect("tile casting fields");
        let tile: Fields = serde_json::from_str(crate::rule_data_str!("enemy_tile_cast_deployment_hosts_fields.json")).expect("tile deployment fields");
        for (key,incoming) in tile.enemies {
            let paths=incoming.iter().map(|f|f.path.clone()).collect::<BTreeSet<_>>();
            let current=fields.enemies.entry(key).or_default();
            current.retain(|f|!paths.contains(&f.path));current.extend(incoming);
        }
        let spatial: Fields = serde_json::from_str(crate::rule_data_str!("enemy_tile_spatial_effects_hosts_fields.json")).expect("tile spatial fields");
        for (key,incoming) in spatial.enemies {
            let paths=incoming.iter().map(|f|f.path.clone()).collect::<BTreeSet<_>>();
            let current=fields.enemies.entry(key).or_default();
            current.retain(|f|!paths.contains(&f.path));current.extend(incoming);
        }
        fields
    })
}
fn projectile_fields() -> &'static BTreeMap<String, Vec<ProjectileField>> {
    static DATA: OnceLock<BTreeMap<String, Vec<ProjectileField>>> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut fields: BTreeMap<String, Vec<ProjectileField>> = serde_json::from_str(crate::rule_data_str!("enemy_casting_tile_projectiles.json"))
            .expect("tile projectile fields");
        fields.extend(serde_json::from_str::<BTreeMap<String, Vec<ProjectileField>>>(crate::rule_data_str!("enemy_skill_object_tile_projectiles.json")).expect("skill tile projectile fields"));
        fields.extend(serde_json::from_str::<BTreeMap<String, Vec<ProjectileField>>>(crate::rule_data_str!("enemy_tile_cast_deployment_projectiles.json")).expect("tile deployment projectile fields"));
        fields
    })
}
pub(crate) fn handles_environment(key: &str) -> bool {
    static ENV: OnceLock<Value> = OnceLock::new();
    let data = ENV.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("env_system_assets.json"))
            .expect("environment tile fields")
    });
    let Some(entries) = data["entities"][key]["components"].as_array() else {
        return false;
    };
    let has = |class: &str| entries.iter().any(|c| c["class"].as_str() == Some(class));
    (has("Act47SideBattleManager")
        && entries.iter().all(|c| {
            matches!(
                c["class"].as_str(),
                Some(
                    "GlobalEnvSystem"
                        | "EnvActionToSetTileGraphicPos"
                        | "UnitBornFinishManager"
                        | "Act47SideBattleManager"
                        | "EnvActionToUnit"
                        | "EnvSetTileGraphicMat"
                        | "EnvLineCoverTiles"
                        | "EnvAudioSignalToTile"
                )
            )
        }))
        || (has("TileMarkManager")
            && has("EnvEnableBuffToTargetsOnTile")
            && entries.iter().all(|c| {
                matches!(
                    c["class"].as_str(),
                    Some(
                        "GlobalEnvSystem"
                            | "TileMarkManager"
                            | "EnvEnableBuffToTargetsOnTile"
                            | "EnvEffectToTile"
                            | "EnvActionToTile"
                    )
                )
            })
            && entries
                .iter()
                .filter(|c| c["class"].as_str() == Some("EnvEnableBuffToTargetsOnTile"))
                .all(|c| {
                    c["fields"]["_buffs"].as_array().is_some_and(|b| {
                        b.len() == 1 && b[0]["buffKey"].as_str() == Some("enemy_fthlgj[burn]")
                    })
                }))
}
fn scalar(bb: &dyn Fn(&str) -> Option<f64>, key: &str) -> Result<Fp, String> {
    bb(key)
        .filter(|v| v.is_finite())
        .map(Fp::from_data)
        .ok_or_else(|| format!("tile casting missing blackboard {key}"))
}
fn n(v: &Value, k: &str) -> i64 {
    v[k].as_i64().unwrap_or(0)
}
fn f(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(0.)
}
fn reference(v: &Value) -> Option<(&str, &str)> {
    v["$ref"].as_str()?.rsplit_once('#')
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TileTarget {
    pub cell: Cell,
    pub unit: Option<Uid>,
}
#[derive(Clone, Debug)]
pub(crate) struct Selector {
    pub self_tile: bool,
    pub reference: String,
    pub root: bool,
    pub filter_type: i64,
    pub filter: TargetFilter,
    pub height: Option<i64>,
    pub max: usize,
    pub duplicates: bool,
    pub camouflage: bool,
    pub ground_first: bool,
    pub profession: i64,
    pub buff_key: String,
    pub exclude_buff: bool,
    pub prefer_blocker: bool,
    pub owner_buffs: Vec<String>,
}
#[derive(Clone, Debug)]
pub(crate) enum Delivery {
    /// [STUB SmdeerAttackHitBehaviour] Text: ice damages an entire selected column.
    Column { speed:Fp, life:Fp, child:Box<Delivery> },
    Authored(Box<crate::enemy_tile_cast_deployment_hosts::Payload>),
    ActionsOnly,
    /// [STUB AttachToTarget] A persistent visual tile attachment, with no
    /// HitBehaviour or damage payload. It expires on its actual lifetime.
    Marker { life: Fp, stop_source: bool },
    Impact {
        speed: Fp,
        life: Fp,
        stop_source: bool,
        force_reach: bool,
        cross: bool,
        burn: Option<Burn>,
        pollution: Option<(Fp, i32)>,
    },
    Sweep {
        speed: Fp,
        life: Fp,
        left_to_right: bool,
        child: Box<Delivery>,
    },
}
#[derive(Clone, Debug)]
pub(crate) struct Burn {
    pub env: String,
    pub duration: Fp,
    pub range: Vec<(i32, i32)>,
}
#[derive(Clone, Debug)]
pub(crate) struct Listener {
    pub duration: Fp,
    pub start_scale: Fp,
    pub max_scale: Fp,
    pub per_second: Fp,
    pub force: Fp,
    pub force_extra: Fp,
    pub marker: CBuff,
    pub weak: [CBuff; 3],
    pub sub: bool,
    pub sub_after: Option<Fp>,
    pub sub_plan: Option<Arc<Plan>>,
}
#[derive(Clone, Debug)]
pub(crate) struct Plan {
    /// The exact authored component graph used during compilation. Runtime
    /// selectors must not reconstruct an enemy prefab from a Character owner.
    pub selector_prefab: Arc<crate::prefab::EnemyPrefab>,
    pub path: String,
    pub class: String,
    pub selector: Selector,
    pub launch_delay: Fp,
    pub repeat_delta: Fp,
    pub launches: usize,
    pub one_by_one: bool,
    pub deliveries: Vec<Delivery>,
    pub dtype: DamageType,
    pub atk_scale: Fp,
    pub ep_ratio: Fp,
    pub active: Vec<CBuff>,
    pub tile_actions: Vec<Op>,
    pub listener: Option<Listener>,
    pub wait_projectile: bool,
    pub handled_buff_keys: Vec<String>,
    pub handled_paths: Vec<String>,
}
fn delivery(key: &str, bb: &dyn Fn(&str) -> Option<f64>) -> Result<Delivery, String> {
    if let Some(payload)=crate::enemy_tile_cast_deployment_hosts::payload(key,bb)? {return Ok(Delivery::Authored(Box::new(payload)));}
    let entries = projectile_fields()
        .get(key)
        .ok_or_else(|| format!("tile projectile original fields missing: {key}"))?;
    let find = |class: &str| entries.iter().find(|c| c.class == class).map(|c| &c.fields);
    let simple = find("SimpleProjectile").ok_or("tile projectile SimpleProjectile missing")?;
    let life = Fp::from_data(f(simple, "_lifeTime"));
    if life <= Fp::ZERO {
        return Err(format!("tile projectile {key}: nonpositive lifetime"));
    }
    if find("AttachToTarget").is_some() && entries.iter().all(|c| matches!(c.class.as_str(),"SimpleProjectile"|"AttachToTarget"|"EffectBehaviour")) {
        return Ok(Delivery::Marker {life, stop_source:n(simple,"_stopWhenSourceInvalid")!=0});
    }
    if let Some(move_fields) = find("TargetTileLRFarthestMovement") {
        let child = find("SubProjectileToTileBeforeReachBehaviour")
            .and_then(|v| v["_projectileKey"].as_str())
            .ok_or("tile sweep child missing")?;
        return Ok(Delivery::Sweep {
            speed: Fp::from_data(f(move_fields, "_speed")),
            life,
            left_to_right: n(move_fields, "_isLeftToRight") != 0,
            child: Box::new(delivery(child, bb)?),
        });
    }
    let speed = if let Some(m) = find("ParacurveMovement").or_else(|| find("AdvancedMovement")) {
        Fp::from_data(f(m, "_speed"))
    } else if find("AttachToTarget").is_some() {
        Fp::ZERO
    } else {
        return Err(format!("tile projectile {key}: movement class unsupported"));
    };
    let burn = if let Some(mark) = find("EnvTileMarkInRangeBehaviour") {
        let range_key = mark["_rangeId"].as_str().ok_or("tile mark range missing")?;
        let range = crate::replacement::fixed_grid(range_key)
            .ok_or_else(|| format!("tile mark fixed range {range_key} missing"))?
            .clone();
        let duration = scalar(
            bb,
            mark["_timeBlackboardKey"]
                .as_str()
                .ok_or("tile mark duration key missing")?,
        )?;
        if duration <= Fp::ZERO {
            return Err("tile mark duration must be positive".into());
        }
        Some(Burn {
            env: mark["_envSystemKey"]
                .as_str()
                .ok_or("tile mark environment key missing")?
                .into(),
            duration,
            range,
        })
    } else {
        None
    };
    let mut pollution = None;
    for action in entries
        .iter()
        .filter(|c| c.class == "ProjectileActionBehaviour")
    {
        if n(&action.fields, "_ev") != 2 {
            return Err(format!(
                "tile projectile {key}: action event other than reach"
            ));
        }
        let raw = action.fields["_actions"]["SerializedState"]
            .as_str()
            .ok_or("tile projectile actions missing")?;
        let list: Vec<Value> =
            serde_json::from_str(raw).map_err(|e| format!("tile projectile action JSON: {e}"))?;
        for op in list {
            if op["$type"]
                .as_str()
                .is_some_and(|s| s.ends_with("+Act31SideAddAreaPollute"))
                && op["_useSnapshotTile"] == true
            {
                pollution = Some((
                    Fp::from_data(f(&op, "_rangeRadius")),
                    n(&op, "_addPolluteV") as i32,
                ));
            } else {
                return Err(format!(
                    "tile projectile {key}: unsupported reach action {}",
                    op["$type"]
                ));
            }
        }
    }
    // [STUB ProjectileToTileAbility] Dhele's handbook explicitly says cross
    // splash. Its projected PhysicsRange omits the complex collider body.
    let cross = burn.is_none();
    if !cross && find("HitBehaviour").is_none() {
        return Err(format!("tile projectile {key}: no hit behaviour"));
    }
    Ok(Delivery::Impact {
        speed,
        life,
        stop_source: n(simple, "_stopWhenSourceInvalid") != 0,
        force_reach: n(simple, "_alwaysReachInTheEnd") != 0
            || find("ParacurveMovement")
                .or_else(|| find("AdvancedMovement"))
                .is_some_and(|v| n(v, "_forceReachedWhenTimeup") != 0),
        cross,
        burn,
        pollution,
    })
}

pub(crate) fn compile(
    prefab: &str,
    path: &str,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Plan, String> {
    let entries = fields()
        .enemies
        .get(prefab)
        .ok_or("tile casting prefab original fields missing")?;
    let prefab_data=crate::prefab::get().enemy(prefab).ok_or("tile casting canonical prefab missing")?;
    let restored=crate::enemy_casting_buff::with_fields(prefab_data,prefab)?;
    compile_entries(path,bb,entries,&restored)
}

/// The same tile-ability classes on predefined units or skills use their
/// complete authored prefab. Callers retain their own source identity and
/// blackboard binding; an enemy proxy must never be fabricated.
pub(crate) fn compile_predefined(raw:&Value,path:&str,bb:&dyn Fn(&str)->Option<f64>)->Result<Plan,String>{
    let components=raw["components"].as_array().ok_or("predefined tile components missing")?;
    let entries=components.iter().map(|c|Ok(Field{
        path:c["go_path"].as_str().ok_or("predefined tile component path missing")?.into(),
        class:c["class"].as_str().ok_or("predefined tile component class missing")?.into(),
        opts:c.get("fields").filter(|v|v.is_object()).ok_or("predefined tile fields missing")?.clone(),
    })).collect::<Result<Vec<_>,String>>()?;
    let prefab=crate::predefined_assets::prefab(raw);
    compile_entries(path,bb,&entries,&prefab)
}
fn compile_entries(path:&str,bb:&dyn Fn(&str)->Option<f64>,entries:&[Field],restored:&crate::prefab::EnemyPrefab)->Result<Plan,String>{
    let owners: Vec<_> = entries
        .iter()
        .filter(|c| {
            c.path == path
                && matches!(
                    c.class.as_str(),
                    "ProjectileToTileAbility"
                        | "MultiProjectileToTileAbility"
                        | "AttachListenerToTileAbility"
                        | "SpawnTokenOnTileAbility"
                )
        })
        .collect();
    if owners.len() != 1 {
        return Err(format!("tile casting component missing/ambiguous: {path}"));
    }
    let owner = owners[0];
    let o = &owner.opts;
    for key in [
        "_transferSource",
        "_useCachedAtkOnly",
        "_splitDamage",
        "_onlyFeedActiveBuffToLastOne",
        "_onlyFeedActiveBuffToFirstOne",
    ] {
        if n(o, key) != 0 {
            return Err(format!("{} {key}: branch not handled", owner.class));
        }
    }
    let (selector_path, selector_class) =
        reference(&o["_selector"]).ok_or("tile selector reference missing")?;
    let sel = entries
        .iter()
        .find(|c| c.path == selector_path && c.class == selector_class)
        .ok_or("tile selector original body missing")?;
    if !matches!(selector_class, "TileSelector" | "TargetRootTileSelector" | "SelfSelector" | "RootTileSelector") {
        return Err(format!("tile selector {selector_class} unsupported"));
    }
    let root = selector_class == "TargetRootTileSelector";
    for key in [
        "checkBuildableOrPassable",
        "checkExtraBuildableCheckers",
        "checkTileMode",
        "checkTileMoveCost",
        "checkTileTypes",
        "checkTileHidden",
    ] {
        if n(&sel.opts["_options"], key) != 0 {
            return Err(format!("tile selector option {key} unsupported"));
        }
    }
    for key in ["allowedTileBlackboardKey", "excludeTileBlackboardKey"] {
        if sel.opts["_options"][key]
            .as_str()
            .is_some_and(|s| !s.is_empty())
        {
            return Err(format!("tile selector option {key} unsupported"));
        }
    }
    let inner = if root {
        reference(&sel.opts["_selector"])
            .and_then(|(p, c)| entries.iter().find(|x| x.path == p && x.class == c))
    } else {
        None
    };
    let mut max = if n(&sel.opts, "_limitTargetNum") != 0 {
        bb("max_cnt").unwrap_or(n(&sel.opts, "_maxNum") as f64).max(0.) as usize
    } else {
        usize::MAX
    };
    if let Some(i) = inner {
        for key in ["_maxTargetKey", "_maxNumBlackboardKey"] {
            if let Some(k) = i.opts[key].as_str().filter(|s| !s.is_empty()) {
                max = bb(k).unwrap_or(f(&i.opts, "_maxNum")).max(0.) as usize;
            }
        }
    }
    let sf = inner
        .filter(|i| i.opts.get("_targetSide").is_some())
        .map(|i| &i.opts)
        .unwrap_or(&sel.opts);
    let secondary = inner.filter(|i| i.class == "GroupSelector").and_then(|i| {
        entries
            .iter()
            .find(|c| c.path == i.path && c.class == "SecondaryFilterAdvancedSelector")
    });
    let owner_condition = entries
        .iter()
        .find(|c| c.path == selector_path && c.class == "SelfSelectorInCertainCondition");
    let selector = Selector {
        self_tile: matches!(selector_class,"SelfSelector"|"RootTileSelector"),
        reference: o["_selector"]["$ref"].as_str().unwrap().into(),
        root,
        filter_type: n(&sel.opts, "_filterType"),
        filter: TargetFilter {
            same_side: n(sf, "_targetSide") == 1,
            side_any: n(sf, "_targetSide") == 3,
            motion: n(sf, "_targetMotion"),
            category: n(sf, "_targetCategory"),
            tf: true,
            atf: true,
         selective: None, },
        height: (n(&sel.opts["_options"], "checkHeightType") != 0)
            .then(|| n(&sel.opts["_options"], "heightType")),
        max,
        duplicates: n(&sel.opts, "_allowDuplicatedRootTile") != 0,
        camouflage: n(&sel.opts, "_excludeCamouflagCharacter") != 0,
        ground_first: n(sf, "_postFilter") == 71,
        profession: if n(sf, "_needProfessionMask") != 0 {
            n(sf, "_professionMask")
        } else {
            0
        },
        buff_key: secondary
            .map(|s| s.opts["_buffKey"].as_str().unwrap_or(""))
            .unwrap_or_else(|| sf["_buffKey"].as_str().unwrap_or(""))
            .into(),
        exclude_buff: secondary.is_some_and(|s| n(&s.opts, "_withoutThisBuff") != 0)
            || n(sf, "_buffKeyExcluded") != 0,
        prefer_blocker: inner.is_some_and(|i| i.class == "GroupSelector")
            && entries
                .iter()
                .any(|c| c.path == inner.unwrap().path && c.class == "IsEnemyBlockerValidator"),
        owner_buffs: owner_condition
            .filter(|c| n(&c.opts, "_checkContainBuffs") != 0)
            .into_iter()
            .flat_map(|c| c.opts["_buffKeys"].as_array().into_iter().flatten())
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
    };
    let canonical = restored
        .at(path)
        .find(|c| c.class == owner.class)
        .ok_or("tile canonical owner missing")?;
    let active = canonical
        .buffs
        .get("_activeBuffs")
        .into_iter()
        .flatten()
        .map(|b| {
            crate::component::bind_buff(b, bb, true, true)?
                .ok_or_else(|| format!("tile active buff {} did not bind", b.key))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let mut plan = Plan {
        selector_prefab: Arc::new(restored.clone()),
        path: path.into(),
        class: owner.class.clone(),
        selector,
        launch_delay: Fp::from_data(f(o, "_preDelay")),
        repeat_delta: Fp::from_data(f(o, "_triggerDelta")),
        launches: 1 + n(o, "_additionalTimes").max(0) as usize,
        one_by_one: n(o, "_castToTileOneByOne") != 0,
        deliveries: vec![],
        dtype: match n(o, "_damageType") {
            0 => DamageType::True,
            1 => DamageType::Physical,
            2 => DamageType::Magical,
            x => return Err(format!("tile damageType {x}")),
        },
        atk_scale: if let Some(k) = o["_atkScaleKey"].as_str().filter(|s| !s.is_empty()) {
            bb(k)
                .map(Fp::from_data)
                .unwrap_or_else(|| Fp::from_data(f(o, "_atkScale")))
        } else {
            Fp::from_data(f(o, "_atkScale"))
        },
        ep_ratio: if n(o, "_elementDamageType") == 0 {
            Fp::ZERO
        } else {
            bb("ep_damage_ratio")
                .map(Fp::from_data)
                .unwrap_or_else(|| Fp::from_data(f(o, "_epDamageRatio")))
        },
        active,
        tile_actions: vec![],
        listener: None,
        wait_projectile: n(o, "_waitForProjectileInvalid") != 0,
        handled_buff_keys: vec![],
        handled_paths: vec![],
    };
    if owner.class == "SpawnTokenOnTileAbility" {
        plan.tile_actions.push(crate::enemy_tile_cast_deployment_hosts::spawn_ability(canonical,bb)?);
        plan.deliveries.push(Delivery::ActionsOnly);
    } else if owner.class == "AttachListenerToTileAbility" {
        if n(o, "_fixCastToTarget") != 1 || n(o, "_fixCastDirectly") != 1 {
            return Err("AttachListenerToTileAbility moving listener branch unsupported".into());
        }
        let listener = entries
            .iter()
            .find(|c| c.path == path && c.class == "BuffToCharacterTileListener")
            .ok_or("BuffToCharacterTileListener missing")?;
        if !listener.opts["_targetValidator"]["$ref"]
            .as_str()
            .is_some_and(|s| s.ends_with("#None"))
        {
            return Err("tile listener nontrivial target validator unsupported".into());
        }
        for key in ["_buffsWhenCasted", "_whiteListBuffKeys"] {
            if listener.opts[key].as_array().is_some_and(|v| !v.is_empty()) {
                return Err(format!("tile listener {key} unsupported"));
            }
        }
        if listener.opts["_buffs"]
            .as_array()
            .is_none_or(|v| v.len() != 1)
        {
            return Err("tile listener requires exactly one authored marker buff".into());
        }
        if n(&listener.opts, "_clearBuffWhenAbilityDetached") != 1
            || n(&listener.opts, "_useBlackList") != 1
        {
            return Err("tile listener detach/blacklist branch unsupported".into());
        }
        let mut marker_raw = crate::prefab::buff_of(
            listener.opts["_buffs"]
                .as_array()
                .and_then(|v| v.first())
                .ok_or("tile listener buff missing")?,
        );
        // Its action-bearing template is performed by this Host; preserve the
        // original key/lifetime/override data as an ordinary empty marker.
        marker_raw.template = "empty".into();
        marker_raw.trigger = None;
        let marker = crate::component::bind_buff(&marker_raw, bb, true, true)?
            .ok_or("listener marker did not bind")?;
        let duration = scalar(
            bb,
            o["_cooldownKey"]
                .as_str()
                .ok_or("listener duration key missing")?,
        )?;
        let sub = o["_cooldownKey"].as_str() == Some("ray_time_sub");
        let weak_duration = ["weak_duration", "weak_duration_2", "weak_duration_3"];
        let mut weak = vec![];
        for duration_key in weak_duration {
            fn child_node<'a>(value: &'a Value, duration: &str) -> Option<&'a Value> {
                if value["_buff"]["buffKey"].as_str() == Some("enemu_nstmom[weak_attr]")
                    && value["_buff"]["durationKey"].as_str() == Some(duration)
                {
                    return Some(value);
                }
                match value {
                    Value::Array(a) => a.iter().find_map(|v| child_node(v, duration)),
                    Value::Object(m) => m.values().find_map(|v| child_node(v, duration)),
                    _ => None,
                }
            }
            let body = crate::prefab::template_info("enemu_nstmom[weak]")
                .and_then(|t| t.body.as_ref())
                .ok_or("listener original weakness body missing")?;
            let node = child_node(body, duration_key).ok_or_else(|| {
                format!("listener original weakness child {duration_key} missing")
            })?;
            scalar(bb, duration_key)?;
            // Use the complete authored BuffData through the ordinary CreateBuff
            // converter, including native priority/override and flag inputs.
            let graph = crate::nodes::with_owner_side(true, || {
                crate::nodes::compile(
                    "literal_listener_weak_attr",
                    &serde_json::json!({"eventToActions":{"ON_BUFF_START":[node]}}),
                    bb,
                    &|_| None,
                )
            })?;
            let child = graph
                .events
                .iter()
                .flat_map(|(_, ops)| ops)
                .find_map(|op| {
                    if let Op::CreateBuff { buff, .. } = op {
                        Some((*buff.0).clone())
                    } else {
                        None
                    }
                })
                .ok_or("listener weakness child did not bind")?;
            weak.push(child);
        }
        let sub_path = format!("{path}/SubRay");
        let sub_plan = if !sub
            && entries
                .iter()
                .any(|c| c.path == sub_path && c.class == owner.class)
        {
            Some(Arc::new(compile_entries(&sub_path, bb, entries, restored)?))
        } else {
            None
        };
        let sub_after = if sub_plan.is_some() {
            Some(duration - scalar(bb, "ray_time_sub")?)
        } else {
            None
        };
        plan.handled_buff_keys = vec![
            "enemy_nstmom[ray]",
            "enemy_nstmom[ray_sub]",
            "enemy_nstmom[ray_sub_trigger]",
            "enemy_nstmom[ray_sub_trigger_internal]",
            "enemy_nstmom[first_attach]",
            "enemy_nstmom[attached]",
            "enemy_nstmom[attached_sub]",
            "enemy_nstmom[attached_extra]",
            "enemy_nstmom[skill_counter]",
            "enemu_nstmom[weak]",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        if sub_plan.is_some() {
            plan.handled_paths.push(sub_path);
        }
        plan.listener = Some(Listener {
            duration,
            start_scale: scalar(bb, "start_scale")?,
            max_scale: scalar(bb, "max_scale")?,
            per_second: scalar(bb, "scale_per_second")?,
            force: scalar(bb, "force")?,
            force_extra: scalar(bb, "force_extra")?,
            marker,
            weak: weak.try_into().map_err(|_| "listener weakness count")?,
            sub,
            sub_after,
            sub_plan,
        });
    } else {
        if n(o, "_timeMode") == 2 && n(o, "_waitForAttackEvent") != 0 {
            plan.launch_delay = plan.launch_delay.max(Fp::from_data(f(o, "_cooldown")));
        }
        let keys = if owner.class == "MultiProjectileToTileAbility" {
            let mut keys=o["_additionalProjectiles"]
                .as_array()
                .ok_or("multi tile projectile list missing")?
                .iter()
                .map(|v| v.as_str().ok_or("multi projectile key malformed"))
                .collect::<Result<Vec<_>, _>>()?;
            if keys.is_empty(){keys.push(o["_projectileKey"].as_str().ok_or("multi tile base projectile missing")?);}
            keys
        } else {
            vec![o["_projectileKey"]
                .as_str()
                .ok_or("tile projectile key missing")?]
        };
        for key in keys {
            plan.deliveries.push(delivery(key, bb)?);
        }
        // [STUB MultiProjectileToTileAbility] The written single sweep stops
        // after visiting each selected tile. Attack-event casts use their
        // authored cooldown between tiles when triggerDelta is zero.
        if plan.one_by_one&&plan.repeat_delta==Fp::ZERO&&n(o,"_waitAttackEventForAllAttacks")!=0 {
            plan.repeat_delta=Fp::from_data(f(o,"_cooldown"));
        }
        if plan.deliveries.is_empty() || (plan.launches > 1 && plan.repeat_delta <= Fp::ZERO) {
            return Err("tile casting invalid launches/delta".into());
        }
    }
    Ok(plan)
}

#[derive(Clone, Debug)]
pub(crate) struct TileShot {
    pub extra:Option<crate::projectile_stop_buffs::State>,
    pub trace:Option<Uid>,
    // [STUB ProjectileToTileAbility] The launched damage packet keeps one
    // attack value across splash victims; damage-triggered gains affect the
    // next launch rather than changing this packet halfway through its list.
    pub atk: Fp,
    pub batch: u64,
    pub source: Uid,
    pub cell: Cell,
    pub launched: Fp,
    pub arrives: Fp,
    pub expires: Fp,
    pub stop_source: bool,
    pub plan: Arc<Plan>,
    pub delivery: Delivery,
}
#[derive(Clone, Debug)]
pub(crate) struct Cast {
    pub owner: Uid,
    pub plan: Arc<Plan>,
    pub targets: Vec<TileTarget>,
    pub next_launch: Fp,
    pub remaining: usize,
    pub index: usize,
}
#[derive(Clone, Debug)]
pub(crate) struct BurnCell {
    pub source: Uid,
    pub cell: Cell,
    pub env: String,
    pub end: Fp,
    pub next: Fp,
    pub interval: Fp,
    pub damage: Fp,
    pub element: Fp,
}
#[derive(Clone, Debug)]
pub(crate) struct Lock {
    pub cell: Cell,
    pub original: Option<Uid>,
    pub attached: BTreeMap<Uid, u32>,
    pub visited: BTreeSet<Uid>,
    pub extra: bool,
}
#[derive(Clone, Debug)]
pub(crate) struct Listening {
    pub owner: Uid,
    pub plan: Arc<Plan>,
    pub start: Fp,
    pub end: Fp,
    pub next: Fp,
    pub locks: Vec<Lock>,
    pub sub_started: bool,
}
#[derive(Clone, Debug)]
pub(crate) struct Balloon {
    pub up: Fp,
    pub down: Fp,
    pub floating: bool,
    pub protected_until: Fp,
    pub original_height: i64,
    pub original_buildable: i64,
}
#[derive(Default)]
pub(crate) struct State {
    pub next_batch: u64,
    pub literal_buffs: BTreeMap<(u64,Uid),Vec<u32>>,
    pub cost_locks: BTreeSet<u64>,
    pub hit_batches: BTreeMap<u64, BTreeSet<Uid>>,
    pub casts: BTreeMap<(Uid, String), Cast>,
    pub shots: Vec<TileShot>,
    pub burns: Vec<BurnCell>,
    pub listeners: BTreeMap<(Uid, String), Listening>,
    pub pollution: BTreeMap<(i32, i32), i32>,
    pub pollution_buffs: BTreeMap<Uid, u32>,
    pub burn_markers: BTreeMap<Uid, u32>,
    pub burn_marker_spec: Option<u32>,
    pub balloons: BTreeMap<(i32, i32), Balloon>,
    pub marker_specs: BTreeMap<(Uid, String), u32>,
    pub active_specs: BTreeMap<(Uid, String), Vec<u32>>,
    pub family_counts: BTreeMap<Uid, usize>,
}

pub(crate) fn offsets(cross: bool) -> Vec<(i32, i32)> {
    if cross {
        vec![(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)]
    } else {
        (-1..=1)
            .flat_map(|r| (-1..=1).map(move |c| (r, c)))
            .collect()
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    // TEXT ProjectileToTileAbility "较长延迟…物理溅射伤害和晕眩" duration=7.2, atk_scale=1.5, stun_s1=6.
    fn orang_delay_cross_and_stun_are_separate_from_occupancy() {
        let p = compile(
            "enemy_6020_orang",
            "enemy_6020_orang/Skills/BinAOE",
            &|k| match k {
                "atk_scale" => Some(1.5),
                "stun_s1" => Some(6.),
                _ => None,
            },
        )
        .unwrap();
        assert_eq!(p.launch_delay, Fp::from_data(7.199999809265137));
        assert_eq!(p.atk_scale, Fp::from_data(1.5));
        assert_eq!(p.active[0].life, Some(Fp::from_int(6)));
        assert_eq!(offsets(true).len(), 5);
        assert!(!offsets(true).contains(&(1, 1)));
        assert_eq!(
            TileTarget {
                cell: Cell { row: 2, col: 3 },
                unit: None
            }
            .unit,
            None
        );
    }
    #[test]
    // TEXT MultiProjectileToTileAbility "最近三排…炽心" preDelay=4, additionalTimes=1, triggerDelta=4.2, burn_time=20.
    fn sweep_count_range_and_lifetime_use_authored_fields() {
        let p = compile(
            "enemy_1563_fthlgj",
            "enemy_1563_fthlgj/Modes/M2/Body/Skills/roar",
            &|k| match k {
                "burn_time" => Some(20.),
                "atk_scale" => Some(1.),
                "ep_damage_ratio" => Some(0.25),
                "max_target" => Some(2.),
                _ => None,
            },
        )
        .unwrap();
        assert_eq!(p.launches, 2);
        assert_eq!(p.launch_delay, Fp::from_int(4));
        assert_eq!(p.repeat_delta, Fp::from_data(4.199999809265137));
        assert_eq!(p.selector.max, 2);
        assert_eq!(p.deliveries.len(), 2);
        let Delivery::Sweep { child, .. } = &p.deliveries[0] else {
            panic!("sweep")
        };
        let Delivery::Impact {
            burn: Some(burn), ..
        } = child.as_ref()
        else {
            panic!("burn")
        };
        assert_eq!(burn.duration, Fp::from_int(20));
        assert_eq!(burn.range.len(), 9);
    }
}

/// [STUB TileTrigger] Search returns whether its real co-located tile selector
/// finds at least _minTileNum endpoints. Sorting/random choice do not affect
/// this count; no synthetic target or unconditional trigger is used.
#[derive(Clone, Debug)]
pub(crate) struct TileReady {
    pub tile_selector: Option<crate::prefab::Comp>,
    pub path: String,
    pub min: usize,
    pub max: usize,
    pub occupied: bool,
    pub character_only: bool,
    pub filter: TargetFilter,
    pub profession: i64,
    pub camouflage: bool,
    pub duplicates: bool,
    pub range: Option<(Fp, bool)>,
    pub options: Value,
    pub owner_buffs: Vec<String>,
    pub owner_not_buffs: Vec<String>,
    pub exclude_owner_tile: bool,
    pub distance: Option<(crate::nodes::Cmp, Fp)>,
}

pub(crate) fn compile_trigger(
    p: &crate::prefab::EnemyPrefab,
    trigger: &crate::prefab::Comp,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<TileReady, String> {
    if trigger.class != "TileTrigger" {
        return Err("TileTrigger class mismatch".into());
    }
    let min = trigger
        .opts
        .get("_minTileNum")
        .and_then(Value::as_i64)
        .and_then(|v| usize::try_from(v).ok())
        .ok_or("TileTrigger min tile count missing/invalid")?;
    let selectors = p
        .at(&trigger.path)
        .filter(|c| {
            matches!(
                c.class.as_str(),
                "TileSelector"
                    | "TargetRootTileSelector"
                    | "MostCharacterSurroundTileSelector"
                    | "FilterAttackRangeCoverTileSelector"
            )
        })
        .collect::<Vec<_>>();
    if selectors.len() != 1 {
        return Err(format!(
            "TileTrigger selector missing/ambiguous: {}",
            trigger.path
        ));
    }
    let s = selectors[0];
    let o = Value::Object(s.opts.clone().into_iter().collect());
    let opts = o
        .get("_options")
        .filter(|v| v.is_object())
        .ok_or("TileTrigger tile options missing")?
        .clone();
    for key in [
        "checkBuildableOrPassable",
        "checkExtraBuildableCheckers",
        "checkTileMode",
        "checkTileHidden",
    ] {
        if n(&opts, key) != 0 {
            return Err(format!("TileTrigger option {key} unsupported"));
        }
    }
    for key in ["allowedTileBlackboardKey", "excludeTileBlackboardKey"] {
        if opts[key].as_str().is_some_and(|v| !v.is_empty()) {
            return Err(format!("TileTrigger option {key} unsupported"));
        }
    }
    for key in [
        "_checkUnitType",
        "_excludeAllCharacter",
        "_fixedDistance",
    ] {
        if n(&o, key) != 0 {
            return Err(format!("TileTrigger {key} unsupported"));
        }
    }
    let filter_type = o
        .get("_filterType")
        .and_then(Value::as_i64)
        .ok_or("TileTrigger filter type missing")?;
    if !matches!(filter_type, 0 | 1 | 2 | 8 | 21 | 24 | 26 | 38 | 39 | 41) {
        return Err(format!("TileTrigger filter type {filter_type} unsupported"));
    }
    let root = s.class == "TargetRootTileSelector";
    let mut source = s;
    if root {
        let (path, class) =
            reference(&o["_selector"]).ok_or("TileTrigger root selector reference missing")?;
        source = p
            .at(path)
            .find(|c| c.class == class)
            .ok_or("TileTrigger root selector missing")?;
        if class == "GroupSelector" {
            // Its first list prefers blocking/unmarked characters; the
            // ordinary secondary selector is the authored fallback. Preference
            // does not exclude all marked targets from readiness.
            source = p
                .at(path)
                .find(|c| c.class == "SecondaryFilterAdvancedSelector")
                .ok_or("TileTrigger group fallback selector missing")?;
        }
    }
    for key in ["_targetSide", "_targetMotion", "_targetCategory"] {
        if source.opts.get(key).and_then(Value::as_i64).is_none() {
            return Err(format!("TileTrigger target field {key} missing"));
        }
    }
    let mut max = if n(&o, "_limitTargetNum") != 0 {
        bb("max_cnt").unwrap_or(n(&o, "_maxNum") as f64) as i64
    } else {
        i64::MAX
    };
    for key in ["_maxTargetKey", "_maxNumBlackboardKey"] {
        if let Some(k) = source
            .opts
            .get(key)
            .and_then(Value::as_str)
            .filter(|k| !k.is_empty())
        {
            if let Some(v) = bb(k) {
                if !v.is_finite() || v < 0. {
                    return Err("TileTrigger max target count invalid".into());
                }
                max = v as i64;
            }
        }
    }
    let max = usize::try_from(max).map_err(|_| "TileTrigger negative max")?;
    let range_path = if root { &source.path } else { &s.path };
    let grid=p.at(range_path).find(|c|c.class=="ConstBoxRange");
    if let Some(grid)=grid {
        if grid.opt_i64("_extendable")!=0||grid.opt_i64("_useBlackboardRangeId")!=0{return Err("TileTrigger ConstBoxRange dynamic options unsupported".into());}
        crate::selector_runtime::fixed_grid(grid.opt_str("_rangeId")).ok_or_else(||format!("TileTrigger ConstBoxRange {}: source grid not extracted",grid.opt_str("_rangeId")))?;
    }
    let range = if grid.is_some() || filter_type==38 || p.at(range_path).any(|c| c.class == "GlobalRange") {
        None
    } else if let Some(r) = p
        .circle_ranges
        .get(range_path)
        .or_else(|| p.physics_ranges.get(range_path))
    {
        if r.extendable || r.bb_range_id {
            return Err("TileTrigger dynamic range unsupported".into());
        }
        Some((
            Fp::from_data(
                r.radius
                    .filter(|v| v.is_finite() && *v >= 0.)
                    .ok_or("TileTrigger radius missing")?,
            ),
            r.scaleble,
        ))
    } else {
        return Err("TileTrigger real range missing".into());
    };
    let cmp = |v: i64| match v {
        0 => Ok(crate::nodes::Cmp::Lt),
        1 => Ok(crate::nodes::Cmp::Le),
        2 => Ok(crate::nodes::Cmp::Gt),
        3 => Ok(crate::nodes::Cmp::Ge),
        4 => Ok(crate::nodes::Cmp::Eq),
        _ => Err("TileTrigger compare enum invalid"),
    };
    if n(&opts, "checkTileMoveCost") != 0 {
        cmp(n(&opts, "moveCostCompareType"))?;
    }
    let condition = p
        .at(&s.path)
        .find(|c| c.class == "SelfSelectorInCertainCondition");
    let keys = || {
        condition
            .into_iter()
            .flat_map(|c| {
                c.opts
                    .get("_buffKeys")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
            })
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect::<Vec<_>>()
    };
    Ok(TileReady {
        tile_selector: (grid.is_some()||matches!(filter_type,2|8|21|38|39|41)).then(||s.clone()),
        path: trigger.path.clone(),
        min,
        max,
        occupied: root || matches!(n(&o, "_filterType"), 24 | 26),
        character_only: !root && matches!(n(&o, "_filterType"), 24 | 26),
        filter: TargetFilter {
            same_side: source.opt_i64("_targetSide") == 1,
            side_any: source.opt_i64("_targetSide") == 3,
            motion: source.opt_i64("_targetMotion"),
            category: source.opt_i64("_targetCategory"),
            tf: true,
            atf: true,
         selective: None, },
        profession: if source.opt_i64("_needProfessionMask") != 0 {
            source.opt_i64("_professionMask")
        } else {
            0
        },
        camouflage: n(&o, "_excludeCamouflagCharacter") != 0,
        duplicates: n(&o, "_allowDuplicatedRootTile") != 0,
        range,
        options: opts,
        owner_buffs: if condition.is_some_and(|c| c.opt_i64("_checkContainBuffs") != 0) {
            keys()
        } else {
            vec![]
        },
        owner_not_buffs: if condition.is_some_and(|c| c.opt_i64("_checkNotContainBuffs") != 0) {
            keys()
        } else {
            vec![]
        },
        exclude_owner_tile: n(&o, "_excludeOwnerRootTile") != 0,
        distance: if s.class == "FilterAttackRangeCoverTileSelector" {
            Some((
                cmp(n(&o, "_distToOwnerCompareType"))?,
                Fp::from_data(f(&o, "_distToOwner")),
            ))
        } else {
            None
        },
    })
}

#[cfg(all(test, feature = "repo-tests"))]mod e1e_predefined_tile_tests{
    use super::*;
    #[test]fn e1e_render_only_branches_do_not_admit_gameplay_direction_branches(){
        // The complete actual ruin tree only selects renderer visibility.
        let ruin=crate::predefined_assets::template_info("enemy_duruin[spawned]").unwrap();
        assert!(ruin.kinds.iter().all(|k|crate::component::is_pure_node(k)||crate::component::is_inert_node(k)));
        assert!(crate::template::compile_template("enemy_duruin[spawned]",&|_|None).unwrap().is_empty());
        // The pillar's same direction node also branches to gameplay. Its
        // missing spatial/event Hosts must not disappear with renderer calls.
        let pillar=crate::predefined_assets::template_info("trap_dupilr_trait").unwrap();
        assert!(pillar.kinds.iter().any(|k|k=="CreateBuff"));
        assert!(crate::template::compile_template("trap_dupilr_trait",&|_|None).is_err());
    }
    #[test]fn e1e_actual_skill_tile_spawn_keeps_delay_token_and_carried_buff(){
        let raw=&crate::predefined_assets::doc()["skills"]["sktok_dupilr"];
        let p=compile_predefined(raw,"sktok_dupilr/SpawnToken",&|k|if k=="stun"{Some(10.)}else{None}).unwrap();
        assert_eq!(p.launch_delay,Fp::from_f32(1.5));
        assert_eq!(p.launches,1);assert_eq!(p.tile_actions.len(),1);
        let Op::TileDeployment(node)=&p.tile_actions[0]else{panic!("actual tile deployment")};
        let crate::enemy_tile_cast_deployment_hosts::Node::Spawn(spawn)=node.as_ref()else{panic!("actual spawn leaf")};
        assert_eq!(spawn.key,"trap_044_duruin");assert!(spawn.check_buildable);assert_eq!(spawn.buffs.len(),1);
        assert_eq!(spawn.buffs[0].0.key,"duruin[spawned]");assert_eq!(spawn.buffs[0].0.life,Some(Fp::from_f32(0.5)));
    }
}
