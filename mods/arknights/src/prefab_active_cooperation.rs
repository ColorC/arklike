//! [STUB Talent/ActiveBuffAbility] Literal first-talent, attack-stack and
//! melee-aura clauses. Character data supplies the selected talent operands.
use crate::{fp::Fp,skill::{blackboard,render}};
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum Kind{RootStack,Probability,ArmorArrow,MeleeAura,ExtraMagic}
#[derive(Clone,Debug)]pub struct Plan{pub kind:Kind,pub values:BTreeMap<String,Fp>,pub talents:Vec<BTreeMap<String,Fp>>,pub lesser:bool,pub duration:Fp}
impl Plan{pub fn v(&self,k:&str)->Fp{self.values.get(k).copied().unwrap_or(Fp::ZERO)}
    pub fn t(&self,i:usize,k:&str)->Fp{self.talents.get(i).and_then(|b|b.get(k)).copied().unwrap_or(Fp::ZERO)}}
pub fn compile(lv:&Value)->Option<Plan>{
    let b=blackboard(&lv["blackboard"]);let(t,_,missing)=render(lv["description"].as_str()?,&b);
    if !missing.is_empty()||b.values().any(|v|!v.is_finite()){return None;}
    let(kind,keys):(Kind,&[&str])=
    if t.contains("每次攻击使自身攻击速度")&&t.contains("最多叠加"){(Kind::RootStack,&["atk","attack_speed","max_stack_cnt"])}
    else if t.contains("第一天赋的触发几率提升至")&&t.contains("逐渐获得"){(Kind::Probability,&["atk","value","talent@prob_scaler","rfalcn_s_2[cost].interval","rfalcn_s_2[cost].cost"])}
    else if t.contains("天赋的发动概率提高至"){(Kind::ArmorArrow,&["atk","talent@prob"])}
    else if t.contains("第一天赋效果提升至"){(Kind::MeleeAura,&["talent_scale"])}
    else if t.contains("每次攻击附加攻击力")&&t.contains("击败敌人后部署费用回复"){(Kind::ExtraMagic,&["atk","attack@skill.atk_scale"])}
    else{return None;};
    if kind==Kind::MeleeAura && !t.split(['，','；']).all(|c|c.starts_with("第一天赋效果提升至")||c.starts_with("阻挡数小于3的近战干员")||c.starts_with("攻击力+")||c.starts_with("攻击范围+")||c.starts_with("阻挡数+")||c=="同时攻击阻挡的所有敌人"){return None;}
    if keys.iter().any(|k|!b.contains_key(*k)){return None;}
    Some(Plan{kind,values:b.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect(),talents:vec![],lesser:t.contains("阻挡数小于3"),duration:Fp::from_data(lv["duration"].as_f64()?)})
}
pub(crate) fn bind(skill:&mut crate::skill::SkillDef,c:&Value,sc:&crate::snapshot::SquadChar){
    let Some(p)=skill.prefab.as_mut().and_then(|s|std::sync::Arc::make_mut(s).active_buff_text.as_mut())else{return;};
    let Some(p)=std::sync::Arc::make_mut(p).cooperation.as_mut()else{return;};
    p.talents=c["talents"].as_array().into_iter().flatten().map(|t|crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank).map(|t|blackboard(&t["blackboard"]).into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect()).unwrap_or_default()).collect();
}
#[cfg(all(test, feature = "repo-tests"))]mod tests{#[test]fn missing_talent_operands_refuse(){assert!(super::compile(&serde_json::json!({"description":"天赋的发动概率提高至100%","duration":20,"blackboard":[]})).is_none());}}
