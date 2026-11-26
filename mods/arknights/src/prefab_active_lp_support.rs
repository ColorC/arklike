//! [STUB ActiveBuffAbility] Literal support clauses, selected by prose and
//! bound to the selected skill/trait/talent blackboard rather than identities.
use crate::{fp::Fp, skill::{blackboard,render}};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Kind { DeckRightmost, DeckVigor, GlassAura, ExtraHeal, DedicatedHeal,
    DamageHeal, AbnormalHeal, RangedGuard, ChainHeal, ConvertHeal, FrontVigor, TokenBuff }
#[derive(Clone,Debug)]
pub struct Plan {
    pub kind:Kind, pub values:BTreeMap<String,Fp>,pub duration:Fp,
    pub talent:BTreeMap<String,Fp>,pub trait_:BTreeMap<String,Fp>,pub talent_grids:Vec<(i32,i32)>,
    pub jump_grids:Vec<(i32,i32)>,
}
impl Plan {
    pub fn v(&self,k:&str)->Fp{self.values.get(k).copied().unwrap_or(Fp::ZERO)}
    pub fn t(&self,k:&str)->Fp{self.talent.get(k).copied().unwrap_or(Fp::ZERO)}
    pub fn tr(&self,k:&str)->Fp{self.trait_.get(k).copied().unwrap_or(Fp::ZERO)}
}
pub fn compile(lv:&Value)->Option<Plan> {
    let mut b=blackboard(&lv["blackboard"]);let (t,_,missing)=render(lv["description"].as_str()?,&b);
    if !missing.is_empty()||b.values().any(|v|!v.is_finite()){return None;}
    let (kind,keys):(Kind,&[&str])=
    if t.contains("待部署区最右边") {(Kind::DeckRightmost,&["cost","cnt","value"])}
    else if t.contains("待部署区所有重装与辅助") {(Kind::DeckVigor,&["value","max_hp","max_stack_cnt","cost_decrease","makiri_s_2[passive].atk","makiri_s_2[passive].hp_recovery_per_sec_by_max_hp_ratio"])}
    else if t.contains("所有友方单位享受第一天赋效果") {(Kind::GlassAura,&["attack_speed","taunt_level"])}
    else if t.contains("每次可额外治疗一名单位") {(Kind::ExtraHeal,&["atk"])}
    else if t.contains("停止攻击并专心对周围友方角色进行治疗") {(Kind::DedicatedHeal,&["atk","base_attack_time"])}
    else if t.contains("相当于伤害量")&&t.contains("友方单位恢复") {(Kind::DamageHeal,&["attack@max_target","attack@heal_scale"])}
    else if t.contains("优先治疗处于异常状态") {(Kind::AbnormalHeal,&["atk","attack_speed"])}
    else if t.contains("远程物理抵挡")&&t.contains("天赋的触发条件") {(Kind::RangedGuard,&["attack_speed","prob","talent@hp_ratio"])}
    else if t.contains("每次治疗的跳跃次数")&&t.contains("天赋的触发条件") {(Kind::ChainHeal,&["atk","attack@chain.extra_value","talent@hp_ratio"])}
    else if t.contains("普通攻击改为治疗友方单位") {(Kind::ConvertHeal,&["atk"])}
    else if t.contains("身前一格为近战位")&&t.contains("精力充沛") {(Kind::FrontVigor,&["atk","attack@max_target","attack@peak_performance.hp_ratio","attack@peak_performance.atk","attack@def","attack@block_cnt"])}
    else if t.contains("自身与流形攻击力") {(Kind::TokenBuff,&["atk","attack_speed","fake_cost","mlyss_s_1[cost].interval"])}
    else{return None;};
    if keys.iter().any(|k|!b.contains_key(*k)){return None;}
    if kind==Kind::DeckVigor {
        b.insert("atk".into(),b["makiri_s_2[passive].atk"]);
        b.insert("hp_recovery_per_sec_by_max_hp_ratio".into(),b["makiri_s_2[passive].hp_recovery_per_sec_by_max_hp_ratio"]);
    }
    Some(Plan{kind,values:b.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect(),duration:Fp::from_data(lv["duration"].as_f64()?),talent:BTreeMap::new(),trait_:BTreeMap::new(),talent_grids:vec![],jump_grids:vec![]})
}
pub(crate) fn owns_first_talent(skill:&crate::skill::SkillDef)->bool {
    skill.prefab.as_ref().and_then(|p|p.active_buff_text.as_ref()).and_then(|p|p.lp_support.as_ref())
        .is_some_and(|p|matches!(p.kind,Kind::GlassAura|Kind::RangedGuard|Kind::ChainHeal))
}
pub(crate) fn bind(skill:&mut crate::skill::SkillDef,data:&crate::data::GameData,c:&Value,sc:&crate::snapshot::SquadChar) {
    let Some(p)=skill.prefab.as_mut().and_then(|s|std::sync::Arc::make_mut(s).active_buff_text.as_mut())else{return;};
    let p=std::sync::Arc::make_mut(p);
    if p.lp_support.as_ref().is_some_and(|s|s.kind==Kind::DamageHeal){
        // In this clause attack@max_target counts healed allies, not the
        // attack's enemy targets. Its damage attack stays single-target.
        p.attack.max_target=1;
    }
    let Some(p)=p.lp_support.as_mut()else{return;};
    if matches!(p.kind,Kind::GlassAura|Kind::RangedGuard|Kind::ChainHeal) {
        let t=crate::optalent::active_candidate(&c["talents"][0],sc.evolve_phase as i64,sc.level,sc.potential_rank).expect("text support first talent");
        p.talent=blackboard(&t["blackboard"]).into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect();
        if let Some(r)=t["rangeId"].as_str(){p.talent_grids=data.range_grids(r).expect("first talent range");}
    }
    if matches!(p.kind,Kind::RangedGuard|Kind::ChainHeal) {
        let t=crate::optalent::active_candidate(&c["trait"],sc.evolve_phase as i64,sc.level,sc.potential_rank).expect("text support trait");
        p.trait_=blackboard(&t["blackboard"]).into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect();
    }
    if p.kind==Kind::ChainHeal {
        // bindings/projectiles.json ConstBoxRange._rangeId, keyed by the
        // actual normal-attack projectile asset, shared by its skill mode.
        let assets:Value=serde_json::from_str(crate::rule_data_str!("medic_chain_ranges.json")).expect("medic chain range assets");
        // The generic op_projectile extract contains damage attacks only;
        // its healer connection is retained from RangedHeal._projectileKey.
        let key=crate::prefab::get().op_projectile.get(&sc.char_id).map(String::as_str)
            .or_else(||assets["operators"][&sc.char_id].as_str()).expect("medic normal-attack projectile asset");
        p.jump_grids=data.range_grids(assets["ranges"][key].as_str().expect("medic chain range asset")).expect("medic chain jump grids");
    }
}
#[cfg(all(test, feature = "repo-tests"))]mod tests {
    #[test]fn compound_support_requires_its_operands(){
        assert!(super::compile(&serde_json::json!({"description":"立即获得10点部署费用，并使当前待部署区最右边的1名干员部署费用-4","blackboard":[],"duration":-1})).is_none());
        assert!(super::compile(&serde_json::json!({"description":"攻击速度+30，自身获得70%的远程物理抵挡，天赋的触发条件变为100%生命时触发","blackboard":[],"duration":20})).is_none());
    }
}
