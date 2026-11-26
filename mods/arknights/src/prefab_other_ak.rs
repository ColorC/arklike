//! [STUB CastSkill/AttachOrDetachSkill/ReplacementSkill] Selected-level text
//! effects. The asset key selects data; behavior is selected by complete prose.
use crate::{attributes::{Attr,FormulaItem},buff::AttackMod,data::DamageType,fp::Fp,opskill::SkillPlan};
use serde_json::Value;
use std::{collections::BTreeMap,sync::{Arc,OnceLock}};
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Kind { Modes, Social, Tokens, Moves, Special, Support, Plain, IdleCaster, RepeatedUse, Retreat, RandomDrain, Next }
#[derive(Clone,Debug)]
pub struct Plan {
    pub modes:Option<Arc<crate::prefab_other_ak_modes::Plan>>,
    pub social:Option<Arc<crate::prefab_other_ak_social::Plan>>,
    pub tokens:Option<Arc<crate::prefab_other_ak_tokens::Plan>>,
    pub moves:Option<Arc<crate::prefab_other_ak_moves::Plan>>,
    pub special:Option<Arc<crate::prefab_other_ak_attack::Plan>>,
    pub support:Option<crate::prefab_other_ak_support::Plan>,
    pub kind:Kind,
    pub values:BTreeMap<String,Fp>,
    pub mods:Vec<(Attr,FormulaItem,Fp)>,
    pub attack:AttackMod,
    pub random:bool,
    pub splash:bool,
    pub weight:bool,
}
impl Plan {pub fn v(&self,k:&str)->Fp {self.values[k]}}
fn assets()->&'static BTreeMap<String,Vec<Value>> {
    static A:OnceLock<BTreeMap<String,Vec<Value>>>=OnceLock::new();
    A.get_or_init(||serde_json::from_str(crate::rule_data_str!("prefab_other_ak.json")).expect("other a-k assets"))
}
pub(crate) fn compile(id:&str,lv:&Value)->Option<Result<SkillPlan,String>> {
    // [STUB cetsyr_s_1] Microdust uses the already shared orbit Host. Its
    // complete text needs no attribute-formula asset; selected trait/talent
    // operands are still bound and checked by the social compiler.
    let empty=vec![];
    let src=match assets().get(id){Some(s)=>s,None if lv["description"].as_str().is_some_and(|t|t.contains("“微尘”的重生速度加快"))=>&empty,_=>return None};
    let bb=crate::skill::blackboard(&lv["blackboard"]);
    let (text,_,missing)=crate::skill::render(lv["description"].as_str()?,&bb);
    if !missing.is_empty(){return Some(Err("literal other text operand missing".into()));}
    if let Some(s)=crate::prefab_other_ak_support::compile(lv){
        return Some(Ok(SkillPlan {other_ak:Some(Arc::new(Plan {modes:None,social:None,tokens:None,moves:None,special:None,kind:Kind::Support,support:Some(s),values:bb.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect(),mods:vec![],attack:AttackMod::NORMAL,random:false,splash:false,weight:false})),recover_sp_when_affecting:crate::opskill::sp_recovery_asset(id),..Default::default()}));
    }
    if let Some(s)=crate::prefab_other_ak_attack::compile(lv,src){return Some(s.map(|(s,owner_buff)|SkillPlan {other_ak:Some(Arc::new(Plan{modes:None,social:None,tokens:None,moves:None,kind:Kind::Special,mods:s.mods.clone(),special:Some(Arc::new(s)),support:None,values:bb.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect(),attack:AttackMod::NORMAL,random:false,splash:false,weight:false})),buffs:owner_buff.into_iter().collect(),recover_sp_when_affecting:crate::opskill::sp_recovery_asset(id),..Default::default()}));}
    if let Some(m)=crate::prefab_other_ak_moves::compile(lv,src){return Some(m.map(|m|SkillPlan{summons:m.common_summon().map(Arc::new),discard:(m.kind==crate::prefab_other_ak_moves::Kind::LastStand).then_some(vec![]),other_ak:Some(Arc::new(Plan{modes:None,social:None,tokens:None,mods:m.mods.clone(),kind:Kind::Moves,moves:Some(Arc::new(m)),special:None,support:None,values:bb.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect(),attack:AttackMod::NORMAL,random:false,splash:false,weight:false})),recover_sp_when_affecting:crate::opskill::sp_recovery_asset(id),..Default::default()}));}
    if let Some(m)=crate::prefab_other_ak_modes::compile(lv,src){return Some(m.map(|m|SkillPlan{discard:(m.kind==crate::prefab_other_ak_modes::Kind::Overdrive).then_some(vec![]),other_ak:Some(Arc::new(Plan{kind:Kind::Modes,modes:Some(Arc::new(m)),social:None,tokens:None,moves:None,special:None,support:None,mods:vec![],values:bb.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect(),attack:AttackMod::NORMAL,random:false,splash:false,weight:false})),recover_sp_when_affecting:crate::opskill::sp_recovery_asset(id),..Default::default()}));}
    if let Some(m)=crate::prefab_other_ak_social::compile(lv,src){return Some(m.map(|m|SkillPlan{infinite:m.kind==crate::prefab_other_ak_social::Kind::BardDust,other_ak:Some(Arc::new(Plan{kind:Kind::Social,social:Some(Arc::new(m)),modes:None,tokens:None,moves:None,special:None,support:None,mods:vec![],values:bb.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect(),attack:AttackMod::NORMAL,random:false,splash:false,weight:false})),recover_sp_when_affecting:crate::opskill::sp_recovery_asset(id),..Default::default()}));}
    if let Some(m)=crate::prefab_other_ak_tokens::compile(lv,src){return Some(m.map(|m|SkillPlan{summons:Some(Arc::new(m.common_plan())),other_ak:Some(Arc::new(Plan{mods:m.mods.clone(),kind:Kind::Tokens,tokens:Some(Arc::new(m)),modes:None,social:None,moves:None,special:None,support:None,values:bb.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect(),attack:AttackMod::NORMAL,random:false,splash:false,weight:false})),recover_sp_when_affecting:crate::opskill::sp_recovery_asset(id),..Default::default()}));}
    let kind=if text.contains("第二次及以后使用时追加") {Kind::RepeatedUse}
    else if text.contains("技能结束后阿米娅强制退出战场") {Kind::Retreat}
    else if text.contains("技能未开启时无法普通攻击") {Kind::IdleCaster}
    else if text.starts_with("每秒流失")&&text.contains("随机攻击范围内的目标") {Kind::RandomDrain}
    else if text.starts_with("下次攻击") && bb.keys().all(|k|k=="atk_scale") {Kind::Next}
    else if text.starts_with("攻击范围改变，攻击间隔大幅度缩短，每次攻击造成相当于攻击力")
        || text.starts_with("攻击力和防御力各+")
        || text.contains("随机对攻击范围内至多")&&text.contains("发射熔岩")
        || text.starts_with("攻击力+")&&text.contains("攻击范围扩大")&&(text.contains("额外攻击两个目标")||text.contains("额外攻击一个目标")) {Kind::Plain}
    else{return None;};
    let mut mods=vec![];
    for (k,a,f) in [("atk",Attr::Atk,FormulaItem::Multiplier),("def",Attr::Def,FormulaItem::Multiplier),("max_hp",Attr::MaxHp,FormulaItem::Multiplier),("attack_speed",Attr::AttackSpeed,FormulaItem::Addition)] {
        if let Some(v)=bb.get(k){mods.push((a,f,Fp::from_data(*v)));}
    }
    if let Some(v)=bb.get("base_attack_time") {
        // [STUB Attributes] Retain the source formula: iris/delphn/hamoni
        // multiply the interval; indigo supplies a percentage reduction,
        // while Eyjafjalla subtracts authored seconds.
        let f=src.iter().flat_map(|c|c["fields"]["_buffs"].as_array().into_iter().flatten())
            .flat_map(|b|b["attributes"]["attributeModifiers"].as_array().into_iter().flatten())
            .find(|m|m["attributeType"]==8).and_then(|m|m["formulaItem"].as_i64());
        let Some(f)=f else{return Some(Err("literal interval formula missing".into()));};
        mods.push((Attr::BaseAttackTime,FormulaItem::from_native(f),Fp::from_data(*v)));
    }
    let mut attack=AttackMod::NORMAL;
    attack.scale=Fp::from_data(bb.get("attack@atk_scale").or_else(||bb.get("damage_scale")).or_else(||bb.get("atk_scale")).copied().unwrap_or(1.));
    attack.times=bb.get("attack@times").copied().unwrap_or(if text.contains("连续攻击两次"){2.}else{1.}) as u32;
    attack.max_target=bb.get("attack@max_target").copied().unwrap_or(if text.contains("额外攻击一个目标"){2.}else{1.}) as u32;
    if text.contains("法术伤害") {attack.dtype=Some(DamageType::Magical);}
    if text.contains("伤害类型变为真实") {attack.dtype=Some(DamageType::True);}
    let p=Plan {modes:None,social:None,tokens:None,moves:None,special:None,support:None,kind,mods,attack,random:text.contains("随机"),splash:text.contains("发射熔岩"),weight:text.contains("全场所有敌人失重"),values:bb.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect()};
    Some(Ok(SkillPlan {other_ak:Some(Arc::new(p)),infinite:kind==Kind::Next || lv["duration"].as_f64().is_some_and(|d|d<0.),recover_sp_when_affecting:crate::opskill::sp_recovery_asset(id),..Default::default()}))
}
#[cfg(all(test, feature = "repo-tests"))] mod tests {
    #[test]fn unknown_prose_does_not_become_covered(){assert!(super::compile("skchr_frncat_2",&serde_json::json!({"description":"未知效果","blackboard":[]})).is_none());}
}

