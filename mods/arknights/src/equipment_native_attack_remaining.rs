//! [STUB PassiveBuffAbility/SetWithdrawCostRecoverRatio/CheckEnemyLevelMask/CheckEnemyLevelType]
//! Complete literal contracts from the selected native carrier, shared by all callers.
use crate::{battle::Battle,event::Sink,fp::Fp,opcomp::TalentObjs,world::Uid};
use serde_json::Value;
use std::{collections::{BTreeMap,BTreeSet},sync::OnceLock};

#[derive(Clone,Debug)]
pub enum Kind {
    Withdraw {ratio:f64,reset:bool,dont_limit:bool},
    EliteHitSp {sp:Fp},
    EliteAttack {scale:Fp},
    FirstTremble {normal:Fp,elite:Fp},
}
#[derive(Default)]
pub(crate) struct Runtime { seen:BTreeSet<(Uid,Uid)> }
fn templates()->&'static BTreeMap<String,Value>{
    static RAW:OnceLock<BTreeMap<String,Value>>=OnceLock::new();
    RAW.get_or_init(||serde_json::from_str(crate::rule_data_str!("equipment_templates.json")).expect("module templates"))
}
fn nodes<'a>(v:&'a Value,wanted:&str,out:&mut Vec<&'a Value>){
    match v{
        Value::Object(m)=>{if m.get("$type").and_then(Value::as_str).is_some_and(|s|s.split(',').next().unwrap_or("").ends_with(&format!("+{wanted}"))){out.push(v);}for v in m.values(){nodes(v,wanted,out);}},
        Value::Array(a)=>for v in a{nodes(v,wanted,out);},_=>{}
    }
}
fn find<'a>(v:&'a Value,wanted:&str)->Vec<&'a Value>{let mut out=vec![];nodes(v,wanted,&mut out);out}
fn n(v:f64)->String{format!("{v:.4}").trim_end_matches('0').trim_end_matches('.').to_string()}
/// The entire PassiveBuffAbility is consumed by a real typed Host. Unknown
/// components, extra Buffs, modes or incomplete prose stay on the refusal path.
pub fn compile(c:&Value,o:&TalentObjs)->Option<crate::equipment_attack_hosts::Plan>{
    if !o.mode_comps.is_empty()||o.comps.iter().any(|p|!matches!(p.class.as_str(),"Talent"|"PassiveBuffAbility")){return None;}
    let passive=o.comps.iter().filter(|p|p.class=="PassiveBuffAbility").collect::<Vec<_>>();
    if passive.len()!=1{return None;}
    let buffs=passive[0].buffs.values().flatten().collect::<Vec<_>>();
    if buffs.len()!=1{return None;}
    let raw=templates().get(&buffs[0].template)?;
    let bb=crate::skill::blackboard(&c["blackboard"]);
    if bb.values().any(|v|!v.is_finite()){return None;}
    let text=crate::skill::render(c["description"].as_str().filter(|s|!s.is_empty()).or_else(||c["upgradeDescription"].as_str()).unwrap_or(""),&bb).0;
    let phase=c["$equipmentPhaseText"].as_str().unwrap_or("");
    let raw_events=raw["eventToActions"].as_object()?;
    let withdrawal=find(raw,"SetWithdrawCostRecoverRatio");
    let kind=if bb.len()==1&&bb.contains_key("withdraw_cost_recover_ratio")&&withdrawal.len()==1
        &&raw_events.len()==1&&raw_events.get("ON_BUFF_START").and_then(Value::as_array).is_some_and(|a|a.len()==1){
        let node=withdrawal[0];
        if node["_targetType"]!="BUFF_OWNER"||node.as_object()?.keys().any(|k|!["$type","_targetType","_ratio","_isReset","_dontLimitMaxWithdrawCost"].contains(&k.as_str())){return None;}
        let literal=node["_ratio"].as_f64()?;
        if !literal.is_finite(){return None;}
        let ratio=bb.get("withdraw_cost_recover_ratio").copied().unwrap_or(literal);
        if !(0.0..=1.0).contains(&ratio){return None;}
        // Both native flags are retained: a capped carrier cannot silently
        // become a paid-price refund, and reset uses the original ratio.
        Kind::Withdraw{ratio,reset:node["_isReset"].as_bool()?,dont_limit:node["_dontLimitMaxWithdrawCost"].as_bool()?}
    }else if bb.len()==1&&bb.contains_key("sp")&&text==format!("普通攻击命中精英或领袖敌人时获得{}点技力",n(bb["sp"]))
        &&raw_events.len()==1&&raw_events.contains_key("ON_CALCULATE_DAMAGE")
        &&find(raw,"CheckEnemyLevelMask").iter().any(|v|v["_targetLevelMask"]=="ELITE_AND_BOSS"&&v["_targetType"]=="TARGET")
        &&find(raw,"ModifySp").iter().any(|v|v["_targetType"]=="SOURCE"&&v["_spString"]=="sp"&&v["_modifyByRatio"]==false){
        Kind::EliteHitSp{sp:Fp::from_data(bb["sp"])}
    }else if bb.len()==1&&bb.contains_key("atk_scale")&&raw_events.len()==1&&raw_events.contains_key("ON_CALCULATE_DAMAGE")
        &&phase.contains(&format!("攻击精英与领袖敌人时攻击力提升至{}%",n(bb["atk_scale"]*100.0)))
        &&find(raw,"CheckEnemyLevelMask").iter().any(|v|v["_targetLevelMask"]=="ELITE_AND_BOSS"&&v["_targetType"]=="TARGET")
        &&find(raw,"AtkScaleUp").iter().any(|v|v["_atkScaleKey"]=="atk_scale"){
        Kind::EliteAttack{scale:Fp::from_data(bb["atk_scale"])}
    }else if bb.len()==2&&bb.contains_key("not_combat_normal")&&bb.contains_key("not_combat_elite")
        &&text.starts_with("对每个敌人首次造成伤害时，使其战栗")&&text.contains("对精英及领袖敌人改为使其战栗")
        &&raw_events.len()==1&&raw_events.contains_key("ON_BEFORE_TARGET_APPLY_MODIFIER")
        &&find(raw,"CheckEnemyLevelType").iter().any(|v|v["_targetLevelType"]=="NORMAL"&&v["_targetType"]=="MODIFIER_TARGET"){
        Kind::FirstTremble{normal:Fp::from_data(bb["not_combat_normal"]),elite:Fp::from_data(bb["not_combat_elite"])}
    }else{return None;};
    Some(crate::equipment_attack_hosts::Plan{source_talent:None,kind:crate::equipment_attack_hosts::Kind::NativeRemaining(kind),initial_cost:0,members:BTreeSet::new(),range_id:None,grids:None})
}
impl<S:Sink> Battle<S>{
    fn native_attack_kinds(&self,uid:Uid)->Vec<Kind>{
        self.world.op[uid as usize].as_ref().map(|op|self.ops[op.template as usize].equipment_attack_hosts.iter().filter_map(|p|if let crate::equipment_attack_hosts::Kind::NativeRemaining(k)=&p.kind{Some(k.clone())}else{None}).collect()).unwrap_or_default()
    }
    fn native_attack_elite(&self,target:Uid)->bool{self.world.enemy[target as usize].and_then(|e|self.level.enemies.get(e.template as usize)).is_some_and(|e|matches!(e.level_type,1|2))}
    pub(crate) fn equipment_native_attack_scale(&self,src:Uid,dst:Uid,attack:bool)->Fp{
        if !attack||!self.native_attack_elite(dst){return Fp::ONE;}
        self.native_attack_kinds(src).into_iter().fold(Fp::ONE,|out,k|if let Kind::EliteAttack{scale}=k{out.mul(scale)}else{out})
    }
    pub(crate) fn equipment_native_attack_hit(&mut self,src:Option<Uid>,dst:Uid,normal:bool){
        let Some(src)=src.filter(|&src|normal&&self.world.alive[src as usize]&&self.world.side[src as usize]!=self.world.side[dst as usize])else{return;};
        if !self.native_attack_elite(dst){return;}
        for k in self.native_attack_kinds(src){if let Kind::EliteHitSp{sp}=k{self.modify_entity_sp(src,sp,false,"native_elite_normal_hit_sp");}}
    }
    pub(crate) fn equipment_native_attack_damage(&mut self,src:Option<Uid>,dst:Uid,damage:Fp){
        let Some(src)=src.filter(|&src|damage>Fp::ZERO&&self.world.side[src as usize]!=self.world.side[dst as usize]&&self.world.enemy[dst as usize].is_some())else{return;};
        for k in self.native_attack_kinds(src){if let Kind::FirstTremble{normal,elite}=k{
            if !self.equipment_trait_runtime.native_attack.seen.contains(&(src,dst)){
                let life=if self.native_attack_elite(dst){elite}else{normal};
                if self.literal_cc_status(src,dst,"disarmed_combat",life).is_some(){
                    self.equipment_trait_runtime.native_attack.seen.insert((src,dst));
                }
            }
        }}
    }
    pub(crate) fn equipment_native_withdraw_refund(&self,uid:Uid)->Option<i64>{
        let ti=self.world.op[uid as usize].as_ref()?.template as usize;
        self.native_attack_kinds(uid).into_iter().find_map(|k|if let Kind::Withdraw{ratio,reset,dont_limit}=k{
            let ratio=if reset{self.ops[ti].withdraw_ratio.0 as f64}else{ratio};
            if dont_limit{return Some(((self.cards[ti].paid as f64*ratio).floor() as i64).max(0));}
            let current=(ratio*self.entity_cost(uid) as f64).floor() as i64;
            let cap=(self.ops[ti].withdraw_ratio.1*self.ops[ti].cost as f32) as i64;
            Some(current.min(cap).max(0))
        }else{None})
    }
    pub(crate) fn equipment_native_attack_finish(&mut self,uid:Uid){self.equipment_trait_runtime.native_attack.seen.retain(|&(src,_)|src!=uid);}
}
