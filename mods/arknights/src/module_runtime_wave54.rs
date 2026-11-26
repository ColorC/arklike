//! [STUB RandomSelector/PassiveBuffAbility/AuraAbility] Selected description
//! clauses use the ordinary attack, damage, deployment and attribute paths.
use crate::{equipment_talent_hosts::{Kind as Host,Plan},fp::Fp,skill::{blackboard,render}};
use serde_json::Value;

#[derive(Clone,Debug)]
pub enum Kind {
    RandomArts { chance:f64, scale:Fp, count:usize, slow:Fp },
    BurstSp { value:Fp },
    NecrosisDot { scale:Fp, interval:Fp },
    BlockPen { ratio:Fp },
    QuietAttack { value:Fp, delay:Fp },
    BarrierAttack { value:Fp },
    GroundRefund { cost:i64 },
    Poison { normal:Fp, ranged:Fp, duration:Fp, burst:Fp },
    Immortal { duration:Fp, speed:Fp },
    CopySp { copy:Fp, born:Fp },
    Recycle { heal:Fp, cap:u32, scale:Fp },
    WolfSteal { each:Fp, cap:Fp },
}
fn plan(kind:Kind)->Plan { Plan{kind:Host::Wave54(kind),profession:String::new(),tag:String::new(),members:Default::default(),skill_index:0,heal_received:Fp::ONE,range_override:None} }
pub fn talent(c:&Value)->Option<Plan> {
    let b=blackboard(&c["blackboard"]);
    if b.values().any(|v|!v.is_finite()){return None;}
    let (t,_,missing)=render(c["description"].as_str().unwrap_or(""),&b);
    if !missing.is_empty(){return None;}
    let phase=c["$equipmentPhaseText"].as_str().unwrap_or(&t);
    let v=|k:&str|b.get(k).copied().map(Fp::from_data);
    let k=if t.starts_with("对一个目标发起攻击时，有")&&t.contains("随机目标造成相当于攻击力")&&t.contains("法术伤害并使其停顿")&&b.contains_key("prob") {
        let count=if t.contains("两个随机目标"){2}else if t.contains("一个随机目标"){1}else{return None;};
        if b.get("emit_count").is_some_and(|v|*v!=count as f64)||b.keys().any(|k|!matches!(k.as_str(),"prob"|"atk_scale"|"sluggish"|"emit_count"))||!(0.0..=1.).contains(b.get("prob")?){return None;}
        Kind::RandomArts{chance:b["prob"],scale:v("atk_scale")?,count,slow:v("sluggish")?}
    }else if b.len()==1&&b.contains_key("sp_recovery_per_sec")&&phase.contains("攻击范围内存在元素损伤爆发的敌人时") {
        Kind::BurstSp{value:v("sp_recovery_per_sec")?}
    }else if t.contains("攻击处于凋亡损伤爆发期间的敌人")&&t.contains("持续至凋亡损伤爆发结束")&&b.len()==2 {
        let interval=v("nymph_t_1[ep_damage].interval")?;if interval<=Fp::ZERO{return None;}
        Kind::NecrosisDot{scale:v("nymph_t_1[ep_damage].element_atk_scale")?,interval}
    }else if b.len()==1&&b.contains_key("def_penetrate")&&phase.contains("攻击自身阻挡的敌人时，无视目标") {
        Kind::BlockPen{ratio:v("def_penetrate")?}
    }else if b.len()==2&&b.contains_key("atk")&&b.contains_key("interval")&&phase.contains("秒内未受到伤害时，攻击力+") {
        Kind::QuietAttack{value:v("atk")?,delay:v("interval")?}
    }else if b.len()==1&&b.contains_key("atk")&&phase.contains("拥有来自自身的屏障时攻击力+") {
        Kind::BarrierAttack{value:v("atk")?}
    }else if b.len()==1&&b.contains_key("cost")&&phase.contains("若该干员为地面干员，则部署后获得")&&b["cost"]>=0.&&b["cost"].fract()==0. {
        Kind::GroundRefund{cost:b["cost"] as i64}
    }else if t.starts_with("攻击使目标中毒，")&&t.contains("对会远程攻击的目标伤害加倍")&&b.contains_key("damage[normal]")&&b.contains_key("damage[ranged]") {
        if b.keys().any(|k|!matches!(k.as_str(),"damage[normal]"|"damage[ranged]"|"duration"|"ep_break_multi")){return None;}
        if t.contains("神经损伤")&&!b.contains_key("ep_break_multi"){return None;}
        Kind::Poison{normal:v("damage[normal]")?,ranged:v("damage[ranged]")?,duration:v("duration")?,burst:v("ep_break_multi").unwrap_or(Fp::ONE)}
    }else if t.starts_with("受到致命伤害时持续使生命值不低于1")&&b.contains_key("surtr_t_2[withdraw].interval") {
        if b.keys().any(|k|!matches!(k.as_str(),"surtr_t_2[withdraw].interval"|"surtr_t_2[withdraw].attack_speed")){return None;}
        Kind::Immortal{duration:v("surtr_t_2[withdraw].interval")?,speed:if t.contains("期间攻击速度+"){v("surtr_t_2[withdraw].attack_speed")?}else{Fp::ZERO}}
    }else if phase.contains("使用流形复制【莱茵生命】干员时")&&b.len()==1&&b.contains_key("sp") {
        Kind::CopySp{copy:v("sp")?,born:Fp::ZERO}
    }else if phase.contains("部署当前复制的【莱茵生命】干员时")&&b.len()==2&&b.contains_key("sp")&&b.contains_key("sp_other") {
        Kind::CopySp{copy:Fp::ZERO,born:v("sp_other")?}
    }else if phase.contains("回收自身周围四格的召唤物")&&b.len()==3&&b.contains_key("hp_ratio")&&b.contains_key("max_stack_cnt")&&b.contains_key("atk_scale") {
        let cap=b["max_stack_cnt"];if cap<1.||cap.fract()!=0.{return None;}
        Kind::Recycle{heal:v("hp_ratio")?,cap:cap as u32,scale:v("atk_scale")?}
    }else if phase.contains("敌人被狼群阻挡时")&&b.len()==2&&b.contains_key("vigil_def")&&b.contains_key("vigil_def_max") {
        Kind::WolfSteal{each:v("vigil_def")?,cap:v("vigil_def_max")?}
    }else{return None;};
    let mut p=plan(k);if matches!(p.kind,Host::Wave54(Kind::CopySp{..})){p.tag="rhine".into();}Some(p)
}

