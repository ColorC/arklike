//! [STUB RO4DLC2BounceEnemy/BounceEnemyPhysicalFeatureTalent]
//! Literal “碰触昔日道标后改变方向”; actual prefab fields and physic board.
use crate::{
    component::{CAbility, CBuff, CKind, CompPlan},
    data::EnemyTemplate,
    fp::Fp,
    nodes::{BbRef, Role},
    prefab::{EnemyPrefab, TemplateInfo},
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, OnceLock},
};
fn fields() -> &'static crate::enemy_casting_buff::FieldFile {
    static DATA: OnceLock<crate::enemy_casting_buff::FieldFile> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_bounce_physics_hosts_fields.json"))
        .expect("bounce fields")
    })
}
pub(crate) fn merge_fields(out: &mut crate::enemy_casting_buff::FieldFile) {
    for (key, cs) in &fields().enemies {
        let current = out.enemies.entry(key.clone()).or_default();
        for c in cs {
            current.retain(|old| old.component_index != c.component_index);
            current.push(crate::enemy_casting_buff::Fields {
                source_path_id: c.source_path_id,
                source_kind: c.source_kind.clone(),
                component_index: c.component_index,
                path: c.path.clone(),
                class: c.class.clone(),
                opts: c.opts.clone(),
                actions: c.actions.clone(),
            });
        }
    }
    out.templates.extend(fields().templates.clone());
}
pub(crate) fn template_info(key: &str) -> Option<&'static TemplateInfo> {
    fields().templates.get(key)
}
#[derive(Clone, Debug)]
pub struct Physical {
    pub friction: Fp,
    pub restitution: Fp,
    pub damage_threshold: Fp,
    pub force: Fp,
    pub radius: f64,
    pub cannot_exit: bool,
}
#[derive(Clone, Debug)]
pub struct Collision {
    pub tile: bool,
    pub radius: f64,
    pub probe_radius: f64,
    pub frame_interval: f64,
    pub velocity_factor: Fp,
    pub enemy_mark: String,
    pub character_mark: String,
    pub boss_mark: String,
    pub buff: CBuff,
}
#[derive(Clone, Debug)]
pub struct Body {
    pub params: Arc<Physical>,
    pub velocity: (Fp, Fp),
    pub accumulated_damage: Fp,
    pub collisions: u64,
    pub last_frame: Option<u64>,
}
#[derive(Default)]
pub struct State {
    pub bodies: BTreeMap<u32, Body>,
    /// Bodies whose owner ran its Entity.OnTick this frame, in tick order;
    /// their physics step waits for the Physics2D.Simulate phase.
    pub due: Vec<u32>,
}
fn number(v: &Value, k: &str) -> Result<f64, String> {
    v[k].as_f64()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("bounce field {k} missing"))
}
fn text(v: &Value, k: &str) -> Result<String, String> {
    v[k].as_str()
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| format!("bounce field {k} missing"))
}
fn flag(v: &Value, k: &str) -> Result<bool, String> {
    match &v[k] {
        Value::Bool(x) => Ok(*x),
        Value::Number(x) if x.as_i64() == Some(0) => Ok(false),
        Value::Number(x) if x.as_i64() == Some(1) => Ok(true),
        _ => Err(format!("bounce flag {k} missing")),
    }
}
fn physical(t: &EnemyTemplate, p: &EnemyPrefab) -> Result<Physical, String> {
    let unit = p
        .comps
        .iter()
        .find(|c| c.class == "RO4DLC2BounceEnemy")
        .ok_or("bounce unit missing")?;
    let tc = p
        .comps
        .iter()
        .find(|c| c.class == "BounceEnemyPhysicalFeatureTalent")
        .ok_or("bounce physical talent missing")?;
    let prefix = tc
        .path
        .rsplit('/')
        .next()
        .ok_or("physical family missing")?;
    let get = |k: &str| {
        t.talent_bb
            .iter()
            .find(|(key, _, _)| key.eq_ignore_ascii_case(&format!("{prefix}.{k}")))
            .map(|(_, v, _)| *v)
            .filter(|v| v.is_finite() && *v >= 0.)
            .map(Fp::from_data)
            .ok_or_else(|| format!("physical blackboard {prefix}.{k} missing/invalid"))
    };
    for k in ["_actionsToSelfWhenCollide", "_actionsToTargetWhenCollide"] {
        let v = unit
            .opts
            .get(k)
            .and_then(|v| v["SerializedState"].as_str())
            .ok_or_else(|| format!("bounce {k} not extracted"))?;
        if v != "[]" {
            return Err(format!("bounce {k} not hosted"));
        }
    }
    static ASSETS: OnceLock<Value> = OnceLock::new();
    let assets = ASSETS.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_bounce_physics_hosts_fields.json"))
        .unwrap()
    });
    let rb = &assets["physics"][&t.prefab];
    if number(&rb["rigidbody2d"], "m_GravityScale")? != 0.
        || number(&rb["rigidbody2d"], "m_Mass")? != 1.
    {
        return Err("bounce unsupported gravity/mass".into());
    }
    Ok(Physical {
        friction: get("friction_factor")?,
        restitution: get("restitution_factor")?,
        damage_threshold: get("value")?,
        force: get("force")?,
        radius: number(&rb["physics_collider"], "radius")?,
        cannot_exit: unit.opt_i64("_canNotExit") != 0,
    })
}
/// Restore the native family through ordinary CAbility attachment and Buff graphs.
/// Validation is transactional: unknown fields/payloads keep their refusals.
pub(crate) fn bind_declared(t: &EnemyTemplate, p: &EnemyPrefab, out: &mut CompPlan) {
    if !p.comps.iter().any(|c| c.class == "RO4DLC2BounceEnemy") {
        return;
    }
    let result = (|| -> Result<_, String> {
        let params = physical(t, p)?;
        let mut abilities = Vec::new();
        for a in p.comps.iter().filter(|a| {
            a.kind == "ability"
                && matches!(
                    a.class.as_str(),
                    "RO4DLC2BounceAbility" | "PassiveBuffAbility"
                )
        }) {
            let board = crate::enemy_casting_buff::board(t, &a.path);
            let bb = |k: &str| {
                board
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(k))
                    .map(|(_, v)| *v)
            };
            let _strings = crate::component::AbilityBbStr::set(
                crate::enemy_casting_buff::board_strings(t, &a.path),
            );
            let kind = if a.class == "RO4DLC2BounceAbility" {
                let v = serde_json::to_value(&a.opts).unwrap();
                if !v["_selector"].is_null() {
                    return Err("bounce selector not supported".into());
                }
                let raw = crate::prefab::comp_of(
                    &serde_json::json!({"class":"PassiveBuffAbility","go_path":a.path,"fields":{"_buffs":[v["_buff"].clone()]}}),
                );
                let buff = raw
                    .buffs
                    .get("_buffs")
                    .and_then(|v| v.first())
                    .ok_or("bounce collision Buff missing")?;
                let buff = crate::enemy_casting_buff::bind_literal(buff, &bb, true, true)?
                    .ok_or("bounce collision Buff empty")?;
                let factor = bb(v["_velocityDecayFactorKey"]
                    .as_str()
                    .ok_or("bounce velocity key missing")?)
                .unwrap_or(number(&v, "_velocityDecayFactor")?);
                if factor < 0. || !factor.is_finite() {
                    return Err("bounce velocity factor invalid".into());
                }
                CKind::Bounce {
                    plan: Arc::new(Collision {
                        tile: flag(&v, "_dealTileCollision")?,
                        radius: {
                            let assets: Value = serde_json::from_str(crate::rule_data_str!("enemy_bounce_physics_hosts_fields.json"))
                            .unwrap();
                            let shape = assets["physics"][&t.prefab]["attached_colliders"]
                                .as_array()
                                .and_then(|cs| {
                                    cs.iter()
                                        .find(|c| c["go_path"].as_str() == Some(a.path.as_str()))
                                })
                                .ok_or("bounce trigger shape missing")?;
                            number(shape, "radius")?
                        },
                        probe_radius: number(&v, "_colliderRadius")?,
                        frame_interval: number(&v, "_frameInterval")?,
                        velocity_factor: Fp::from_data(factor),
                        enemy_mark: text(&v, "_sealEnemyBuffKey")?,
                        character_mark: text(&v, "_sealCharBuffKey")?,
                        boss_mark: text(&v, "_bossBuffKey")?,
                        buff,
                    }),
                }
            } else {
                let buffs = a
                    .buffs
                    .get("_buffs")
                    .ok_or("bounce passive Buffs missing")?
                    .iter()
                    .map(|b| crate::enemy_casting_buff::bind_literal(b, &bb, true, true))
                    .filter_map(Result::transpose)
                    .collect::<Result<Vec<_>, _>>()?;
                CKind::Passive { buffs }
            };
            abilities.push(CAbility {
                skill_inactive: false,
                toggle_group: None,
                alias: a
                    .opts
                    .get("_metadata")
                    .and_then(|v| v["namedAsAlias"].as_str())
                    .unwrap_or("")
                    .into(),
                selector: None,
                path: a.path.clone(),
                class: a.class.clone(),
                kind,
                talent: p.at(&a.path).any(|c| c.kind == "talent"),
                mode: None,
            });
        }
        Ok((params, abilities))
    })();
    match result {
        Ok((params, abilities)) => {
            let paths = abilities
                .iter()
                .map(|a| a.path.clone())
                .collect::<BTreeSet<_>>();
            out.abilities.retain(|a| !paths.contains(&a.path));
            out.refused
                .retain(|r| !paths.iter().any(|p| r.starts_with(&format!("{p}:"))));
            out.abilities.extend(abilities);
            out.bounce = Some(Arc::new(params));
            for (key, _, _) in &t.talent_bb {
                if [
                    "friction_factor",
                    "restitution_factor",
                    "value",
                    "force",
                    "direction",
                ]
                .iter()
                .any(|k| key.eq_ignore_ascii_case(&format!("physic.{k}")))
                {
                    out.consumed_keys.insert(key.clone());
                }
            }
        }
        Err(why) => out
            .refused
            .push(format!("{}:RO4DLC2BounceEnemy ({why})", t.prefab)),
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct ForceNode {
    pub target: Role,
    pub source: Role,
    pub direction: BbRef,
    pub directly: bool,
}
pub(crate) fn compile_force(
    v: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<ForceNode, String> {
    let key = text(v, "_directionKey")?;
    Ok(ForceNode {
        target: crate::nodes::role(&v["_target"], "bounce force target")?,
        source: crate::nodes::role(&v["_source"], "bounce force source")?,
        direction: if bb(&key).is_some() {
            crate::nodes::bbref_live(&key, bb)
        } else {
            BbRef::Lit(Some(0.))
        },
        directly: flag(v, "_applyForceDirectly")?,
    })
}
/// Map directions use the existing grid convention: right, up, left, down.
pub(crate) fn direction(n: i32) -> Option<(f64, f64)> {
    match n {
        0 => Some((1., 0.)),
        1 => Some((0., 1.)),
        2 => Some((-1., 0.)),
        3 => Some((0., -1.)),
        _ => None,
    }
}
pub(crate) fn cardinal(x: f64, y: f64) -> (f64, f64) {
    if x.abs() >= y.abs() {
        (if x >= 0. { 1. } else { -1. }, 0.)
    } else {
        (0., if y >= 0. { 1. } else { -1. })
    }
}
