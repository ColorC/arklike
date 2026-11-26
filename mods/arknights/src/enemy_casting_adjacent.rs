//! [STUB EmitProjectileUseAbilitySelector/UpdateAttackElementDamageScale/CoopApplyForceByTarget]
//! Literal adjacent nodes carried by the fixed casting buffs. Values and
//! selectors remain data, while packets and displacement use ordinary Hosts.
use crate::{
    fp::Fp,
    nodes::{BbRef, Op, Role},
};
use serde_json::Value;
pub(crate) const NODE_KINDS: &[&str] = &[
    "EmitProjectileUseAbilitySelector",
    "UpdateAttackElementDamageScale",
    "CoopApplyForceByTarget",
    "FilterRootTileMotionModePassable",
    "ChangeEnemyRouteMotionMode",
    "MarkEnemyKilledAndUnharmful",
    "MarkEnemyHeightChanged",
    "EnemyTracePointAwayFromTarget",
    "ResetAbilityAtkScale",
    "ModifyAbilityBlackboard",
    "EnsureBlackboardDefaultValue",
];
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Plan {
    /// BuffData carried to each actual projectile contact.
    HitBuffs(Vec<[Result<crate::nodes::ChildBuff,String>;2]>),
    Defaults(Vec<(u8, f32, bool)>),
    Emit {
        source: Role,
        name: String,
        key: String,
        actions: Vec<Op>,
        count: u32,
    },
    Element {
        key: String,
        target: Role,
        name: String,
        ratio: Fp,
    },
    Force {
        target: Role,
        force: Fp,
        length: Fp,
        width: Fp,
    },
    Passable {
        target: Role,
        mode: i32,
    },
    RouteMotion {
        target: Role,
        mode: i32,
        value: Option<BbRef>,
    },
    MarkKilled {
        target: Role,
    },
    HeightChanged {
        target: Role,
    },
    Retreat {
        target: Role,
        distance: Fp,
        mode: i32,
    },
    AttackScale {
        target: Role,
        name: String,
        value: BbRef,
        fallback: Fp,
        overwrite: bool,
    },
    AbilityValue {
        target: Role,
        name: String,
        key: String,
        value: BbRef,
    },
}
pub(crate) fn projectile_buffs(v:&Value,bb:&dyn Fn(&str)->Option<f64>)->Result<Plan,String>{
    let mut buffs=Vec::new();
    for raw in v.as_array().ok_or("projectile buff list missing")? {
        let data=crate::nodes::prefab_buff_of_template_json(raw)?;
        // [STUB EmitProjectile] Bind for the actual hit unit's native side,
        // using the same BuffData and creator board for every caller.
        let bind=|enemy|crate::nodes::with_bound_owner_side(enemy,||crate::component::bind_buff(&data,bb,enemy,true))
            .and_then(|buff|buff.map(|b|crate::nodes::ChildBuff(std::sync::Arc::new(b))).ok_or_else(||"projectile Buff has no effect".to_string()));
        buffs.push([bind(false),bind(true)]);
    }
    Ok(Plan::HitBuffs(buffs))
}
pub(crate) fn mode(v: &Value) -> Result<i32, String> {
    match v.as_str() {
        Some("WALK") => Ok(0),
        Some("FLY") => Ok(1),
        Some("NONE") => Ok(2),
        x => Err(format!("casting adjacent motion {x:?}")),
    }
}
fn role(v: &Value, k: &str) -> Result<Role, String> {
    crate::nodes::role(&v[k], k)
}
fn text(v: &Value, k: &str) -> Result<String, String> {
    v[k].as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("casting adjacent {k} missing"))
}
fn number(bb: &dyn Fn(&str) -> Option<f64>, k: &str) -> Result<Fp, String> {
    bb(k)
        .filter(|v| v.is_finite())
        .map(Fp::from_data)
        .ok_or_else(|| format!("casting adjacent blackboard {k} missing"))
}
fn reference(k: &str, bb: &dyn Fn(&str) -> Option<f64>) -> BbRef {
    crate::nodes::rt_index(k)
        .map(BbRef::Rt)
        .unwrap_or_else(|| BbRef::Lit(bb(k).map(|v| v as f32)))
}
pub(crate) fn compile(
    c: &str,
    v: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Plan, String> {
    Ok(match c {
        "EnsureBlackboardDefaultValue" => {
            let mut values = vec![];
            for entry in v["_defaultSettings"]
                .as_array()
                .ok_or("default settings missing")?
            {
                let key = text(entry, "key")?;
                let slot = crate::nodes::rt_index(&key).ok_or("default blackboard slot missing")?;
                let value = entry["val"].as_f64().ok_or("numeric default missing")? as f32;
                values.push((slot, value, entry["overrideIfExists"] == true));
            }
            Plan::Defaults(values)
        }
        "EmitProjectileUseAbilitySelector" => {
            for k in [
                "_hookStartPoint",
                "_useAbilityFromOther",
                "_overwriteBuffs",
                "_extraBlackboard",
                "_overwriteBlackboard",
                "_useMountPointGroup",
                "_cacheAtkToActions",
                "_useProjectilePos",
                "_excludeTarget",
            ] {
                if v[k] == true {
                    return Err(format!("{c} {k} branch unavailable"));
                }
            }
            if v["_ev"] != "ON_HIT_OBJECT"
                || v["_buffDataList"].as_array().is_some_and(|a| !a.is_empty())
            {
                return Err(format!("{c} non-hit/buff branch unavailable"));
            }
            // Serialized actions are the complete damage payload on this
            // EmptyAbility selector. Source calculation is the ordinary
            // packet calculation, not an invented second damage source.
            let actions = crate::nodes::compile_tile_actions(&v["_actions"], bb, strings)?;
            Plan::Emit {
                source: role(v, "_sourceType")?,
                name: text(v, "_abilityName")?,
                key: strings("projectile")
                    .or_else(|| {
                        v["_projectileKey"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .map(str::to_string)
                    })
                    .ok_or("selector projectile key missing")?,
                actions,
                count: v["_emitCount"]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .filter(|n| *n > 0)
                    .ok_or("selector projectile count missing")?,
            }
        }
        "UpdateAttackElementDamageScale" => Plan::Element {
            key: text(v,"_epDamageRatioKey")?,
            target: role(v, "_targetType")?,
            name: text(v, "_abilityName")?,
            ratio: number(bb, &text(v, "_epDamageRatioKey")?)?,
        },
        "CoopApplyForceByTarget" => {
            if v["_directByInputTarget"] != true || v["_useBuffAbility"] != true {
                return Err("CoopApplyForceByTarget unsupported source/direction branch".into());
            }
            Plan::Force {
                target: role(v, "_target")?,
                force: number(bb, "force")?,
                length: number(bb, "length")?,
                width: number(bb, "width")?,
            }
        }
        "FilterRootTileMotionModePassable" => Plan::Passable {
            target: role(v, "_targetType")?,
            mode: mode(&v["_motionModeToCheck"])?,
        },
        "ChangeEnemyRouteMotionMode" => Plan::RouteMotion {
            target: role(v, "_target")?,
            mode: mode(&v["_motionMode"])?,
            value: crate::nodes::rt_index("motion").map(BbRef::Rt).or_else(||bb("motion").map(|n|BbRef::Lit(Some(n as f32)))),
        },
        "MarkEnemyKilledAndUnharmful" => Plan::MarkKilled {
            target: role(v, "_targetType")?,
        },
        "MarkEnemyHeightChanged" => Plan::HeightChanged {
            target: role(v, "_targetType")?,
        },
        "EnemyTracePointAwayFromTarget" => Plan::Retreat {
            target: role(v, "_target")?,
            distance: Fp::from_data(v["_distance"].as_f64().ok_or("retreat distance missing")?),
            mode: mode(&v["_motionMode"])?,
        },
        "ResetAbilityAtkScale" => {
            if v["_useBuffAbility"] == true {
                return Err("ResetAbilityAtkScale implicit ability branch unavailable".into());
            }
            Plan::AttackScale {
                target: role(v, "_targetType")?,
                name: text(v, "_abilityName")?,
                value: reference(&text(v, "_atkScale")?, bb),
                fallback: Fp::from_data(
                    v["_defaultAtkScale"]
                        .as_f64()
                        .ok_or("attack scale default missing")?,
                ),
                overwrite: v["_overwriteAtkScale"] == true,
            }
        }
        "ModifyAbilityBlackboard" => {
            for k in [
                "fromAbilityBlackBoard",
                "_fromBuffBlackboard",
                "_useSnapshotAbility",
                "_isUpdateSelector",
                "_assignString",
            ] {
                if v[k] == true {
                    return Err(format!("ModifyAbilityBlackboard {k} branch unavailable"));
                }
            }
            Plan::AbilityValue {
                target: role(v, "_abilityOwnerType")?,
                name: v["_abilityName"].as_str().unwrap_or("").into(),
                key: text(v, "_blackboardKeys")?,
                value: v["_fromBlackboardKeys"].as_str().filter(|s|!s.is_empty()).map(|key|reference(key,bb))
                    .unwrap_or(BbRef::Lit(v["_value"].as_f64().map(|n|n as f32))),
            }
        }
        _ => return Err(format!("casting adjacent node {c} unsupported")),
    })
}
