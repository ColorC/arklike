//! [STUB PassiveAttachmentAbility/PassiveBuffAbility/AppearTalent]
//! Shared authored attachment data and literal lifecycle hosts.
pub(crate) fn merge_fields(fields: &mut crate::enemy_casting_buff::FieldFile) {
    let incoming: crate::enemy_casting_buff::FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_passive_attachment_appearance_hosts_fields.json"))
    .expect("passive attachment and appearance fields");
    for (key, components) in incoming.enemies {
        // Merge exact component identities; sibling hosts retain their own fields.
        let current = fields.enemies.entry(key).or_default();
        for component in components {
            current.retain(|old| old.component_index != component.component_index);
            current.push(component);
        }
    }
    fields.templates.extend(incoming.templates);
    for (key, clips) in incoming.animations {
        fields.animations.entry(key).or_default().extend(clips);
    }
}

/// [STUB AppearTalent/Ability.AddPassiveBuffs] Owner passives attach once on
/// the ordinary component lifecycle. Their Buff graphs retain trigger/removal events.
pub(crate) fn bind_passives(
    t: &crate::data::EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
    out: &mut crate::component::CompPlan,
) {
    use crate::component::{CAbility, CKind};
    for a in p.comps.iter().filter(|c| c.class == "PassiveBuffAbility") {
        if !owns_passive(&a.path, &a.class) {
            continue;
        }
        if p.at(&a.path).any(|c| {
            !matches!(
                c.class.as_str(),
                "PassiveBuffAbility" | "Talent" | "AppearTalent"
            )
        }) {
            continue;
        }
        if a.opt_i64("_ignoreIfOwnerDead") != 0 || a.opt_i64("_forceAsDmgOrHealAbility") != 0 {
            continue;
        }
        let board = crate::enemy_casting_buff::board(t, &a.path);
        let bb = |key: &str| {
            board
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| *v)
        };
        let _strings = crate::component::AbilityBbStr::set(
            crate::enemy_casting_buff::board_strings(t, &a.path),
        );
        let bound = a
            .buffs
            .get("_buffs")
            .into_iter()
            .flatten()
            .map(|b| crate::enemy_casting_buff::bind_literal(b, &bb, true, true))
            .filter_map(Result::transpose)
            .collect::<Result<Vec<_>, _>>();
        let buffs = match bound {
            Ok(v) => v,
            Err(why) => {
                out.refused
                    .retain(|r| !r.starts_with(&format!("{}:PassiveBuffAbility (", a.path)));
                out.refused
                    .push(format!("{}:PassiveBuffAbility ({why})", a.path));
                continue;
            }
        };
        if buffs.is_empty() {
            continue;
        }
        let mode = p
            .comps
            .iter()
            .find(|c| c.kind == "unit")
            .and_then(|c| c.opts.get("_modes"))
            .and_then(|v| v.as_array())
            .and_then(|ms| {
                ms.iter().position(|r| {
                    r["$ref"]
                        .as_str()
                        .and_then(|r| r.rsplit_once('#'))
                        .is_some_and(|(root, _)| a.path.starts_with(&format!("{root}/")))
                })
            })
            .map(|m| m as u8);
        out.abilities
            .retain(|old| old.path != a.path || old.class != a.class);
        out.abilities.push(CAbility {
            skill_inactive: false,
            toggle_group: None,
            alias: a
                .alias
                .clone()
                .unwrap_or_else(|| a.path.rsplit('/').next().unwrap_or("").into()),
            selector: None,
            path: a.path.clone(),
            class: a.class.clone(),
            kind: CKind::Passive { buffs },
            talent: true,
            mode,
        });
        out.refused
            .retain(|r| !r.starts_with(&format!("{}:PassiveBuffAbility (", a.path)));
        if let Some(tc) = p.at(&a.path).find(|c| c.kind == "talent") {
            let family = tc.opt_str("_overwriteTalentKey");
            let family = if family.is_empty() {
                a.path.rsplit('/').next().unwrap_or("")
            } else {
                family
            };
            out.owned_families.insert(family.to_ascii_lowercase());
        }
    }
}

