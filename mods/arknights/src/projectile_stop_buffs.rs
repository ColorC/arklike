//! [STUB /] ActionController extra Buff delivery.
//! Serialized flags select reached, stopped-hit or stopped-trace delivery;
//! BuffData and its ordinary graph retain all operands and derived effects.
use crate::{nodes::ChildBuff, prefab::TemplateInfo};
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeMap, sync::{Arc, OnceLock}};

#[derive(Deserialize)]
struct Assets {
    controllers: BTreeMap<String, Value>,
    active: BTreeMap<String, Vec<Value>>,
    templates: BTreeMap<String, TemplateInfo>,
    movements: BTreeMap<String, Vec<Value>>,
    projectiles: BTreeMap<String, Value>,
}
fn assets() -> &'static Assets {
    static A: OnceLock<Assets> = OnceLock::new();
    A.get_or_init(|| serde_json::from_str(crate::rule_data_str!("projectile_stop_buffs.json")).expect("projectile stop Buff assets"))
}
pub(crate) fn template_info(key: &str) -> Option<&'static TemplateInfo> { assets().templates.get(key) }
pub(crate) fn controller(key: &str) -> Option<&'static Value> { assets().controllers.get(key) }
pub(crate) fn projectiles() -> &'static BTreeMap<String,Value> { &assets().projectiles }
pub(crate) fn has_extra(c:&Value)->Result<bool,String> {
    c["_extraBuffsInTheEnd"].as_array().map(|v|!v.is_empty()).ok_or("[STUB 0x06011723] extra Buff list missing".into())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub buffs: Vec<ChildBuff>,
    pub reached: bool,
    pub stop_hit: bool,
    pub detach: bool,
    pub active: Vec<ChildBuff>,
    pub parents: Vec<ChildBuff>,
    pub trace_only: bool,
    pub active_once: bool,
    pub delay: crate::fp::Fp,
}
fn flag(c: &Value, key: &str) -> Result<bool, String> {
    match c[key].as_i64() {
        Some(0) => Ok(false), Some(1) => Ok(true),
        _ => Err(format!("[STUB 0x06011723] ActionController {key} missing/invalid")),
    }
}
pub(crate) fn bind_buff(raw: &Value, bb: &dyn Fn(&str)->Option<f64>, enemy: bool) -> Result<ChildBuff,String> {
    let raw=crate::prefab::buff_of(raw);
    crate::enemy_casting_buff::bind_literal(&raw,bb,enemy,true)?
        .map(|b|ChildBuff(Arc::new(b))).ok_or_else(||format!("projectile Buff {} did not bind",raw.key))
}
pub fn compile_controller(c: &Value, bb: &dyn Fn(&str)->Option<f64>, enemy: bool) -> Result<Option<Arc<Plan>>,String> {
    let rows=c["_extraBuffsInTheEnd"].as_array().ok_or("[STUB 0x06011723] extra Buff list missing")?;
    if rows.is_empty() {return Ok(None);}
    if flag(c,"_useSelfBlackboard")? {return Err("[STUB 0x06011723] projectile self blackboard producer unavailable".into());}
    Ok(Some(Arc::new(Plan {
        buffs: rows.iter().map(|r|bind_buff(r,bb,enemy)).collect::<Result<_,_>>()?,
        reached: flag(c,"_addExtraBuffsWhenReached")?, stop_hit:flag(c,"_useExtraBuffsWhenStopHit")?,
        detach:flag(c,"_detachAllExtraBuffsWhenStopped")?,
        trace_only:flag(c,"_onlyAddBuffsToTraceTarget")?, active_once:flag(c,"_onlyAddBuffsToTargetOnce")?,
        active:vec![],parents:vec![],
        delay:crate::fp::Fp::ZERO,
    })))
}
pub fn compile(key: &str, bb: &dyn Fn(&str)->Option<f64>, enemy: bool) -> Result<Option<Arc<Plan>>,String> {
    let mut plan=controller(key).map_or(Ok(None),|c|compile_controller(c,bb,enemy))?;
    if let Some(plan)=plan.as_mut() {
        if let Some(m)=assets().movements.get(key).into_iter().flatten().find(|m|m["class"]=="AdvancedMovement") {
            Arc::make_mut(plan).delay=crate::fp::Fp::from_data(bb("projectile_delay_time").unwrap_or(m["fields"]["_delayAfterReached"].as_f64().unwrap_or(0.)));
        }
    }
    Ok(plan)
}
pub(crate) fn bind_attack(plan: &mut Plan, char_id: &str, key: &str, talents: &[(String,&Value)], bb: &dyn Fn(&str)->Option<f64>) -> Result<(),String> {
    fn references_source(v:&Value,key:&str)->bool {
        match v {
            Value::Object(o)=> {
                let source=o.get("_targetType").or_else(||o.get("_sourceType")).is_some_and(|v|v=="BUFF_SOURCE");
                source && (o.get("_buffKey").is_some_and(|v|v==key) || o.get("_buffKeys").and_then(Value::as_array).is_some_and(|v|v.iter().any(|v|v==key)))
                    || o.values().any(|v|references_source(v,key))
            },
            Value::Array(a)=>a.iter().any(|v|references_source(v,key)), _=>false,
        }
    }
    let Some(rows)=assets().active.get(char_id) else {return Ok(());};
    let mut raw=None;
    for row in rows.iter().filter(|r|r["projectile"]==key) {
        if raw.is_some_and(|r|r!=&row["buffs"]) {return Err("projectile active Buff writers disagree".into());}
        raw=Some(&row["buffs"]);
    }
    let Some(raw)=raw else {return Ok(());};
    plan.active=raw.as_array().ok_or("projectile attack Buffs missing")?.iter().map(|r|bind_buff(r,bb,true)).collect::<Result<_,_>>()?;
    // Empty passive parents are real talent BuffData. The attack's authored
    // mark graph tests/attaches to them and automatically dies with its parent.
    for (_,cand) in talents {
        if let Some(objs)=crate::opcomp::talent_objects(cand,char_id,cand["prefabKey"].as_str().unwrap_or("")) {
            for b in objs.comps.iter().filter(|c|c.class=="PassiveBuffAbility").flat_map(|c|c.buffs.get("_buffs").into_iter().flatten()) {
                if b.template=="empty" && plan.active.iter().any(|a|template_info(&a.0.template).is_some_and(|t|t.body.as_ref().is_some_and(|body|references_source(body,&b.key)))) {
                    let bound=crate::enemy_casting_buff::bind_literal(b,bb,false,true)?.ok_or("projectile passive parent missing")?;
                    plan.parents.push(ChildBuff(Arc::new(bound)));
                }
            }
        }
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub(crate) struct State {
    pub plan: Arc<Plan>,
    pub reached: bool,
    pub active_targets: Vec<crate::world::Uid>,
    pub held: Vec<crate::buff::BuffUid>,
    pub finished: bool,
}
impl State {
    pub(crate) fn new(plan:Arc<Plan>)->Self {Self{plan,reached:false,active_targets:vec![],held:vec![],finished:false}}
}
#[derive(Clone,Copy)]
pub(crate) enum Event {Reached,StopHit(crate::world::Uid),Stopped{eliminated:bool}}
