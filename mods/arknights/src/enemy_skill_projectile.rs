//! EnemySkill child payload at a single trace hit. Existing flight remains
//! the M1 transport; this does not certify RangedAttack's full lifecycle.
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};
#[derive(Deserialize)]
struct Table {
    projectiles: BTreeMap<String, Record>,
}
#[derive(Deserialize)]
struct Record {
    simple_count: usize,
    #[serde(rename = "type")]
    kind: Option<i64>,
    controller: Option<Value>,
    classes: Option<Vec<String>>,
    trace_at_end: Option<i64>,
    trace_at_reach: Option<i64>,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Delivery {
    pub buffs: bool,
    pub attachments: bool,
}
fn flag(c: &Value, key: &str) -> Result<bool, String> {
    match c.get(key).and_then(Value::as_i64) {
        Some(0) => Ok(false),
        Some(1) => Ok(true),
        _ => Err(format!(
            "A-9309: projectile ActionController field {key} missing/invalid"
        )),
    }
}
pub(crate) fn presentation_attachment(key:&str)->bool {
    static TABLE:OnceLock<Table>=OnceLock::new();
    let table=TABLE.get_or_init(||serde_json::from_str(crate::rule_data_str!("enemy_skill_projectile_delivery.json")).expect("projectile delivery"));
    table.projectiles.get(key).is_some_and(|r|r.classes.as_ref().is_some_and(|cs|
        cs.iter().any(|c|c=="AttachToTarget")&&cs.iter().all(|c|matches!(c.as_str(),"SimpleProjectile"|"AttachToTarget"|"EffectBehaviour"))
    )&&r.trace_at_end==Some(0)&&r.trace_at_reach==Some(0))
}
/// rule engine Init C45-82 registers the source ability's
/// own buffs and actions. OnHitTarget C44-85 gates buff/attachment
/// delivery, then calls _RunActions(ev0). Only one trace hit is hosted here:
/// trace-only and once flags have the same first-hit predicate, not defaults.
pub(crate) fn delivery(key: &str) -> Result<Delivery, String> {
    static T: OnceLock<Table> = OnceLock::new();
    let t = T.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_skill_projectile_delivery.json"))
            .expect("source projectile delivery table")
    });
    let r = t
        .projectiles
        .get(key)
        .ok_or_else(|| format!("A-9309: projectile {key} controller evidence missing"))?;
    if r.simple_count != 1 || !matches!(r.kind, Some(0 | 1)) {
        return Err(format!(
            "A-9309: projectile {key} requires unsupported type/controller Host"
        ));
    }
    // rule engine Projectile.DealProjectileReached C55-103
    // invokes every actual behaviour before its explicit trace-hit fallback.
    // ProjSpec's absent hit plan does not prove those native behaviours empty.
    // [STUB ] A-9310: other serialized behaviour classes need their
    // owning Host; never run a chain/area/link asset as this single trace hit.
    let classes = r
        .classes
        .as_ref()
        .ok_or_else(|| format!("A-9310: projectile {key} complete behaviour list unproduced"))?;
    for class in classes {
        if !matches!(
            class.as_str(),
            "SimpleProjectile" | "AdvancedMovement" | "EffectBehaviour"
        ) {
            return Err(format!("A-9310: projectile {key} behaviour {class} Host unavailable for EnemySkill single trace-hit payload"));
        }
    }
    if classes
        .iter()
        .filter(|c| c.as_str() == "SimpleProjectile")
        .count()
        != 1
        || classes
            .iter()
            .filter(|c| c.as_str() == "AdvancedMovement")
            .count()
            != 1
    {
        return Err(format!(
            "A-9310: projectile {key} single trace-hit movement/behaviour producer unproduced"
        ));
    }
    // /738 full104B ordinary ARM: / read
    // serialized +0x1ab/+0x1ac. C59-70 requires their OR for the
    // fallback hit; a known 0/0 is not permission to synthesize that hit.
    if !matches!(r.trace_at_end, Some(0 | 1)) || !matches!(r.trace_at_reach, Some(0 | 1)) {
        return Err(format!(
            "A-9310: projectile {key} trace-hit flags unproduced/invalid"
        ));
    }
    if r.trace_at_end != Some(1) && r.trace_at_reach != Some(1) {
        return Err(format!(
            "A-9310: projectile {key} native trace-hit producer disabled; behaviour Host required"
        ));
    }
    let c = r
        .controller
        .as_ref()
        .ok_or_else(|| format!("A-9309: projectile {key} controller unproduced"))?;
    for k in [
        "_detachBuffsWhenTargetLeave",
        "_detachAllBuffsWhenStopped",
        "_useSelfBlackboard",
        "_detachAllExtraBuffsWhenStopped",
    ] {
        if flag(c, k)? {
            return Err(format!("A-9309: projectile {key} {k} Host unavailable"));
        }
    }
    crate::projectile_stop_buffs::has_extra(c)?;
    for k in [
        "_onlyAddBuffsToTraceTarget",
        "_onlyAddBuffsToTargetOnce",
        "_useExtraBuffsWhenStopHit",
        "_addExtraBuffsWhenReached",
    ] {
        flag(c, k)?;
    }
    let buffs = !flag(c, "_dontAddBuffs")?;
    Ok(Delivery {
        buffs,
        attachments: buffs && !flag(c, "_excludeAttachments")?,
    })
}
