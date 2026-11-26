//! [STUB Sbell2AttachListenerToTileAbility/ActiveBuffAbility] Literal snow
//! layers and temporary attraction. Shared tile-snow Host owns all sources.
use crate::{fp::Fp,skill::{blackboard,render}};
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum Kind{SnowGrow,SnowAttract}
#[derive(Clone,Debug)]pub struct Plan{pub mode:u8,pub kind:Kind,pub values:BTreeMap<String,Fp>,pub talent:BTreeMap<String,Fp>}
impl Plan{pub fn v(&self,k:&str)->Fp{self.values.get(k).copied().unwrap_or(Fp::ZERO)}pub fn t(&self,k:&str)->Fp{self.talent.get(k).copied().unwrap_or(Fp::ZERO)}}
pub fn compile(lv:&Value)->Option<Plan>{let b=blackboard(&lv["blackboard"]);let(t,_,m)=render(lv["description"].as_str()?,&b);if !m.is_empty()||b.values().any(|v|!v.is_finite()){return None;}
    let(kind,keys):(Kind,&[&str])=if t.contains("积雪超过5层")&&t.contains("目标点变为冻结状态"){(Kind::SnowGrow,&["attack@atk_scale_s2","talent@s2_magic_scale","talent@max_cast_tile_count","talent@cold"])}else if t.contains("立即诱导攻击范围内的所有敌人")&&t.contains("积雪生成速度加快"){(Kind::SnowAttract,&["atk","attack_speed","attract_time","interval","magic_resist_penetrate_fixed","attack@atk_scale_s3"])}else{return None;};
    if keys.iter().any(|k|!b.contains_key(*k)){return None;}Some(Plan{mode:0,kind,values:b.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect(),talent:BTreeMap::new()})}
pub(crate) fn bind(skill:&mut crate::skill::SkillDef,c:&Value,sc:&crate::snapshot::SquadChar){let Some(p)=skill.prefab.as_mut().and_then(|p|std::sync::Arc::make_mut(p).active_buff_text.as_mut())else{return;};let Some(p)=std::sync::Arc::make_mut(p).terrain.as_mut()else{return;};p.mode=crate::opcomp::data().modes[&sc.char_id].iter().position(|m|m==&format!("S{}",sc.skill_index+1)).expect("authored snow skill mode") as u8;let t=crate::optalent::active_candidate(&c["talents"][0],sc.evolve_phase as i64,sc.level,sc.potential_rank).expect("snow talent");p.talent=blackboard(&t["blackboard"]).into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect();for k in ["interval","max_cast_cnt","move_speed","talent_magic_scale"]{assert!(p.talent.contains_key(k),"snow operand {k}");}}
#[cfg(all(test, feature = "repo-tests"))]mod tests{#[test]fn snow_requires_both_attack_and_ground_operands(){assert!(super::compile(&serde_json::json!({"description":"积雪超过5层时会扩散，目标点变为冻结状态","blackboard":[]})).is_none());}}
