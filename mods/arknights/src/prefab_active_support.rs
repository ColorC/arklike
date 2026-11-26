//! [STUB ActiveBuffAbility/CalculateTraitAbilityBlackboard] Literal support
//! clauses. Operands are selected-level blackboards and character/token data.
use crate::{fp::Fp,skill::{blackboard,render}};
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone,Copy,Debug,PartialEq,Eq)] pub enum Kind {AttackCost,EvadeCost,RepeatHeal,Potion,Device,Unhealable,Reload}
#[derive(Clone,Debug)] pub struct Plan {
    pub kind:Kind,pub values:BTreeMap<String,Fp>,pub duration:Fp,
    pub element:Fp,pub ground_element:Fp,pub radius:Fp,pub ammo:u32,pub reload_extra:u32,pub reload:Fp,pub trait_scale:Fp,
    pub shield_cap:Fp,pub device_limit:u32,
}
impl Plan {pub fn v(&self,k:&str)->Fp {self.values.get(k).copied().unwrap_or(Fp::ZERO)}}
pub fn compile(lv:&Value)->Option<Plan> {
    let bb=blackboard(&lv["blackboard"]);let (t,_,missing)=render(lv["description"].as_str()?,&bb);
    if !missing.is_empty()||bb.values().any(|v|!v.is_finite()) {return None;}
    let (kind,keys):(Kind,&[&str])=
    if t.contains("每次攻击时获得")&&t.contains("物理闪避") {(Kind::AttackCost,&["attack_speed","prob","cost"])}
    else if t.contains("逐渐获得")&&t.contains("物理和法术闪避") {(Kind::EvadeCost,&["atk","block_cnt","base_attack_time","prob","value","cost"])}
    else if t.contains("连续治疗同一目标时")&&t.contains("元素损伤回复量") {(Kind::RepeatHeal,&["attack_speed","attack@heal_continuously_scale"])}
    else if t.contains("复合药剂弹片")&&t.contains("优先选择敌人") {(Kind::Potion,&["attack@heal_scale","attack@atk_scale"])}
    else if t.contains("停止攻击")&&t.contains("装置效果改为")&&t.contains("不会超过天赋上限") {(Kind::Device,&["max_hp","def","overwrite_ratio","interval"])}
    else if t.contains("不再成为其他角色的治疗目标") {(Kind::Unhealable,&["atk"])}
    else if t.contains("装填间隔增大")&&t.contains("攻击使目标停顿") {(Kind::Reload,&["atk","reload_interval","attack@sluggish"])}
    else {return None;};
    if keys.iter().any(|k|!bb.contains_key(*k)) {return None;}
    Some(Plan{kind,values:bb.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect(),duration:Fp::from_data(lv["duration"].as_f64()?),
        element:Fp::ZERO,ground_element:Fp::ONE,radius:Fp::ZERO,ammo:0,reload_extra:0,reload:Fp::ZERO,trait_scale:Fp::ONE,shield_cap:Fp::ZERO,device_limit:0})
}
pub(crate) fn bind(skill:&mut crate::skill::SkillDef,data:&crate::data::GameData,c:&Value,sc:&crate::snapshot::SquadChar) {
    let Some(p)=skill.prefab.as_mut().and_then(|s|std::sync::Arc::make_mut(s).active_buff_text.as_mut()) else{return;};
    let Some(p)=std::sync::Arc::make_mut(p).support.as_mut() else{return;};
    if matches!(p.kind,Kind::RepeatHeal|Kind::Reload) {
        let trait_=crate::optalent::active_candidate(&c["trait"],sc.evolve_phase as i64,sc.level,sc.potential_rank).expect("support trait");
        let tb=blackboard(&trait_["blackboard"]);
        if p.kind==Kind::RepeatHeal {
            p.element=Fp::from_data(tb["ep_heal_ratio"]);
            if let Some(t)=c["talents"].as_array().and_then(|t|t.first()).and_then(|t|crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank)) {
                p.ground_element=Fp::from_data(blackboard(&t["blackboard"])["ep_heal_scale"]);
            }
        } else {
            p.ammo=tb["value"] as u32;p.reload_extra=tb.get("extra_add").copied().unwrap_or(0.0)as u32;p.trait_scale=Fp::from_data(tb["atk_scale"]);
            // The prose leaves baseline loading time unspecified: use the
            // unmodified attack interval, plus the authored reload_interval.
            p.reload=Fp::from_data(c["phases"][sc.evolve_phase]["attributesKeyFrames"][0]["data"]["baseAttackTime"].as_f64().expect("base loading interval"));
        }
    }
    if p.kind==Kind::Potion {
        let key=&crate::prefab::get().op_projectile[&sc.char_id];
        p.radius=Fp::from_data(crate::prefab::get().projectiles[key].radius.expect("compound potion radius"));
    }
    if p.kind==Kind::Device {
        let tokens=c["displayTokenDict"].as_object().expect("support device link");assert_eq!(tokens.len(),1);
        let raw=&data.character_table[tokens.keys().next().unwrap()];
        let t=crate::optalent::active_candidate(&raw["talents"][0],sc.evolve_phase as i64,sc.level,sc.potential_rank).expect("device shield data");
        p.shield_cap=Fp::from_data(blackboard(&t["blackboard"])["max_shield_ratio"]);
        let phase=sc.evolve_phase.min(raw["phases"].as_array().unwrap().len()-1);
        p.device_limit=raw["phases"][phase]["attributesKeyFrames"].as_array().unwrap().last().unwrap()["data"]["maxDeployCount"].as_u64().expect("device deployment limit") as u32;
    }
}
#[cfg(all(test, feature = "repo-tests"))] mod tests {
    #[test] fn incomplete_support_operands_refuse() {
        assert!(super::compile(&serde_json::json!({"description":"攻击范围缩小，连续治疗同一目标时，治疗量和元素损伤回复量提高至150%","duration":10,"blackboard":[]})).is_none());
    }
}
