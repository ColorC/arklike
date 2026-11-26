//! [STUB ActiveBuffAbility/ChainProjectile/ReturnProjectile] Literal attack
//! clauses use selected-level prose and blackboards, never character identity.
use crate::{fp::Fp,skill::{blackboard,render}};
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Kind {ChainFull,ChainMore,ChainRepeat,LowExtra,TalentRoot,TalentStun,CurrentLoss,ReturnLine,ReturnBurst,SplashLevitate,FixedBomb,CostDot}
#[derive(Clone,Debug)]
pub struct Plan {
    pub kind:Kind,pub values:BTreeMap<String,Fp>,pub trait_:BTreeMap<String,Fp>,pub talent:BTreeMap<String,Fp>,
    pub speed:Fp,pub radius:Fp,
}
impl Plan {pub fn v(&self,k:&str)->Fp{self.values.get(k).copied().unwrap_or(Fp::ZERO)}
    pub fn tr(&self,k:&str)->Fp{self.trait_.get(k).copied().unwrap_or(Fp::ZERO)}
    pub fn ta(&self,k:&str)->Fp{self.talent.get(k).copied().unwrap_or(Fp::ZERO)}}
pub fn compile(lv:&Value)->Option<Plan>{
    let bb=blackboard(&lv["blackboard"]);let(t,_,m)=render(lv["description"].as_str()?,&bb);if !m.is_empty(){return None;}
    let(kind,keys):(Kind,&[&str])=
    if t.contains("攻击在跳跃时不再降低伤害"){(Kind::ChainFull,&["atk"])}
    else if t.contains("攻击最大弹跳次数提升至"){(Kind::ChainMore,&["atk","attack@max_target","base_attack_time"])}
    else if t.contains("攻击可在敌人间重复跳跃")&&bb.contains_key("attack@max_target"){(Kind::ChainRepeat,&["atk","attack@max_target"])}
    else if t.contains("额外追加一次无视敌人")&&(t.contains("额外攻击一名目标")||t.contains("额外攻击一个目标")){(Kind::LowExtra,&["atk","attack@hp_ratio","attack@def_penetrate_fixed"])}
    else if t.contains("第一天赋额外攻击1个目标并附加"){(Kind::TalentRoot,&["atk","attack@max_target","attack@unmovable"])}
    else if t.contains("第一天赋额外攻击2个目标并附加"){(Kind::TalentStun,&["atk","attack@max_target","attack@stun","attack@hp_ratio"])}
    else if t.contains("使自身流失")&&t.contains("当前生命"){(Kind::CurrentLoss,&["attack@atk_scale","attack@hp_ratio"])}
    else if t.contains("短暂突进后折返")&&t.contains("返回时对穿过的所有敌人"){(Kind::ReturnLine,&["attack@atk_scale","attack@atk_scale_comeback","attack@sluggish","attack@move_ahead_time","attack@projectile_range"])}
    else if t.contains("投射物全部回收时")&&t.contains("周围8格"){(Kind::ReturnBurst,&["attack@atk_scale","cnt","atk_scale_aoe","sluggish","attack@aoe.max_target"])}
    else if t.contains("攻击溅射到重量小于等于"){(Kind::SplashLevitate,&["atk","def","attack@value","attack@levitate_duration"])}
    else if t.contains("持续固定攻击范围内正前方最远一格"){(Kind::FixedBomb,&["attack@atk_scale","attack@atk_scale_2","attack@dist"])}
    else if t.contains("每次攻击时获得")&&t.contains("效果最多可叠加10次"){(Kind::CostDot,&["attack_speed","attack@atk_scale_2","attack@duration_2","attack@max_cnt","cost"])}
    else{return None;};
    if keys.iter().any(|k|!bb.contains_key(*k))||bb.values().any(|v|!v.is_finite()){return None;}
    Some(Plan{kind,values:bb.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect(),trait_:BTreeMap::new(),talent:BTreeMap::new(),speed:Fp::ZERO,radius:Fp::ZERO})
}
pub(crate) fn bind(skill:&mut crate::skill::SkillDef,_data:&crate::data::GameData,c:&Value,sc:&crate::snapshot::SquadChar){
    let Some(base)=skill.prefab.as_mut().and_then(|p|std::sync::Arc::make_mut(p).active_buff_text.as_mut()) else{return;};
    let base=std::sync::Arc::make_mut(base);let Some(p)=base.lp_attack.as_mut()else{return;};
    if matches!(p.kind,Kind::ChainFull|Kind::ChainMore|Kind::ChainRepeat|Kind::SplashLevitate){
        let tr=crate::optalent::active_candidate(&c["trait"],sc.evolve_phase as i64,sc.level,sc.potential_rank).expect("attack prose trait");
        p.trait_=blackboard(&tr["blackboard"]).into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect();
    }
    if matches!(p.kind,Kind::TalentRoot|Kind::TalentStun){
        let ta=crate::optalent::active_candidate(&c["talents"][0],sc.evolve_phase as i64,sc.level,sc.potential_rank).expect("first-talent attack operands");
        p.talent=blackboard(&ta["blackboard"]).into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect();
    }
    if matches!(p.kind,Kind::ChainFull|Kind::ChainMore|Kind::ChainRepeat|Kind::ReturnLine|Kind::ReturnBurst|Kind::FixedBomb){
        let key=&crate::prefab::get().op_projectile[&sc.char_id];
        let projectile=&crate::prefab::get().projectiles[key];
        p.speed=Fp::from_data(projectile.speed.expect("projectile speed"));
        if matches!(p.kind,Kind::ChainFull|Kind::ChainMore|Kind::ChainRepeat){p.radius=Fp::from_data(projectile.radius.expect("chain jump range"));}
        if p.kind==Kind::FixedBomb {
            // The fixed bombardment uses the authored skill projectile's
            // enlarged circle, alongside attack@dist for the central circle.
            p.radius=Fp::from_data(crate::prefab::get().projectiles[&format!("{key}_s3")].radius.expect("fixed bombardment radius"));
        }
    }
}
#[cfg(all(test, feature = "repo-tests"))]mod tests{
    #[test]fn complete_operands_are_required(){
        assert!(super::compile(&serde_json::json!({"description":"攻击在跳跃时不再降低伤害","blackboard":[]})).is_none());
        assert!(super::compile(&serde_json::json!({"description":"普通攻击不受影响","blackboard":[]})).is_none());
    }
}
