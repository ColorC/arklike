//! [STUB Transport/DragTowardSource/DamageByDistance]
//! Spatial nodes consume real units, route cursors and accepted displacement.
use crate::{data::DamageType, fp::Fp, nodes::{Role,ChildBuff}};
use serde_json::Value;

pub const NODE_KINDS: &[&str] = &[
    "FilterModifierTargetType", "CreateNoSourceBuff", "Transport", "DragTowardSource", "DamageByDistance",
    "AssignEnemyLastMoveDirectionToBB", "AssignDirectionToBB",
];

#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    ModifierTarget {sp:bool},
    NoSourceBuff {owner:Role,buffs:Box<[Result<ChildBuff,String>;2]>,raw:Value,derived:bool},
    Transport { source: Role, target: Role, both: bool },
    Drag { source: Role, target: Role, force: Fp, separation: Fp },
    Direction { target: Role, out: u8, last_move: bool, reverse: bool, host: bool },
    Distance { source: Role, target: Role, init: bool, per_tile: Fp, dtype: DamageType },
}

pub(crate) fn compile(class: &str, v: &Value, bb: &dyn Fn(&str)->Option<f64>) -> Result<Plan,String> {
    let allowed:&[&str]=match class {
        "FilterModifierTargetType"=>&["$type","_modifierTargetType"],
        "Transport"=>&["$type","_sourceType","_targetType","_isBidirectional"],
        "DragTowardSource"=>&["$type","_source","_target"],
        "AssignEnemyLastMoveDirectionToBB"=>&["$type","_target","_blackboardKey"],
        "AssignDirectionToBB"=>&["$type","_targetType","_blackboardKey","_isReverse","_fromTokenOrHost"],
        "DamageByDistance"=>&["$type","_isInit","_targetType","_sourceType","_attackType","_damageType"],
        "CreateNoSourceBuff"=>&["$type","_buff","_buffOwner","_isDerivedBuff"],
        _=>return Err(format!("unknown spatial node {class}")),
    };
    if let Some(field)=v.as_object().ok_or("spatial node body missing")?.keys().find(|key|!allowed.contains(&key.as_str())){return Err(format!("{class} unknown field {field}"));}
    let role=|field:&str|crate::nodes::role(&v[field],class);
    let value=|key:&str|bb(key).filter(|x|x.is_finite()).map(Fp::from_data).ok_or_else(||format!("{class} missing blackboard {key}"));
    Ok(match class {
        "FilterModifierTargetType"=>Plan::ModifierTarget{sp:match v["_modifierTargetType"].as_str(){Some("SP")=>true,Some("HP")=>false,_=>return Err("FilterModifierTargetType unsupported target".into())}},
        "CreateNoSourceBuff"=>{
            let raw=crate::nodes::prefab_buff_of_template_json(&v["_buff"])?;
            let bind=|enemy|crate::nodes::with_bound_owner_side(enemy,||crate::component::bind_buff(&raw,bb,enemy,true)).and_then(|b|b.map(|b|ChildBuff(std::sync::Arc::new(b))).ok_or_else(||format!("CreateNoSourceBuff {} has no executable effect",raw.key)));
            let buffs=[bind(false),bind(true)];if let [Err(_),Err(why)]=&buffs{return Err(why.clone());}
            Plan::NoSourceBuff{owner:role("_buffOwner")?,buffs:Box::new(buffs),raw:v["_buff"].clone(),derived:v["_isDerivedBuff"]==true}
        },
        "Transport"=>Plan::Transport {source:role("_sourceType")?,target:role("_targetType")?,both:v["_isBidirectional"].as_bool().ok_or("Transport bidirectional flag missing")?},
        "DragTowardSource"=>{
            let separation=value("dist")?;
            if separation<Fp::ZERO{return Err("DragTowardSource negative distance".into());}
            Plan::Drag{source:role("_source")?,target:role("_target")?,force:value("force")?,separation}
        },
        "AssignEnemyLastMoveDirectionToBB"|"AssignDirectionToBB"=>{
            let key=v["_blackboardKey"].as_str().filter(|s|!s.is_empty()).ok_or("direction output key missing")?;
            Plan::Direction{target:role(if class=="AssignEnemyLastMoveDirectionToBB"{"_target"}else{"_targetType"})?,out:crate::nodes::rt_index(key).ok_or("direction output slot missing")?,last_move:class=="AssignEnemyLastMoveDirectionToBB",reverse:v["_isReverse"]==true,host:v["_fromTokenOrHost"]==true}
        },
        "DamageByDistance"=>{
            if v["_attackType"]!="BUFF" {return Err("DamageByDistance non-Buff attack type unsupported".into());}
            let distance=value("dist")?;
            if distance<=Fp::ZERO{return Err("DamageByDistance requires positive dist".into());}
            let dtype=match v["_damageType"].as_str(){Some("PURE")=>DamageType::True,Some("MAGICAL")=>DamageType::Magical,Some("PHYSICAL")=>DamageType::Physical,_=>return Err("DamageByDistance damage type unsupported".into())};
            Plan::Distance{source:role("_sourceType")?,target:role("_targetType")?,init:v["_isInit"].as_bool().ok_or("DamageByDistance init flag missing")?,per_tile:value("value")?.div(distance),dtype}
        },
        _=>return Err(format!("unknown spatial node {class}")),
    })
}