pub(crate) fn bind(skill:&mut crate::skill::SkillDef,data:&crate::data::GameData,c:&Value,sc:&crate::snapshot::SquadChar){
    // [STUB switch_mode_restart_fsm] Literal skill hosts still enter the
    // authored mode, so ordinary UnitMode passives detach and later restore.
    if let Some(index)=skill.prefab_id.as_ref().and_then(|id|assets().get(id))
        .into_iter().flatten().flat_map(|c|["_buffs","_passiveBuffs"].into_iter().flat_map(move |k|c["fields"][k].as_array().into_iter().flatten()))
        .filter(|b|b["templateKey"].as_str().is_some_and(|s|s.starts_with("switch_mode")))
        .flat_map(|b|b["blackboard"].as_array().into_iter().flatten())
        .find(|b|b["key"]=="mode").and_then(|b|b["value"].as_f64()).map(|v|v as u8) {
        if let Some(name)=crate::opcomp::data().modes.get(&sc.char_id).and_then(|m|m.get(index as usize)){
            if let Some(p)=skill.prefab.as_mut(){Arc::make_mut(p).mode=Some((index,name.clone()));}
        }
    }
    let Some(p)=skill.prefab.as_mut().and_then(|p|Arc::make_mut(p).other_ak.as_mut()).map(Arc::make_mut)else{return;};
    if let Some(s)=p.modes.as_mut(){if let Err(e)=crate::prefab_other_ak_modes::bind(Arc::make_mut(s),c,sc){skill.family=crate::skill::Family::Unsupported("prefab_refused");skill.refusal=Some(e);}}
    if let Some(s)=p.social.as_mut(){if let Err(e)=crate::prefab_other_ak_social::bind(Arc::make_mut(s),c,sc){skill.family=crate::skill::Family::Unsupported("prefab_refused");skill.refusal=Some(e);}}
    if let Some(s)=p.tokens.as_mut(){if let Err(e)=crate::prefab_other_ak_tokens::bind(Arc::make_mut(s),data,c,sc){skill.family=crate::skill::Family::Unsupported("prefab_refused");skill.refusal=Some(e);}}
    if let Some(s)=p.special.as_mut(){if let Err(e)=crate::prefab_other_ak_attack::bind(Arc::make_mut(s),c,sc){skill.family=crate::skill::Family::Unsupported("prefab_refused");skill.refusal=Some(e);}}
    if let Some(s)=p.support.as_mut(){if let Err(e)=crate::prefab_other_ak_support::bind(s,c,sc){skill.family=crate::skill::Family::Unsupported("prefab_refused");skill.refusal=Some(e);}}
}

