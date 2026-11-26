//! [STUB ChannelingMeleeAttack/FeverCommonBehaviour/AuraAbility]
//! Literal channel, multi-packet, field and attack-reaction clauses.
use crate::{attributes::{Attr,FormulaItem},fp::Fp,skill::{blackboard,render}};
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Kind { Heavy,AllyBlocked,Reflect,Counter,TargetBurn,AttackBurn,Water,TargetDot,Flame,Saw,RampSaw,HalfExtra,LowHpScale,Freeze,Beam,Cost }
#[derive(Clone,Debug)]
pub struct Plan {pub talent:BTreeMap<String,Fp>,pub kind:Kind,pub values:BTreeMap<String,Fp>,pub mods:Vec<(Attr,FormulaItem,Fp)>,pub duration:Fp,pub interval:Fp,pub delay:Fp,pub packets:usize,pub random:bool,pub attachment_hits:bool,pub early_finish:Option<Fp>}
impl Plan{
    pub fn v(&self,k:&str)->Fp{self.values[k]}
    pub fn cost_reward(&self,roll:f64)->Fp{self.v("mid_cost")+if roll<self.v("prob_minus").to_f64(){-self.v("step")}else if roll<self.v("prob_minus").to_f64()+self.v("prob_stay").to_f64(){Fp::ZERO}else{self.v("step")}}
}
pub(crate) fn compile(lv:&Value,src:&[Value])->Option<Result<(Plan, Option<crate::component::CBuff>),String>> {
    let bb=blackboard(&lv["blackboard"]);let(t,_,missing)=render(lv["description"].as_str()?,&bb);
    let(kind,keys):(Kind,&[&str])=if t.contains("攻击变为特殊的")&&t.contains("连击") {(Kind::Heavy,&["attack@atk_scale_heavy","attack@atk_scale_light"])}
    else if t.contains("周围8格友方单位阻挡的所有敌人") {(Kind::AllyBlocked,&["attack@atk_scale","atk_scale"])}
    else if t.contains("每次受到攻击时")&&t.contains("防御力") {(Kind::Reflect,&["def","taunt_level","atk_scale"])}
    else if t.contains("闪避成功后立即")&&t.contains("反击频率") {(Kind::Counter,&["jaksel_skill_2[evade].prob","attack@atk_scale","base_attack_time"])}
    else if t.contains("敌人所在位置释放灼烧地段") {(Kind::TargetBurn,&["attack@atk_scale","attack@ep_damage_ratio","attack@projectile_life_time"])}
    else if t.contains("目标周围四格地面")&&t.contains("燃烧区域") {(Kind::AttackBurn,&["projectile_life_time","burn.atk_scale","attack@projectile_delay_time","attack@burn.atk_scale"])}
    else if t.contains("只攻击被阻挡的敌人")&&t.contains("水域") {(Kind::Water,&["damage_value","base_attack_time","move_speed"])}
    else if t.starts_with("使范围内两名敌人") {(Kind::TargetDot,&["atk_scale","move_speed","max_target","hit_duration"])}
    else if t.starts_with("对攻击范围内的地面敌人造成每秒") {(Kind::Flame,&["atk_scale","hp_ratio","magic_resistance"])}
    else if t.contains("使用盾牌进行切割") {(Kind::Saw,&["atk","def"])}
    else if t.contains("攻击力和防御力逐渐增至")&&t.contains("技能结束时") {(Kind::RampSaw,&["atk","def","damage_by_atk_scale","hp_ratio"])}
    else if t.contains("每个敌人最多受到一次额外物理伤害") {(Kind::HalfExtra,&["atk","attack@max_target_s2","atk_scale_s2_extra","hp_ratio"])}
    else if t.contains("且对生命值低于一半") {(Kind::LowHpScale,&["atk","attack_speed","hp_ratio","damage_scale"])}
    else if t.contains("冻结延长至技能结束") {(Kind::Freeze,&["atk_scale","attack_speed","max_target"])}
    else if t.contains("无限长直线的光束") {(Kind::Beam,&["atk_scale","interval"])}
    else if t.contains("技能结束后随机获得")&&t.contains("部署费用") {(Kind::Cost,&["mid_cost","step","prob_add","prob_stay","prob_minus","floor","ground"])}else{return None;};
    Some((||{
        if !missing.is_empty()||keys.iter().any(|k|bb.get(*k).is_none_or(|v|!v.is_finite())){return Err("literal channel operand missing".into());}
        let mut mods=vec![];
        if kind!=Kind::RampSaw {for (k,a,f) in [("atk",Attr::Atk,FormulaItem::Multiplier),("def",Attr::Def,FormulaItem::Multiplier),("attack_speed",Attr::AttackSpeed,FormulaItem::Addition),("taunt_level",Attr::TauntLevel,FormulaItem::Addition)]{if let Some(&v)=bb.get(k){mods.push((a,f,Fp::from_data(v)));}}}
        if kind==Kind::Water {
            let formula=src.iter().flat_map(|c|["_buffs","_passiveBuffs"].into_iter().flat_map(move |k|c["fields"][k].as_array().into_iter().flatten())).flat_map(|b|b["attributes"]["attributeModifiers"].as_array().into_iter().flatten()).find(|m|m["attributeType"]==8).and_then(|m|m["formulaItem"].as_i64()).ok_or("water interval source missing")?;
            mods.push((Attr::BaseAttackTime,FormulaItem::from_native(formula),Fp::from_data(bb["base_attack_time"])));
        }
        let channel=src.iter().find(|c|c["class"]=="ChannelingMeleeAttack");
        let interval=if kind==Kind::Beam{bb["interval"]}else{channel.and_then(|c|c["fields"]["_triggerDelta"].as_f64()).unwrap_or(1.)};
        let delay=channel.and_then(|c|c["fields"]["_preDelay"].as_f64()).unwrap_or(interval);
        let duration = lv["duration"].as_f64().ok_or("channel duration missing")?;
        let (early_finish, owner_buff) = if kind == Kind::RampSaw {
            let (finish, buff) = bind_ramp_finish(src, &bb, duration)?;
            (Some(finish), Some(buff))
        } else {
            (None, None)
        };
        Ok((Plan{attachment_hits:channel.is_some(),talent:BTreeMap::new(),kind,mods,duration:Fp::from_data(duration),interval:Fp::from_data(interval),delay:Fp::from_data(delay),packets:if t.contains("八连击"){8}else{3},random:t.contains("随机"),values:bb.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect(),early_finish}, owner_buff))
    })())
}

