//! [STUB Talent/ActiveBuffAbility] Literal talent overrides, using the selected
//! talent, trait, faction and skill blackboards without identity dispatch.
use crate::{fp::Fp,skill::{blackboard,render}};
use serde_json::Value;
use std::collections::{BTreeMap,BTreeSet};
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum Kind{CounterGuard,DoubleProc,Aura,Root,Penetration,EliteCharge,ArmorStacks}
#[derive(Clone,Debug)]pub struct Plan {
    pub kind:Kind,pub values:BTreeMap<String,Fp>,pub talent:BTreeMap<String,Fp>,
    pub group:BTreeSet<String>,pub charge_cap:u32,
}
impl Plan {
    pub fn v(&self,k:&str)->Fp {self.values.get(k).copied().unwrap_or(Fp::ZERO)}
    pub fn t(&self,k:&str)->Fp {self.talent.get(k).copied().unwrap_or(Fp::ZERO)}
}
pub fn compile(lv:&Value)->Option<Plan>{
    let bb=blackboard(&lv["blackboard"]);let(t,_,missing)=render(lv["description"].as_str()?,&bb);
    if !missing.is_empty()||bb.values().any(|v|!v.is_finite()){return None;}
    let(kind,keys):(Kind,&[&str])=
    if t.contains("下次受到的物理伤害减少")&&t.contains("触发后下次攻击") {(Kind::CounterGuard,&["damage_resistance","attack@defensive_atk_scale"])}
    else if t.contains("攻击变为二连击")&&t.contains("天赋发动概率提升至") {(Kind::DoubleProc,&["atk","talent@prob"])}
    else if t.contains("第一天赋的效果提升至")&&t.contains("倍") {(Kind::Aura,&["atk","talent_scale"])}
    else if t.contains("天赋的触发几率提升至") {(Kind::Root,&["atk","talent_scale"])}
    else if t.contains("天赋无视防御的概率提高至") {(Kind::Penetration,&["atk","talent_scale"])}
    else if t.contains("只以精英或领袖敌人为攻击目标")&&t.contains("第一天赋的伤害加成") {(Kind::EliteCharge,&["atk","attack_speed","talent_scale_multiplier"])}
    else if t.contains("第一天赋使目标防御力降低")&&t.contains("最多叠加8次") {(Kind::ArmorStacks,&["attack@atk_scale","attack@max_target","attack_speed"])}
    else{return None;};
    if keys.iter().any(|k|!bb.contains_key(*k)){return None;}
    Some(Plan{kind,values:bb.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect(),talent:BTreeMap::new(),group:BTreeSet::new(),charge_cap:0})
}
pub(crate) fn bind(skill:&mut crate::skill::SkillDef,data:&crate::data::GameData,c:&Value,sc:&crate::snapshot::SquadChar){
    let Some(p)=skill.prefab.as_mut().and_then(|s|std::sync::Arc::make_mut(s).active_buff_text.as_mut())else{return;};
    let Some(p)=std::sync::Arc::make_mut(p).talent.as_mut()else{return;};
    if p.kind!=Kind::CounterGuard {
        let t=crate::optalent::active_candidate(&c["talents"][0],sc.evolve_phase as i64,sc.level,sc.potential_rank).expect("skill modifies an unlocked first talent");
        p.talent=blackboard(&t["blackboard"]).into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect();
    }
    if p.kind==Kind::DoubleProc {
        let group=c["groupId"].as_str().expect("talent group link");
        p.group=data.character_table.as_object().unwrap().iter().filter(|(_,c)|c["groupId"].as_str()==Some(group)).map(|(k,_)|k.clone()).collect();
    }
    if p.kind==Kind::EliteCharge {
        let t=crate::optalent::active_candidate(&c["trait"],sc.evolve_phase as i64,sc.level,sc.potential_rank).expect("stored attack trait");
        p.charge_cap=blackboard(&t["blackboard"])["times"] as u32;
    }
}
#[cfg(all(test, feature = "repo-tests"))]mod tests {
    #[test]fn probability_and_target_operands_are_required(){
        assert!(super::compile(&serde_json::json!({"description":"攻击变为二连击，天赋发动概率提升至60%","blackboard":[]})).is_none());
        assert!(super::compile(&serde_json::json!({"description":"只以精英或领袖敌人为攻击目标，第一天赋的伤害加成提升至原本140%","blackboard":[]})).is_none());
    }
}
