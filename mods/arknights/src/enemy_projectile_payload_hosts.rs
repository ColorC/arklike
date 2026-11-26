//! [STUB HitBehaviour/PhysicsRange/AttachToTarget/FarthestPointMovement]
//! Literal projectile payloads. Authored movement, contact masks and timers are
//! shared by skill objects and buff EmitProjectile; absent operands refuse.
use crate::{component::TargetFilter, fp::Fp, nodes::Op, prefab::Comp};
use serde_json::Value;
use std::sync::{Arc, OnceLock};
pub(crate) fn assets() -> &'static Value {
    static A: OnceLock<Value> = OnceLock::new();
    A.get_or_init(|| {
        let mut a: Value=serde_json::from_str(crate::rule_data_str!("enemy_projectile_payload_hosts_fields.json")).expect("projectile payload fields");
        let b:Value=serde_json::from_str(crate::rule_data_str!("enemy_projectile_hit_heal_hosts_fields.json")).expect("hit/heal payload fields");
        a["projectiles"].as_object_mut().unwrap().extend(b["projectiles"].as_object().unwrap().clone());
        for (key,rows) in b["enemies"].as_object().unwrap() {
            let current=a["enemies"].as_object_mut().unwrap().entry(key.clone()).or_insert(serde_json::json!([]));
            current.as_array_mut().unwrap().extend(rows.as_array().unwrap().clone());
        }
        for (key,asset) in crate::enemy_casting_animation_sequence_hosts::projectile_assets().as_object().unwrap() {a["projectiles"].as_object_mut().unwrap().entry(key.clone()).or_insert_with(||asset.clone());}
        let persistent: Value=serde_json::from_str(crate::rule_data_str!("enemy_persistent_projectile_hosts_fields.json")).expect("persistent projectile assets");
        a["projectiles"].as_object_mut().unwrap().extend(persistent["projectiles"].as_object().unwrap().clone());
        for (key,asset) in crate::enemy_skill_binding_equipment_hosts::assets()["projectiles"].as_object().unwrap(){a["projectiles"].as_object_mut().unwrap().entry(key.clone()).or_insert_with(||asset.clone());}
        for (key,asset) in crate::enemy_headshot_payload_hosts::projectile_assets().as_object().unwrap() {a["projectiles"].as_object_mut().unwrap().entry(key.clone()).or_insert_with(||asset.clone());}
        for (key,asset) in crate::enemy_attack_spatial_timing_payload_hosts::assets()["projectiles"].as_object().unwrap() {
            // Chain assets share the existing payload host; scatter keeps its special delivery.
            if asset["components"].as_array().is_some_and(|cs|cs.iter().any(|c|c["class"]=="ChainedSelector")) {
                a["projectiles"].as_object_mut().unwrap().entry(key.clone()).or_insert_with(||asset.clone());
            }
        }
        for (key,asset) in crate::projectile_stop_buffs::projectiles() {a["projectiles"].as_object_mut().unwrap().entry(key.clone()).or_insert_with(||asset.clone());}
        a
    })
}
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Circle(Fp),
    Box(Fp, Fp),
    CrossBox(Fp, Fp),
    Grid(Vec<(i32, i32)>),
    Trace,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Motion {
    Stationary,
    Attach { follow: bool },
    Travel,
    /// The landed patch holds its impact position until lifetime expiry.
    Landing,
    Ray,
    Orbit { radius: Fp, speed: f64 },
}
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub key: String,
    pub extra: Option<Arc<crate::projectile_stop_buffs::Plan>>,
    pub motion: Motion,
    pub shape: Shape,
    pub filter: Option<TargetFilter>,
    pub profession_mask:i64,
    pub speed: Fp,
    pub delay: Fp,
    pub life: Option<Fp>,
    pub interval: Option<Fp>,
    pub first: Fp,
    pub max_hits: Option<u32>,
    pub total_limit: bool,
    pub stop_hit: bool,
    pub stop_source: bool,
    pub stop_target: bool,
    pub repeat: bool,
    pub keep: Fp,
    pub detach: bool,
    pub detach_leave: bool,
    pub aura: bool,
    pub trace_reach: bool,
    pub select_post: i64,
    pub select_max: usize,
    pub contact: bool,
    pub stop_only: bool,
    pub actions: Vec<Op>,
    pub count: u32,
    pub arc: bool,
    pub attachments: bool,
    pub buffs: bool,
    pub detonate: bool,
    pub splash: Option<(Shape, TargetFilter)>,
    pub stop_circuit: bool,
    pub reach_on_expiry: bool,
    pub linked: bool,
    pub chain: Option<(usize,Fp)>,
    pub chain_exclude_owner: bool,
    pub hit_actions: Option<Vec<Op>>,
    pub reach_children: Vec<Arc<Plan>>,
    pub no_damage: bool,
    pub managed: bool,
    pub aura_after_reach: bool,
    pub landed_life: Option<Fp>,
}
fn num(f: &Value, k: &str) -> Result<f64, String> {
    f[k].as_f64()
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("projectile {k} missing"))
}
fn yes(f: &Value, k: &str) -> bool {
    f[k] == 1 || f[k] == true
}
fn compile_shape(
    asset: &Value,
    hit: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Shape, String> {
    let path = hit["_rangeToLoad"]["$ref"]
        .as_str()
        .and_then(|r| r.rsplit_once('#'))
        .map(|x| x.0);
    let rows = asset["components"]
        .as_array()
        .ok_or("projectile components missing")?;
    if let Some(path) = path {
        if let Some(r) = rows
            .iter()
            .find(|c| c["go_path"] == path && c["class"] == "ConstBoxRange")
        {
            let id = r["fields"]["_rangeId"]
                .as_str()
                .ok_or("projectile grid id missing")?;
            let grids = assets()["ranges"][id]
                .as_array()
                .ok_or_else(|| format!("projectile grid {id} missing"))?;
            return Ok(Shape::Grid(
                grids
                    .iter()
                    .map(|g| {
                        Ok((
                            g["row"].as_i64().ok_or("grid row missing")? as i32,
                            g["col"].as_i64().ok_or("grid col missing")? as i32,
                        ))
                    })
                    .collect::<Result<_, String>>()?,
            ));
        }
    }
    let collider = asset["colliders"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.iter())
        .find(|(p, _)| path.is_none_or(|want| p.as_str() == want))
        .map(|(_, v)| v)
        .ok_or("projectile collider missing")?;
    if collider["enabled"] != 1 || collider["offset"] != serde_json::json!([0., 0.]) {
        return Err("projectile collider offset/disabled branch unsupported".into());
    }
    let scale = if rows.iter().any(|c| {
        c["class"] == "CircleRange"
            && path.is_none_or(|p| c["go_path"] == p)
            && yes(&c["fields"], "_scaleble")
    }) {
        bb("projectile_range").unwrap_or(1.)
    } else {
        1.
    };
    match collider["class"].as_str() {
        Some("CircleCollider2D") => Ok(Shape::Circle(Fp::from_data(
            bb("projectile_range").unwrap_or(num(collider, "radius")? * scale),
        ))),
        Some("BoxCollider2D") => {
            let x = Fp::from_data(collider["size"][0].as_f64().ok_or("box width missing")? / 2.);
            let y = Fp::from_data(collider["size"][1].as_f64().ok_or("box height missing")? / 2.);
            Ok(if asset["text_cross"] == true {
                Shape::CrossBox(x, y)
            } else {
                Shape::Box(x, y)
            })
        }
        _ => Err("projectile collider type unsupported".into()),
    }
}
/// [STUB ] Only these projected movement/behaviour branches are
/// hosted. Other behaviour classes retain their ordinary explicit refusal.
pub(crate) fn compile(
    key: &str,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Option<Arc<Plan>>, String> {
    let asset = &assets()["projectiles"][key];
    if asset.is_null() {
        return Ok(None);
    }
    let cs = asset["components"]
        .as_array()
        .ok_or("projectile components missing")?;
    // Keep pre-existing specialised tile/harpoon hosts in charge of their assets.
    if cs.iter().any(|c| {
        !matches!(
            c["class"].as_str(),
            Some(
                "SimpleProjectile" | "LassoProjectile" | "HarpoonMovement" | "HarpoonRenderer"
                    | "ChainedSelector" | "ChainLightningHitBehaviour" | "ChainLightningEffectBehaviour"
                    | "HitBehaviour"
                    | "SelectorHitBehaviour"
                    | "PhysicsRange"
                    | "CircleRange"
                    | "ConstBoxRange"
                    | "AdvancedSelector"
                    | "AttachToTarget"
                    | "FarthestPointMovement"
                    | "AdvancedMovement"
                    | "BombdMovement" | "ParacurveMovement"
                    | "EffectBehaviour"
                    | "ProjectileActionBehaviour"
                    | "AuraHitBehaviour"
                    | "RotateAroundMovement"
                    | "StopInMagicCircuitBehavior"
                    | "SectorFarthestPointMovement"
                    | "BoomerHitBehaviour"
                    | "EmptyRange"
                    | "ParallelGroupSelector"
                    | "AdvancedSelectorWithTagAndBuffKey"
            )
        )
    }) {
        return Ok(None);
    }
    let get = |class: &str| {
        cs.iter()
            .find(|c| c["class"] == class)
            .map(|c| &c["fields"])
    };
    if let Some(link)=get("LassoProjectile") {
        return compile_link(key,link,get("AttachToTarget"),get("HarpoonMovement"),bb).map(|p|Some(Arc::new(p)));
    }
    let simple = get("SimpleProjectile").ok_or("SimpleProjectile missing")?;
    if let Some(m)=get("ParacurveMovement") {
        // [STUB ParacurveMovement] Straight map-space flight; height is a
        // visual arc. Directional/predefined/return branches need a real Host.
        for flag in ["_useSourceDirection","_useTargetDirection","_useStartToTarget","_awayFromSourceAsDirection","_flyToTargetLocationOnly","_flyToPredefinedLocation","_comeBack"] {
            if m[flag].as_i64()!=Some(0) {return Err(format!("ParacurveMovement {flag} unsupported/missing"));}
        }
        if m["_onlyReachedInTime"].as_f64()!=Some(0.) || !matches!(m["_delayAfterReached"].as_i64(),Some(0|1)) {return Err("ParacurveMovement fixed arrival/hold branch unsupported".into());}
    }

    if !matches!(simple["_hitNumType"].as_i64(), Some(1 | 2)) {
        return Err("projectile hit-count mode unsupported/missing".into());
    }
    let controller = &simple["_actionController"];
    let extra=crate::projectile_stop_buffs::compile_controller(controller,bb,false)?;
    for key in ["_useSelfBlackboard"] {
        if yes(controller, key) {
            return Err(format!("projectile controller {key} unsupported"));
        }
    }
    for c in cs.iter().filter(|c| {
        matches!(
            c["class"].as_str(),
            Some("AdvancedMovement" | "FarthestPointMovement" | "SectorFarthestPointMovement")
        )
    }) {
        for key in ["_comeBack", "_useDynamicSpeed", "_addInertia"] {
            if yes(&c["fields"], key) {
                return Err(format!("projectile movement {key} unsupported"));
            }
        }
    }
    let mut speed = Fp::ZERO;
    let mut delay = Fp::ZERO;
    let motion = if let Some(m) = get("AttachToTarget") {
        delay = Fp::from_data(num(m, "_delayToStart")?);
        Motion::Attach {
            follow: yes(m, "_followTarget") || yes(m, "_keepUpdate"),
        }
    } else if let Some(m) = get("RotateAroundMovement") {
        Motion::Orbit {
            radius: Fp::from_data(num(m, "_projectileAroundRadius")?),
            speed: num(m, "_aroundSpeed")?,
        }
    } else if let Some(m) = get("FarthestPointMovement")
        .or_else(|| get("SectorFarthestPointMovement"))
        .or_else(|| get("AdvancedMovement"))
        .or_else(|| get("ParacurveMovement"))
        .or_else(|| get("BombdMovement"))
    {
        speed = Fp::from_data(num(m, "_speed")?);
        if speed <= Fp::ZERO {
            return Err(format!("projectile {key} speed invalid"));
        }
        delay=if let Some(para)=get("ParacurveMovement") {if yes(para,"_delayAfterReached"){Fp::ZERO}else{Fp::from_data(num(m,"_delayTime")?)}}else{Fp::from_data(num(m,"_delayToStart")?)};
        if get("FarthestPointMovement").is_some() || get("SectorFarthestPointMovement").is_some() {
            Motion::Ray
        } else if get("ParacurveMovement").is_some_and(|m|yes(m,"_delayAfterReached")) {
            Motion::Landing
        } else if get("AuraHitBehaviour").is_some() && yes(m,"_clearTraceTargetWhenReached") {Motion::Landing} else {Motion::Travel}
    } else if (yes(simple, "_alwaysReachInTheEnd") || yes(simple,"_alwaysHitTraceTargetInTheEnd")) && simple["_lifeTimeType"] == 1 {
        // No movement component: actual reach is produced by lifetime expiry.
        delay = Fp::from_data(num(simple, "_lifeTime")?);
        Motion::Stationary
    } else {
        return Ok(None);
    };
    let life = if let Some(m)=get("AttachToTarget").filter(|m|yes(m,"_immediatelyReach")&&yes(m,"_delayAfterReached")) {Some(Fp::from_data(num(m,"_delayTime")?))} else if simple["_lifeTimeType"]==0 {Some(Fp::from_data(num(simple,"_lifeTime")?))} else if yes(simple, "_getLifeTimeFromBB") {
        Some(Fp::from_data(
            bb("projectile_life_time")
                .or_else(|| bb("duration"))
                .ok_or("projectile lifetime blackboard missing")?,
        ))
    } else {
        match simple["_lifeTimeType"].as_i64() {
            Some(1) => Some(Fp::from_data(num(simple, "_lifeTime")?)),
            Some(2) => None,
            _ => return Err("projectile lifetime type unsupported".into()),
        }
    };
    let chain = if get("ChainLightningHitBehaviour").is_some() {
        let selector=get("ChainedSelector").ok_or("chain selector missing")?;
        let hit=get("ChainLightningHitBehaviour").unwrap();
        if ["_hitPasserby","_exceptTraceTarget","_onlyCheckHitWhenStop","_waitFirstPeriod"].iter().any(|k|yes(hit,k))
            || !hit["_freeJumpValidator"].is_null() || !hit["_atkScaleUpValidator"].is_null()
            || yes(selector,"_fixAllowRepetitionIfNoTarget") {
            return Err("chain contact/repetition/validator branch not hosted".into());
        }
        let count=bb(if yes(selector,"_useChainPrefix") {"chain.max_target"}else{"max_target"}).ok_or("chain count missing")?;
        let scale=bb(if yes(hit,"_useChainPrefix") {"chain.atk_scale"}else{"atk_scale"}).ok_or("chain scale missing")?;
        if count<1. || count.fract()!=0. || scale<0. {return Err("chain operands invalid".into());}
        Some((count as usize,Fp::from_data(scale)))
    }else{None};
    let aura = get("AuraHitBehaviour");
    let selector = get("SelectorHitBehaviour").or_else(|| get("BoomerHitBehaviour"));
    let hit = get("HitBehaviour").or(aura);
    let mut profession_mask=0;
    let (shape, mut filter, interval, first) = if let Some(h)=get("ChainLightningHitBehaviour") {
        let selector=get("ChainedSelector").ok_or("chain selector missing")?;
        (compile_shape(asset,h,bb)?,Some(TargetFilter {same_side:selector["_targetSide"]==1,side_any:selector["_targetSide"]==3 || selector["_targetSide"]==7,motion:selector["_targetMotion"].as_i64().ok_or("chain motion missing")?,category:selector["_targetCategory"].as_i64().ok_or("chain category missing")?,tf:!yes(selector,"_ignoreTargetFree"),atf:true, selective: None }),None,Fp::ZERO)
    }else if let Some(h) = selector {
        let reference = h["_selector"]["$ref"]
            .as_str()
            .ok_or("projectile selector reference missing")?;
        let path = reference
            .rsplit_once('#')
            .ok_or("projectile selector identity missing")?
            .0;
        let s = cs
            .iter()
            .find(|c| c["go_path"] == path && c["class"] == "AdvancedSelector")
            .map(|c| &c["fields"]);
        let (sh, filter) = if let Some(s) = s {
            let synthetic =
                serde_json::json!({"_rangeToLoad":{"$ref":format!("{path}#PhysicsRange")}});
            let sh = if let Some(range) = cs
                .iter()
                .find(|c| c["go_path"] == path && c["class"] == "ConstBoxRange")
            {
                compile_shape(
                    asset,
                    &serde_json::json!({"_rangeToLoad":{"$ref":format!("{}#ConstBoxRange",range["go_path"].as_str().unwrap())}}),
                    bb,
                )?
            } else {
                compile_shape(asset, &synthetic, bb)?
            };
            (sh, Some(selector_filter(s)?))
        } else if cs.iter().any(|c| c["class"] == "ParallelGroupSelector") {
            // Passerby bullets have a 0.3 contact sensor; the separate root
            // HitBehaviour is the explosion radius, not the collision radius.
            let c = cs
                .iter()
                .find(|c| c["class"] == "AdvancedSelector")
                .ok_or("passerby selector missing")?;
            let filter = selector_filter(&c["fields"])?;
            (
                compile_shape(
                    asset,
                    &serde_json::json!({"_rangeToLoad":{"$ref":format!("{}#CircleRange",c["go_path"].as_str().ok_or("passerby path missing")?)}}),
                    &|_| None,
                )?,
                Some(filter),
            )
        } else {
            return Err("projectile selector branch unsupported".into());
        };
        let delta = bb(h["_intervalBbKey"].as_str().unwrap_or("")).unwrap_or(num(h, "_interval")?);
        if delta <= 0. {
            return Err("projectile contact interval invalid".into());
        }
        let first = if yes(h, "_waitFirstPeriod") {
            let n = num(h, "_firstPeriod")?;
            if n < 0. {
                delta
            } else {
                n
            }
        } else {
            0.
        };
        (sh, filter, Some(Fp::from_data(delta)), Fp::from_data(first))
    } else if let Some(h) = hit {
        let c = Comp {
            class: "TargetValidator".into(),
            opts: std::collections::BTreeMap::from([(
                "_targetOptions".into(),
                h["_targetOptions"].clone(),
            )]),
            ..Default::default()
        };
        let (filter,profession,_)=crate::component::op_validator(&c)?;profession_mask=profession;
        (compile_shape(asset,h,bb)?,Some(filter),None,Fp::ZERO)
    } else {
        (Shape::Trace, None, None, Fp::ZERO)
    };
    if asset["text_all_sides"] == true {
        if let Some(filter) = &mut filter {
            filter.side_any = true;
            filter.motion = 3;
        }
    }
    let select = get("AdvancedSelector");
    let select_post = select.map_or(0, |s| s["_postFilter"].as_i64().unwrap_or(0));
    let select_max = select
        .filter(|s| yes(s, "_limitTargetNum"))
        .map_or(usize::MAX, |s| {
            bb(s["_maxTargetKey"].as_str().unwrap_or(""))
                .unwrap_or(s["_maxNum"].as_f64().unwrap_or(1.)) as usize
        });
    let contact = selector.is_some()
        || aura.is_some()
        || hit.is_some_and(|h| {
            !yes(h, "_onlyCheckHitWhenReachTarget") && !yes(h, "_onlyCheckHitWhenStop")
        });
    let mut actions = vec![];
    let mut hit_actions = None;
    let mut reach_children = vec![];
    for c in cs
        .iter()
        .filter(|c| c["class"] == "ProjectileActionBehaviour")
    {
        let f = &c["fields"];
        let v: Value = serde_json::from_str(f["_actions"]["SerializedState"].as_str().ok_or("projectile action body missing")?).map_err(|e|e.to_string())?;
        match f["_ev"].as_i64() {
            Some(0) if yes(f,"_overwriteActions") => {
                if hit_actions.is_some(){return Err("multiple projectile hit action overrides unsupported".into());}
                hit_actions=Some(crate::nodes::with_owner_side(true,||crate::nodes::compile_projectile_actions(&v,bb,strings))?);
            },
            Some(1) => {
                let mut ordinary=vec![];
                for node in v.as_array().ok_or("projectile reached actions missing")? {
                    if node["$type"].as_str().is_some_and(|s|s.ends_with("+EmitProjectileFromProjectile")) {
                        // [STUB EmitProjectileFromProjectile] Preserve source,
                        // launch position and the child asset's own hit actions.
                        if !node["_emitOffsetBbKey"].is_null(){return Err("child projectile offset not hosted".into());}
                        let child=node["_projectileKey"].as_str().ok_or("child projectile key missing")?;
                        reach_children.push(compile(child,bb,strings)?.ok_or_else(||format!("child projectile {child} Host missing"))?);
                    }else{ordinary.push(node.clone());}
                }
                actions.extend(crate::nodes::with_owner_side(true,||crate::nodes::compile_projectile_actions(&Value::Array(ordinary),bb,strings))?);
            },
            _=>return Err("projectile action event/override unsupported".into()),
        }
    }
    let max_hits = if simple["_hitNumType"] == 1 {
        let n = if yes(simple, "_getMaxHitNumFromBB") {
            bb(simple["_maxHitNumBBKey"]
                .as_str()
                .ok_or("hit limit key missing")?)
            .ok_or("hit limit value missing")?
        } else {
            num(simple, "_maxHitNum")?
        };
        Some(
            u32::try_from(n as i64)
                .ok()
                .filter(|n| *n > 0)
                .ok_or("projectile hit limit invalid")?,
        )
    } else {
        None
    };
    let splash = if get("BoomerHitBehaviour").is_some() {
        let hit = get("HitBehaviour").ok_or("explosive projectile splash missing")?;
        let c = Comp {
            class: "TargetValidator".into(),
            opts: std::collections::BTreeMap::from([(
                "_targetOptions".into(),
                hit["_targetOptions"].clone(),
            )]),
            ..Default::default()
        };
        Some((
            compile_shape(asset, hit, bb)?,
            crate::component::target_filter(&c)?,
        ))
    } else {
        None
    };
    let controller = &simple["_actionController"];
    Ok(Some(Arc::new(Plan {
        key: key.into(),
        extra,
        motion:motion.clone(),
        shape,
        filter,
        profession_mask,
        speed,
        delay,
        life,
        interval,
        first,
        max_hits,
        total_limit: simple["_hitNumType"] == 1,
        stop_hit: (yes(simple, "_stopAfterMaxHit") || yes(simple, "_stopAfterFirstHit")) && !(matches!(motion,Motion::Landing) && simple["_hitNumType"]==2),
        stop_source: yes(simple, "_stopWhenSourceInvalid"),
        stop_target: get("AttachToTarget")
            .is_some_and(|m| yes(m, "_stopIfTargetDead") || yes(m, "_stopIfTargetDisappeared")),
        repeat: yes(simple, "_canHitSameTargetMultipleTimes") || selector.is_some() || matches!(motion,Motion::Landing) && num(simple,"_keepAlreadyHitTime")?>0.,
        keep: Fp::from_data(num(simple, "_keepAlreadyHitTime")?),
        detach: yes(controller, "_detachAllBuffsWhenStopped"),
        detach_leave: yes(controller, "_detachBuffsWhenTargetLeave"),
        aura: aura.is_some(),
        select_post,
        select_max,
        trace_reach: yes(simple, "_alwaysHitTraceTargetInTheEnd")
            || yes(simple, "_alwaysHitTraceTargetWhenReached"),
        contact,
        stop_only: hit.is_some_and(|h| yes(h, "_onlyCheckHitWhenStop")),
        actions,
        count: 1,
        arc: false,
        detonate: get("BoomerHitBehaviour").is_some(),
        splash,
        stop_circuit: get("StopInMagicCircuitBehavior").is_some(),
        // A timed attached charge has no immediate reach producer.
        linked: false,
        chain,
        chain_exclude_owner:get("ChainedSelector").is_some_and(|s|yes(s,"_excludeOwner")),
        hit_actions, reach_children,
        // [STUB AdvancedMovement] "留下持续燃烧的火焰": the skill's
        // projectile_delay_time holds the landed field; travel has its own timeout.
        landed_life:if matches!(motion,Motion::Landing) && aura.is_some(){Some(Fp::from_data(bb("projectile_delay_time").filter(|v|v.is_finite()&&*v>0.).ok_or("aura landed duration missing/invalid")?))}else{None},
        no_damage:aura.is_some_and(|a|yes(a,"_hitTargetNoDamage")),
        managed:yes(simple,"_managedBySource"),
        aura_after_reach:aura.is_some_and(|a|yes(a,"_onlyCheckHitWhenReachTarget")),
        reach_on_expiry: get("AttachToTarget").is_some_and(|m| !yes(m,"_checkReached") && !yes(m,"_immediatelyReach")),
        attachments: !yes(controller, "_excludeAttachments") && !yes(controller, "_dontAddBuffs"),
        buffs: !yes(controller, "_dontAddBuffs"),
    })))
}
pub(crate) fn ability(
    a: &Comp,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Option<Arc<crate::enemy_special_ranged_hosts::Delivery>>, String> {
    if !matches!(
        a.class.as_str(),
        "RangedAttack"
            | "MultiRangedAttack"
            | "CrossRangedAttack"
            | "NoTargetRangedAttack"
            | "RangedAttackWithProjectilesRotatingAround"
    ) {
        return Ok(None);
    }
    let Some(mut payload) = compile(a.opt_str("_projectileKey"), bb, strings)? else {
        return Ok(None);
    };
    let p = Arc::make_mut(&mut payload);
    if a.class == "CrossRangedAttack" {
        p.count = if a.opt_i64("_useEightDirections") != 0 {
            8
        } else {
            4
        };
        p.arc = true;
    }
    if a.class == "NoTargetRangedAttack" {
        p.count = u32::try_from(a.opt_i64("_projectileNum"))
            .ok()
            .filter(|n| *n > 0)
            .ok_or("sector projectile count missing")?;
        p.arc = true;
    }
    if a.class == "RangedAttackWithProjectilesRotatingAround" {
        if let Motion::Orbit { radius, .. } = &mut p.motion {
            // [STUB RangedAttackWithProjectilesRotatingAround] The owning
            // ability supplies its radius operand to the rotating fragment.
            *radius = Fp::from_data(bb(a.opt_str("_radiusKey")).unwrap_or(a.opt_f64("_radius")));
        }

        p.count = bb(a.opt_str("_initCountKey")).unwrap_or(a.opt_i64("_initCount") as f64) as u32;
        if p.count == 0 {
            return Err("orbit projectile count invalid".into());
        }
    }
    Ok(Some(Arc::new(
        crate::enemy_special_ranged_hosts::Delivery {
            payload: Some(payload),
            contact: false,
            lifetime: None,
            splash_filter: None,
            speed: Fp::ZERO,
            flight_time: None,
            radius: None,
            splash: false,
            grid: None,
            offset: Fp::ZERO,
            tile_actions: vec![],
            cross: a.class == "CrossRangedAttack" || a.class == "NoTargetRangedAttack",
            eight: false,
            length: Fp::ZERO,
            charge: None,
            resistance: vec![],
            line_filter: None,
            main_target: false,
            attack_type: crate::damage_context::SourceAttackType::parse(
                a.opts
                    .get("_attackType")
                    .ok_or("payload attack type missing")?,
            )?,
            attachments: false,
        },
    )))
}

fn selector_filter(s: &Value) -> Result<TargetFilter, String> {
    let n = |key: &str| {
        s[key]
            .as_i64()
            .ok_or_else(|| format!("projectile selector {key} missing"))
    };
    let side = n("_targetSide")?;
    Ok(TargetFilter {
        same_side: side == 1,
        side_any: side == 3 || side == 7,
        motion: n("_targetMotion")?,
        category: n("_targetCategory")?,
        tf: n("_ignoreTargetFree")? == 0,
        atf: n("_ignoreAllyTargetFree")? == 0,
     selective: None, })
}

pub(crate) fn owns(_p: &crate::prefab::EnemyPrefab, path: &str) -> bool {
    let enemy = path.split('/').next().unwrap_or("");
    assets()["enemies"][enemy]
        .as_array()
        .into_iter()
        .flatten()
        .any(|r| {
            r["path"] == path
                && matches!(
                    r["class"].as_str(),
                    Some(
                        "RangedAttack" | "Heal"
                            | "MultiRangedAttack"
                            | "CrossRangedAttack"
                            | "NoTargetRangedAttack"
                            | "RangedAttackWithProjectilesRotatingAround"
                    )
                )
        })
}

/// [STUB LassoProjectile] Linked payloads repeat at the authored hit memory
/// interval (or explicit interval board) and end with their owning cast.
fn compile_link(key:&str,link:&Value,attach:Option<&Value>,harpoon:Option<&Value>,bb:&dyn Fn(&str)->Option<f64>)->Result<Plan,String>{
    if !yes(link,"_keepHitTarget") || link["_maxHitTimes"]!=-1 {return Err("linked retarget/limited-hit branch not hosted".into());}
    let interval=bb("interval").unwrap_or(num(link,"_keepAlreadyHitTime")?);
    if interval<=0. {return Err("linked projectile interval invalid".into());}
    let life=Fp::from_data(bb("hit_duration").unwrap_or(num(link,"_linkDuration")?));
    let (motion,speed)=if attach.is_some(){(Motion::Attach{follow:true},Fp::ZERO)}else{
        (Motion::Travel,Fp::from_data(num(harpoon.ok_or("linked movement missing")?,"_speed")?))
    };
    Ok(Plan{key:key.into(),extra:crate::projectile_stop_buffs::compile_controller(&link["_actionController"],bb,false)?,motion,shape:Shape::Trace,filter:None,profession_mask:0,speed,delay:Fp::ZERO,
        life:Some(life),interval:Some(Fp::from_data(interval)),first:Fp::ZERO,max_hits:None,total_limit:false,
        stop_hit:false,stop_source:true,stop_target:true,repeat:true,keep:Fp::from_data(interval),
        detach:yes(&link["_actionController"],"_detachAllBuffsWhenStopped"),detach_leave:false,aura:false,
        trace_reach:true,select_post:0,select_max:usize::MAX,contact:false,stop_only:false,actions:vec![],count:1,
        arc:false,attachments:true,buffs:true,detonate:false,splash:None,stop_circuit:false,reach_on_expiry:false,
        linked:true,chain:None,chain_exclude_owner:false,hit_actions:None,reach_children:vec![],no_damage:false,managed:false,aura_after_reach:false,landed_life:None})
}
