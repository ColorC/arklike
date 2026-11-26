//! [STUB DeckMiscTalent] A self-selected card's authored deployment masks.
use crate::{data::{OperatorTemplate,Tile},fp::Fp,opcomp::TalentObjs};
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Clone,Debug)]
pub struct Plan { pub buildable:i64, pub advanced:i64 }

/// EmptyAbility is only the inert carrier beside the actual DeckMiscTalent;
/// its complete self-card modifier is retained as executable placement data.
pub fn compile(c:&Value,o:&TalentObjs)->Option<crate::equipment_talent_hosts::Plan>{
    if !o.mode_comps.is_empty(){return None;}
    let t=o.comps.iter().find(|p|p.class=="DeckMiscTalent")?;
    if o.comps.iter().any(|p|!std::ptr::eq(p,t)&&!(p.class=="EmptyAbility"&&p.buffs.is_empty()&&p.nodes.is_empty()&&p.opts.iter().all(|(k,v)|matches!(k.as_str(),"_attachPassiveBuffsOnDummy"|"_interruptAbilityOnDetach")&&v==1))){return None;}
    if !t.buffs.is_empty()||!t.nodes.is_empty()||t.opts.keys().any(|k|!["_overwriteTalentKey","_options","_dontOccupyDeployCnt","_additionBuildableType","_additionMask"].contains(&k.as_str())){return None;}
    if t.opt_i64("_dontOccupyDeployCnt")!=0{return None;}
    let options=t.opts.get("_options")?;
    if options["minCntToTrig"]!=0||options.as_object()?.keys().any(|k|!["selector","minCntToTrig"].contains(&k.as_str())){return None;}
    let selector=&options["selector"];
    if selector["onlySelectMe"]!=1||selector["categoryMask"]!=1{return None;}
    for(k,v)in selector.as_object()?{
        if matches!(k.as_str(),"onlySelectMe"|"categoryMask"){continue;}
        if !["filterTag","subprofessionTag","excludeMe","mapTags","enableOverride","excludeNotInHand","excludeNotShowInCardList","excludeHiddenByCardState"].contains(&k.as_str())
            ||!(v==0||v==""||v.as_array().is_some_and(Vec::is_empty)){return None;}
    }
    let bb=crate::skill::blackboard(&c["blackboard"]);
    let(text,_,missing)=crate::skill::render(c["description"].as_str().or_else(||c["upgradeDescription"].as_str()).unwrap_or(""),&bb);
    if !missing.is_empty()||text!="可以额外部署在远程位"||bb.len()!=1||bb.get("buildable_type")!=Some(&2.0){return None;}
    let authored=t.opts.get("_additionBuildableType")?.as_i64()?;
    let advanced=t.opts.get("_additionMask")?.as_i64()?;
    if authored!=2||advanced<0{return None;}
    let kind=crate::equipment_talent_hosts::Kind::DeckMisc(Plan{buildable:bb["buildable_type"]as i64,advanced});
    Some(crate::equipment_talent_hosts::Plan{kind,profession:String::new(),tag:String::new(),members:BTreeSet::new(),skill_index:0,heal_received:Fp::ONE,range_override:None})
}
pub fn has_plan(t:&OperatorTemplate)->bool{t.equipment_talent_hosts.iter().any(|p|matches!(p.kind,crate::equipment_talent_hosts::Kind::DeckMisc(_)))}
pub fn additional_buildable(t:&OperatorTemplate,tile:&Tile)->bool{
    let base=if t.melee{1}else{2};
    let masks=t.equipment_talent_hosts.iter().filter_map(|p|if let crate::equipment_talent_hosts::Kind::DeckMisc(p)=&p.kind{Some(p.buildable)}else{None}).collect::<Vec<_>>();
    !masks.is_empty()&&tile.buildable&masks.into_iter().fold(base,|m,v|m|v)!=0
}
/// The native _additionMask extends this selected card's advanced mask too;
/// it never changes the operator's MELEE classification or anybody else's card.
pub fn advanced_allows(t:&OperatorTemplate,tile:&Tile)->Result<bool,String>{
    if !has_plan(t){return crate::tiles_extra::allows(&t.char_id,tile);}
    let required=u32::try_from(tile.advanced_buildable_mask).or_else(|_|i32::try_from(tile.advanced_buildable_mask).map(|v|v as u32)).map_err(|_|"tile advanced mask not int32")?;
    if required==0{return Ok(true);}
    let base=crate::tiles::build_mask(&t.char_id).ok_or_else(||format!("{}: original advanced build mask missing",t.char_id))?as u32;
    let mask=t.equipment_talent_hosts.iter().fold(base,|mask,p|if let crate::equipment_talent_hosts::Kind::DeckMisc(p)=&p.kind{mask|p.advanced as u32}else{mask});
    Ok(required&mask==required)
}
