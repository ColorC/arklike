//! [STUB PassiveBuffAbility/GlobalAuraAbility/DeckTalentToAddCardCost]
//! Native and selected equipment candidates share the same literal stat hosts.
//! No candidate is relabelled as equipment to gain access to a compiler.
use crate::{attributes::{Attr,FormulaItem},equipment_talent_hosts::{Kind,Plan},fp::Fp,opcomp::TalentObjs,skill::{blackboard,render}};
use serde_json::Value;
use std::collections::{BTreeMap,BTreeSet};

fn number(v:f64)->String{format!("{v:.4}").trim_end_matches('0').trim_end_matches('.').to_string()}
fn plain(text:&str)->String{
    let mut result=text.to_string();
    while let Some(start)=result.find("（+"){
        let Some(end)=result[start..].find('）')else{break;};
        result.replace_range(start..start+end+'）'.len_utf8(),"");
    }
    result
}
fn plan(kind:Kind)->Plan{Plan{kind,profession:String::new(),tag:String::new(),members:BTreeSet::new(),skill_index:0,heal_received:Fp::ONE,range_override:None}}
fn modifier(attr:Attr,item:FormulaItem,value:f64)->(Attr,FormulaItem,Fp){(attr,item,Fp::from_data(value))}
fn authored(o:&TalentObjs,attr:Attr)->bool{
    o.comps.iter().any(|c|c.class=="PassiveBuffAbility"&&c.buffs.values().flatten().any(|b|b.template=="empty"&&b.mods.iter().any(|m|m.0==attr.native())))
}
pub fn compile(c:&Value,o:&TalentObjs)->Option<Plan>{
    let bb=blackboard(&c["blackboard"]);
    let (text,_,missing)=render(c["description"].as_str().or_else(||c["upgradeDescription"].as_str())?,&bb);
    if !missing.is_empty()||bb.values().any(|v|!v.is_finite()){return None;}
    let text=plain(&text);
    let self_stats=|mods|plan(Kind::SelfStats{permanent:mods,active:vec![]});
    if bb.len()==1&&authored(o,Attr::SpRecoveryPerSec){
        let value=*bb.get("sp_recovery_per_sec")?;
        if value>=0.0&&text==format!("自身的技力自然回复速度+{}/秒",number(value)){
            return Some(self_stats(vec![modifier(Attr::SpRecoveryPerSec,FormulaItem::Addition,value)]));
        }
    }
    if bb.len()==2&&authored(o,Attr::MaxHp)&&authored(o,Attr::HpRecoveryPerSecByMaxHpRatio){
        let (hp,regen)=(*bb.get("max_hp")?,*bb.get("hp_recovery_per_sec_by_max_hp_ratio")?);
        let expected=if regen==0.0{format!("生命上限+{}%",number(hp*100.0))}else{format!("生命上限+{}%，每秒回复最大生命{}%的生命",number(hp*100.0),number(regen*100.0))};
        if hp>=0.0&&regen>=0.0&&text==expected{return Some(self_stats(vec![modifier(Attr::MaxHp,FormulaItem::Multiplier,hp),modifier(Attr::HpRecoveryPerSecByMaxHpRatio,FormulaItem::Addition,regen)]));}
    }
    if bb.len()==1&&authored(o,Attr::DefPenetrate){
        let value=*bb.get("def_penetrate")?;
        if (0.0..=1.0).contains(&value)&&text==format!("攻击无视敌人{}%的防御力",number(value*100.0)){
            return Some(self_stats(vec![modifier(Attr::DefPenetrate,FormulaItem::Addition,value)]));
        }
    }
    if bb.len()==1&&o.comps.iter().any(|c|c.class=="GlobalAuraAbility"&&c.buffs.values().flatten().any(|b|b.template=="atk_to_hp_recovery")){
        let value=*bb.get("atk_to_hp_recovery_ratio")?;
        if value>=0.0&&text==format!("在战场时全体友方单位每秒恢复相当于调香师攻击力{}%的生命",number(value*100.0)){
            return Some(plan(Kind::Stats{mods:vec![],own_extra:vec![],squad:false,range:false,double_skill:false,skill_regen:Fp::ZERO,source_regen:Fp::from_data(value),delay:Fp::ZERO,resist:false}));
        }
    }
    None
}

