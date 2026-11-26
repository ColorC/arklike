//! [STUB phatom_e_003_trait/SetMultiAppearSkillPendingToCast]
//! Selected module text supplies shared next-deployment and appear-skill effects.
use crate::{equipment_talent_hosts::{Kind as Host,Plan},fp::Fp,skill::{blackboard,render}};
use serde_json::Value;
#[derive(Clone,Debug,PartialEq,Eq)]
pub enum Kind {
    Attack{seconds:Fp,enabled:bool,recast:bool,slotless:bool,cap:usize},
    Carrier,
}
pub fn talent(c:&Value)->Option<Plan>{
    // These hidden native carriers own no extra numeric operands. Their real
    // effect is supplied once by the owner's selected trait plan below.
    let resource=c["$equipmentResource"].as_str()?;
    static B:std::sync::OnceLock<std::collections::BTreeMap<String,Value>>=std::sync::OnceLock::new();
    let bindings=B.get_or_init(||serde_json::from_str(crate::rule_data_str!("equipment_bindings.json")).expect("equipment bindings"));
    let parts=bindings.get(resource)?.as_array()?;
    if !parts.iter().any(|p|p["fields"]["_buffs"].as_array().is_some_and(|bs|bs.iter().any(|b|matches!(b["templateKey"].as_str(),Some("phatom_e_003_t_10"|"phatom_e_003_t_10[trigger]"))))){return None;}
    Some(Plan{kind:Host::Wave54Shadow(Kind::Carrier),profession:String::new(),tag:String::new(),members:Default::default(),skill_index:0,heal_received:Fp::ONE,range_override:None})
}
pub fn trait_plan(c:&Value,phase:&Value,elite:i64,level:i64,potential:i64)->Option<crate::equipment_trait_hosts::Plan>{
    let b=blackboard(&c["blackboard"]);
    if b.len()!=2||b.values().any(|v|!v.is_finite())||b.get("respawn_time")!=Some(&-1.)||b.get("phatom_e_003_trait[remaining].remaining_respawn_time")!=Some(&1.){return None;}
    let t=render(c["additionalDescription"].as_str()?,&b).0;
    if !t.contains("攻击时使自身和召唤物下次再部署时间减少")||!t.contains("召唤物也具有该效果"){return None;}
    let prose=phase["parts"].as_array()?.iter().filter(|p|p["isToken"]!=true).filter_map(|p|crate::optalent::active_candidate(&p["addOrOverrideTalentDataBundle"],elite,level,potential)).filter_map(|p|p["upgradeDescription"].as_str()).collect::<Vec<_>>().join("；");
    let recast=prose.contains("部署虚影时自身再次释放技能");
    // The literal text names the maximum simultaneous effects, not a lifetime
    // deployment count. Completed attack stacks and expired shields free slots.
    if recast&&!prose.contains("最多同时叠加8次技能效果"){return None;}
    let enabled=phase["$equipmentGameTag"].as_str()==Some("roguelike");
    Some(crate::equipment_trait_hosts::Plan{effects:vec![crate::equipment_trait_hosts::Effect::Wave54Shadow(Kind::Attack{seconds:Fp::from_data(-b["respawn_time"]),enabled,recast,slotless:prose.contains("虚影不占用部署位"),cap:8})],..Default::default()})
}
/// Token parts name the reciprocal side of the same two-card/appear-skill
/// mechanism. Keep an explicit token marker, validated on ordinary birth.
pub fn token_plan(part:&Value,c:&Value,phase:&Value,sc:&crate::snapshot::SquadChar)->Option<Result<Vec<crate::equipment_token_hosts::Effect>,String>>{
    if part["isToken"]!=true{return None;}
    let b=blackboard(&c["blackboard"]);
    let t=c["upgradeDescription"].as_str().or_else(||c["additionalDescription"].as_str()).unwrap_or("");
    let trait_side=part["target"]=="TRAIT"&&t.contains("攻击时使自身和所属干员下次再部署时间减少")&&b.get("respawn_time")==Some(&-1.)&&b.get("phatom_e_003_trait[remaining].remaining_respawn_time")==Some(&1.)&&b.len()==2;
    let data_side=part["target"]=="TALENT_DATA_ONLY"&&t.contains("部署时使傀影再次释放技能")&&b.is_empty();
    let mut candidate=c.clone();candidate["$equipmentResource"]=part["resKey"].clone();
    let hidden_side=part["target"]=="TALENT"&&talent(&candidate).is_some();
    if !trait_side&&!data_side&&!hidden_side{return None;}
    let owner=phase["parts"].as_array()?.iter().filter(|p|p["isToken"]!=true&&p["target"]=="TRAIT").find_map(|p|crate::optalent::active_candidate(&p["overrideTraitDataBundle"],sc.evolve_phase as i64,sc.level,sc.potential_rank)).and_then(|p|trait_plan(p,phase,sc.evolve_phase as i64,sc.level,sc.potential_rank));
    Some(if owner.is_some(){Ok(vec![crate::equipment_token_hosts::Effect::Wave54Shadow])}else{Err("shadow reciprocal token part has no matching owner trait".into())})
}
