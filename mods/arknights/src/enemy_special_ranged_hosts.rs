//! [STUB CrossRangedAttack/CooledChargeRangedAttack/MainTargetMultiRangedAttack]
//! Literal handbook effects; authored fields supply operands and projectile shape.
use crate::{
    data::EnemyTemplate,
    fp::Fp,
    nodes::Op,
    prefab::{Comp, EnemyPrefab},
};
use serde_json::Value;
use std::sync::{Arc, OnceLock};

fn assets() -> &'static Value {
    static A: OnceLock<Value> = OnceLock::new();
    A.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_special_ranged_projectiles.json"))
        .expect("special ranged projectiles")
    })
}
pub fn owns(p: &EnemyPrefab, path: &str) -> bool {
    // Sparse projections may omit even the projectile key. Resolve the same
    // original component fields before certifying a reachable mode attack.
    let restored = crate::enemy_casting_buff::with_fields(p, path.split('/').next().unwrap_or(""));
    let Ok(p) = restored else {
        return false;
    };
    let result = p.at(path).any(|c| {
        !assets()[c.opt_str("_projectileKey")].is_null()
            && matches!(
                c.class.as_str(),
                "MultiRangedAttack"
                    | "MainTargetMultiRangedAttack"
                    | "CrossRangedAttack"
                    | "CooledChargeRangedAttack"
            )
    });
    result
}
#[derive(Clone, Debug)]
pub struct Delivery {
    pub payload:Option<Arc<crate::enemy_projectile_payload_hosts::Plan>>,
    pub contact:bool,
    pub lifetime:Option<Fp>,
    pub splash_filter:Option<crate::component::TargetFilter>,
    pub speed: Fp,
    pub flight_time: Option<Fp>,
    pub radius: Option<Fp>,
    pub splash: bool,
    pub grid: Option<Vec<(i32, i32)>>,
    pub offset: Fp,
    pub tile_actions: Vec<Op>,
    pub cross: bool,
    pub eight: bool,
    pub length: Fp,
    pub charge: Option<(u32, Fp)>,
    pub resistance: Vec<crate::component::CBuff>,
    pub line_filter: Option<(i64, String)>,
    pub main_target: bool,
    pub attack_type: crate::damage_context::SourceAttackType,
    pub attachments: bool,
}
pub(crate) fn compile(
    t: &EnemyTemplate,
    p: &EnemyPrefab,
    a: &Comp,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Option<Arc<Delivery>>, String> {
    let key = a.opt_str("_projectileKey");
    let asset = &assets()[key];
    if !matches!(
        a.class.as_str(),
        "MultiRangedAttack"
            | "MainTargetMultiRangedAttack"
            | "CrossRangedAttack"
            | "CooledChargeRangedAttack"
            | "RangedAttackWithExtraActions"
    ) || asset.is_null()
    {
        return Ok(None);
    }
    let components = asset["components"]
        .as_array()
        .ok_or("special projectile components missing")?;
    let field = |class: &str| {
        components
            .iter()
            .find(|c| c["class"] == class)
            .map(|c| &c["fields"])
    };
    // Steam sweeps have their existing tile projectile host, including their charge.
    let extra = a.class == "RangedAttackWithExtraActions";
    let tile = field("TileSelectorHitBehaviour");
    if extra && tile.is_none() {
        return Ok(None);
    }
    let cross = a.class == "CrossRangedAttack";
    let movement = components
        .iter()
        .find(|c| c["fields"]["_speed"].as_f64().is_some_and(|s| s > 0.));
    let fixed = field("AmiyaS2Movement")
        .and_then(|f| f["_time"].as_f64())
        .map(Fp::from_data);
    let immediate = field("AttachToTarget").is_some_and(|f| f["_immediatelyReach"] == 1);
    if movement.is_none() && fixed.is_none() && !immediate {
        return Err(format!("special projectile motion missing: {key}"));
    }
    let speed = movement
        .map(|c| Fp::from_data(c["fields"]["_speed"].as_f64().unwrap()))
        .unwrap_or(Fp::ONE);
    let mut grid = None;
    let mut radius = None;
    for collider in asset["colliders"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
    {
        if let Some(r) = collider["radius"].as_f64() {
            radius = Some(Fp::from_data(r));
        }
        if let Some(size) = collider["size"].as_array() {
            let w = size[0].as_f64().ok_or("special projectile width missing")?;
            let h = size[1]
                .as_f64()
                .ok_or("special projectile height missing")?;
            let mut cells = Vec::new();
            for r in -(h as i32 / 2)..=(h as i32 / 2) {
                for c in -(w as i32 / 2)..=(w as i32 / 2) {
                    cells.push((r, c));
                }
            }
            grid = Some(cells);
        }
    }
    if field("HitBehaviour").is_none() {
        radius = None;
    } else if let Some(scale) = bb("projectile_range") {
        radius = radius.map(|r| r.mul(Fp::from_data(scale)));
    }
    let mut tile_actions = Vec::new();
    if extra {
        let input = crate::extra_projectile_inputs::load(&a.path)?;
        if input.input.action_event != 2 {
            return Err("special tile extra event requires stop delivery".into());
        }
        let raw = input
            .input
            .actions
            .as_ref()
            .ok_or("special tile action array missing")?;
        let actions: Value = serde_json::from_str(
            raw["SerializedState"]
                .as_str()
                .ok_or("special tile action state missing")?,
        )
        .map_err(|e| e.to_string())?;
        tile_actions = crate::nodes::with_owner_side(true, || {
            crate::nodes::compile_tile_actions(&actions, bb, strings)
        })?;
        if grid.is_none() {
            return Err("special tile collider missing".into());
        }
    }
    let charge = if a.class == "CooledChargeRangedAttack" {
        let max = bb("times")
            .or_else(|| bb("max_charge_times"))
            .or_else(|| bb("max_charge_cnt"))
            .unwrap_or(a.opt_i64("_maxChargeTimes") as f64);
        let period = bb("cooldown")
            .or_else(|| bb("charge_cool_down"))
            .or_else(|| bb("charge_cooldown"))
            .unwrap_or(a.opt_f64("_chargeCoolDown"));
        if max <= 0. || period <= 0. {
            return Err("charge count/cooldown operands missing".into());
        }
        Some((max as u32, Fp::from_data(period)))
    } else {
        None
    };
    let mut resistance = Vec::new();
    if let Some((max, _)) = charge {
        for listener in p.comps.iter().filter(|c| is_charge_listener(c)) {
            let board = crate::enemy_casting_buff::board(t, &listener.path);
            let value = board
                .iter()
                .find(|(k, _)| k == "damage_resistance")
                .map(|(_, v)| *v)
                .ok_or("charge resistance value missing")?;
            let body = crate::prefab::template_info(&listener.buffs["_buffs"][0].template)
                .and_then(|i| i.body.as_ref())
                .ok_or("charge listener body missing")?;
            fn buff(v: &Value) -> Option<&Value> {
                if v["$type"].as_str().is_some_and(|s| {
                    s.split(',')
                        .next()
                        .is_some_and(|s| s.ends_with("+CreateBuff"))
                }) {
                    return v.get("_buff");
                }
                match v {
                    Value::Object(m) => m.values().find_map(buff),
                    Value::Array(a) => a.iter().find_map(buff),
                    _ => None,
                }
            }
            let raw = crate::nodes::prefab_buff_of_template_json(
                buff(body).ok_or("charge resistance buff missing")?,
            )?;
            for count in 1..=max {
                resistance.push(
                    crate::enemy_casting_buff::bind_literal(
                        &raw,
                        &|key| {
                            if key == "damage_resistance" {
                                Some(value * count as f64)
                            } else {
                                bb(key)
                            }
                        },
                        true,
                        true,
                    )?
                    .ok_or("charge resistance did not bind")?,
                );
            }
            break;
        }
    }
    let offset = field("ParacurveMovementWithRandomLocation")
        .and_then(|f| bb("offset_bound").or_else(|| f["_offset"].as_f64()))
        .map(Fp::from_data)
        .unwrap_or(Fp::ZERO);
    let line_filter = field("AdvancedSelectorWithTagAndBuffKey").map(|f| {
        (
            f["_targetSide"].as_i64().unwrap_or(2),
            f["_buffKey"].as_str().unwrap_or("").to_owned(),
        )
    });
    let length = if cross {
        let life = field("SimpleProjectile")
            .and_then(|f| f["_lifeTime"].as_f64())
            .filter(|n| *n > 0.)
            .ok_or("cross projectile lifetime missing")?;
        speed.mul(Fp::from_data(life))
    } else {
        Fp::ZERO
    };
    Ok(Some(Arc::new(Delivery {
        payload:None,contact:false,lifetime:None,
        splash_filter:None,
        speed,
        flight_time: if immediate { Some(Fp::ZERO) } else { fixed },
        radius,
        splash: field("HitBehaviour").is_some(),
        grid,
        offset,
        tile_actions,
        cross,
        eight: a.opt_i64("_useEightDirections") != 0,
        length,
        charge,
        resistance,
        line_filter,
        main_target: a.class == "MainTargetMultiRangedAttack",
        attack_type: crate::damage_context::SourceAttackType::parse(
            a.opts
                .get("_attackType")
                .ok_or("special attack type missing")?,
        )?,
        attachments: field("SimpleProjectile").is_some_and(|f| {
            f["_actionController"]["_excludeAttachments"] == 0
                && f["_actionController"]["_dontAddBuffs"] == 0
        }),
    })))
}
fn is_charge_listener(c: &Comp) -> bool {
    c.class == "PassiveBuffAbility"
        && c.buffs.get("_buffs").is_some_and(|bs| {
            bs.len() == 1
                && crate::prefab::template_info(&bs[0].template).is_some_and(|i| {
                    i.kinds
                        .iter()
                        .any(|k| k == "CheckEnemyMultiChargeAbilityIsCharge")
                })
        })
}
pub(crate) fn prepare_listeners(
    t: &EnemyTemplate,
    p: &EnemyPrefab,
    out: &mut crate::component::CompPlan,
) -> std::collections::BTreeSet<String> {
    let mut paths = std::collections::BTreeSet::new();
    for c in p.comps.iter().filter(|c| is_charge_listener(c)) {
        // [STUB CheckEnemyMultiChargeAbilityIsCharge] The charge host dispatches
        // the authored resistance changes on charge/release. Retain a normal
        // component handle, so mode detach and departure can retire its state.
        let valid = p
            .comps
            .iter()
            .filter(|a| a.class == "CooledChargeRangedAttack")
            .all(|a| crate::enemy_casting_buff::compile_component(t, &a.path).is_ok());
        if !valid {
            continue;
        }
        out.abilities.push(crate::component::CAbility {
            skill_inactive: false,
            toggle_group: None,
            alias: String::new(),
            selector: None,
            path: c.path.clone(),
            class: c.class.clone(),
            kind: crate::component::CKind::Dormant,
            talent: true,
            mode: None,
        });
        paths.insert(c.path.clone());
        out.consumed_keys.extend(
            t.talent_bb
                .iter()
                .filter(|(k, _, _)| {
                    k.split('.')
                        .next()
                        .is_some_and(|f| c.path.ends_with(&format!("/{f}")))
                })
                .map(|(k, _, _)| k.clone()),
        );
    }
    paths
}
