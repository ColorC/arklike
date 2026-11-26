//! [STUB ActiveBuffAbility] Literal persistent areas, attached units and
//! linked enemies. Description shapes choose behaviour; table keys link assets.
use crate::{fp::Fp, skill::{blackboard,render}};
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Kind {Burn,Erosion,Drone,Orbit,Union,Freeling,Candle}
#[derive(Clone,Debug)]
pub struct Plan {
    pub kind:Kind,pub values:BTreeMap<String,Fp>,pub trait_:BTreeMap<String,Fp>,
    pub token_range:Vec<(i32,i32)>,pub extra_enemy:String,
}
impl Plan {pub fn v(&self,k:&str)->Fp{self.values.get(k).copied().unwrap_or(Fp::ZERO)}
    pub fn t(&self,k:&str)->Fp{self.trait_.get(k).copied().unwrap_or(Fp::ZERO)}}
pub fn compile(lv:&Value)->Option<Plan>{
    let bb=blackboard(&lv["blackboard"]);let(t,_,missing)=render(lv["description"].as_str()?,&bb);
    if !missing.is_empty()||bb.values().any(|v|!v.is_finite()){return None;}
    let(kind,keys):(Kind,&[&str])=
    if t.contains("灼烧地段") {(Kind::Burn,&["atk","base_attack_time","attack@max_target","attack@hp_ratio","move_speed","atk_scale","element_damage_scale"])}
    else if t.contains("侵蚀损伤")&&t.contains("冷却恢复速度") {(Kind::Erosion,&["attack@max_target","attack@extra_atk_scale","attack@ep_damage_ratio","attack@ep_break_recover_speed"])}
    else if t.contains("自身与浮游单元")&&t.contains("晕眩") {(Kind::Drone,&["atk","attack@prob","attack@stun"])}
    else if t.contains("微尘")&&t.contains("不再碰撞友方") {(Kind::Orbit,&["extra_cnt","outside_radius","attack@atk","atk_scale","unmoveable_duration","dynamic_spd"])}
    else if t.contains("援军原本攻击范围") {(Kind::Union,&["attack@atk_scale","base_attack_time","attack@slow_down","attack@slow_down_time","attack@max_stack_cnt","attack@slow_down_max","attack_trigger_cnt","max_trigger_cnt","cost_period","closur_s_3[add_cost_period].cost","closur_s_3[add_cost_period].interval"])}
    else if t.contains("小自在")&&t.contains("召唤/刷新") {(Kind::Freeling,&["atk","base_attack_time"])}
    else if t.contains("心烛只受") {(Kind::Candle,&["atk","attack_speed","attack@max_target","attack@max_hp_scale","attack@def_scale","attack@magic_resistance_scale"])}
    else{return None;};
    if keys.iter().any(|k|!bb.contains_key(*k)){return None;}
    Some(Plan{kind,values:bb.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect(),trait_:BTreeMap::new(),token_range:vec![],extra_enemy:String::new()})
}
pub(crate) fn bind(skill:&mut crate::skill::SkillDef,data:&crate::data::GameData,c:&Value,sc:&crate::snapshot::SquadChar){
    let Some(p)=skill.prefab.as_mut().and_then(|s|std::sync::Arc::make_mut(s).active_buff_text.as_mut())else{return;};
    let Some(p)=std::sync::Arc::make_mut(p).field.as_mut()else{return;};
    if p.kind==Kind::Drone {
        let t=crate::optalent::active_candidate(&c["trait"],sc.evolve_phase as i64,sc.level,sc.potential_rank).expect("floating unit trait");
        p.trait_=blackboard(&t["blackboard"]).into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect();
        for key in ["init_atk_scale","delta_atk_scale","max_atk_scale","max_stack_cnt"]{assert!(p.trait_.contains_key(key),"floating unit trait operand {key}");}
    }
    if p.kind==Kind::Orbit {
        let t=crate::optalent::active_candidate(&c["talents"][0],sc.evolve_phase as i64,sc.level,sc.potential_rank).expect("orb talent");
        p.trait_=blackboard(&t["blackboard"]).into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect();
        for key in ["cnt","range_radius","cooldown","talent_duration","attack@trait_mul"]{assert!(p.trait_.contains_key(key),"orb talent operand {key}");}
    }
    if p.kind==Kind::Union {
        let t=crate::optalent::active_candidate(&c["talents"][0],sc.evolve_phase as i64,sc.level,sc.potential_rank).expect("tactical point talent");
        let raw=&data.character_table[t["tokenKey"].as_str().expect("tactical point asset")];
        let id=raw["skills"][sc.skill_index]["skillId"].as_str().expect("tactical point skill");
        // Token skills may author a single invariant level, independently
        // of the operator's ten skill/mastery levels.
        let levels=data.skill_table[id]["levels"].as_array().expect("tactical point levels");
        let lv=&levels[sc.main_skill_lvl.saturating_sub(1).min(levels.len().checked_sub(1).expect("nonempty tactical point levels"))];
        let rid=lv["rangeId"].as_str().or_else(||raw["phases"][sc.evolve_phase.min(raw["phases"].as_array().unwrap().len()-1)]["rangeId"].as_str()).expect("tactical point range");
        p.token_range=data.range_grids(rid).expect("tactical point grids");
    }
    if p.kind==Kind::Candle {
        for t in c["talents"].as_array().into_iter().flatten().filter_map(|t|crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank)) {
            if blackboard(&t["blackboard"]).get("skill_index").is_some_and(|v|*v as usize!=sc.skill_index){continue;}
            if let Some(k)=t["blackboard"].as_array().into_iter().flatten().find(|v|v["key"]=="take_extra_enemy_key").and_then(|v|v["valueStr"].as_str()){p.extra_enemy=k.into();}
        }
        assert!(!p.extra_enemy.is_empty(),"linked enemy asset");
    }
}
#[cfg(all(test, feature = "repo-tests"))]mod tests{
    #[test]fn field_operands_are_required(){
        assert!(super::compile(&serde_json::json!({"description":"攻击留下灼烧地段","blackboard":[]})).is_none());
        assert!(super::compile(&serde_json::json!({"description":"心烛只受自身攻击影响","blackboard":[]})).is_none());
    }
}
