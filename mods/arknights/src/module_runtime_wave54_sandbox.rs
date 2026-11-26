//! [STUB SandboxCheckHasFoodBuff/zumama_e_4] Literal sandbox module clauses.
use crate::{equipment_talent_hosts::{Kind as H,Plan},equipment_trait_hosts,fp::Fp,skill::{blackboard,render}};
use serde_json::Value;
#[derive(Clone,Debug)]pub enum Kind{Module{enabled:bool,radius:Fp,block:Fp,fragile:Fp},BlockSp{value:Fp},Carrier}
fn plan(k:Kind)->Plan{Plan{kind:H::Wave54Sandbox(k),profession:String::new(),tag:String::new(),members:Default::default(),skill_index:0,heal_received:Fp::ONE,range_override:None}}
pub fn talent(c:&Value)->Option<Plan>{
 let mode=c["$equipmentGameTag"].as_str()?;
 let b=blackboard(&c["blackboard"]);if b.values().any(|v|!v.is_finite()){return None;}
 let text=render(c["description"].as_str().unwrap_or(""),&b).0;
 // DATA_ONLY supplies the sandbox.4 operand, but retains a separate.2
 // ordinary sentence. Read the selected actual mode, never reuse.4 outside.
 if c["$equipmentDataOnly"]==true&&text.starts_with("阻挡敌人时技力回复速度+0.2/秒")&&b.len()==1&&b.get("sp_recovery_per_sec")==Some(&0.4){return Some(plan(Kind::BlockSp{value:Fp::from_data(if mode=="sandbox"{0.4}else{0.2})}));}
 let resource=c["$equipmentResource"].as_str()?;
 static B:std::sync::OnceLock<std::collections::BTreeMap<String,Value>>=std::sync::OnceLock::new();
 let bs=B.get_or_init(||serde_json::from_str(crate::rule_data_str!("equipment_bindings.json")).expect("equipment bindings"));
 let phase=c["$equipmentPhaseText"].as_str()?;
 if !phase.contains("拥有食物效果时可以回复技力")||!phase.contains("开启技能时会吸引大范围的敌人走向自身所在位置")||b.get("range_radius").is_none_or(|v|*v<=0.){return None;}
 // L1's Talent writes this same radius into the skill board and attaches
 // zumama_e_4 directly in _buffs; L2/3 use the aura's _passiveBuffs. Both
 // feed the selected Module trait's actual radius/food/skill consumer.
 if bs.get(resource)?.as_array()?.iter().any(|p|["_buffs","_passiveBuffs"].into_iter().any(|key|p["fields"][key].as_array().is_some_and(|v|v.iter().any(|b|b["templateKey"]=="zumama_e_4")))){Some(plan(Kind::Carrier))}else{None}
}
pub fn trait_plan(c:&Value,phase:&Value,elite:i64,level:i64,potential:i64)->Option<equipment_trait_hosts::Plan>{
 let mode=phase["$equipmentGameTag"].as_str()?;
 let b=blackboard(&c["blackboard"]);let text=render(c["additionalDescription"].as_str()?,&b).0;
 if b.len()!=1||b.get("sp_recover_ratio")!=Some(&-1.)||!text.contains("拥有食物效果时可以回复技力")||!text.contains("开启技能时会吸引大范围的敌人走向自身所在位置"){return None;}
 let mut board=std::collections::BTreeMap::new();
 for p in phase["parts"].as_array()?.iter().filter(|p|p["isToken"]!=true&&p["target"]=="TALENT"){
  if let Some(c)=crate::optalent::active_candidate(&p["addOrOverrideTalentDataBundle"],elite,level,potential){board.extend(blackboard(&c["blackboard"]));}
 }
 if board.values().any(|v|!v.is_finite())||board.get("range_radius").is_none_or(|v|*v<=0.){return None;}
 let block=*board.get("block_cnt").unwrap_or(&0.);let fragile=*board.get("damage_scale").unwrap_or(&1.);
 if block<0.||block.fract()!=0.||fragile<1.{return None;}
 Some(equipment_trait_hosts::Plan{effects:vec![equipment_trait_hosts::Effect::Wave54Sandbox(Kind::Module{enabled:mode=="sandbox",radius:Fp::from_data(board["range_radius"]),block:Fp::from_data(block),fragile:Fp::from_data(fragile)})],..Default::default()})
}
