//! [STUB RoguelikeRecordUnitStatus / Sandbox*UnitState] Battle-local
//! inheritance records. The authored record_hp_ratio/record_dead options
//! select the stored properties; refresh consumes an actual prior record.
use std::collections::{BTreeMap,BTreeSet};
use crate::{battle::Battle,event::Sink,fp::Fp,nodes::{Op,Role},systems::nodes::Ctx,world::Uid};
use serde_json::Value;

#[derive(Clone,Debug)]
pub struct Record {
    pub id:String,
    pub hp_ratio:Option<Fp>,
    pub dead:Option<bool>,
}
#[derive(Default)]
pub struct State {
    /// Explicit caller-supplied prior records, keyed by this battle's Unit
    /// identity. A fresh single-battle input starts with an empty dictionary;
    /// it must not fabricate records from the prefab's default HP.
    pub inherited:BTreeMap<Uid,Record>,
    pub recorded:BTreeMap<Uid,Record>,
    /// Only the placed-item producer registers these. Predefined Enemy,
    /// Character, Trap and placed item are independent classifications.
    pub placed_items:BTreeSet<Uid>,
}
#[derive(Clone,Debug,PartialEq)]
pub enum Action {
    Dialog(Role),Placed(Role),
    Refresh{at:Role,placed:bool},
    Record{at:Role,placed:Option<bool>,hp:bool,dead:bool,addition:Fp},
}
pub const KINDS:&[&str]=&["IsTargetInDialog","RoguelikeRecordUnitStatus","SandboxIsPlacedItem",
    "SandboxRefreshPlacedItemState","SandboxRefreshUnitState","SandboxRecordPlacedItemState","SandboxRecordUnitState"];

pub fn compile(class:&str,v:&Value,bb:&dyn Fn(&str)->Option<f64>)->Result<Op,String> {
    let role_field=if matches!(class,"IsTargetInDialog"|"RoguelikeRecordUnitStatus") {"_target"}else{"_targetType"};
    if v.as_object().is_none_or(|m|m.keys().any(|k|k!="$type"&&k!=role_field&&k!="_additionHpRatioKey")) {
        return Err(format!("{class} unknown field"));
    }
    let at=crate::nodes::role(&v[role_field],class)?;
    let action=match class {
        "IsTargetInDialog"=>Action::Dialog(at),"SandboxIsPlacedItem"=>Action::Placed(at),
        "SandboxRefreshPlacedItemState"|"SandboxRefreshUnitState"=>Action::Refresh{at,placed:class=="SandboxRefreshPlacedItemState"},
        "RoguelikeRecordUnitStatus"=>Action::Record{at,placed:None,hp:true,dead:true,addition:Fp::ZERO},
        "SandboxRecordPlacedItemState"|"SandboxRecordUnitState"=> {
            let option=|key:&str|->Result<bool,String>{match bb(key) {
                None|Some(0.)=>Ok(false),Some(1.)=>Ok(true),Some(_)=>Err(format!("{class} {key} must be 0/1")),
            }};
            let key=v["_additionHpRatioKey"].as_str().ok_or_else(||format!("{class} addition HP key missing"))?;
            // 假设： absent optional addition means no extra HP, as with
            // ordinary Blackboard optional adjustments. Invalid values refuse.
            let addition=bb(key).unwrap_or(0.);
            if !addition.is_finite(){return Err(format!("{class} nonfinite addition HP ratio"));}
            Action::Record{at,placed:Some(class=="SandboxRecordPlacedItemState"),hp:option("record_hp_ratio")?,dead:option("record_dead")?,addition:Fp::from_data(addition)}
        },
        _=>return Err(format!("unknown unit status action {class}")),
    };
    Ok(Op::GlobalUnitStatus(action))
}
impl<S:Sink> Battle<S> {
    /// [STUB Unit.OnGameOver / Buff.OnGameOver ] Deliver once at
    /// terminal publication; ordinary enabled/finished Buff gates still apply.
    pub(crate) fn global_unit_status_game_over(&mut self) {
        if self.graph_ev_mask & crate::nodes::ev_bit(crate::nodes::Ev::GameOver)==0{return;}
        for uid in 0..self.world.len() as Uid {
            if self.world.alive[uid as usize] {self.run_owner_event(uid,crate::nodes::Ev::GameOver,None);}
        }
    }

    pub(crate) fn global_unit_status_action(&mut self,cx:&Ctx,action:&Action)->bool {
        let at=match *action {Action::Dialog(r)|Action::Placed(r)=>r,Action::Refresh{at,..}|Action::Record{at,..}=>at};
        let Some(uid)=self.node_role(cx,at) else{return false;};
        self.apply_unit_status(uid,action)
    }

    /// Typed state adapter for a caller carrying a real Unit handle. Graphs
    /// resolve their authored role before entering this same implementation.
    pub fn apply_unit_status(&mut self,uid:Uid,action:&Action)->bool {
        let u=uid as usize;
        let result=(||->Result<bool,String>{
            let meta=self.world.unit_meta.get(u).ok_or("unit status target missing")?;
            match *action {
                Action::Dialog(_)=>Ok(*self.world.dialog_target.get(u).ok_or("unit dialog state missing")?),
                Action::Placed(_)=>Ok(self.global_unit_status.placed_items.contains(&uid)),
                Action::Record{placed,hp,dead,addition,..}=>{
                    if placed.is_some_and(|p|self.global_unit_status.placed_items.contains(&uid)!=p) {return Ok(false);}
                    if meta.id.is_empty(){return Err("unit status identity input missing".into());}
                    let max=self.world.stats[u].max_hp;
                    if hp&&max<=Fp::ZERO{return Err("unit status max HP must be positive".into());}
                    let record=Record{id:meta.id.clone(),hp_ratio:hp.then(||(self.world.hp[u].div(max)+addition).clamp(Fp::ZERO,Fp::ONE)),
                        dead:dead.then_some(!self.world.alive[u]&&crate::world::finish::is_death(self.world.finish_reason[u]))};
                    self.global_unit_status.recorded.insert(uid,record);Ok(true)
                },
                Action::Refresh{placed,..}=>{
                    if self.global_unit_status.placed_items.contains(&uid)!=placed {return Ok(false);}
                    // 假设： carry-over is optional for new units. A dictionary
                    // miss reports no refresh; it does not synthesize a prior
                    // HP/death observation or report a successful restoration.
                    let Some(record)=self.global_unit_status.inherited.get(&uid).cloned() else{return Ok(false);};
                    if meta.id.is_empty(){return Err("unit status identity input missing".into());}
                    if record.id!=meta.id{return Err("unit status inherited identity mismatch".into());}
                    if let Some(ratio)=record.hp_ratio {
                        if ratio<Fp::ZERO||ratio>Fp::ONE{return Err("unit status inherited HP ratio outside 0..1".into());}
                        self.world.hp[u]=self.world.stats[u].max_hp.mul(ratio);
                    }
                    if record.dead==Some(true) {self.world.hp[u]=Fp::ZERO;self.finish_unit(uid,None,"inherit_dead");}
                    Ok(true)
                },
            }
        })();
        match result {Ok(value)=>value,Err(why)=>{self.refuse(crate::backend::Mech::Component,why);false}}
    }
}
