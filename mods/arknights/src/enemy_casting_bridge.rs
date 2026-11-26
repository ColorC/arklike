//! [STUB DynamicBuffTileModeOneLine] Serialized bridge operations share the
//! actual dynamic tile plans, buff UIDs and native route/passability state.
use crate::{buff::BuffUid, data::Cell, fp::Fp, world::Uid};
use serde_json::Value;
use std::collections::BTreeMap;
pub(crate) const NODE_KINDS: &[&str] = &[
    "AssignRootTileToBB",
    "CheckDynamicBuffTileModeOneLine",
    "SwitchDynamicBuffTileModeOneLine",
    "RewriteDynamicBuffTileOptionsOneLine",
    "IsBlackboardEqualWithString",
    "AddBuffBlackboard",
    "AddAbilityBlackboard",
    "ModifyAbilityAttackTime",
    "CheckCurrentTileKey",
    "CheckDistanceToTileCenter",
    "CheckDynamicBuffTileModeInEnum",
    "CheckMotionMode",
    "EnemyFallDown",
    "DynamicChangeUnitShadow",
    "AddGlobalBlackboard", "FilterByGlobalBlackboard",
];
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plan {
    pub class: String,
    pub args: Value,
    pub values: BTreeMap<String, f64>,
    pub roles: BTreeMap<String,crate::nodes::Role>,
}
#[derive(Default, Debug)]
pub(crate) struct State {
    pub global: BTreeMap<(String,String),GlobalValue>,
    pub roots: BTreeMap<BuffUid, Cell>,
    pub strings: BTreeMap<(BuffUid, String), String>,
    pub ability: BTreeMap<(Uid, String, String), f64>,
    pub durations: BTreeMap<(Uid, String), Fp>,
    pub periods: BTreeMap<(Uid,String),Fp>,
}
#[derive(Clone,Debug,PartialEq)]
pub(crate) enum GlobalValue { Number(Fp), Text(String) }
pub(crate) fn handles(class: &str, v: &Value) -> bool {
    NODE_KINDS.contains(&class)
        || (class == "CalculateBlackboardValueViaParams" && v["_useAbilityBlackboard"] == true)
        || (class == "TriggerEnemySkill"
            && (v["_checkSkillActive"] == true
                || v["_checkSkillReady"] == true
                || v["_assignCombatAbility"] == true))
}
pub(crate) fn compile(
    class: &str,
    v: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Plan, String> {
    let mut values = BTreeMap::new();
    for field in [
        "_multiplyParamKey",
        "_dividedParamKey",
        "_addParamKey",
        "_minusParamKey",
        "_minValueKey",
        "_maxValueKey",
        "_addBlackboardKey",
        "_additionKey",
        "_maxValueKey",
        "_bbKey",
        "_valueBlackboardKey",
    ] {
        if let Some(key) = v[field].as_str().filter(|s| !s.is_empty()) {
            // [STUB ModifyAbilityAttackTime/AddAbilityBlackboard] Native
            // ability-board outputs (e.g. skill_time) are read by the live
            // ability State after counting/calculating, never snapshotted
            // through the enclosing Buff's compile-time board.
            if crate::nodes::rt_index(key).is_some() {
                continue;
            }
            if let Some(value) = bb(key) {
                if !value.is_finite() {
                    return Err(format!("bridge {key} nonfinite"));
                }
                values.insert(key.to_ascii_lowercase(), value);
            }
        }
    }
    if class=="AddAbilityBlackboard" && v["_isLimitValue"]==true {return Err("AddAbilityBlackboard limit branch not hosted".into());}
    match class {
        "FilterByGlobalBlackboard"=>{
            for key in ["_channel","_blackboardKey"] {v[key].as_str().filter(|s|!s.is_empty()).ok_or("global filter key missing")?;}
            if !matches!(v["_condType"].as_str(),Some("LT"|"LE"|"GT"|"GE"|"EQ")){return Err("global filter comparison unsupported".into());}
            v["_valueToCompare"].as_f64().filter(|v|v.is_finite()).ok_or("global comparison value missing")?;
        },
        "AddGlobalBlackboard"=>{
            for key in ["_channel","_blackboardKey"] {
                v[key].as_str().filter(|s|!s.is_empty()).ok_or_else(||format!("AddGlobalBlackboard {key} missing"))?;
            }
            v["_overwrite"].as_bool().ok_or("AddGlobalBlackboard overwrite flag missing")?;
            if v["_addString"].as_bool().ok_or("AddGlobalBlackboard string flag missing")? {
                v["_valueStr"].as_str().ok_or("AddGlobalBlackboard string value missing")?;
            }else if let Some(key)=v["_valueBlackboardKey"].as_str().filter(|s|!s.is_empty()) {
                if crate::nodes::rt_index(key).is_none()&&!values.contains_key(&key.to_ascii_lowercase()){return Err(format!("AddGlobalBlackboard input {key} missing"));}
            }else{v["_value"].as_f64().filter(|v|v.is_finite()).ok_or("AddGlobalBlackboard numeric value missing")?;}
        },
        "AssignRootTileToBB"
            if v["_assignAsString"] == true || v["_assignTargetTokenOrHost"] == true =>
        {
            return Err("AssignRootTileToBB alternate string/host target".into());
        }
        "IsBlackboardEqualWithString" if v["_useBuffBlackboard"] != true => {
            return Err("bridge string comparison requires named buff board".into());
        }
        "TriggerEnemySkill" if v["_forceFindTargetBySkillSelector"] == true => {
            return Err("bridge skill trigger alternate selector".into());
        }
        _ => {}
    }
    // [STUB ActionContext] Resolve roles inside the event's compile context.
    // Runtime callbacks must not revalidate MODIFIER_SOURCE as a BuffStart role.
    let mut roles=BTreeMap::new();
    for field in ["_targetType","_sourceType","_ownerType","_target","_source","_host","_abilityOwnerType"] {
        if v[field].is_string(){roles.insert(field.into(),crate::nodes::role(&v[field],class)?);}
    }
    Ok(Plan {
        roles,
        class: class.into(),
        args: v.clone(),
        values,
    })
}

/// [STUB DynamicBuffQuickSandTile] Reuse the complete authored base and
/// seventeen dynamic-mode buff lists; the node graph owns sink/fall logic.
pub(crate) fn compile_quicksand(
    tile: &crate::data::Tile,
    a: &crate::tiles::TileAsset,
) -> Result<crate::tiles::TilePlan, String> {
    let mut base = a.clone();
    base.class = "DynamicBuffTile".into();
    base.classes = vec![base.class.clone()];
    let mut p = crate::tiles::bind(tile, &base)?;
    p.dynamic = Some(crate::tiles_dynamic::compile(tile, &base)?);
    Ok(p)
}
