//! [STUB Act33SideCollectCharactersWithRope/Act33SideBurnCharactersWithRope]
//! Literal connected-target damage from the authored enemy templates
//! (AOEElementDamage: `enemy_element_block_nodes.rs`, A6 g9c). Connections contain real unit UIDs, never enemy IDs.
use crate::{data::DamageType, fp::Fp, nodes::{Cmp, Role}, world::Uid};
use serde_json::Value;
use std::collections::BTreeSet;

pub(crate) const ENV_KEY: &str = "env_012_act33side";

#[derive(Clone, Debug)]
pub(crate) struct Config {
    pub range: Vec<(i32,i32)>,
    pub max_links: usize,
    pub profession_mask: u32,
    pub motion_mask: i64,
    pub enemy_buffs: Vec<crate::prefab::PrefabBuff>,
    pub break_buff: crate::prefab::PrefabBuff,
    pub hit_radius: Fp,
}

pub(crate) fn config(key:&str,data:&crate::data::GameData)->Result<Option<Config>,String>{
    if key!=ENV_KEY{return Ok(None);}
    static ASSETS:std::sync::OnceLock<Value>=std::sync::OnceLock::new();
    let assets=ASSETS.get_or_init(||serde_json::from_str(crate::rule_data_str!("env_system_assets.json")).expect("environment assets"));
    let components=assets["entities"][key]["components"].as_array().ok_or("Act33SideManager source components missing")?;
    let fields=&components.iter().find(|c|c["class"]=="Act33SideManager").ok_or("Act33SideManager source fields missing")?["fields"];
    let range_id=fields["_rangeId"].as_str().filter(|s|!s.is_empty()).ok_or("Act33SideManager _rangeId missing")?;
    let range=data.range_grids(range_id).ok_or_else(||format!("Act33SideManager range {range_id} missing"))?;
    let max_links=fields["_ropeMaxCnt"].as_u64().and_then(|n|usize::try_from(n).ok()).filter(|n|*n>0).ok_or("Act33SideManager _ropeMaxCnt missing")?;
    let opts=&fields["_targetOptions"];
    let profession_mask=opts["professionMask"].as_u64().and_then(|n|u32::try_from(n).ok()).ok_or("Act33SideManager professionMask missing")?;
    let motion_mask=opts["targetMotion"].as_i64().ok_or("Act33SideManager targetMotion missing")?;
    if opts["targetSide"]!=1 || opts["targetCategory"]!=1 {return Err("Act33SideManager target side/category unsupported".into());}
    let action=components.iter().find(|c|c["class"]=="EnvActionToUnit").ok_or("rope EnvActionToUnit missing")?;
    let actions:Value=serde_json::from_str(action["fields"]["_actions"]["SerializedState"].as_str().ok_or("rope enemy actions missing")?).map_err(|e|e.to_string())?;
    let mut enemy_buffs=vec![];
    for node in actions.as_array().ok_or("rope enemy actions are not a list")?{
        if !node["$type"].as_str().is_some_and(|s|s.ends_with("+CreateNoSourceBuff")){return Err("rope enemy action class unsupported".into());}
        enemy_buffs.push(crate::nodes::prefab_buff_of_template_json(&node["_buff"])?);
    }
    let break_buff=crate::prefab::buff_of(&fields["_breakRopebuff"]);
    let radius=crate::prefab::get().projectiles.get("projectile_act33side_rope_hit_line").and_then(|p|p.radius).filter(|r|r.is_finite()&&*r>0.).ok_or("rope hit projectile collider radius missing")?;
    Ok(Some(Config{range,max_links,profession_mask,motion_mask,enemy_buffs,break_buff,hit_radius:Fp::from_data(radius)}))
}

pub(crate) const NODE_KINDS: &[&str] = &[
    "Act33SideCollectCharactersWithRope", "Act33SideBurnCharactersWithRope", "Act33SideFilterByTargetRopeCnt", "Act33SideCutRopeBySource",
];

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Plan {
    Cut,
    Count {target:Role,cmp:Cmp,value:i64},
    Collect { target: Role },
    Burn { source: Role, damage: Option<(DamageType, Fp)>, element: Option<(u8, Fp)> },
}