fn bind_ramp_finish(
    src: &[Value], board: &BTreeMap<String, f64>, duration: f64,
) -> Result<(Fp, crate::component::CBuff), String> {
    let component = |name: &str| src.iter().find(|c| c["class"] == name)
        .ok_or_else(|| format!("channel finish {name} source missing"));
    let cast = &component("CastSkill")?["fields"];
    let attack = &component("ChannelingMeleeAttack")?["fields"];
    let animation = component("ThreePartChannelingAnimation")?;
    let fields = &animation["fields"];
    if cast["_earlySkillFinishAtAttackFinished"] != 1 || attack["_timeMode"] != 1
        || attack["_cooldownKey"] != "duration" || attack["_enableUpdateCooldown"] != 0
        || fields["_fireAttackFinishEvent"] != 1 || fields["_delayToFireAttackSkillEvent"] != 1
        || fields["_waitForAttachFinishEvent"] != 0 || fields["_delayToAnimateEndAnimation"] != 0
        || fields["_overrideUpAnimation"] != 0
    {
        return Err("unsupported channel finish event layout".into());
    }
    let delay = fields["_delaySecond"].as_f64().filter(|v| v.is_finite() && *v >= 0.0)
        .ok_or("channel finish event delay missing")?;
    let mut end_time = None;
    let variants = if fields["_overrideDownAnimation"] == 1 { &["_default", "_down"][..] } else { &["_default"][..] };
    for &variant in variants {
        let clip = &animation["clip_playback"]["variants"][variant];
        let bundle = &fields[variant];
        let begin = clip["begin_seconds"].as_f64().filter(|v| v.is_finite() && *v >= 0.0)
            .ok_or("channel begin duration missing")?;
        let end = clip["end_seconds"].as_f64().filter(|v| v.is_finite() && *v > delay)
            .ok_or("channel end duration missing")?;
        if clip["begin_key"] != bundle["beginAnim"] || clip["end_key"] != bundle["endAnim"]
            || duration <= begin + end || end_time.is_some_and(|old| old != end)
        {
            return Err("unsupported scaled or direction-dependent channel finish".into());
        }
        end_time = Some(end);
    }
    // ThreePartChannelingAnimation 1012030/10140b0: begin + loop
    // consumes cooldown - end, then the separate finish event waits delay.
    let finish = Fp::from_data(duration - end_time.ok_or("channel end clip missing")? + delay);
    let buffs = component("BuffDuringCasting")?["fields"]["_buffs"].as_array()
        .filter(|v| v.len() == 1).ok_or("channel owner Buff source missing")?;
    let raw = crate::prefab::buff_of(&buffs[0]);
    let bb = |key: &str| board.get(&key.to_ascii_lowercase()).copied()
        .or_else(|| key.eq_ignore_ascii_case("duration").then_some(duration));
    let bound = crate::component::bind_buff(&raw, &bb, false, true)?
        .ok_or("channel owner Buff did not bind")?;
    let program = bound.graph.as_ref().ok_or("channel owner Buff graph missing")?;
    if program.ops(crate::nodes::Ev::BuffTrigger).is_none()
        || program.ops(crate::nodes::Ev::SkillFinish).is_none()
    {
        return Err("channel owner Buff requires its periodic and finish actions".into());
    }
    Ok((finish, bound))
}
#[cfg(all(test, feature = "repo-tests"))]mod tests{#[test]fn unknown_text_is_not_a_channel(){assert!(super::compile(&serde_json::json!({"description":"未知效果","blackboard":[]}),&[]).is_none());}}

pub(crate) fn bind(p:&mut Plan,c:&Value,sc:&crate::snapshot::SquadChar)->Result<(),String>{
    if p.kind!=Kind::Freeze{return Ok(());}
    let t=crate::optalent::active_candidate(&c["talents"][0],sc.evolve_phase as i64,sc.level,sc.potential_rank).ok_or("freeze skill requires its cold talent")?;
    let bb=blackboard(&t["blackboard"]);if ["cold","damage_scale_cold","damage_scale_freeze"].iter().any(|k|!bb.contains_key(*k)){return Err("cold talent operand missing".into());}
    p.talent=bb.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect();Ok(())
}