pub const NODE_KINDS: &[&str] = &[
    "CheckBlockerContainsBuff",
    "FinishGame",
    "ModifyAttributeDataRangeOverride",
    "LogExtraBattleInfoInstId",
    "RewriteTileOptionsInRange",
];
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    ShiningReach {
        smoke: std::sync::Arc<crate::selector_runtime::SelectorSpec>,
        victims: std::sync::Arc<crate::selector_runtime::SelectorSpec>,
        buffs: Vec<crate::nodes::ChildBuff>,
        scale: crate::fp::Fp,
    },
    Tiles {
        source: crate::nodes::Role,
        grid: Vec<(i32, i32)>,
        restore: bool,
        build: Option<u8>,
    },
    Finish {
        win: bool,
    },
    Range {
        target: crate::nodes::Role,
        attr: crate::attributes::Attr,
        min: crate::nodes::BbRef,
        max: crate::nodes::BbRef,
        clear: bool,
        refresh: bool,
    },
    InstanceLog {
        target: crate::nodes::Role,
        key: String,
    },
    Blocker {
        target: crate::nodes::Role,
        keys: Vec<String>,
        all: bool,
    },
}
pub(crate) fn node(
    v: &serde_json::Value,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Node, String> {
    match v["$type"]
        .as_str()
        .unwrap_or("")
        .split(',')
        .next()
        .unwrap_or("")
        .rsplit('+')
        .next()
        .unwrap_or("")
    {
        "RewriteTileOptionsInRange" => {
            if v["_nightMode"] == true || v["_advancedBuildableMask"] != "DEFAULT" {
                return Err("tile range mask/night branch unsupported".into());
            }
            let id = v["_rangeId"].as_str().ok_or("tile range missing")?;
            return Ok(Node::Tiles {
                source: crate::nodes::role(&v["_sourceType"], "tile source")?,
                grid: appearance_grid(id).ok_or("tile grid missing")?.clone(),
                restore: v["_restoreTileOptions"] == true,
                build: if v["_buildableChange"] == true {
                    Some(match v["_buildableType"].as_str() {
                        Some("NONE") => 0,
                        Some("MELEE") => 1,
                        Some("RANGED") => 2,
                        Some("ALL") => 3,
                        _ => return Err("tile build type unsupported".into()),
                    })
                } else {
                    None
                },
            });
        }
        "FinishGame" => {
            return Ok(Node::Finish {
                win: match v["_gameResult"].as_str() {
                    Some("LOSE") => false,
                    Some("WIN") => true,
                    _ => return Err("FinishGame result unsupported".into()),
                },
            })
        }
        "ModifyAttributeDataRangeOverride" => {
            return Ok(Node::Range {
                target: crate::nodes::role(&v["_targetType"], "range owner")?,
                attr: v["_attributeType"]
                    .as_str()
                    .and_then(|v| crate::attributes::Attr::from_bb_key(&v.to_ascii_lowercase()))
                    .ok_or("range attribute unsupported")?,
                min: crate::nodes::bbref(v["_minValueKey"].as_str().unwrap_or(""), bb),
                max: crate::nodes::bbref(v["_maxValueKey"].as_str().unwrap_or(""), bb),
                clear: v["_doClear"] == true,
                refresh: v["_refresh"] == true,
            })
        }
        "LogExtraBattleInfoInstId" => {
            return Ok(Node::InstanceLog {
                target: crate::nodes::role(&v["_target"], "log owner")?,
                key: v["_key"].as_str().ok_or("instance log key missing")?.into(),
            })
        }
        _ => {}
    }

    if v["_loadFromBlackboard"] == true || v["_checkBuffSource"] == true {
        return Err("blocker buff source/board branch unsupported".into());
    }
    Ok(Node::Blocker {
        target: crate::nodes::role(&v["_targetType"], "blocker owner")?,
        keys: v["_buffKeys"]
            .as_array()
            .ok_or("blocker keys missing")?
            .iter()
            .map(|k| {
                k.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| "blocker key invalid".to_string())
            })
            .collect::<Result<_, _>>()?,
        all: v["_isAND"] == true,
    })
}