/// [STUB EquipmentData] A hidden DATA_ONLY carrier shares the visible trait's
/// exact blackboard and consumer. Seed it only after that complete match.
pub fn hidden_data(c:&Value,phase:&Value,sc:&crate::snapshot::SquadChar)->bool {
    let b=blackboard(&c["blackboard"]);
    c["isHideTalent"]==true&&b.len()==1&&b.contains_key("ep_damage_ratio")&&phase["parts"].as_array().into_iter().flatten().filter(|p|p["target"]=="TRAIT"&&p["isToken"]==false).filter_map(|p|crate::optalent::active_candidate(&p["overrideTraitDataBundle"],sc.evolve_phase as i64,sc.level,sc.potential_rank)).any(|t|blackboard(&t["blackboard"])==b&&crate::equipment_trait_hosts::compile(t,&serde_json::json!({}),phase,None,sc.evolve_phase as i64,sc.level,sc.potential_rank).is_some_and(|p|p.is_ok_and(|p|p.effects.iter().any(|e|matches!(e,crate::equipment_trait_hosts::Effect::NeuralDamage{..})))))
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn incomplete_random_damage_never_compiles() {
        assert!(talent(&serde_json::json!({"description":"对一个目标发起攻击时，有40%几率额外对攻击范围内两个随机目标造成相当于攻击力65%的法术伤害并使其停顿0.8秒","blackboard":[{"key":"prob","value":0.4}]})).is_none());
    }
}
