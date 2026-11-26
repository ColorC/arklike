//! [STUB ActiveBuffAbility/Heal] Literal healing, delayed HP loss and planted
//! ground effects. Data binding preserves selected trait/talent operands.
use crate::{fp::Fp,skill::{blackboard,render}};
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum Kind{SpHeal,HitHeal,Debt,Drone,SeedHeal,SeedAttack,Switch,Dedicated}
#[derive(Clone,Debug)]pub struct Plan{pub converts:bool,pub surrounding:bool,pub kind:Kind,pub values:BTreeMap<String,Fp>,pub talent:BTreeMap<String,Fp>,pub heal_scale:Fp,pub maximum_protect:Fp,pub token_grids:Vec<(i32,i32)>}
impl Plan{pub fn v(&self,k:&str)->Fp{self.values.get(k).copied().unwrap_or(Fp::ZERO)}pub fn t(&self,k:&str)->Fp{self.talent.get(k).copied().unwrap_or(Fp::ZERO)}}
pub fn compile(lv:&Value)->Option<Plan>{
    let b=blackboard(&lv["blackboard"]);let(t,_,m)=render(lv["description"].as_str()?,&b);if !m.is_empty()||b.values().any(|v|!v.is_finite()){return None;}
    let(kind,keys):(Kind,&[&str])=
    if t.contains("在治疗目标时为其恢复")&&t.contains("技力"){(Kind::SpHeal,&["attack_speed","sp"])}
    else if t.contains("治疗干员后为其施加一个增益")&&t.contains("每次受到伤害时恢复"){(Kind::HitHeal,&["atk","attack@buff_duration","attack@fixed_heal_value"])}
    else if t.contains("物理与法术伤害的")&&t.contains("变为持续")&&t.contains("生命流失"){(Kind::Debt,&["attack@final_duration","attack@interval","damage_reduce_scale_display"])}
    else if t.contains("可以使用一个辅助无人机"){(Kind::Drone,&["attack_speed","damage_resistance_scale"])}
    else if t.contains("停止攻击专注治疗")&&t.contains("治疗拥有特殊间隔"){(Kind::SeedHeal,&["atk","block_cnt","extra_extend_scale","attack@max_target","base_attack_time"])}
    else if t.contains("敌人经过播种地块")&&t.contains("被传送回该地块"){(Kind::SeedAttack,&["atk","e_atk","e_attack_speed","max_distance"])}
    else if t.replace("的友方","友方").contains("停止攻击并专心对周围友方角色进行治疗"){(Kind::Dedicated,&["atk","base_attack_time"])}
    else if t.contains("技能持续时间无限")&&t.contains("可主动关闭技能")&&t.replace("\\n","，").split(['，','\n']).all(|c|c.starts_with("攻击力+")||c.starts_with("技能持续时间无限")||c=="可主动关闭技能"){(Kind::Switch,&["atk"])}
    else{return None;};
    if keys.iter().any(|k|!b.contains_key(*k)){return None;}
    Some(Plan{converts:false,surrounding:kind==Kind::Dedicated,kind,values:b.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect(),talent:BTreeMap::new(),heal_scale:Fp::ONE,maximum_protect:Fp::ZERO,token_grids:vec![]})
}
pub(crate) fn bind(skill:&mut crate::skill::SkillDef,data:&crate::data::GameData,c:&Value,sc:&crate::snapshot::SquadChar){
    let Some(p)=skill.prefab.as_mut().and_then(|s|std::sync::Arc::make_mut(s).active_buff_text.as_mut())else{return;};let Some(p)=std::sync::Arc::make_mut(p).recovery.as_mut()else{return;};
    if matches!(p.kind,Kind::Switch|Kind::Dedicated){
        p.converts=p.kind==Kind::Dedicated||crate::opprefab::skill_mode(&sc.char_id,sc.skill_index).is_some_and(|m|m.dtype()==Some(crate::data::DamageType::Heal));
        if p.converts{if let Some(t)=crate::optalent::active_candidate(&c["trait"],sc.evolve_phase as i64,sc.level,sc.potential_rank){if let Some(&scale)=blackboard(&t["blackboard"]).get("heal_scale"){p.heal_scale=Fp::from_data(scale);}}}
    }
    if matches!(p.kind,Kind::SpHeal|Kind::Drone){let t=crate::optalent::active_candidate(&c["trait"],sc.evolve_phase as i64,sc.level,sc.potential_rank).expect("healing conversion trait");p.heal_scale=Fp::from_data(blackboard(&t["blackboard"])["heal_scale"]);}
    if matches!(p.kind,Kind::Drone|Kind::SeedHeal|Kind::SeedAttack){
        if let Some(t)=crate::optalent::active_candidate(&c["talents"][0],sc.evolve_phase as i64,sc.level,sc.potential_rank){
            p.talent=blackboard(&t["blackboard"]).into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect();
            if p.kind==Kind::Drone{
                let text=t["description"].as_str().expect("protection prose");
                let maximum=text.split("最大").nth(1).expect("protection cap").split('%').next().unwrap();p.maximum_protect=Fp::from_data(maximum.parse::<f64>().expect("protection percentage")/100.0);
                let token=c["displayTokenDict"].as_object().expect("drone link").keys().next().expect("one support drone");let raw=&data.character_table[token];let t=crate::optalent::active_candidate(&raw["talents"][0],sc.evolve_phase as i64,sc.level,sc.potential_rank).expect("drone protection range");p.token_grids=data.range_grids(t["rangeId"].as_str().unwrap()).expect("drone grids");
            }
        }
    }
}
#[cfg(all(test, feature = "repo-tests"))]mod tests{#[test]fn recovery_requires_duration_and_value(){assert!(super::compile(&serde_json::json!({"description":"治疗干员后为其施加一个增益，使其每次受到伤害时恢复生命","blackboard":[]})).is_none());}}
