//! [STUB Talent/PassiveBuffAbility/ToggleablePassiveBuffAbility]
//! Literal O15 clauses: the selected description and board supply operands.
use crate::{equipment_talent_hosts::{Kind as Host,Plan},fp::Fp,opcomp::TalentObjs,skill::{blackboard,render}};
use serde_json::Value;
use std::collections::BTreeSet;
#[derive(Clone,Debug)]
pub enum Kind {
 TaggedPhysical{scale:Fp},
 IdleStrike{delay:Fp,scale:Fp,stun:Fp},
 KillAttack{each:Fp,speed:Fp,cap:u32}, FrontHeal{normal:Fp,group:Fp},
 SkillSpeed{idle:Fp,active:Fp}, SkillMedicAura{hp:Fp,resist:Fp}, DefensiveSp{normal:Fp,born:Fp},
 EnemySp{value:Fp}, GroundSpeed{value:Fp}, QuietAttack{value:Fp,delay:Fp},
 EmptyCross{atk:Fp,sp:Fp}, AdjacentSp{interval:Fp,value:Fp},
 LowSpRest{ratio:Fp,heal:Fp}, SniperSquad{atk:Fp},
 BornBlockShield{extra:bool}, BornRespawn{seconds:Fp},
 SeaGuard{regen:Fp,reduction:Fp}, SkillHeal{scale:Fp},
}
fn f(n:f64)->Fp{Fp::from_data(n)}
fn after(t:&str,k:&str)->Option<f64>{t.split_once(k)?.1.chars().take_while(|c|c.is_ascii_digit()||*c=='.').collect::<String>().parse().ok()}
fn n(x:Fp)->String{format!("{:.4}",x.to_f64()).trim_end_matches('0').trim_end_matches('.').to_string()}
fn without_potential(mut t:String)->String{while let Some(a)=t.find("（+"){let Some(b)=t[a..].find('）')else{break;};t.replace_range(a..a+b+'）'.len_utf8(),"");}t}
pub fn squad(k:&Kind)->bool{matches!(k,Kind::SniperSquad{..})}
pub fn compile(c:&Value,o:&TalentObjs)->Option<Plan>{
 let bb=blackboard(&c["blackboard"]);let (text,_,missing)=render(c["description"].as_str().unwrap_or(""),&bb);
 if !missing.is_empty()||bb.values().any(|n|!n.is_finite()){return None;}
 let class=|k:&str|o.comps.iter().any(|x|x.class==k);
 let prose=c["$equipmentPhaseText"].as_str().unwrap_or(&text);
 let kind=if text.starts_with("对【感染生物】造成的物理伤害提升")&&bb.len()==1 {Kind::TaggedPhysical{scale:f(*bb.get("atk_scale")?)}}
 else if text.starts_with("如果")&&text.contains("秒内没有主动攻击过，下一次攻击的攻击力提升至")&&text.contains("并晕眩目标")&&bb.len()==3 {Kind::IdleStrike{delay:f(*bb.get("delay")?),scale:f(*bb.get("atk_scale")?),stun:f(*bb.get("stun")?)}}
 else if bb.len()==2&&bb.contains_key("atk")&&bb.contains_key("max_stack_cnt")&&text.is_empty()&&prose.contains("每击杀一名敌人后获得+")&&prose.contains("且攻击力+") {Kind::KillAttack{each:f(bb["atk"]),speed:Fp::ZERO,cap:bb["max_stack_cnt"]as u32}}
 else if text.starts_with("每击杀一名敌人后获得+")&&bb.len()==2&&bb.contains_key("attack_speed")&&bb.contains_key("max_stack_cnt") {Kind::KillAttack{each:Fp::ZERO,speed:f(bb["attack_speed"]),cap:bb["max_stack_cnt"]as u32}}
 else if text.starts_with("技能持续期间外，攻击速度+")&&text.contains("，技能期间攻击速度+")&&bb.len()==2{Kind::SkillSpeed{idle:f(*bb.get("attack_speed")?),active:f(*bb.get("phenxi_e_t_2[in_skill].attack_speed")?)}}
 else if text.starts_with("技能开启时，所有【医疗】和【辅助】干员")&&text.ends_with("获得抵抗")&&bb.keys().all(|k|matches!(k.as_str(),"max_hp"|"one_minus_status_resistance")){Kind::SkillMedicAura{hp:f(bb.get("max_hp").copied().unwrap_or(0.0)),resist:Fp::ONE+f(*bb.get("one_minus_status_resistance")?)}}
 else if text.starts_with("在场时所有受击回复的技能在干员攻击时也回复1点技力，其他卡西米尔干员部署时自身获得")&&bb.len()==2{Kind::DefensiveSp{normal:f(*bb.get("sp")?),born:f(*bb.get("blemsh_e_sp.sp")?)}}
 else if text.starts_with("每攻击一名敌人时为自身与身前一格的我方干员恢复")&&text.contains("并使所有【米诺斯】干员额外恢复")&&bb.len()==2 {Kind::FrontHeal{normal:f(*bb.get("value")?),group:f(*bb.get("pallas_e_t_2.value")?)}}
 else if bb.len()==1&&bb.contains_key("sp_recovery_per_sec")&&text=="攻击范围内存在敌人时技力自然恢复速度+0.2/秒"&&bb["sp_recovery_per_sec"]==0.2 {Kind::EnemySp{value:f(0.2)}}
 else if bb.len()==1&&bb.contains_key("attack_speed")&&text=="范围内存在地面敌人时攻击速度+8"&&bb["attack_speed"]==8.0 {Kind::GroundSpeed{value:f(8.0)}}
 else if text.starts_with("最近")&&text.contains("秒内未受伤害时，攻击力+")&&class("ToggleablePassiveBuffAbility")&&bb.len()==2 {Kind::QuietAttack{value:f(*bb.get("atk")?),delay:f(*bb.get("delay")?)}}
 else if text.starts_with("当周围4格没有敌人时，攻击力+")&&text.contains("，技力自然回复速度+")&&bb.len()==1 {Kind::EmptyCross{atk:f(after(&text,"攻击力+")?/100.0),sp:f(*bb.get("sp_recovery_per_sec")?)}}
 else if text.starts_with("周围8格内有近战友方单位时，自身每")&&text.ends_with("秒回复1点技力")&&bb.len()==2&&class("AdjacentAllyToggleChecker"){Kind::AdjacentSp{interval:f(*bb.get("interval")?),value:f(*bb.get("sp")?)}}
 else if text.starts_with("未开启技能且技力小于或等于最大值一半时，停止攻击并每秒恢复")&&text.ends_with("最大生命值")&&bb.len()==2 {Kind::LowSpRest{ratio:f(*bb.get("sp_ratio")?),heal:f(*bb.get("hp_recovery_per_sec_by_max_hp_ratio")?)}}
 else if text.starts_with("携带黑和另外至少一名【狙击】干员时，所有【狙击】干员的攻击力+")&&bb.len()==1&&class("DeckBuffTalent") {Kind::SniperSquad{atk:f(*bb.get("atk")?)}}
 else if text.starts_with("部署后，使场上阻挡数大于等于3的友方近战单位获得1层物理护盾")&&bb.is_empty() {Kind::BornBlockShield{extra:text.contains("额外再获得1层")}}
 else if text.starts_with("部署时，使正在再部署的【卡西米尔】阵营干员缩短")&&text.ends_with('秒')&&bb.len()==1 {Kind::BornRespawn{seconds:f(*bb.get("remaining_respawn_time")?)}}
 else if text.starts_with("在场时，所有【深海猎人】干员每秒回复")&&text.contains("最大生命值且受到敌人的物理与法术伤害降低")&&bb.len()==2 {Kind::SeaGuard{regen:f(*bb.get("hp_recovery_per_sec_by_max_hp_ratio")?),reduction:f(*bb.get("damage_resistance")?)}}
 else if text.starts_with("技能的治疗效果提高")&&bb.len()==1 {Kind::SkillHeal{scale:f(*bb.get("heal_scale")?)}}
 else{return None;};
 let clean=without_potential(text.clone());
 let expected=match &kind{
  Kind::TaggedPhysical{scale}=>Some(format!("对【感染生物】造成的物理伤害提升{}%",n((*scale-Fp::ONE).mul(Fp::from_int(100))))),
  Kind::IdleStrike{delay,scale,stun}=>Some(format!("如果{}秒内没有主动攻击过，下一次攻击的攻击力提升至{}%并晕眩目标{}秒",n(*delay),n(scale.mul(Fp::from_int(100))),n(*stun))),
  Kind::SkillSpeed{idle,active}=>Some(format!("技能持续期间外，攻击速度+{}，技能期间攻击速度+{}",n(*idle),n(*active))),
  Kind::SkillMedicAura{hp,..}=>Some(format!("技能开启时，所有【医疗】和【辅助】干员{}获得抵抗",if *hp>Fp::ZERO{format!("生命上限+{}%并",n(hp.mul(Fp::from_int(100))))}else{String::new()})),
  Kind::DefensiveSp{normal,born}=>Some(format!("在场时所有受击回复的技能在干员攻击时也回复{}点技力，其他卡西米尔干员部署时自身获得{}点技力",n(*normal),n(*born))),
  Kind::FrontHeal{normal,group}=>Some(format!("每攻击一名敌人时为自身与身前一格的我方干员恢复{}点生命值并使所有【米诺斯】干员额外恢复{}点生命值",n(*normal),n(*group))),
  Kind::QuietAttack{value,delay}=>Some(format!("最近{}秒内未受伤害时，攻击力+{}%",n(*delay),n(value.mul(Fp::from_int(100))))),
  Kind::EmptyCross{atk,sp}=>Some(format!("当周围4格没有敌人时，攻击力+{}%，技力自然回复速度+{}/秒",n(atk.mul(Fp::from_int(100))),n(*sp))),
  Kind::AdjacentSp{interval,value}=>Some(format!("周围8格内有近战友方单位时，自身每{}秒回复{}点技力",n(*interval),n(*value))),
  Kind::LowSpRest{ratio,heal}=>{if *ratio!=f(0.5){return None;}Some(format!("未开启技能且技力小于或等于最大值一半时，停止攻击并每秒恢复{}%最大生命值",n(heal.mul(Fp::from_int(100)))))},
  Kind::SniperSquad{atk}=>Some(format!("携带黑和另外至少一名【狙击】干员时，所有【狙击】干员的攻击力+{}%",n(atk.mul(Fp::from_int(100))))),
  Kind::BornBlockShield{extra}=>Some(format!("部署后，使场上阻挡数大于等于3的友方近战单位获得1层物理护盾{}",if *extra{"，【卡西米尔】阵营干员额外再获得1层"}else{""})),
  Kind::BornRespawn{seconds}=>Some(format!("部署时，使正在再部署的【卡西米尔】阵营干员缩短{}秒",n(*seconds))),
  Kind::SeaGuard{regen,reduction}=>Some(format!("在场时，所有【深海猎人】干员每秒回复{}%最大生命值且受到敌人的物理与法术伤害降低{}%",n(regen.mul(Fp::from_int(100))),n(reduction.mul(Fp::from_int(100))))),
  Kind::SkillHeal{scale}=>Some(format!("技能的治疗效果提高{}%",n((*scale-Fp::ONE).mul(Fp::from_int(100))))),
  _=>None,
 };
 if expected.is_some_and(|expected|expected!=clean){return None;}
 let tag=if matches!(kind,Kind::TaggedPhysical{..}){"infection"}else if matches!(kind,Kind::FrontHeal{..}){"minos"}else if matches!(kind,Kind::SeaGuard{..}){"abyssal"}else if matches!(kind,Kind::BornRespawn{..}|Kind::BornBlockShield{..}|Kind::DefensiveSp{..}){"kazimierz"}else{""};
 Some(Plan{kind:Host::Next(kind),tag:tag.into(),profession:String::new(),members:BTreeSet::new(),skill_index:0,heal_received:Fp::ONE,range_override:None})
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests{
 use super::*;
 #[test]
 fn full_text_and_board_must_agree(){
  let o=TalentObjs::default();let c=serde_json::json!({"description":"技能的治疗效果提高20%","blackboard":[{"key":"heal_scale","value":1.2}]});
  assert!(compile(&c,&o).is_some());let mut bad=c.clone();bad["blackboard"][0]["value"]=serde_json::json!(1.3);assert!(compile(&bad,&o).is_none());
  let mut bad=c;bad["description"]=serde_json::json!("技能的治疗效果提高20%，且使敌人晕眩");assert!(compile(&bad,&o).is_none());
 }
}