/// [STUB DeckTalentToAddCardCost] The whole selected sentence includes its
/// carried profession reduction as well as the selected extra reduction.
pub fn deck_cost(c:&Value,o:&TalentObjs)->Option<crate::talent_small_a::Plan>{
    let bb=blackboard(&c["blackboard"]);if bb.len()!=1||bb.values().any(|v|!v.is_finite()){return None;}
    let cost=*bb.get("cost")?;if cost.fract()!=0.0||cost>=0.0{return None;}
    let (text,_,missing)=render(c["description"].as_str()?,&bb);if !missing.is_empty(){return None;}
    let text=plain(&text);
    let object=o.comps.iter().find(|x|x.class=="DeckTalentToAddCardCost")?;
    let sel=object.opts.get("_selector")?;
    if sel["excludeMe"]!=0||sel["enableOverride"]!=0||sel["excludeNotInHand"]!=0||sel["excludeNotShowInCardList"]!=0||sel["excludeHiddenByCardState"]!=0||sel["filterTag"]!=""||!sel["mapTags"].as_array()?.is_empty(){return None;}
    let delta=number(cost);
    let base=format!("编入队伍时所有【先锋】职业干员的部署费用{delta}");
    let own=format!("自身部署费用{delta}");
    let mut board:BTreeMap<_,_>=bb.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect();
    let (mask,self_only)=if text==own&&sel["onlySelectMe"]==1&&sel["categoryMask"]==0&&(sel["subprofessionTag"]==""||sel["subprofessionTag"].is_null()){(0,true)}
        else if text==base&&sel["onlySelectMe"]==0&&sel["categoryMask"]==512&&sel["subprofessionTag"]==""{(512,false)}
        else if text==format!("{base}，自身部署费用额外{delta}")&&sel["onlySelectMe"]==1&&sel["categoryMask"]==0&&sel["subprofessionTag"]==""{board.insert("native_deck_base_cost".into(),Fp::from_data(cost));(0,true)}
        else if text==format!("{base}，【尖兵】分支职业干员部署费用额外{delta}")&&sel["onlySelectMe"]==0&&sel["categoryMask"]==512&&sel["subprofessionTag"]=="pioneer"{board.insert("native_deck_base_cost".into(),Fp::from_data(cost));board.insert("native_deck_pioneer_only".into(),Fp::ONE);(512,false)}
        else{return None;};
    Some(crate::talent_small_a::Plan{definition:None,kind:crate::talent_small_a::Kind::DeckCost,device:None,candidate:c.clone(),grids:None,bb:board,text,tags:vec![],mask,self_only,skill_indices:vec![],enabled:true})
}

/// Native token providers can use the ordinary Talent container. The born
/// charge template, token key and complete literal description are checked by
/// the same decoy-token host used by the upgraded SkillInfluencedTalent.
pub fn native_decoy(o:&TalentObjs)->bool{
    o.comps.iter().any(|x|x.class=="Talent")&&o.comps.iter().any(|x|x.class=="PassiveBuffAbility"&&x.buffs.values().flatten().any(|b|b.template=="charge_token[born]"))
}

/// [STUB SkillInfluencedTalent] The hidden carrier's attack/skill selector
/// limits are real operands; DISPLAY supplies the complete four-target prose.
pub fn heal_targets(c:&Value,o:&TalentObjs)->Option<crate::equipment_mode_hosts::Plan>{
    let bb=blackboard(&c["blackboard"]);
    if bb.values().any(|x|!x.is_finite())||!o.comps.iter().any(|x|matches!(x.class.as_str(),"Talent"|"SkillInfluencedTalent"))
        ||!o.comps.iter().any(|x|x.class=="EmptyAbility")
        ||o.comps.iter().any(|x|!matches!(x.class.as_str(),"Talent"|"SkillInfluencedTalent"|"EmptyAbility")){return None;}
    let phase=c["$equipmentPhaseText"].as_str()?;
    if !render(phase,&BTreeMap::new()).0.split('；').any(|s|s=="同时恢复四个友方单位的生命"){return None;}
    if bb.get("attack@max_target")!=Some(&4.0)||!(bb.len()==1||bb.len()==2&&bb.get("skill@max_target")==Some(&4.0)){return None;}
    Some(crate::equipment_mode_hosts::Plan::ExtraHealTargets{count:4})
}
