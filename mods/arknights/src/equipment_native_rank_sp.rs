//! [STUB AuraAbility/AdvancedEnemyValidator/CreateBuff] An enemy in the
//! authored range owns the derived self SP buff; removal removes that buff.
use crate::{fp::Fp,opcomp::TalentObjs,skill::blackboard};
use serde_json::Value;
use std::{collections::BTreeMap,sync::OnceLock};

pub(crate) fn compile(c:&Value,o:&TalentObjs)->Option<(u8,Fp)>{
    let bb=blackboard(&c["blackboard"]);
    if bb.len()!=1||!bb.get("sp_recovery_per_sec").is_some_and(|v|v.is_finite()){return None;}
    let v=o.comps.iter().find(|c|c.class=="AdvancedEnemyValidator")?;
    let opts=v.opts.get("_targetOptions")?;
    if opts["targetSide"]!=2||opts["targetMotion"]!=3||opts["targetCategory"]!=1||opts["enableAdvancedOptions"]!=0
        ||v.opts.get("_motionMask").and_then(Value::as_i64)!=Some(3)||v.opts.get("_allowNoneApplyWay").and_then(Value::as_i64)!=Some(1)||v.opts.get("_applyWay").and_then(Value::as_i64)!=Some(3)||v.opt_i64("_checkIsBlockedByOwner")!=0{return None;}
    let mask=v.opts.get("_enemyLevelMask")?.as_i64()?;if !(1..=7).contains(&mask){return None;}
    let aura=o.comps.iter().find(|c|c.class=="AuraAbility")?;
    // comp_of deliberately omits authored zero fields. Both zero defaults
    // here are present in the original serialized class fields, not guesses.
    if aura.opts.get("_removeBuffWhenTargetLeave").and_then(Value::as_i64)!=Some(1)||aura.opts.get("_removeBuffWhenAbilityDetached").and_then(Value::as_i64)!=Some(1)||aura.opt_i64("_selfOption")!=0{return None;}
    static RAW:OnceLock<BTreeMap<String,Value>>=OnceLock::new();
    let raw=RAW.get_or_init(||serde_json::from_str(crate::rule_data_str!("equipment_templates.json")).expect("equipment templates"));
    if aura.buffs.values().flatten().count()!=1{return None;}
    let parent=aura.buffs.values().flatten().next()?;
    let events=raw.get(&parent.template)?["eventToActions"].as_object()?;
    let actions=events.get("ON_BUFF_START")?.as_array()?;if events.len()!=1||actions.len()!=1{return None;}
    let a=&actions[0];let child=&a["_buff"];
    let mods=child["attributes"]["attributeModifiers"].as_array()?;
    if !a["$type"].as_str()?.split(',').next()?.ends_with("+CreateBuff")||a["_buffOwner"]!="BUFF_SOURCE"
        ||a["_isDerivedBuff"]!=true||a["_finishDerivedBuffIfParentFinish"]!=true||child["templateKey"]!="empty"
        ||mods.len()!=1||mods[0]["attributeType"]!="SP_RECOVERY_PER_SEC"||mods[0]["formulaItem"]!="ADDITION"
        ||mods[0]["loadFromBlackboard"]!=true||mods[0]["fetchBaseValueFromSourceEntity"]!=false{return None;}
    Some((mask as u8,Fp::from_data(bb["sp_recovery_per_sec"])))
}