/// A physical rope is an edge, so two independent ropes never share victims.
/// The owning rope host adds/removes actual endpoint UIDs on connection change.
#[derive(Default, Debug)]
pub(crate) struct State {
    pub edges: Vec<(Uid, Uid)>,
    pub config: Option<Config>,
    pub born: BTreeSet<Uid>,
    pub enemy_specs: Vec<crate::buff::SpecId>,
    pub break_spec: Option<crate::buff::SpecId>,
    pub initialized_enemies: BTreeSet<Uid>,
    pub previous_positions: std::collections::BTreeMap<Uid,(Fp,Fp)>,
    pub active_edge: Option<(Uid,Uid)>,
}
impl State {
    pub(crate) fn connect(&mut self, a: Uid, b: Uid) {
        if a != b && !self.edges.iter().any(|&(x,y)| (x==a&&y==b)||(x==b&&y==a)) {
            self.edges.push((a,b));
        }
    }
    pub(crate) fn disconnect(&mut self, a: Uid, b: Uid) {
        self.edges.retain(|&(x,y)| !((x==a&&y==b)||(x==b&&y==a)));
    }
}
fn role(v: &Value, key: &str) -> Result<Role,String> { crate::nodes::role(&v[key],key) }
fn scalar(bb: &dyn Fn(&str)->Option<f64>, key: &str) -> Result<Fp,String> {
    bb(key).filter(|v|v.is_finite()).map(Fp::from_data).ok_or_else(||format!("rope blackboard {key} missing"))
}
fn element(v: &Value) -> Result<u8,String> {
    match v.as_str() {Some("SANITY")=>Ok(1),Some("WATER")=>Ok(2),Some("FIRE")=>Ok(3),Some("DARK")=>Ok(4),_=>Err(format!("rope elemental type {v}"))}
}
fn damage(v: &Value) -> Result<DamageType,String> {
    match v.as_str() {Some("PHYSICAL")=>Ok(DamageType::Physical),Some("MAGICAL")=>Ok(DamageType::Magical),Some("TRUE")=>Ok(DamageType::True),_=>Err(format!("rope damage type {v}"))}
}
pub(crate) fn compile(class: &str, v: &Value, bb: &dyn Fn(&str)->Option<f64>, _strings: &dyn Fn(&str)->Option<String>) -> Result<Plan,String> {
    match class {
        "Act33SideCutRopeBySource"=>{
            if v["_sourceType"]!="PROJECTILE_SOURCE"{return Err("CutRopeBySource source role unsupported".into());}
            Ok(Plan::Cut)
        },
        "Act33SideFilterByTargetRopeCnt"=>Ok(Plan::Count{target:role(v,"_targetType")?,
            cmp:match v["_condType"].as_str(){Some("LT")=>Cmp::Lt,Some("LE")=>Cmp::Le,Some("GT")=>Cmp::Gt,Some("GE")=>Cmp::Ge,Some("EQUALS")=>Cmp::Eq,_=>return Err("rope count comparison unsupported".into())},
            value:v["_valueToCompare"].as_i64().ok_or("rope count operand missing")?}),
        "Act33SideCollectCharactersWithRope"=>Ok(Plan::Collect{target:role(v,"_targetType")?}),
        "Act33SideBurnCharactersWithRope"=>{
            let hp = if v["_damageType"]=="NONE" {None} else {
                Some((damage(&v["_damageType"])?,scalar(bb,v["_damageKey"].as_str().ok_or("rope damage key missing")?)?))
            };
            let ep = if v["_elementDamageType"]=="NONE" {None} else {
                if v["_isFixedEpDamage"]!=true {return Err("rope non-fixed elemental branch needs its scale".into());}
                Some((element(&v["_elementDamageType"])?,scalar(bb,v["_fixedEpDamageKey"].as_str().ok_or("rope elemental key missing")?)?))
            };
            Ok(Plan::Burn{source:role(v,"_sourceType")?,damage:hp,element:ep})
        },
        _=>Err(format!("rope node {class} unavailable")),
    }
}

// Original table bodies used by the rope environment. Presentation-only
// nodes remain ordinary inert nodes; combat actions are kept in full.
pub(crate) fn template_info(key:&str)->Option<&'static crate::prefab::TemplateInfo>{
    static TABLE:std::sync::OnceLock<std::collections::BTreeMap<String,crate::prefab::TemplateInfo>>=std::sync::OnceLock::new();
    TABLE.get_or_init(||{
        let bodies:std::collections::BTreeMap<String,Value>=serde_json::from_str(crate::rule_data_str!("enemy_casting_rope_templates.json")).expect("rope template bodies");
        bodies.into_iter().map(|(key,body)|{
            let mut kinds=vec![];crate::prefab::node_kinds(&body["eventToActions"],&mut kinds);
            (key,crate::prefab::TemplateInfo{kinds,body:Some(body),on_event_priority:Some(serde_json::json!(0))})
        }).collect()
    }).get(key)
}
