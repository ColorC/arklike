//! [STUB GlobalAuraAbility/AuraAbility/Heal] Profession, inspiration and
//! selected heal-target clauses; no operator identity dispatch.
use crate::{attributes::{Attr,FormulaItem},fp::Fp,skill::{blackboard,render}};
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Kind { Caster,Medic,Defense,Resistance,InspireAtk,InspireDef,ReducedHeal,SplashHeal,BarrierHeal,ElementHeal }
#[derive(Clone,Debug)]
pub struct Plan {pub key:String,pub kind:Kind,pub values:BTreeMap<String,Fp>,pub mods:Vec<(Attr,FormulaItem,Fp)>,pub targets:usize,pub element:Option<Fp>}
impl Plan {pub fn v(&self,k:&str)->Fp {self.values[k]}}
pub(crate) fn compile(lv:&Value)->Option<Plan> {
    let bb=blackboard(&lv["blackboard"]);let(t,_,missing)=render(lv["description"].as_str()?,&bb);
    if !missing.is_empty(){return None;}
    let(kind,keys):(Kind,&[&str])=if t.contains("所有【术师】干员攻击力") {(Kind::Caster,&["atk","attack_speed"])}
    else if t.contains("所有医疗干员攻击力") {(Kind::Medic,&["atk","ability_range_forward_extend","attack@max_target"])}
    else if t.contains("周围4格内的其余友方单位防御力") {(Kind::Defense,&["bison_s_2[self].def","bison_s_2[ally].def","bison_s_2[self].taunt_level"])}
    else if t.contains("治疗目标数+1")&&t.contains("友方单位获得抵抗") {(Kind::Resistance,&["atk","attack@max_target","one_minus_status_resistance"])}
    else if t.contains("阻挡数-3")&&t.contains("鼓舞效果") {(Kind::InspireAtk,&["atk","block_cnt","attack@atk_to_hp_recovery_ratio"])}
    else if t.contains("阻挡数+1")&&t.contains("鼓舞效果") {(Kind::InspireDef,&["def","max_hp","block_cnt","attack@atk_to_hp_recovery_ratio"])}
    else if t.contains("治疗目标数-1") {(Kind::ReducedHeal,&["atk"])}
    else if t.contains("发射医疗弹")&&t.contains("周围单位的治疗量减半") {(Kind::SplashHeal,&["atk","attack@scale"])}
    else if t.contains("每次治疗使目标获得一个屏障") {(Kind::BarrierHeal,&["atk","base_attack_time","attack@scale"])}
    else if t.contains("每次治疗以元素损伤最严重") {(Kind::ElementHeal,&["atk","attack@max_target"])}else{return None;};
    if keys.iter().any(|k|!bb.contains_key(*k)){return None;}
    let mut mods=vec![];
    if matches!(kind,Kind::ReducedHeal|Kind::SplashHeal|Kind::BarrierHeal|Kind::ElementHeal|Kind::Resistance){mods.push((Attr::Atk,FormulaItem::Multiplier,Fp::from_data(bb["atk"])));}
    if kind==Kind::Caster{mods.push((Attr::AttackSpeed,FormulaItem::Addition,Fp::from_data(bb["attack_speed"])));}
    if kind==Kind::Medic{mods.push((Attr::AbilityRangeForwardExtend,FormulaItem::Addition,Fp::from_data(bb["ability_range_forward_extend"])));}
    if kind==Kind::Defense {mods.push((Attr::Def,FormulaItem::Multiplier,Fp::from_data(bb["bison_s_2[self].def"])));mods.push((Attr::TauntLevel,FormulaItem::Addition,Fp::from_data(bb["bison_s_2[self].taunt_level"])));}
    // Source ActiveBuffAbility's attribute8 formula0 adds authored seconds.
    if kind==Kind::BarrierHeal {mods.push((Attr::BaseAttackTime,FormulaItem::Addition,Fp::from_data(bb["base_attack_time"])));}
    let targets=bb.get("attack@max_target").copied().unwrap_or(if kind==Kind::ReducedHeal{2.}else{1.}) as usize;
    Some(Plan {key:lv["prefabId"].as_str()?.into(),kind,mods,targets,element:None,values:bb.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect()})
}
pub(crate) fn bind(p:&mut Plan,c:&Value,sc:&crate::snapshot::SquadChar)->Result<(),String>{
    if p.kind==Kind::ElementHeal {
        p.element=crate::optalent::active_candidate(&c["trait"],sc.evolve_phase as i64,sc.level,sc.potential_rank).and_then(|t|blackboard(&t["blackboard"]).get("ep_heal_ratio").copied()).map(Fp::from_data);
        if p.element.is_none(){return Err("wandering medic trait operand missing".into());}
    }
    Ok(())
}
#[cfg(all(test, feature = "repo-tests"))]mod tests{#[test]fn unrelated_clauses_stay_unhandled(){assert!(super::compile(&serde_json::json!({"description":"攻击力+20%，未知效果","blackboard":[]})).is_none());}}