pub(crate) fn owns_first_talent(skill:&crate::skill::SkillDef)->bool{skill.prefab.as_ref().and_then(|p|p.other_ak.as_ref()).and_then(|p|p.special.as_ref()).is_some_and(|p|p.kind==crate::prefab_other_ak_attack::Kind::Freeze)}

pub(crate) fn owns_trait(skill:&crate::skill::SkillDef)->bool{let Some(p)=skill.prefab.as_ref().and_then(|p|p.other_ak.as_ref())else{return false;};p.modes.as_ref().is_some_and(|p|crate::prefab_other_ak_modes::owns_trait(p))||p.social.as_ref().is_some_and(|p|crate::prefab_other_ak_social::owns_trait(p))}
pub(crate) fn owns_talent(skill:&crate::skill::SkillDef,index:usize)->bool{let Some(p)=skill.prefab.as_ref().and_then(|p|p.other_ak.as_ref())else{return false;};index==0&&owns_first_talent(skill)||index==0&&p.modes.as_ref().is_some_and(|p|crate::prefab_other_ak_modes::owns_first_talent(p))||p.social.as_ref().is_some_and(|p|crate::prefab_other_ak_social::owns_talent(p,index))||p.tokens.as_ref().is_some_and(|p|crate::prefab_other_ak_tokens::owns_talent(p,index))}
