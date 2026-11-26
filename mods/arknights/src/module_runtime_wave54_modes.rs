//! [STUB GameTagToggleChecker/GlobalAuraAbility/ModifyAbilityBlackboard]
//! Mode-scoped text clauses retain their ordinary attribute and attack hosts.
use crate::{attributes::{Attr,FormulaItem as F},cond::{Cond,CondPart},equipment_talent_hosts::{Kind as Host,Plan},fp::Fp,skill::{blackboard,render}};
use serde_json::Value;
#[derive(Clone,Debug)]
pub enum Kind {
    SelfRecovery { speed:Fp, ratio:Fp, enabled:bool },
    Weight { delta:i64, enabled:bool },
    FloatDamage { interval:Fp, scale:Fp, duration:Fp, speed:Fp, enabled:bool },
    AttackSp { interval:Fp, sp:Fp, hit:Fp, attack:Fp, enabled:bool },
    PullLowest { force:Fp, skill_force:Fp, skill_targets:Option<usize>, enabled:bool },
}
fn plan(kind:Kind)->Plan{Plan{kind:Host::Wave54Modes(kind),profession:String::new(),tag:String::new(),members:Default::default(),skill_index:0,heal_received:Fp::ONE,range_override:None}}
fn after(t:&str,key:&str)->Option<f64>{t.split_once(key)?.1.chars().take_while(|c|c.is_ascii_digit()||*c=='.'||*c=='-').collect::<String>().parse().ok()}
pub fn talent(c:&Value)->Option<Plan>{
    let b=blackboard(&c["blackboard"]);if b.values().any(|v|!v.is_finite()){return None;}
    let (t,_,missing)=render(c["description"].as_str().unwrap_or(""),&b);if !missing.is_empty(){return None;}
    let phase=c["$equipmentPhaseText"].as_str().unwrap_or(&t);
    let enabled=c["$equipmentGameTag"].as_str()?=="roguelike";
    let v=|k:&str|b.get(k).copied().map(Fp::from_data);
    let k=if b.len()==3&&b.get("attack_speed")==Some(&50.)&&b.get("hp_recovery_per_sec_by_max_hp_ratio")==Some(&0.04)&&b.get("sp_recovery_per_sec")==Some(&0.)&&phase.contains("攻击速度+50，每秒恢复4%生命值") {
        Kind::SelfRecovery{speed:v("attack_speed")?,ratio:v("hp_recovery_per_sec_by_max_hp_ratio")?,enabled}
    }else if b.len()==1&&b.contains_key("mass_level")&&phase.contains("在场时全场敌人重量额外-")&&b["mass_level"].fract()==0. {
        Kind::Weight{delta:b["mass_level"]as i64,enabled}
    }else if t.contains("全场友方单位攻速+")&&t.contains("全场处于失衡、浮空状态的敌人每")&&b.contains_key("interval")&&b.contains_key("atk_scale")&&b.keys().all(|k|matches!(k.as_str(),"interval"|"atk_scale"|"duration")) {
        let interval=v("interval")?;if interval<=Fp::ZERO{return None;}
        let duration=if t.contains("开启技能期间攻击使目标浮空"){v("duration")?}else{Fp::ZERO};
        Kind::FloatDamage{interval,scale:v("atk_scale")?,duration,speed:Fp::from_data(after(&t,"全场友方单位攻速+")?),enabled}
    }else if phase.contains("所有干员的攻击回复技能都享受该效果")&&b.contains_key("sp_onattack")&&b.contains_key("interval")&&b.keys().all(|k|matches!(k.as_str(),"interval"|"sp"|"sp_onattack"|"atk")) {
        let interval=v("interval")?;if interval<=Fp::ZERO{return None;}
        let attack=if phase.contains("持续时间内攻击力+"){v("atk")?}else{Fp::ZERO};
        Kind::AttackSp{interval,sp:v("sp")?,hit:v("sp_onattack")?,attack,enabled}
    }else if phase.contains("目标数+1并将其大力地拖拽至面前")&&b.contains_key("force_base")&&b.contains_key("force_in_skill")&&b.keys().all(|k|matches!(k.as_str(),"force_base"|"force_in_skill"|"max_target_plus_in_skill")) {
        let skill_targets=if phase.contains("技能期间目标数再+"){let extra=after(phase,"技能期间目标数再+")?;let base=1.+after(phase,"目标数+")?;let n=*b.get("max_target_plus_in_skill")?;if extra<1.||extra.fract()!=0.||n!=base+extra{return None;}Some(extra as usize)}else{None};
        Kind::PullLowest{force:v("force_base")?,skill_force:v("force_in_skill")?,skill_targets,enabled}
    }else{return None;};Some(plan(k))
}

pub fn trait_plan(c:&Value,phase:&Value,elite:i64,level:i64,potential:i64)->Option<crate::equipment_trait_hosts::Plan>{
    let b=blackboard(&c["blackboard"]);if b.len()!=2||!b.contains_key("ability_range_forward_extend")||!b.contains_key("max_valid_stack_cnt")||b.values().any(|v|!v.is_finite()){return None;}
    let prose=phase["parts"].as_array()?.iter().filter_map(|p|crate::optalent::active_candidate(&p["overrideTraitDataBundle"],elite,level,potential)).filter_map(|c|c["additionalDescription"].as_str()).map(|s|render(s,&Default::default()).0).collect::<Vec<_>>().join("；");
    if !prose.contains("每有一个携带攻击回复技能的干员在场")||!prose.contains("空弦攻击距离+"){return None;}
    let enabled=phase["$equipmentGameTag"].as_str()?=="roguelike";
    let cap=b["max_valid_stack_cnt"];if cap<1.||cap.fract()!=0.||b["ability_range_forward_extend"]<=0.{return None;}
    // An explicitly different game mode has no copy of this scoped clause.
    let parts=if enabled{(1..=cap as i64).map(|count|CondPart::AttrWhile{cond:Some(Cond::SelfAttackSpAllyCount(count)),mods:vec![(Attr::AbilityRangeForwardExtend,F::Addition,Fp::from_data(b["ability_range_forward_extend"]))]}).collect()}else{vec![]};
    Some(crate::equipment_trait_hosts::Plan{parts,..Default::default()})
}
#[cfg(all(test, feature = "repo-tests"))]mod tests{use super::*;#[test]fn mode_context_and_all_active_operands_are_required(){let c=serde_json::json!({"description":"在场时全场敌人重量额外-1","$equipmentPhaseText":"在场时全场敌人重量额外-1","blackboard":[{"key":"mass_level","value":-1}]});assert!(talent(&c).is_none());let mut c=c;c["$equipmentGameTag"]="roguelike".into();assert!(matches!(talent(&c).unwrap().kind,Host::Wave54Modes(Kind::Weight{delta:-1,enabled:true})));}}
