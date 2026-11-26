//! [STUB EquipmentData.validInGameTag] Literal special-mode module producers.
//! The selected resource supplies its board; whole clauses supply damage masks,
//! targets and lifetime. Unknown active profiles stay with the ordinary refusal.
use crate::{fp::Fp,opcomp::TalentObjs,skill::{blackboard,render}};
use serde_json::Value;

#[derive(Clone,Debug,PartialEq,Eq)]
pub enum Plan {
    Remaining(crate::equipment_mode_remaining::Plan),
    TypedScale{output:Fp,taken:Fp},
    ColdDot{interval:Fp,scale:Fp},
    ColdFragile{cold:Fp,frozen_multiplier:Fp,growth:Fp,cap:Fp},
    AttackCold{duration:Fp},
    AllySkillCold{duration:Fp,delay:Fp,tags:Vec<String>},
    HeavyPhysical{mass:i64,scale:Fp},
    ArrowRain{scale:Fp,cooldown:Fp,hits:u32,hit_interval:Fp,stun:Fp,life:Fp},
    DollExtra{scale:Fp},
    DollProtect{duration:Fp,base_scale:Fp,extra_scale:Fp,slow:Fp},
    ExtraTargets{attack:usize,skill:usize},
    ExtraHealTargets{count:usize},
    TokenShield,
    TokenArts{scale:Fp},
    SquadFirstSummon{life:Fp},
    CardCost{scale:Fp},
    MerchantCost{scale:Fp,interval:Fp,cost:i64,respawn_per_cost:Fp},
    MerchantCoins{capacity:u32,extra:u32,stacks:u32},
    MerchantGoldCap{cap:u32},
    FirstSkillStats{hp:Fp,atk:Fp,def:Fp},
}
#[derive(Clone,Debug)]
pub struct Compiled {
    pub plan:Plan,
    /// These clauses extend an already translated base talent, rather than
    /// replacing its first-attack summon or substitute carrier.
    pub keep_ordinary:bool,
}

#[derive(Clone,Debug)]
pub enum Ordinary{
    SmallA(crate::talent_small_a::Plan),
    SmallB(crate::talent_small_b::Plan),
}

/// The mode clause and its ordinary base are compiled separately, with the
/// selected module's real objects and new board. This never changes resKey or
/// selects a base prefab. Only the two already translated ordinary hosts named
/// below may accept the authored ordinary prefix.
pub fn ordinary(c:&Value,prose:&str,o:Option<&TalentObjs>,plan:&Plan)->Option<Result<Ordinary,String>>{
    let mut c=c.clone();let prose=prose.replace("\\\\n","\n").replace("\\n","\n");
    match plan{
        Plan::DollExtra{..}=>{
            let prefix=prose.split(['；','\n']).find(|s|s.trim_start().starts_with("<替身>")).map(str::trim)
                .or_else(||c["description"].as_str().and_then(|s|s.split(['；','\n']).find(|s|s.trim_start().starts_with("<替身>"))));
            let Some(prefix)=prefix else{return Some(Err("module ordinary substitute clause missing".into()));};
            let prefix=prefix.to_string();c["description"]=Value::String(prefix);
            Some(crate::talent_small_a::compile(&c,o).filter(|p|p.kind==crate::talent_small_a::Kind::DollAura)
                .map(Ordinary::SmallA).ok_or_else(||"module ordinary substitute host did not compile".into()))
        },
        Plan::ExtraTargets{..}=>{
            let prefix=prose.split(['；','\n']).find(|s|s.contains("部署后首次攻击敌人时")).map(str::trim)
                .or_else(||c["description"].as_str().and_then(|s|s.split(['；','\n']).find(|s|s.contains("部署后首次攻击敌人时"))));
            let Some(prefix)=prefix else{return Some(Err("module ordinary first-summon clause missing".into()));};
            let prefix=prefix.to_string();c["description"]=Value::String(prefix);
            let Some(o)=o else{return Some(Err("module ordinary first-summon objects absent".into()));};
            Some(crate::talent_small_b::compile(&c,o).filter(|p|p.kind==crate::talent_small_b::Kind::FirstSummon)
                .map(Ordinary::SmallB).ok_or_else(||"module ordinary first-summon host did not compile".into()))
        },
        _=>None,
    }
}

