//! [STUB Chen3S2CastSkill/DemetrS3CastSkill/ChantWithProjectileBeforeSkill]
//! Selected-level movement, post-slash, tactical relocation and final stand.
use crate::{attributes::{Attr,FormulaItem},fp::Fp,skill::{blackboard,render}};
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum Kind{Glide,Slash,Wave,Duel,Anchor,LastStand}
#[derive(Clone,Debug)]pub struct Plan{pub kind:Kind,pub values:BTreeMap<String,Fp>,pub mods:Vec<(Attr,FormulaItem,Fp)>,pub duration:Fp,pub strike_interval:Fp,pub grids:Vec<(i32,i32)>}
impl Plan{
    pub fn v(&self,k:&str)->Fp{self.values[k]}
    pub fn common_summon(&self)->Option<crate::crowd_summons::Plan>{(self.kind==Kind::Anchor).then(||crate::crowd_summons::Plan{kind:crate::crowd_summons::Kind::Equipment,deck_max_stack:1,..Default::default()})}
}
pub(crate) fn compile(lv:&Value,src:&[Value])->Option<Result<Plan,String>>{
    let bb=blackboard(&lv["blackboard"]);let(t,_,missing)=render(lv["description"].as_str()?,&bb);
    let(kind,keys):(Kind,&[&str])=if t.contains("向前方滑翔起飞") {(Kind::Glide,&["atk","base_attack_time","attack@max_target","chant_duration","mass_level","buff_duration_ground_bound","buff_duration_levitate"])}
    else if t.contains("发动10次斩击") {(Kind::Slash,&["atk_scale","chen3_s2[respawn_buff].atk","chen3_s2[respawn_buff].prob"])}
    else if t.contains("可转向的剑气") {(Kind::Wave,&["hp_ratio","projectile_min_atk_scale","attack@atk_scale","attack@max_target"])}
    else if t.contains("受到致命伤害时不撤退但会结束技能") {(Kind::Duel,&["attack@demetr_s3[bonus].atk","attack@demetr_s3[bonus].attack_speed","attack@demetr_s3[bonus].prob","attack@demetr_s3[bonus].prob_atk_scale","attack@demetr_s3[target_timer].time_stack","attack@demetr_s3[target_timer].interval","attack@finish_listener_duration"])}
    else if t.contains("部署战术锚点后") {(Kind::Anchor,&["atk","base_attack_time"])}
    else if t.contains("承担攻击范围内我方干员受到的致命伤害") {(Kind::LastStand,&["max_hp","atk","attack@max_target","before_dead_duration"])}else{return None;};
    Some((||{
        if !missing.is_empty()||keys.iter().any(|k|bb.get(*k).is_none_or(|v|!v.is_finite())){return Err("literal movement operand missing".into());}
        let mut mods=vec![];
        if kind!=Kind::Slash{for(k,a,f)in[("atk",Attr::Atk,FormulaItem::Multiplier),("max_hp",Attr::MaxHp,FormulaItem::Multiplier)]{if let Some(&v)=bb.get(k){mods.push((a,f,Fp::from_data(v)));}}}
        if kind==Kind::Duel{mods.push((Attr::Atk,FormulaItem::Multiplier,Fp::from_data(bb["attack@demetr_s3[bonus].atk"])));mods.push((Attr::AttackSpeed,FormulaItem::Addition,Fp::from_data(bb["attack@demetr_s3[bonus].attack_speed"])));}
        if let Some(&v)=bb.get("base_attack_time"){
            // [STUB Kalts2StatesRecorder] Its negative base_attack_time
            // is a seconds delta to the heal interval; apply the table value.
            let f=if kind==Kind::Anchor{0}else{src.iter().flat_map(|c|c["fields"].as_object().into_iter().flat_map(|m|m.values()).flat_map(|v|v.as_array().into_iter().flatten())).flat_map(|b|b["attributes"]["attributeModifiers"].as_array().into_iter().flatten()).find(|m|m["attributeType"]==8).and_then(|m|m["formulaItem"].as_i64()).ok_or("movement interval formula missing")?};
            mods.push((Attr::BaseAttackTime,FormulaItem::from_native(f),Fp::from_data(v)));
        }
        let interval=if kind==Kind::Slash{src.iter().find(|c|c["class"]=="MultiMeleeAttack").and_then(|c|c["fields"]["_triggerDelta"].as_f64()).ok_or("slash interval source missing")?}else{0.};
        let grids=if kind==Kind::Duel{src.iter().find(|c|c["class"]=="DemetrGridPositionRange").and_then(|c|c["fields"]["_gridPositions"].as_array()).ok_or("duel search range missing")?.iter().map(|p|Ok((p["row"].as_i64().ok_or("duel row")? as i32,p["col"].as_i64().ok_or("duel col")? as i32))).collect::<Result<Vec<_>,String>>()?}else{vec![]};
        Ok(Plan{kind,mods,duration:Fp::from_data(lv["duration"].as_f64().ok_or("movement duration missing")?),strike_interval:Fp::from_data(interval),grids,values:bb.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect()})
    })())
}
#[cfg(all(test, feature = "repo-tests"))]mod tests{#[test]fn unfamiliar_move_text_refuses_selection(){assert!(super::compile(&serde_json::json!({"description":"移动到未知位置","blackboard":[]}),&[]).is_none());}}
