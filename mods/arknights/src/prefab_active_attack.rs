//! [STUB ActiveBuffAbility/AbstractBasicAttack] Literal target and hit clauses.
//! Dispatch uses complete description shapes; identities only bind authored data.
use crate::{fp::Fp, skill::{blackboard, render}};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { SplashRadius, ExtraProjectile, MainExtra, LifeLoss, Execute,
    StackDot, Slow, Neural, Silence, AllTrait, BlockedRange, Line, Air, Sleep, Sticky }
#[derive(Clone, Debug)]
pub struct Plan { pub kind: Kind, pub values: BTreeMap<String,Fp>, pub trait_scale: Fp }
impl Plan { pub fn v(&self,k:&str)->Fp { self.values.get(k).copied().unwrap_or(Fp::ZERO) } }
pub fn compile(lv:&Value)->Option<Plan> {
    let bb=blackboard(&lv["blackboard"]);
    let (t,_,missing)=render(lv["description"].as_str()?,&bb);
    if !missing.is_empty() || bb.values().any(|v|!v.is_finite()) {return None;}
    let (kind,keys): (Kind,&[&str])=
    if t.starts_with("普通攻击的爆炸范围提升至") {(Kind::SplashRadius,&["attack@range_scale"])}
    else if t.contains("每次攻击额外发射1个回旋投射物") {(Kind::ExtraProjectile,&["atk","cnt"])}
    else if t.contains("每次攻击额外攻击2个目标") || t.contains("对主目标额外射击一次") && t.contains("额外攻击2个目标") {(Kind::MainExtra,&["atk","attack@times"])}
    else if t.contains("每次攻击到敌人时使自身流失") {(Kind::LifeLoss,&["atk","attack_speed","hp_ratio"])}
    else if t.contains("使该次伤害的攻击力额外+") {(Kind::Execute,&["atk","base_attack_time","hp_ratio","crow_s_2[atk].atk"])}
    else if t.contains("最多叠加4次") && t.contains("持续至技能结束") {(Kind::StackDot,&["atk","damage_addition","max_cnt"])}
    else if t.contains("不再以生命值低于50%的敌人为目标") && t.contains("移动速度") {(Kind::Slow,&["atk","attack@move_speed","attack@duration"])}
    else if t.contains("攻击附带造成法术伤害") && t.contains("神经损伤") {(Kind::Neural,&["atk","attack@max_target","attack@ep_damage_ratio"])}
    else if t.contains("攻击使目标敌人特殊能力失效持续至技能结束") {(Kind::Silence,&["atk"])}
    else if t.contains("攻击时对攻击范围内的所有敌人应用特性加成") {(Kind::AllTrait,&["atk"])}
    else if t.contains("可以攻击到范围外被阻挡的敌方单位") {(Kind::BlockedRange,&["attack_speed"])}
    else if t.contains("前方无限长的直线") && t.contains("原本范围以外") {(Kind::Line,&["atk","damage_scale"])}
    else if t.contains("立刻起飞") && t.contains("可额外攻击1个飞行敌人") {(Kind::Air,&["atk","attack@max_walk_target","attack@max_target","attack@sluggish"])}
    else if t.contains("优先攻击沉睡的目标") {(Kind::Sleep,&["atk","attack_speed"])}
    else if t.contains("回旋投射物命中后会继续附着目标") && t.contains("额外斩击目标4次") {(Kind::Sticky,&["atk","attack@interval","attack@cut_duration","attack@sluggish","attack@cut_scale"])}
    else {return None;};
    if keys.iter().any(|k|!bb.contains_key(*k)) {return None;}
    Some(Plan{kind,values:bb.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect(),trait_scale:Fp::ONE})
}
pub(crate) fn bind(skill:&mut crate::skill::SkillDef,c:&Value,sc:&crate::snapshot::SquadChar) {
    let Some(p)=skill.prefab.as_mut().and_then(|s|std::sync::Arc::make_mut(s).active_buff_text.as_mut()) else{return;};
    let Some(p)=std::sync::Arc::make_mut(p).on_attack.as_mut() else{return;};
    if p.kind==Kind::AllTrait {
        let candidate=crate::optalent::active_candidate(&c["trait"],sc.evolve_phase as i64,sc.level,sc.potential_rank).expect("trait described by skill");
        p.trait_scale=Fp::from_data(blackboard(&candidate["blackboard"])["atk_scale"]);
    }
    if matches!(p.kind,Kind::ExtraProjectile|Kind::Sticky) {
        let key=&crate::prefab::get().op_projectile[&sc.char_id];
        let speed=crate::prefab::get().projectiles[key].speed.expect("boomerang speed");
        assert!(speed>0.0);
        p.values.insert("projectile_speed".into(),Fp::from_data(speed));
    }
}
#[cfg(all(test, feature = "repo-tests"))] mod tests {
    #[test] fn missing_operands_refuse() {
        assert!(super::compile(&serde_json::json!({"description":"攻击附带造成法术伤害15%的神经损伤","blackboard":[]})).is_none());
        assert!(super::compile(&serde_json::json!({"description":"生成一个未知装置","blackboard":[]})).is_none());
    }
}
