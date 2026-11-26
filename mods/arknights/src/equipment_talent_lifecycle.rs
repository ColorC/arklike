//! [STUB FilterBuffTargetValidator/CheckCost/HpRatioToggleChecker/IfModifierTarget]
//! Whole equipment lifecycle sentences; fields retain source operands.
use crate::{fp::Fp,opcomp::TalentObjs};
use std::collections::BTreeMap;
use serde_json::Value;
#[derive(Clone,Debug)]
pub enum Kind{
    UnharmedGround { damage:Fp, stun:Fp },
    CostRevive { cost:i64, step:i64, hp:Fp },
    PaidAttack { value:Fp, cap:u32 },
    HealthLocks { thresholds:Vec<Fp>, heal:Fp, floor:Fp, duration:Fp, penetration:Fp, above:Fp },
    QuietRamp { delay:Fp, evade:f64, taunt:Fp, value:Fp, cap:u32, interval:Fp },
}
fn f(v:f64)->Fp{Fp::from_data(v)}
fn after(text:&str,word:&str)->Option<f64>{text.split_once(word)?.1.chars().skip_while(|c|*c=='+').take_while(|c|c.is_ascii_digit()||*c=='.').collect::<String>().parse().ok()}
fn suffix(bb:&BTreeMap<String,f64>,s:&str)->Option<f64>{bb.iter().find_map(|(k,v)|k.ends_with(s).then_some(*v))}
fn periodic(o:&TalentObjs)->Option<Fp>{o.comps.iter().flat_map(|c|c.buffs.values().flatten()).filter_map(|b|b.trigger).find_map(|(_,_,n,_,_)|(n>0.0).then_some(f(n)))}
fn resetting_ramp(o:&TalentObjs)->bool{
    static RAW:std::sync::OnceLock<BTreeMap<String,Value>>=std::sync::OnceLock::new();
    let raw=RAW.get_or_init(||serde_json::from_str(crate::rule_data_str!("equipment_templates.json")).expect("equipment templates"));
    o.comps.iter().filter(|c|c.class=="PassiveBuffAbility").flat_map(|c|c.buffs.values().flatten()).any(|b|{
        let Some(e)=raw.get(&b.template).and_then(|v|v["eventToActions"].as_object())else{return false;};
        let Some(a)=e.get("ON_TAKE_DAMAGE").and_then(Value::as_array)else{return false;};
        e.len()==2&&a.len()==2&&a[0]["$type"].as_str().is_some_and(|s|s.split(',').next().unwrap_or("").ends_with("+IfModifierTarget"))
            &&a[1]["$type"].as_str().is_some_and(|s|s.split(',').next().unwrap_or("").ends_with("+FinishDerivedBuff"))&&e.contains_key("ON_BUFF_TRIGGER")
    })
}
pub(crate) fn compile(text:&str,bb:&BTreeMap<String,f64>,o:&TalentObjs)->Option<Kind>{
    if text.starts_with("对未伤害过自身的地面敌人造成的物理伤害提升")&&text.contains("且造成的晕眩效果影响时间+")&&text.ends_with('%')&&bb.len()==1{
        return Some(Kind::UnharmedGround{damage:f(*bb.get("damage_scale")?),stun:Fp::ONE+f(after(text,"晕眩效果影响时间+")?*0.01)});
    }
    if text.is_empty()&&bb.len()==1&&bb.contains_key("one_minus_status_resistance")&&o.comps.iter().any(|c|c.class=="FilterBuffTargetValidator")&&o.comps.iter().any(|c|c.class=="GlobalAuraAbility"){
        return Some(Kind::UnharmedGround{damage:Fp::ONE,stun:Fp::ONE+f(bb["one_minus_status_resistance"])});
    }
    if text.starts_with("受到致命伤害时，若费用足够则消耗")&&text.contains("点部署费用使生命恢复到")&&text.contains("每次触发该天赋时消耗的费用增加")&&bb.len()==3{
        return Some(Kind::CostRevive{cost:(-*bb.get("cost")?).floor() as i64,step:(-*bb.get("cost_addition")?).floor() as i64,hp:f(*bb.get("hp_ratio")?)});
    }
    if text.starts_with("每次特性消耗费用时攻击力+")&&text.contains("最多可以叠加")&&text.ends_with('次')&&bb.len()==3&&bb.contains_key("interval"){
        return Some(Kind::PaidAttack{value:f(*bb.get("atk")?),cap:*bb.get("max_stack_cnt")? as u32});
    }
    if (text.starts_with("在生命值首次低于")&&text.contains("时，回复")||text.starts_with("在生命值低于")&&text.contains("时，仅一次回复"))&&text.contains("秒内使生命值不低于")&&(text.contains("且生命值高于")||text.contains("且在生命值高于"))&&text.ends_with("点防御力"){
        let list=text.split_once("低于")?.1.split_once('时')?.0;
        let thresholds=list.split('、').map(|s|s.trim_end_matches('%').parse::<f64>().ok().map(|v|f(v*0.01))).collect::<Option<Vec<_>>>()?;
        return Some(Kind::HealthLocks{thresholds,heal:f(suffix(bb,"[heal].hp_ratio")?),floor:f(suffix(bb,"[lock].min_hp_ratio")?),duration:f(suffix(bb,"[lock].duration")?),penetration:f(after(text,"无视目标")?),above:f(after(text,"生命值高于")?*0.01)});
    }
    if text.is_empty()&&bb.len()==2&&bb.contains_key("def_penetrate_fixed")&&bb.contains_key("hp_ratio")&&o.comps.iter().any(|c|c.class=="HpRatioToggleChecker")&&o.comps.iter().any(|c|c.class=="ToggleablePassiveBuffAbility"){
        return Some(Kind::HealthLocks{thresholds:vec![],heal:Fp::ZERO,floor:Fp::ZERO,duration:Fp::ZERO,penetration:f(bb["def_penetrate_fixed"]),above:f(bb["hp_ratio"])});
    }
    if text.is_empty()&&bb.contains_key("def_penetrate_fixed")&&bb.len()==6&&o.comps.iter().any(|c|c.class=="HpRatioToggleChecker")&&o.comps.iter().any(|c|c.class=="AbilitySequenceGroup"){
        return Some(Kind::HealthLocks{thresholds:vec![f(suffix(bb,"[lock].check_hp_ratio")?)],heal:f(suffix(bb,"[lock].hp_ratio")?),floor:f(suffix(bb,"[lock].min_hp_ratio")?),duration:f(suffix(bb,"[lock].duration")?),penetration:f(bb["def_penetrate_fixed"]),above:f(*bb.get("hp_ratio")?)});
    }
    if text.starts_with("在战场停留")&&text.contains("秒后获得")&&text.contains("的物理和法术闪避，且不容易成为敌人的攻击目标。未受到伤害时")&&text.contains("秒内攻击力逐渐提升至最高+")&&text.ends_with("受到伤害时重置攻击力")&&bb.len()==3{
        let cap=after(text,"未受到伤害时")? as u32;if cap==0{return None;}
        return Some(Kind::QuietRamp{delay:f(*bb.get("interval")?),evade:*bb.get("prob")?,taunt:f(*bb.get("taunt_level")?),value:f(after(text,"逐渐提升至最高+")?*0.01/f64::from(cap)),cap,interval:Fp::ONE});
    }
    if text.is_empty()&&bb.len()==2&&bb.contains_key("atk")&&bb.contains_key("max_stack_cnt")&&resetting_ramp(o){
        return Some(Kind::QuietRamp{delay:Fp::ZERO,evade:0.0,taunt:Fp::ZERO,value:f(bb["atk"]),cap:bb["max_stack_cnt"] as u32,interval:periodic(o)?});
    }
    None
}
