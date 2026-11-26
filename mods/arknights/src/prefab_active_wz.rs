//! [STUB ActiveBuffAbility] W–Z literal clauses selected by prose, never IDs.
use crate::{attributes::{Attr,FormulaItem},buff::AttackMod,fp::Fp,skill::{blackboard,render}};
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Kind { Burning, Dodge, MagicPair, Push, SplashPush, CostSlow, Spin, BlockStun, Charged, ResistHeal, Unavoidable, TalentHeal, ReflectBurn, Barrier, RandomDrones, ChaseDrones }
#[derive(Clone,Debug)]
pub struct Plan { pub kind:Kind,pub values:BTreeMap<String,Fp>,pub talent:BTreeMap<String,Fp>,pub traits:BTreeMap<String,Fp> }
impl Plan {pub fn v(&self,k:&str)->Fp{self.values.get(k).copied().unwrap_or(Fp::ZERO)}}
pub fn compile(lv:&Value)->Option<crate::prefab_active_buff::Plan>{
    let b=blackboard(&lv["blackboard"]);let(t,_,m)=render(lv["description"].as_str()?,&b);
    if !m.is_empty()||b.values().any(|v|!v.is_finite()){return None;}
    let(kind,keys):(Kind,&[&str])=
    if t.contains("攻击附带造成法术伤害")&&t.contains("灼燃损伤"){(Kind::Burning,&["attack_speed","attack@ep_damage_ratio"])}
    else if t.contains("概率抵挡物理伤害"){(Kind::Dodge,&["atk","prob"])}
    else if t.contains("远程攻击不再降低攻击力")&&t.contains("伤害类型变为法术"){(Kind::MagicPair,&["atk"])}
    else if t.contains("往攻击方向")&&t.contains("推开"){(Kind::Push,&["atk","attack@force"])}
    else if t.contains("切换为远程群体攻击")&&t.contains("推开"){(Kind::SplashPush,&["atk","base_attack_time","ability_range_forward_extend","base_force_level"])}
    else if t.contains("每次攻击获得")&&t.contains("点部署费用")&&t.contains("停顿"){(Kind::CostSlow,&["attack_speed","cost","attack@sluggish"])}
    else if t.contains("投掷回旋的大飞镖"){(Kind::Spin,&["attack@atk_scale","attack@duration","attack@move_speed"])}
    else if t.contains("持续使阻挡的敌人全部")&&t.contains("晕眩"){(Kind::BlockStun,&["atk","base_attack_time"])}
    else if t.contains("蓄力：")&&t.contains("灼燃损伤"){(Kind::Charged,&["atk","base_attack_time","enhanced_duration","attack@ep_damage_scale"])}
    else if t.contains("天赋生命回复效果提升至")&&t.contains("每次治疗使目标获得"){(Kind::ResistHeal,&["base_attack_time","talent_scale","attack@status_resistance[limit]","attack@one_minus_status_resistance"])}
    else if t.contains("攻击无法被闪避"){(Kind::Unavoidable,&["attack@max_target","attack@atk_scale"])}
    else if t.contains("每秒恢复天赋生效目标"){(Kind::TalentHeal,&["attack_speed","attack@max_target","attack@xingzh_s_2[heal].interval","attack@xingzh_s_2[heal].atk_to_hp_recovery_ratio"])}
    else if t.contains("每次受到攻击对目标")&&t.contains("灼燃损伤"){(Kind::ReflectBurn,&["max_hp","def","ep_damage_ratio","taunt_level"])}
    else if t.contains("立即流失")&&t.contains("技能结束后逐渐流失"){(Kind::Barrier,&["atk","hp_ratio","scale","block_cnt","max_scale","shield_decrease"])}
    else if t.contains("浮游单元随机锁定敌人攻击")&&t.contains("恐惧"){(Kind::RandomDrones,&["atk","attack@cnt","attack@prob","attack@fear"])}
    else if t.contains("特殊形态")&&t.contains("各自追逐较近的敌人"){(Kind::ChaseDrones,&["atk","attack@cnt","attack@fear","attack@move_speed","attack@magic_atk_scale","attack@projectile_move_speed","attack@range_radius"])}
    else{return None;};
    if keys.iter().any(|k|!b.contains_key(*k)){return None;}
    let p=Plan{kind,talent:BTreeMap::new(),traits:BTreeMap::new(),values:b.iter().map(|(k,v)|(k.clone(),Fp::from_data(*v))).collect()};
    let mut mods=vec![];
    for (a,f) in [(Attr::Atk,FormulaItem::Multiplier),(Attr::AttackSpeed,FormulaItem::Addition),(Attr::BaseAttackTime,if matches!(kind,Kind::SplashPush|Kind::ResistHeal){FormulaItem::Multiplier}else{FormulaItem::Addition}),(Attr::AbilityRangeForwardExtend,FormulaItem::Addition)]{
        if let Some(v)=b.get(a.bb_key()){mods.push((a,f,Fp::from_data(*v)));}
    }
    for a in [Attr::MaxHp,Attr::Def,Attr::BlockCnt]{if let Some(v)=b.get(a.bb_key()){mods.push((a,if a==Attr::BlockCnt{FormulaItem::Addition}else{FormulaItem::Multiplier},Fp::from_data(*v)));}}
    let mut attack=AttackMod::NORMAL;
    attack.max_target=b.get("attack@max_target").copied().unwrap_or(1.0) as u32;
    attack.scale=Fp::from_data(b.get("attack@atk_scale").copied().unwrap_or(1.0));
    if kind==Kind::MagicPair{attack.max_target=2;attack.dtype=Some(crate::data::DamageType::Magical);}
    Some(crate::prefab_active_buff::Plan{wz:Some(p),hunter:None,brand:None,terrain:None,recovery:None,cooperation:None,duration:None,lp_support:None,lp_attack:None,lp_special:if kind==Kind::Unavoidable{Some(crate::prefab_active_lp_special::Plan{kind:crate::prefab_active_lp_special::Kind::LiberatorBasic,values:BTreeMap::new(),talents:vec![],group:Default::default(),token_range:vec![]})}else{None},lp_core:None,clauses:None,on_attack:None,support:None,talent:None,field:None,extra:None,mods,attack,blocked:kind==Kind::Barrier,lowest_hp:false,below_half:false,splash:false,stun_after:Fp::ZERO,defense_priority:0,all_targets:false,silence:Fp::ZERO})
}
#[cfg(all(test, feature = "repo-tests"))]mod tests{
    #[test]fn unknown_or_missing_operands_refuse(){
        assert!(super::compile(&serde_json::json!({"description":"攻击附带造成法术伤害15%的灼燃损伤","blackboard":[]})).is_none());
        assert!(super::compile(&serde_json::json!({"description":"未知条款","blackboard":[]})).is_none());
    }
}