/// [STUB CheckGameMode] Scope a prose paragraph to the supplied real mode.
/// A missing mode is a refusal; inactive prose does not become active effects.
/// Semicolon/newline boundaries are authored in the DATA_ONLY descriptions.
pub fn active_description(raw:&str,game_tag:Option<&str>)->Result<String,String>{
    let raw=raw.replace("\\\\n","\n").replace("\\n","\n");
    let mut parts=Vec::new();
    for paragraph in raw.split(['；','\n']) {
        let text=render(paragraph,&Default::default()).0;
        let required=if text.trim_start().starts_with("在集成战略中") {Some("roguelike")}
            else if text.trim_start().starts_with("在生息演算中") {Some("sandbox")}else{None};
        if let Some(required)=required {
            let actual=game_tag.ok_or("module prose game-mode context not supplied")?;
            if actual!=required{continue;}
        }
        if !paragraph.trim().is_empty(){parts.push(paragraph.trim().to_string());}
    }
    Ok(parts.join("；"))
}

fn class(o:Option<&TalentObjs>,name:&str)->bool{o.is_some_and(|o|o.comps.iter().any(|c|c.class==name))}
fn n(v:f64)->String{format!("{v:.4}").trim_end_matches('0').trim_end_matches('.').to_string()}

/// The caller passes the selected candidate's complete upgraded prose, falling
/// back to DISPLAY for hidden parts, and the actual game tag. No ID selects code.
pub fn compile(c:&Value,prose:&str,o:Option<&TalentObjs>,token:bool,game_tag:Option<&str>)->Option<Result<Compiled,String>>{
    let bb=blackboard(&c["blackboard"]);
    let prose=match active_description(prose,game_tag){Ok(t)=>t,Err(e)=>return Some(Err(e))};
    let (text,_,missing)=render(&prose,&bb);
    if !missing.is_empty()||bb.values().any(|v|!v.is_finite()){return None;}
    let keys=|names:&[&str]|bb.len()==names.len()&&names.iter().all(|k|bb.contains_key(*k));
    let v=|k:&str|Fp::from_data(bb[k]);
    let take=|plan,keep_ordinary|Some(Ok(Compiled{plan,keep_ordinary}));
    if keys(&["output_damage_scale","take_damage_scale"])&&text.contains("自身和<替身>")&&text.contains("物理和法术伤害")
        &&text.contains(&format!("提升{}%",n((bb["output_damage_scale"]-1.0)*100.0)))&&text.contains(&format!("减少{}%",n((1.0-bb["take_damage_scale"])*100.0))) {
        return take(Plan::TypedScale{output:v("output_damage_scale"),taken:v("take_damage_scale")},false);
    }
    if keys(&["atk_scale","interval"])&&text.contains("寒冷")&&text.contains("冻结")&&text.contains(&format!("每{}秒",n(bb["interval"])))&&text.contains(&format!("攻击力{}%",n(bb["atk_scale"]*100.0)))&&bb["interval"]>0.0 {
        return take(Plan::ColdDot{interval:v("interval"),scale:v("atk_scale")},false);
    }
    if keys(&["damage_scale_cold","multi","add","max"])&&text.contains("寒冷")&&text.contains("脆弱")&&text.contains("冻结") {
        return take(Plan::ColdFragile{cold:v("damage_scale_cold"),frozen_multiplier:v("multi"),growth:v("add"),cap:v("max")},false);
    }
    if keys(&["cold","delay"])&&class(o,"FilterGroupTagTargetValidator")&&text.contains("其他【")&&text.contains("干员每次开启技能后") {
        let tags=o.into_iter().flat_map(|o|o.comps.iter()).find(|c|c.class=="FilterGroupTagTargetValidator").and_then(|c|c.opts.get("_tags")).and_then(Value::as_array).map(|a|a.iter().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>());
        let Some(tags)=tags.filter(|a|!a.is_empty())else{return Some(Err("module skill aura group tags missing".into()));};
        return take(Plan::AllySkillCold{duration:v("cold"),delay:v("delay"),tags},false);
    }
    if keys(&["cold"])&&class(o,"PassiveAttachmentAbility")&&text.contains("攻击造成1秒")&&text.contains("寒冷") {
        return take(Plan::AttackCold{duration:v("cold")},false);
    }
    if keys(&["damage_scale","value"])&&bb["value"]>=0.0&&bb["value"].fract()==0.0&&text.contains(&format!("重量等级大于等于{}",n(bb["value"])))&&text.contains("无视其物理闪避") {
        return take(Plan::HeavyPhysical{mass:bb["value"] as i64,scale:v("damage_scale")},false);
    }
    if keys(&["atk_scale","cast_interval","stun","projectile_life_time","max_hit_num","hit_interval"])&&text.contains("始终标记1名全场最重的敌人")&&text.contains("箭雨随机攻击") {
        return take(Plan::ArrowRain{scale:v("atk_scale"),cooldown:v("cast_interval"),stun:v("stun"),life:v("projectile_life_time"),hits:bb["max_hit_num"] as u32,hit_interval:v("hit_interval")},false);
    }
    if keys(&["move_speed","atk_scale","talent_override_rangeid_flag","atk_scale_2"])&&text.contains("<替身>")&&text.contains("每秒额外造成一次") {
        return take(Plan::DollExtra{scale:v("atk_scale_2")},true);
    }
    if keys(&["protect_duration","undead_duration","atk_scale","atk_scale_2","move_speed"])&&text.contains("周围8格地面上的其他干员被击倒时") {
        if bb["protect_duration"]!=bb["undead_duration"]{return Some(Err("module substitute protection duration mismatch".into()));}
        return take(Plan::DollProtect{duration:v("protect_duration"),base_scale:v("atk_scale"),extra_scale:v("atk_scale_2"),slow:v("move_speed")},false);
    }
    if keys(&["attack@tokenduration","attack@times","skill@times"])&&text.contains("额外攻击一个目标") {
        return take(Plan::ExtraTargets{attack:bb["attack@times"] as usize,skill:bb["skill@times"] as usize},true);
    }
    if keys(&["heal_scale","hp_ratio"])&&text.contains("在集成战略中，同时治疗两个目标") {
        return take(Plan::ExtraHealTargets{count:2},false);
    }
    if bb.is_empty()&&token&&class(o,"PassiveBuffAbility")&&text.contains("生成时获得1层护盾") {
        return take(Plan::TokenShield,false);
    }
    if keys(&["atk_scale"])&&!token&&class(o,"GlobalAuraAbility")&&text.contains("攻击时附带")&&text.contains(&format!("{}%攻击力的法术伤害",n(bb["atk_scale"]*100.0))) {
        return take(Plan::TokenArts{scale:v("atk_scale")},false);
    }
    if bb.is_empty()&&class(o,"DeckBuffTalent")&&text.contains("携带")&&text.contains("所有干员首次攻击时在目标所在位置召唤") {
        let life=text.split_once("持续").and_then(|(_,s)|s.chars().take_while(|c|c.is_ascii_digit()||*c=='.').collect::<String>().parse::<f64>().ok());
        return match life{Some(life)=>take(Plan::SquadFirstSummon{life:Fp::from_data(life)},false),None=>Some(Err("DeckBuffTalent summon lifetime missing from module text".into()))};
    }
    if keys(&["cost_scale"])&&class(o,"DeckManagedCardBuffTalent")&&text.contains(&format!("部署和在场消耗的部署费用-{}%",n((1.0-bb["cost_scale"])*100.0))) {
        return take(Plan::CardCost{scale:v("cost_scale")},false);
    }
    if keys(&["respawn_time_ratio","interval","cost","cost_scale"])&&text.contains("自身每消耗1点费用")&&text.contains(&format!("再部署时间-{}秒",n(bb["respawn_time_ratio"]))) {
        return take(Plan::MerchantCost{scale:v("cost_scale"),interval:v("interval"),cost:(-bb["cost"]) as i64,respawn_per_cost:v("respawn_time_ratio")},false);
    }
    if keys(&["sp","sp_add","atk_per_coin"])&&text.contains("金币上限+5")&&text.contains("特性消耗费用时额外获得1枚金币") {
        return take(Plan::MerchantCoins{capacity:bb["sp"] as u32,extra:bb["sp_add"] as u32,stacks:bb["atk_per_coin"] as u32},false);
    }
    if keys(&["max"])&&text.contains("每有1源石锭攻击力叠加上限+1次") {
        return take(Plan::MerchantGoldCap{cap:bb["max"] as u32},false);
    }
    if keys(&["max_hp","atk","def"])&&text.contains("首次开启技能后")&&text.contains("生命上限、攻击力、防御力提升至150%") {
        return take(Plan::FirstSkillStats{hp:v("max_hp"),atk:v("atk"),def:v("def")},false);
    }
    None
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn inactive_mode_paragraph_never_rewrites_the_ordinary_base_clause(){
        let t="攻击力和防御力提升10%，每再阻挡一个敌人提升4%；\n在<@ba.kw>生息演算</>中，所有地面干员阻挡数+3";
        assert_eq!(active_description(t,Some("roguelike")).unwrap(),"攻击力和防御力提升10%，每再阻挡一个敌人提升4%");
        assert!(active_description(t,None).is_err());
        assert!(active_description(t,Some("sandbox")).unwrap().contains("阻挡数+3"));
    }
}
