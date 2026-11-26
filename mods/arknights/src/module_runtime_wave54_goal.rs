//! [STUB PassiveAttachmentAbility/CheckTileTypesMask/CreateBuffInCircleRange]
//! Air attacks, goal-tile entry and skill splash use ordinary combat events.
use crate::{equipment_talent_hosts::{Kind as Host,Plan},fp::Fp,skill::{blackboard,render}};
use serde_json::Value;
#[derive(Clone,Debug)]pub enum Kind{AirAttack{scale:Fp,silence:Fp},Goal{life:i64,levitate:Fp,enabled:bool},Splash{radius:Fp,enabled:bool}}
fn plan(kind:Kind)->Plan{Plan{kind:Host::Wave54Goal(kind),profession:String::new(),tag:String::new(),members:Default::default(),skill_index:0,heal_received:Fp::ONE,range_override:None}}
pub fn talent(c:&Value)->Option<Plan>{
    let b=blackboard(&c["blackboard"]);if b.values().any(|v|!v.is_finite()){return None;}
    let (t,_,missing)=render(c["description"].as_str().unwrap_or(""),&b);if !missing.is_empty(){return None;}
    let phase=c["$equipmentPhaseText"].as_str().unwrap_or(&t);let v=|k:&str|b.get(k).copied().map(Fp::from_data);
    // The base air/silence sentence is mode independent. Its additional
    // module sentences have separate selected carriers below.
    if t.starts_with("攻击空中敌人时攻击力提升至")&&t.contains("并使其特殊能力失效")&&b.len()==2&&b.contains_key("atk_scale")&&b.contains_key("silence"){return Some(plan(Kind::AirAttack{scale:v("atk_scale")?,silence:v("silence")?}));}
    let enabled=c["$equipmentGameTag"].as_str()?=="roguelike";
    if phase.contains("首次部署获得1点临时目标生命值")&&phase.contains("首次有敌人进入目标点所在地块时")&&b.len()==2&&b.contains_key("life_point")&&b.contains_key("levitate_duration"){
        if b["life_point"]<0.||b["life_point"].fract()!=0.{return None;}
        return Some(plan(Kind::Goal{life:b["life_point"]as i64,levitate:v("levitate_duration")?,enabled}));
    }
    if phase.contains("自身技能会对敌人及其周围的目标同时造成浮空效果和伤害效果")&&b.len()==1&&b.get("range_radius").is_some_and(|v|*v>0.){return Some(plan(Kind::Splash{radius:v("range_radius")?,enabled}));}
    None
}
pub fn trait_plan(c:&Value,phase:&Value,elite:i64,level:i64,potential:i64)->Option<crate::equipment_trait_hosts::Plan>{
    let b=blackboard(&c["blackboard"]);if b.len()!=2||!b.contains_key("sp")||!b.contains_key("magic_resist_penetrate_fixed")||b.values().any(|v|!v.is_finite()){return None;}
    let prose=phase["parts"].as_array()?.iter().filter_map(|p|crate::optalent::active_candidate(&p["overrideTraitDataBundle"],elite,level,potential)).filter_map(|c|c["additionalDescription"].as_str()).map(|s|render(s,&Default::default()).0).collect::<Vec<_>>().join("；");
    if !prose.contains("每个敌人首次进入目标点所在地块时，恢复自身")||!prose.contains("点法术抗性"){return None;}
    let active=phase["$equipmentGameTag"].as_str()?=="roguelike";
    Some(if active{crate::equipment_trait_hosts::Plan{effects:vec![crate::equipment_trait_hosts::Effect::GoalSp{ratio:Fp::from_data(b["sp"]),penetration:Fp::from_data(b["magic_resist_penetrate_fixed"])}],..Default::default()}}else{Default::default()})
}
#[cfg(all(test, feature = "repo-tests"))]mod tests{use super::*;#[test]fn incomplete_air_sentence_refuses(){assert!(talent(&serde_json::json!({"description":"攻击空中敌人时攻击力提升至145%，并使其特殊能力失效5秒","blackboard":[{"key":"atk_scale","value":1.45}]})).is_none());}}