/// [STUB ParacurveMovement/SelectorHitBehaviour] Shining's direct dependency
/// flies at the authored speed, disables matching smoke for the stated time,
/// and emits the instantaneous physical area packet at each selected smoke.
/// Vertical arc artwork does not alter the planar ordinary projectile flight.
pub(crate) fn appearance_delivery(
    t: &crate::data::EnemyTemplate,
    a: &crate::prefab::Comp,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Option<std::sync::Arc<crate::enemy_special_ranged_hosts::Delivery>>, String> {
    use crate::{
        enemy_projectile_payload_hosts::{Motion, Plan, Shape},
        fp::Fp,
        nodes::{ChildBuff, Op},
    };
    use std::sync::{Arc, OnceLock};
    static D: OnceLock<serde_json::Value> = OnceLock::new();
    let assets = D.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_passive_attachment_appearance_projectiles.json"))
        .expect("appearance projectiles")
    });
    let key = a.opt_str("_projectileKey");
    let Some(cs) = assets["projectiles"][key]["components"].as_array() else {
        return Ok(None);
    };
    let get = |name: &str| cs.iter().find(|c| c["class"] == name).map(|c| &c["fields"]);
    let Some(movement) = get("ParacurveMovement") else {
        return Ok(None);
    };
    if movement["_comeBack"] != 0 || movement["_flyToPredefinedLocation"] != 0 {
        return Err("appearance paracurve return/location unsupported".into());
    }
    let hit = get("SelectorHitBehaviour").ok_or("appearance selector-hit missing")?;
    if hit["_onlyCheckHitWhenReachTarget"] != 1 {
        return Err("appearance periodic selector-hit unsupported".into());
    }
    let reference = hit["_selector"]["$ref"]
        .as_str()
        .ok_or("appearance selector ref missing")?;
    let mut p = crate::prefab::EnemyPrefab::default();
    // Assumption: when the stage omits a projectile range override, the
    // AutoLoadBoxRange uses the caster's ordinary table range around impact.
    let range_id = strings("projectile_range");
    for raw in cs {
        let mut c = crate::prefab::comp_of(raw);
        if c.class == "AutoLoadBoxRange" {
            if let Some(id) = &range_id {
                c.class = "ConstBoxRange".into();
                c.opts.insert("_rangeId".into(), id.clone().into());
            } else {
                c.class = "GlobalRange".into();
                c.opts.clear();
            }
        }
        p.comps.push(c);
    }
    let holder = crate::prefab::Comp {
        opts: std::collections::BTreeMap::from([(
            "_selector".into(),
            serde_json::json!({"$ref":reference}),
        )]),
        ..Default::default()
    };
    let smoke = Arc::new({
        let mut selector = crate::selector_runtime::compile_selector(&p, &holder, bb)?;
        if let Some(id) = &range_id {
            selector.fixed_grid = Some(Arc::new(
                appearance_grid(id)
                    .ok_or("appearance range grid missing")?
                    .clone(),
            ));
        } else {
            selector.fixed_grid = None;
            selector.range = crate::component::CRange::Circle(t.range_radius);
        }
        selector
    });
    let action = get("ProjectileActionBehaviour").ok_or("appearance reached action missing")?;
    if action["_ev"] != 1 {
        return Err("appearance projectile action event unsupported".into());
    }
    let actions: serde_json::Value = serde_json::from_str(
        action["_actions"]["SerializedState"]
            .as_str()
            .ok_or("appearance actions missing")?,
    )
    .map_err(|e| e.to_string())?;
    let emit = &actions[0];
    let child = emit["_projectileKey"]
        .as_str()
        .ok_or("appearance child missing")?;
    let child_cs = assets["projectiles"][child]["components"]
        .as_array()
        .ok_or("appearance child asset missing")?;
    let child_get = |name: &str| {
        child_cs
            .iter()
            .find(|c| c["class"] == name)
            .map(|c| &c["fields"])
    };
    if child_get("AttachToTarget").is_none_or(|m| m["_immediatelyReach"] != 1) {
        return Err("appearance child delayed motion unsupported".into());
    }
    let options =
        &child_get("HitBehaviour").ok_or("appearance child hit missing")?["_targetOptions"];
    let grid_id = child_get("ConstBoxRange")
        .and_then(|v| v["_rangeId"].as_str())
        .ok_or("appearance child grid missing")?;
    let grid = assets["ranges"][grid_id]
        .as_array()
        .ok_or("appearance child grid unprojected")?
        .iter()
        .map(|v| {
            Ok((
                v[0].as_i64().ok_or("grid row")? as i32,
                v[1].as_i64().ok_or("grid col")? as i32,
            ))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let victims = Arc::new(crate::selector_runtime::SelectorSpec {
        fixed_grid: Some(Arc::new(grid)),
        class: "AdvancedSelector".into(),
        range: crate::component::CRange::OwnerRange,
        range_path: child.into(),
        self_only: false,
        host_only: false,
        tile_only: false,
        side: options["targetSide"]
            .as_i64()
            .ok_or("appearance side missing")?,
        motion: options["targetMotion"]
            .as_i64()
            .ok_or("appearance motion missing")?,
        category: options["targetCategory"]
            .as_i64()
            .ok_or("appearance category missing")?,
        ignore_target_free: false,
        force_ignore_camouflage: true,
        target_free_exempt: if options["ignoreTargetFree"] == 1
            && options["onlyIgnoreSomeOfTargetFreeCase"] == 1
            && options["abnormalFlag"] == 9
        {
            crate::buff::ABN_INVISIBLE
        } else {
            0
        },
        ignore_ally_target_free: false,
        ignore_heal_free: false,
        ignore_motion: false,
        exclude_owner: false,
        filter: Default::default(),
        post: 0,
        max: usize::MAX,
        secondary: None,
        height: None,
        block_cnt_limit: None,
        post_class: None,
    });
    let damage = &emit["_actions"][0];
    if damage["_damageType"] != "PHYSICAL" {
        return Err("appearance child damage type unsupported".into());
    }
    let scale = bb(damage["_atkScaleVar"]
        .as_str()
        .ok_or("appearance damage key missing")?)
    .or_else(|| damage["_defaultAtkScale"].as_f64())
    .ok_or("appearance damage scale missing")?;
    let buffs = a
        .buffs
        .get("_activeBuffs")
        .into_iter()
        .flatten()
        .map(|b| {
            crate::enemy_casting_buff::bind_literal(b, bb, true, true).and_then(|b| {
                b.map(|b| ChildBuff(Arc::new(b)))
                    .ok_or_else(|| "appearance active Buff missing".into())
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    if buffs.len() != 1 || buffs[0].0.life.is_none_or(|d| d <= Fp::ZERO) {
        return Err("appearance smoke-disable duration unsupported".into());
    }
    let speed = movement["_speed"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.)
        .ok_or("appearance projectile speed missing")?;
    let life = get("SimpleProjectile")
        .and_then(|s| s["_lifeTime"].as_f64())
        .ok_or("appearance projectile life missing")?;
    let payload = Arc::new(Plan {
        key: key.into(),
        extra:crate::projectile_stop_buffs::compile_controller(&get("SimpleProjectile").ok_or("appearance projectile missing")?["_actionController"],bb,false)?,
        motion: Motion::Travel,
        shape: Shape::Trace,
        filter: None,
        // Carrier has no contact hits; the authored child selector owns its victims.
        profession_mask: 0,
        speed: Fp::from_data(speed),
        delay: Fp::ZERO,
        life: Some(Fp::from_data(life)),
        interval: None,
        first: Fp::ZERO,
        max_hits: None,
        total_limit: false,
        stop_hit: false,
        stop_source: false,
        stop_target: false,
        repeat: false,
        keep: -Fp::ONE,
        detach: false,
        detach_leave: false,
        aura: false,
        trace_reach: false,
        select_post: 0,
        select_max: 0,
        contact: false,
        stop_only: false,
        actions: vec![Op::PassiveAppearance(Box::new(Node::ShiningReach {
            smoke,
            victims,
            buffs,
            scale: Fp::from_data(scale),
        }))],
        count: 1,
        arc: false,
        attachments: false,
        buffs: false,
        detonate: false,
        splash: None,
        stop_circuit: false,
        reach_on_expiry: get("SimpleProjectile").is_some_and(|s|s["_alwaysReachInTheEnd"]==1),
        linked: false,
        chain: None,
        chain_exclude_owner: false,
        hit_actions:None,reach_children:vec![],no_damage:false,managed:false,aura_after_reach:false,landed_life:None,
    });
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
            cross: false,
            eight: false,
            length: Fp::ZERO,
            charge: None,
            resistance: vec![],
            line_filter: None,
            main_target: false,
            attack_type: crate::damage_context::SourceAttackType::parse(
                a.opts
                    .get("_attackType")
                    .ok_or("appearance attack type missing")?,
            )?,
            attachments: false,
        },
    )))
}

/// [STUB pshark_t[invisible_controller]] The sand controller owns the
/// salt movement state it grants; detaching that controller releases its state.
pub(crate) fn finish_owned_state(
    b: &crate::prefab::PrefabBuff,
    bound: &mut crate::component::CBuff,
) {
    if b.template != "pshark_t[invisible_controller]" {
        return;
    }
    fn own(ops: &mut [crate::nodes::Op]) {
        for op in ops {
            match op {
                crate::nodes::Op::CreateBuff {
                    derived,
                    finish_if_parent_done,
                    ..
                } => {
                    *derived = true;
                    *finish_if_parent_done = true;
                }
                crate::nodes::Op::IfElse { then, els, .. } => {
                    own(then);
                    own(els);
                }
                _ => {}
            }
        }
    }
    if let Some(g) = &mut bound.graph {
        for (_, ops) in &mut std::sync::Arc::make_mut(g).events {
            own(ops);
        }
    }
}

fn appearance_grid(id: &str) -> Option<&'static Vec<(i32, i32)>> {
    static G: std::sync::OnceLock<std::collections::BTreeMap<String, Vec<(i32, i32)>>> =
        std::sync::OnceLock::new();
    G.get_or_init(|| {
        serde_json::from_str::<serde_json::Value>(crate::rule_data_str!("enemy_passive_attachment_appearance_projectiles.json"))
        .unwrap()["ranges"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), serde_json::from_value(v.clone()).unwrap()))
            .collect()
    })
    .get(id)
}

