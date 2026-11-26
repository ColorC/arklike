//! [STUB ModifyCharacterSkillAbilityBlackboard/ProjectileAuraAbility]
//! Equipment clauses whose ordinary consumers already own healing/projectiles.
use crate::{fp::Fp,opcomp::TalentObjs};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone,Debug)]
pub enum Kind {
    HealTargets { count:usize },
    AlchemySp { value:Fp },
}
fn skill_selector_writer(o:&TalentObjs)->bool{
    static RAW:std::sync::OnceLock<BTreeMap<String,Value>>=std::sync::OnceLock::new();
    let raw=RAW.get_or_init(||serde_json::from_str(crate::rule_data_str!("equipment_templates.json")).expect("equipment templates"));
    o.comps.iter().filter(|c|c.class=="PassiveBuffAbility").flat_map(|c|c.buffs.values().flatten()).any(|b|{
        let Some(events)=raw.get(&b.template).and_then(|v|v["eventToActions"].as_object())else{return false;};
        let Some(actions)=events.get("ON_BUFF_START").and_then(Value::as_array)else{return false;};
        events.len()==1&&actions.len()==1&&actions[0]["$type"].as_str().is_some_and(|s|s.split(',').next().unwrap_or("").ends_with("+ModifyCharacterSkillAbilityBlackboard"))
            &&actions[0]["_targetType"]=="BUFF_OWNER"&&actions[0]["_updateSkillAbilitySelector"]==true
    })
}
pub(crate) fn compile(text:&str,bb:&BTreeMap<String,f64>,o:&TalentObjs)->Option<Kind>{
    if text.is_empty()&&bb.len()==1&&skill_selector_writer(o){
        let n=*bb.get("max_target_heal")?;
        if n>=1.0&&n.fract()==0.0{return Some(Kind::HealTargets{count:n as usize});}
    }
    let n=*bb.get("sp_recovery_per_sec")?;
    let number=format!("{n:.4}").trim_end_matches('0').trim_end_matches('.').to_string();
    if bb.len()==1&&text==format!("场上存在炼金单元时，技力自然恢复速度+{number}/秒")
        &&o.comps.iter().any(|c|c.class=="ProjectileAuraAbility")
        &&o.comps.iter().any(|c|c.class=="GlobalRange")
        &&o.comps.iter().any(|c|c.class=="ProjectileValidator"&&c.opt_i64("_targetSide")==1&&c.opt_i64("_projectileType")==1&&c.opt_i64("_onlySourceIsMe")==0)
        &&o.comps.iter().any(|c|c.class=="AddBuffViaProjectileAuraBehaviour"){
        return Some(Kind::AlchemySp{value:Fp::from_data(n)});
    }
    None
}
