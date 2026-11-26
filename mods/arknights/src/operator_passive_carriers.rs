//! Native PassiveBuffAbility carriers; no literal damage multiplier or unit-ID routing.
//! Unit.AttachCommonAbilities b14eb0, Ability.AddPassiveBuffs601b30;
//! Dice1186ba0, AtkScaleUp10f9130 read the live Buff blackboard.
use serde_json::Value;
use std::{collections::BTreeMap,sync::OnceLock};
pub(crate) fn assets()->&'static Value {
    static D:OnceLock<Value>=OnceLock::new();
    D.get_or_init(||{let d:Value=serde_json::from_str(crate::rule_data_str!("operator_passive_carriers.json")).expect("native passive carrier source");assert_eq!(d["schema"],"ak_game.operator-passive-carriers.v1");d})
}
pub(crate) fn template_info(key:&str)->Option<&'static crate::prefab::TemplateInfo>{
    static D:OnceLock<BTreeMap<String,crate::prefab::TemplateInfo>>=OnceLock::new();
    D.get_or_init(||serde_json::from_value(assets()["templates"].clone()).expect("native passive template closure")).get(key)
}
pub(crate) fn common(char_id:&str)->Result<Vec<crate::component::CAbility>,String>{
    let Some(raw)=assets()["common"].get(char_id) else{return Ok(Vec::new());};
    let plan=crate::component::compile_operator(&crate::predefined_assets::prefab(raw),&[]);
    if !plan.refused.is_empty(){return Err(format!("{char_id}: native common passive {}",plan.refused.join("; ")));}
    Ok(plan.abilities)
}
pub(crate) fn priority_talent(cand:&Value,char_id:&str,index:usize,mode:Option<(u8,&str)>)->Option<Result<crate::opcomp::TalentPlan,String>>{
    let name=cand["prefabKey"].as_str().map(str::to_owned).unwrap_or_else(||(index+1).to_string());
    let objects=crate::opcomp::talent_objects(cand,char_id,&name)?;
    let carrier = objects.comps.iter().flat_map(|c| c.buffs.values().flatten()).find(|buff|
        matches!(buff.template.as_str(), "critical_atkscale" | "vulpis_t_2")
    )?;
    // The recovery template owns both the cost-period hook and the
    // applied-damage callback that immediately suspends regeneration.
    Some(crate::opcomp::compile_talent(cand,char_id,index,mode).unwrap_or_else(||Err(format!("native {} talent objects unavailable", carrier.template))))
}