fn owns_passive(path: &str, class: &str) -> bool {
    static P: std::sync::OnceLock<std::collections::BTreeSet<(String, String)>> =
        std::sync::OnceLock::new();
    P.get_or_init(|| {
        let fields: crate::enemy_casting_buff::FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_passive_attachment_appearance_hosts_fields.json"))
        .unwrap();
        fields
            .enemies
            .values()
            .flatten()
            .filter(|c| c.class == "PassiveBuffAbility")
            .map(|c| (c.path.clone(), c.class.clone()))
            .collect()
    })
    .contains(&(path.into(), class.into()))
}

/// [STUB AuraAbility/AutoLoadBoxRange] A source-projected range_id supplies
/// the shared grid aura. Group attachment still owns its on/off lifecycle.
pub(crate) fn prepare_auras(
    t: &crate::data::EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
    out: &mut crate::component::CompPlan,
) -> std::collections::BTreeSet<String> {
    let mut paths = std::collections::BTreeSet::new();
    for a in p.comps.iter().filter(|c| {
        c.class == "AuraAbility" && p.at(&c.path).any(|r| r.class == "AutoLoadBoxRange")
    }) {
        let strings = crate::enemy_casting_buff::board_strings(t, &a.path);
        let Some((_, id)) = strings
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("range_id"))
        else {
            continue;
        };
        let _strings = crate::component::AbilityBbStr::set(strings.clone());
        let board = crate::enemy_casting_buff::board(t, &a.path);
        let bb = |k: &str| {
            board
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(k))
                .map(|(_, v)| *v)
        };
        let mut normalized = p.clone();
        for r in &mut normalized.comps {
            if r.path == a.path && r.class == "AutoLoadBoxRange" {
                r.class = "ConstBoxRange".into();
                r.opts.insert("_rangeId".into(), id.clone().into());
            }
        }
        let Ok(kind) = crate::component::bind_physics_aura(&normalized, a, &bb, true, true) else {
            continue;
        };
        let Ok(binding) = crate::toggle_group::binding(p, a) else {
            continue;
        };
        out.abilities.push(crate::component::CAbility {
            skill_inactive: false,
            toggle_group: binding,
            alias: a.path.rsplit('/').next().unwrap_or("").into(),
            selector: None,
            path: a.path.clone(),
            class: a.class.clone(),
            kind,
            talent: true,
            mode: None,
        });
        paths.insert(a.path.clone());
    }
    paths
}
