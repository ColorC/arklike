//! [STUB HoldOutWorldMeshAnimAbility] Hold/release the authored external
//! body on ordinary ability attachment and named casts. Presence follows the
//! authored mode containing a tile-selected global marker, not an enemy ID.
use crate::{component::{CAbility, CKind, CompPlan}, data::EnemyTemplate, prefab::{Comp, EnemyPrefab}};
use std::{collections::{BTreeMap, BTreeSet}, sync::Arc};

#[derive(Clone, Debug)]
pub struct Plan {
    pub path: String,
    pub alias: String,
    pub mesh: String,
    pub hidden_modes: BTreeSet<u8>,
}
#[derive(Clone, Debug)]
pub(crate) struct Held {
    pub mesh: String,
    pub casts: u32,
}
#[derive(Default)]
pub(crate) struct State {
    pub held: BTreeMap<(crate::world::Uid, String), Held>,
    pub hidden: BTreeMap<crate::world::Uid, u32>,
    pub transitioning: BTreeSet<crate::world::Uid>,
}

fn reference(v: &serde_json::Value) -> Option<(&str, &str)> {
    v["$ref"].as_str()?.rsplit_once('#')
}
pub(crate) fn compile(p: &EnemyPrefab, a: &Comp) -> Result<Plan, String> {
    if a.class != "HoldOutWorldMeshAnimAbility" { return Err("external body class mismatch".into()); }
    let mesh = a.opts.get("_meshAnimName").and_then(|v|v.as_str()).filter(|s|!s.is_empty()).ok_or("external body mesh name missing")?;
    if a.opts.get("_selector").is_some_and(|v|!v.is_null())
        || a.opt_i64("_alwaysIncludeSelf") != 1
        || a.buffs.values().any(|v|!v.is_empty())
        || a.actions.as_ref().is_some_and(|v|v.as_array().is_none_or(|v|!v.is_empty()))
        || !a.nodes.is_empty() {
        return Err("external body nonempty action/Buff/selector branch is not hosted".into());
    }
    let modes = p.comps.iter().find(|c|c.kind=="unit")
        .and_then(|c|c.opts.get("_modes")).and_then(|v|v.as_array()).ok_or("external body owner modes missing")?;
    let mut hidden_modes = BTreeSet::new();
    for (index, mode) in modes.iter().enumerate() {
        let (path,class)=reference(mode).ok_or("external body mode reference missing")?;
        let m=p.at(path).find(|c|c.class==class).ok_or("external body mode missing")?;
        // Written effect: the ordinary form exists outside the field while
        // selecting the most crowded allied target. Its existing SwitchMode
        // actions publish landing and takeoff. Assumption: identify that form
        // through its authored tile-marker general ability, not its index/name.
        let hidden=m.opts.get("_generalAbilities").and_then(|v|v.as_array()).into_iter().flatten()
            .filter_map(reference).filter_map(|(path,class)|p.at(path).find(|c|c.class==class))
            .any(|c|c.class=="GloballUniqueBuffAbility"&&c.opt_i64("_useTileSelectorForSearchCharacter")!=0);
        if hidden { hidden_modes.insert(u8::try_from(index).map_err(|_|"external body mode index overflow")?); }
    }
    Ok(Plan {path:a.path.clone(),alias:a.alias.clone().filter(|s|!s.is_empty()).unwrap_or_else(||a.path.rsplit('/').next().unwrap_or("").into()),mesh:mesh.into(),hidden_modes})
}

pub(crate) fn bind_declared(_t: &EnemyTemplate, p: &EnemyPrefab, out: &mut CompPlan) {
    for a in p.comps.iter().filter(|c|c.class=="HoldOutWorldMeshAnimAbility") {
        let result=compile(p,a);
        out.refused.retain(|r|!r.starts_with(&format!("{}:HoldOutWorldMeshAnimAbility",a.path)));
        match result {
            Ok(plan)=>{
                let bound=CAbility {path:a.path.clone(),class:a.class.clone(),alias:plan.alias.clone(),selector:None,kind:CKind::Dormant,talent:false,mode:None,toggle_group:None,skill_inactive:false};
                // The shared compiler may have already established per-index
                // mode slots. Rebinding its common ability must retain that
                // index rather than moving this entry behind mode children.
                if let Some(existing)=out.abilities.iter_mut().find(|c|c.path==a.path&&c.class==a.class){*existing=bound;}
                else {out.abilities.push(bound);}
                out.hold_bodies.insert(a.path.clone(),Arc::new(plan));
            }
            Err(why)=>out.refused.push(format!("{}:HoldOutWorldMeshAnimAbility ({why})",a.path)),
        }
    }
}