/// Selected talent/trait operands remain data; behaviour dispatch remains prose.
pub(crate) fn bind(skill:&mut crate::skill::SkillDef,c:&Value,sc:&crate::snapshot::SquadChar){
 let Some(base)=skill.prefab.as_mut().and_then(|s|std::sync::Arc::make_mut(s).active_buff_text.as_mut())else{return;};
 let Some(p)=std::sync::Arc::make_mut(base).wz.as_mut()else{return;};
 let read=|v:&Value|crate::optalent::active_candidate(v,sc.evolve_phase as i64,sc.level,sc.potential_rank).map(|v|blackboard(&v["blackboard"]).into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect()).unwrap_or_default();
 p.talent=read(&c["talents"][0]);p.traits=read(&c["trait"]);
 if matches!(p.kind,Kind::RandomDrones|Kind::ChaseDrones){
    p.values.insert("drone_base".into(),Fp::from_int(crate::trait_summon::BASE_FLOATING_UNIT_COUNT as i64));
 }
}
pub(crate) fn owns_first_talent(s:&crate::skill::SkillDef)->bool{s.prefab.as_ref().and_then(|s|s.active_buff_text.as_ref()).and_then(|s|s.wz.as_ref()).is_some_and(|p|matches!(p.kind,Kind::ResistHeal|Kind::TalentHeal|Kind::Unavoidable|Kind::RandomDrones|Kind::ChaseDrones))}
