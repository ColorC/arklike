//! [STUB DeckBuffTalent/FilterBuffToggleChecker/ProfessionCntToggleChecker]
//! Complete selected text clauses use live skill, status and character counts.
use crate::{attributes::{Attr,FormulaItem},equipment_talent_hosts::{Kind as Host,Plan},fp::Fp,opcomp::TalentObjs,skill::{blackboard,render}};
use serde_json::Value;
use std::collections::{BTreeMap,BTreeSet};
#[derive(Clone,Debug)]
pub enum Kind{
    StudentAttack{each:Fp,cap:Fp},
    FullStackAttack{key:String,atk:Fp,cap:u32},
    BurningMagic{count:u32,scale:Fp,global:bool},
}
fn n(v:f64)->String{format!("{v:.4}").trim_end_matches('0').trim_end_matches('.').to_string()}
fn plan(kind:Kind,tag:&str)->Plan{Plan{kind:Host::NativeConditions(kind),profession:String::new(),tag:tag.into(),members:BTreeSet::new(),skill_index:0,heal_received:Fp::ONE,range_override:None}}
fn after(text:&str,marker:&str)->Option<f64>{text.split_once(marker)?.1.chars().take_while(|x|x.is_ascii_digit()||*x=='.').collect::<String>().parse().ok()}
fn template_data()->&'static BTreeMap<String,Value>{
    static RAW:std::sync::OnceLock<BTreeMap<String,Value>>=std::sync::OnceLock::new();
    RAW.get_or_init(||serde_json::from_str(crate::rule_data_str!("equipment_native_condition_templates.json")).expect("selected native condition templates"))
}
fn node(v:&Value,name:&str)->bool{v["$type"].as_str().is_some_and(|s|s.split(',').next().unwrap_or("").ends_with(&format!("+{name}")))}
fn full_gate(key:&str)->bool{
    template_data().values().any(|v|{
        let Some(actions)=v["eventToActions"]["ON_OTHER_BUFF_START"].as_array()else{return false;};
        actions.iter().any(|a|node(a,"FilterByBuffStackCount")&&a["_stackCountKey"]=="max_stack_cnt"&&a["_condType"]=="GE")
            &&actions.iter().any(|a|node(a,"CreateBuff")&&a["_buff"]["buffKey"]==key&&a["_buffOwner"]=="BUFF_SOURCE")
            &&actions.first().is_some_and(|a|node(a,"CheckMainBuffId")&&a["_idToFilter"]=="sluggish")
    })
}
pub fn squad(kind:&Kind)->bool{matches!(kind,Kind::StudentAttack{..})}
pub fn compile(c:&Value,o:&TalentObjs)->Option<Plan>{
    let bb=blackboard(&c["blackboard"]);if bb.values().any(|v|!v.is_finite()){return None;}
    let (text,_,missing)=render(c["description"].as_str().unwrap_or(""),&bb);if !missing.is_empty(){return None;}
    let phase=render(c["$equipmentPhaseText"].as_str().unwrap_or(&text),&BTreeMap::new()).0;
    if bb.len()==2&&bb.contains_key("init_atk")&&bb.contains_key("max_atk"){
        let part=o.comps.iter().find(|x|x.class=="DeckBuffTalent")?;
        let opt=part.opts.get("_options")?;let sel=&opt["selector"];
        let tag=sel["filterTag"].as_str()?;
        if tag!="student"||sel["categoryMask"]!=1023||sel["onlySelectMe"]!=0||sel["excludeMe"]!=0||opt["minCntToTrig"]!=0||opt["useOtherSelectorWhenGetBuff"]!=0{return None;}
        let (each,cap)=(bb["init_atk"],bb["max_atk"]);
        if each<=0.0||cap<each{return None;}
        let sentence=format!("每有一名【乌萨斯学生自治团】干员处于技能期间时，【乌萨斯学生自治团】干员的攻击力额外+{}%（最多+{}%）",n(each*100.0),n(cap*100.0));
        if !phase.contains(&sentence)||!part.buffs.values().flatten().any(|b|template_data().get(&b.template).is_some_and(|v|v["eventToActions"]["ON_SKILL_START"].as_array().is_some_and(|a|a.first().is_some_and(|x|node(x,"AddGlobalBlackboard")))&&v["eventToActions"]["ON_BUFF_TRIGGER"].as_array().is_some_and(|a|a.iter().any(|x|node(x,"CalculateBlackboardValueViaParams")&&x["_inputKey"]=="init_atk"&&x["_maxValueKey"]=="max_atk")))){return None;}
        return Some(plan(Kind::StudentAttack{each:Fp::from_data(each),cap:Fp::from_data(cap)},tag));
    }
    if bb.len()==1&&bb.contains_key("atk")&&o.comps.iter().any(|x|x.class=="FilterBuffToggleChecker"){
        let checker=o.comps.iter().find(|x|x.class=="FilterBuffToggleChecker")?;
        let key=checker.opts.get("_buffKey")?.as_str()?;
        if checker.opt_i64("_excludeBuff")!=0||!full_gate(key)||!o.comps.iter().any(|x|x.class=="ToggleablePassiveBuffAbility"&&x.buffs.values().flatten().any(|b|b.template=="empty"&&b.mods.iter().any(|m|m.0==Attr::Atk.native()&&m.1==1))){return None;}
        let atk=bb["atk"];let cap=after(&phase,"最多叠加")?;
        if atk<=0.0||cap<1.0||cap.fract()!=0.0||!phase.contains(&format!("叠满后使自身攻击力+{}%",n(atk*100.0))){return None;}
        return Some(plan(Kind::FullStackAttack{key:key.into(),atk:Fp::from_data(atk),cap:cap as u32},""));
    }
    if bb.len()==2&&bb.contains_key("cnt")&&bb.contains_key("damage_scale"){
        let checker=o.comps.iter().find(|x|x.class=="ProfessionCntToggleChecker")?;
        if checker.opt_i64("_professionMask")!=639||checker.opt_i64("_forceToggleFlag")!=0||checker.opt_i64("_checkMaxSameProfessionCount")!=0||checker.opt_i64("_checkMaxDifferentProfessionCount")!=0{return None;}
        let (count,scale)=(bb["cnt"],bb["damage_scale"]);
        if count<1.0||count.fract()!=0.0||scale<=1.0||!phase.contains(&format!("不低于{}时，自身对处于灼燃损伤爆发期间的目标造成的法术伤害提升{}%",n(count),n((scale-1.0)*100.0))){return None;}
        if !o.comps.iter().any(|x|x.buffs.values().flatten().any(|b|b.template=="damage_scale[target_in_fire_break][magic]")){return None;}
        let modes=c["validModeIndices"].as_array()?;
        let global=if modes==&vec![Value::from(3)]&&o.comps.iter().any(|x|x.class=="ToggleablePassiveAbilityGroup")&&o.comps.iter().any(|x|x.class=="GlobalAuraAbility"){true}
            else if modes==&vec![Value::from(0),Value::from(1),Value::from(2)]&&o.comps.iter().any(|x|x.class=="ToggleablePassiveBuffAbility"){false}else{return None;};
        return Some(plan(Kind::BurningMagic{count:count as u32,scale:Fp::from_data(scale),global},""));
    }
    // The original carried attack clause remains a separate native component
    // when the selected module adds its independent skill-count carrier.
    if bb.len()==1&&bb.contains_key("atk")&&o.comps.iter().any(|x|x.class=="DeckBuffTalent"){
        let value=bb["atk"];
        let prefix=format!("编入队伍时，所有【乌萨斯学生自治团】干员攻击力+{}%",n(value*100.0));
        let base=text.split('，').take(2).collect::<Vec<_>>().join("，");
        // Potential annotations lie after the base percentage. They carry no
        // second effect and the selected board already contains their sum.
        if (base==prefix||base.starts_with(&format!("{prefix}（+")))&&value>=0.0{
            let mut p=plan(Kind::StudentAttack{each:Fp::ZERO,cap:Fp::ZERO},"student");
            p.kind=Host::Stats{mods:vec![(Attr::Atk,FormulaItem::Multiplier,Fp::from_data(value))],own_extra:vec![],squad:true,range:false,double_skill:false,skill_regen:Fp::ZERO,source_regen:Fp::ZERO,delay:Fp::ZERO,resist:false};
            return Some(p);
        }
    }
    None
}
