//! Structured evidence for text judges (`--evidence`, M1-TESTSYS P1).
//!
//! One layer on the shared entry points only: the Buff add path stamps each
//! new instance with its producer, the node interpreter's `run_list` keeps the
//! stack of Buffs whose actions are running, and `Battle::emit` attaches an
//! `ev` object to the already-built event. Family code never sees this module.
//! Nothing here feeds back into the battle; when the tracker is absent (the
//! default, and always under `NullSink`) no field is built.
//!
//! Producer of a new Buff instance, first rule that applies:
//! 1. a Buff whose actions are running since the last independent-effect
//!    boundary (innermost `run_list` with a Buff
//!    context) -- the child inherits that Buff's producer, `parent` = it;
//! 2. the template's source kind and the source unit: operator skill ->
//!    `skill` + the equipped skill id; enemy skill -> `enemy_skill` + the last
//!    skill this unit started; operator talent -> `talent` + char id; enemy
//!    talent -> `enemy_talent` + enemy key; relic / outer / extra rows ->
//!    the row owner encoded in the template key (`<kind>:<owner>:<row>`);
//!    tile / rune / abnormal / level global -> that kind + template key.
//!
//! Event fields (`ev`, only with the tracker):
//! * buff_*: `producer {kind,key,owner}`, `parent`, `life` (full template
//!   lifetime, null = infinite), on add also `bb` (the Buff's runtime
//!   blackboard keys and values).
//! * damage_settle / heal / abnormal_change / spawn: `producer` from the
//!   damage's producer Buff, else the running Buff, else the source unit's
//!   active skill (`skill_active`).
use crate::battle::Battle;
use crate::buff::{BuffUid, SourceKind, SpecId};
use crate::event::{Kind, Payload, Sink, UnitRef};
use crate::world::Uid;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

mod imported_attributes;

/// An independent attachment hides ambient graphs; its own start actions can
/// still produce children. Owning the stack handle lets Drop restore it on
/// normal, refused and unwinding exits without borrowing the Battle.
#[derive(Debug)]
pub(crate) struct Scope {
    graph: Arc<Mutex<Vec<Option<BuffUid>>>>,
    depth: usize,
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{attributes::{Attr, FormulaItem}, battle::BattleOpts, buff::BuffSpec,
        data::GameData, event::{JsonlSink, NullSink}, fp::Fp, nodes::{ChildBuff, Op, Role},
        relic::{self, Effect, Resolution, Row}, snapshot::Snapshot, systems::nodes::Ctx};
    use std::sync::OnceLock;

    fn data() -> &'static GameData {
        static DATA: OnceLock<GameData> = OnceLock::new();
        DATA.get_or_init(|| GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap())
    }
    fn snapshot() -> Snapshot {
        let mut s = Snapshot::from_json(include_str!("../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json")).unwrap();
        s.squad.truncate(1); s.deploy_script.truncate(1); s.skill_script.clear();
        s.roguelike_input.relic_buffs.clear(); s.roguelike_input.outer_buffs.clear();
        s
    }
    fn field() -> (Battle<JsonlSink<Vec<u8>>>, Uid) {
        let mut b = Battle::new_with(data(), &snapshot(), JsonlSink::new(Vec::new()), false,
            BattleOpts { evidence: true, ..Default::default() }).unwrap();
        b.cost = 999; b.tick();
        let u = b.cards[0].on_field.unwrap();
        for _ in 0..120 {
            if b.world.op_state[u as usize] != crate::systems::combat::OP_BORN { break; }
            b.outcome=None; b.tick();
        }
        let t = b.world.op[u as usize].as_ref().unwrap().template as usize;
        b.ops[t].profession = "SNIPER".into();
        (b, u)
    }
    fn stamp(b: &mut Battle<JsonlSink<Vec<u8>>>, u: Uid, key: &str, kind: SourceKind) -> BuffUid {
        let s = b.buffs.register(BuffSpec::simple(key, kind, None, vec![]));
        b.add_independent_buff(s, u, Some(u)).unwrap()
    }
    fn book() -> crate::relic_dynamic_abilities::Plan {
        let rows: Vec<Value> = serde_json::from_str(include_str!("../../ak_game/tests/relic_dynamic_ability_rows.json")).unwrap();
        let v = rows.iter().find(|v| v["relic_id"] == "rogue_3_relic_book_6").unwrap();
        let r = Row { source: SourceKind::Relic, owner: v["relic_id"].as_str().unwrap().into(),
            key: "char_ability_new".into(), bb: relic::Bb::parse(&v["blackboard"]).unwrap(), layer: 1 };
        let Resolution::Applied(Effect::DynamicAbility(p)) = relic::compile(&r) else { panic!("book row") };
        p
    }
    fn events(b: &Battle<JsonlSink<Vec<u8>>>) -> Vec<Value> {
        String::from_utf8(b.sink.out.clone()).unwrap().lines().map(|l|serde_json::from_str(l).unwrap()).collect()
    }

    // TEXT rogue_3_relic_book_6 "每有一名狙击干员在场，所有我方单位的攻击速度+12";
    // rogue_3_relic_fight_6 "攻击速度+25，但每秒流失25生命值".
    #[test]
    fn independent_aura_damage_birth_refresh_and_cleanup_keep_their_own_origin() {
        let (mut b, u) = field();
        let fight = stamp(&mut b,u,"relic:rogue_3_relic_fight_6:hp_loss",SourceKind::Relic);
        let baseline = b.world.attrs[u as usize].get(Attr::AttackSpeed);
        let outer = b.evidence_scope(Some(fight));
        b.install_relic_dynamic_ability(&book());
        assert_eq!(b.world.attrs[u as usize].get(Attr::AttackSpeed), baseline + Fp::from_int(12));
        // Actual ordinary birth callback re-enters the same membership refresh.
        b.relic_dynamic.born.remove(&u);
        b.relic_dynamic_on_born(u);
        b.refresh_relic_dynamic_abilities();
        let adds = events(&b).into_iter().filter(|e|e["kind"]=="buff_add" &&
            e["logic"]["buff_key"].as_str().is_some_and(|k|k.starts_with("dynamic:"))).collect::<Vec<_>>();
        assert_eq!(adds.len(),1,"unchanged refresh must not fabricate another attachment");
        assert_eq!(adds[0]["ev"]["producer"]["key"],"rogue_3_relic_book_6");
        assert!(adds[0]["ev"]["parent"].is_null());
        let other = b.world.spawn(crate::event::Side::Ally,b.world.uref(u).class,
            b.world.pos[u as usize],crate::attributes::AttrSet::new(b.world.attrs[u as usize].raw));
        b.world.op[other as usize]=b.world.op[u as usize].clone();
        b.world.attack[other as usize]=None;
        b.live_ops.push(other); b.buffs.ensure_owner(other);
        b.relic_dynamic_on_born(other);
        assert_eq!(b.world.attrs[u as usize].get(Attr::AttackSpeed),baseline+Fp::from_int(24));
        assert_eq!(b.world.attrs[other as usize].get(Attr::AttackSpeed),baseline+Fp::from_int(24));
        let aura = b.buffs.by_owner[u as usize].iter().copied().find(|&id|
            !b.buffs.insts[id as usize].finished && b.buffs.spec_of(id).key.starts_with("dynamic:")).unwrap();
        // A real lethal damage packet removes the carrier while the foreign
        // graph is active, then invokes the normal death/membership refresh.
        b.run_list(&Ctx { buff: Some(fight), source: Some(u), target: Some(u), ..Default::default() },
            &[Op::NoSourceDamage { value: Fp::from_int(100000), ignore_for_sp: true }]);
        assert!(!b.world.alive[u as usize]);
        assert!(b.buffs.insts[aura as usize].finished);
        assert_eq!(b.world.attrs[other as usize].get(Attr::AttackSpeed),baseline+Fp::from_int(12));
        let evs = events(&b);
        for e in evs.iter().filter(|e|e["logic"]["buff_key"].as_str().is_some_and(|k|k.starts_with("dynamic:"))) {
            assert_eq!(e["ev"]["producer"]["key"],"rogue_3_relic_book_6");
            assert!(e["ev"]["parent"].is_null());
        }
        assert!(evs.iter().any(|e| e["kind"]=="buff_remove" &&
            e["ev"]["producer"]["key"]=="rogue_3_relic_book_6" && e["ev"]["parent"].is_null()));
        assert_eq!(b.evidence.as_deref().unwrap().running_buff(),Some(fight));
        drop(outer);
        assert_eq!(b.evidence.as_deref().unwrap().running_buff(),None);
    }

    // TEXT CreateBuff "图内创建的子效果属于父效果；独立常驻效果分别归属自身来源".
    #[test]
    fn independent_roots_restore_context_and_real_create_buff_inherits() {
        let (mut b,u) = field();
        let a = stamp(&mut b,u,"relic:root_a:attr",SourceKind::Relic);
        let outer = b.evidence_scope(Some(a));
        let c = stamp(&mut b,u,"outer:root_b:attr",SourceKind::Outer);
        assert_eq!(b.evidence.as_deref().unwrap().producer_of(c).unwrap().key,"root_b");
        assert_eq!(b.evidence.as_deref().unwrap().parent_of(c),None);
        assert_eq!(b.evidence.as_deref().unwrap().running_buff(),Some(a));
        let pb = crate::prefab::PrefabBuff { key: "text_real_child".into(), life_type: 2,
            max_stack:1,max_valid_stack:-1,override_on_event_priority:Some(true),
            on_event_priority:Some(json!(0)), ..Default::default() };
        let mut cb = crate::component::bind_buff(&pb,&|_|None,false,true).unwrap().unwrap();
        // This synthetic child has explicitly empty action/event lists.
        cb.native_ability_events_empty=true;
        cb.trigger_actions_known_empty=true;
        let op = Op::CreateBuff { buff: ChildBuff(Arc::new(cb)), owner: Role::BuffOwner,
            source: None, derived: true, finish_if_parent_done: true, count: 1 };
        assert!(b.run_list(&Ctx { buff:Some(c),source:Some(u),target:Some(u),..Default::default() },&[op]),"{:?}",b.refused);
        let child = *b.derived_buffs.get(&c).unwrap().last().unwrap();
        assert_eq!(b.evidence.as_deref().unwrap().producer_of(child).unwrap().key,"root_b");
        assert_eq!(b.evidence.as_deref().unwrap().parent_of(child),Some(c));
        // A refused node list still restores the surrounding producer.
        assert!(!b.run_list(&Ctx { buff:Some(c),..Default::default() },
            &[Op::CreateInstantBuff { owner: Role::Target }]));
        assert_eq!(b.evidence.as_deref().unwrap().running_buff(),Some(a));
        b.remove_buff(c,"text_cleanup");
        assert!(b.buffs.insts[child as usize].finished);
        drop(outer);
    }

    #[test]
    fn scopes_unwind_without_leaking_and_null_sink_does_not_allocate_tracker() {
        let mut t = Tracker::default();
        let p = t.intern(Producer {kind:"relic", key:"root".into(),owner:None});
        t.buffs.insert(1,(p,None)); t.buffs.insert(2,(p,None));
        let outer = t.scope(Some(1));
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _root = t.scope(None);
            assert_eq!(t.running_buff(),None);
            let _child = t.scope(Some(2));
            panic!("test unwind");
        }));
        assert!(caught.is_err()); assert_eq!(t.running_buff(),Some(1));
        drop(outer); assert_eq!(t.running_buff(),None);
        let mut b = Battle::new_with(data(),&snapshot(),NullSink,false,
            BattleOpts {evidence:true,..Default::default()}).unwrap();
        b.cost=999; b.tick(); let u=b.cards[0].on_field.unwrap();
        assert!(b.evidence.is_none()); assert!(b.evidence_scope(None).is_none());
        let s=b.buffs.register(BuffSpec::simple("no_sink",SourceKind::Talent,None,
            vec![(Attr::AttackSpeed,FormulaItem::Addition,Fp::from_int(12))]));
        let before=b.world.attrs[u as usize].get(Attr::AttackSpeed);
        let id=b.add_independent_buff(s,u,Some(u)).unwrap();
        assert_eq!(b.world.attrs[u as usize].get(Attr::AttackSpeed),before+Fp::from_int(12));
        b.remove_buff(id,"text_cleanup");
        assert_eq!(b.world.attrs[u as usize].get(Attr::AttackSpeed),before);
        assert!(b.evidence.is_none());
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        self.graph.lock().unwrap().truncate(self.depth);
    }
}

/// [STUB EffectScope] Text operands used by the ordinary effect host.
/// This declaration cannot change a battle: the judge must still check
/// actual Buff modifiers or paired lifecycle observations.
#[derive(Clone, Debug)]
pub struct EffectBinding {
    pub kind: &'static str,
    pub producer: String,
    pub item: String,
    pub effect: String,
    pub target: EffectTarget,
    pub condition: Option<EffectCondition>,
    pub attributes: Vec<AttributeBinding>,
}

#[derive(Clone, Debug)]
pub enum EffectTarget { Owner, Ally, Enemy, Unit(Uid) }

#[derive(Clone, Debug)]
pub struct EffectCondition {
    pub key: String,
    pub active: bool,
    pub observed: Option<crate::fp::Fp>,
    pub threshold_key: Option<String>,
    pub comparison: &'static str,
}

impl EffectCondition {
    pub fn flag(key: impl Into<String>, active: bool) -> Self {
        Self { key: key.into(), active, observed: None, threshold_key: None, comparison: "flag" }
    }
    pub fn compare(key: impl Into<String>, observed: crate::fp::Fp,
        comparison: &'static str, threshold_key: impl Into<String>, active: bool) -> Self {
        Self { key: key.into(), active, observed: Some(observed),
            threshold_key: Some(threshold_key.into()), comparison }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum AttributeOperation { Direct, Replace, Add, Gate }

#[derive(Clone, Debug)]
pub struct AttributeBinding {
    pub attribute: crate::attributes::Attr,
    pub formula: crate::attributes::FormulaItem,
    /// Stable keys in the selected text item, never expected numeric output.
    pub keys: Vec<String>,
    pub operation: AttributeOperation,
}

impl AttributeBinding {
    pub fn direct(attribute: crate::attributes::Attr, formula: crate::attributes::FormulaItem,
        key: impl Into<String>) -> Self {
        Self { attribute, formula, keys: vec![key.into()], operation: AttributeOperation::Direct }
    }
}

impl EffectBinding {
    pub fn new(kind: &'static str, producer: impl Into<String>, item: impl Into<String>,
        effect: impl Into<String>) -> Self {
        Self { kind, producer: producer.into(), item: item.into(), effect: effect.into(),
            target: EffectTarget::Owner, condition: None, attributes: Vec::new() }
    }
    pub fn talent(char_id: &str, index: usize, effect: impl Into<String>) -> Self {
        Self::new("talent", char_id, format!("{char_id}#talent{}", index + 1), effect)
    }
    fn json(&self, owner: Uid) -> Value {
        let target = match self.target {
            EffectTarget::Owner => json!({"role":"owner", "uid":owner}),
            EffectTarget::Ally => json!({"role":"ally"}),
            EffectTarget::Enemy => json!({"role":"enemy"}),
            EffectTarget::Unit(uid) => json!({"role":"unit", "uid":uid}),
        };
        let condition = self.condition.as_ref().map(|c| json!({"key":c.key,"active":c.active,
            "observed_raw":c.observed.map(|v|v.raw()),"threshold_key":c.threshold_key,"comparison":c.comparison}));
        json!({"schema":1,"item":self.item,"key":self.effect,"owner":owner,"target":target,
            "condition":condition,"attributes":self.attributes.iter().map(|a|json!({
                "attribute":a.attribute.bb_key(),"formula":a.formula.name(),"keys":a.keys,
                "operation":match a.operation { AttributeOperation::Direct=>"direct",
                    AttributeOperation::Replace=>"replace",AttributeOperation::Add=>"add",AttributeOperation::Gate=>"gate" }
            })).collect::<Vec<_>>()})
    }
}

#[derive(Clone, Copy, Debug)]
pub enum WindowPhase { Start, End, Cancel }

/// A finite interval on the existing play clock. The ordinary host emits
/// End only at its real cutoff, Cancel on departure/interruption. An instance
/// is one activation, never a producer-wide timer.
#[derive(Clone, Debug)]
pub struct EffectWindow {
    pub instance: u64,
    pub clause: String,
    pub start: crate::fp::Fp,
    pub deadline: crate::fp::Fp,
    pub phase: WindowPhase,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Producer {
    pub kind: &'static str,
    pub key: String,
    pub owner: Option<Uid>,
}

#[derive(Default, Debug)]
pub struct Tracker {
    producers: Vec<Producer>,
    index: HashMap<Producer, u32>,
    /// Buff instance -> (producer, parent Buff).
    buffs: HashMap<BuffUid, (u32, Option<BuffUid>)>,
    bindings: HashMap<BuffUid, EffectBinding>,
    imported_attributes: HashMap<usize, Vec<Value>>,
    effect_states: HashMap<(Uid, Uid, String, String), bool>,
    condition_checks: HashMap<(Uid, Uid, String, String), ConditionChecks>,
    tick_phase: Option<u8>,
    /// None is an independent-effect boundary, Some is a running Buff graph.
    graph: Arc<Mutex<Vec<Option<BuffUid>>>>,
    /// Last skill id each unit started (enemy skills have no single skill).
    last_skill: HashMap<Uid, String>,
}

/// [STUB ConditionalAbility] Observations, never simulated state. One span per
/// selected ability/owner/target; missed checks stay visible as frame gaps.
#[derive(Debug)]
struct ConditionChecks {
    binding: EffectBinding,
    first: u32,
    last: u32,
    frames: u32,
    max_gap: u32,
    consistent: bool,
    any_active: bool,
    min: Option<i64>,
    max: Option<i64>,
    phases: [CheckSpan; 8],
}

#[derive(Clone, Copy, Debug, Default)]
struct CheckSpan { first:u32, last:u32, frames:u32, max_gap:u32 }

impl CheckSpan {
    fn observe(&mut self, frame:u32) {
        if self.frames==0 {self.first=frame;self.last=frame;self.frames=1;return;}
        if frame>self.last {self.max_gap=self.max_gap.max(frame-self.last);self.frames+=1;}
        self.last=frame;
    }
}

impl ConditionChecks {
    fn observe(&mut self, binding: &EffectBinding, frame: u32, active: bool, phase:Option<u8>) {
        if let Some(p)=phase.filter(|&p|p<8) {self.phases[p as usize].observe(frame);}
        let a=self.binding.condition.as_ref();let b=binding.condition.as_ref();
        self.consistent &= match (a,b) {
            (Some(a),Some(b)) => a.key==b.key && a.comparison==b.comparison && a.threshold_key==b.threshold_key
                && a.observed.is_some()==b.observed.is_some(),
            _ => false,
        };
        self.any_active |= active || b.is_none_or(|c|c.active);
        if let Some(n)=b.and_then(|c|c.observed).map(|v|v.raw()) {
            self.min=Some(self.min.map_or(n,|v|v.min(n)));
            self.max=Some(self.max.map_or(n,|v|v.max(n)));
        }
        if frame>self.last {self.max_gap=self.max_gap.max(frame-self.last);self.frames+=1;}
        if frame<self.last {self.consistent=false;}
        self.last=frame;
    }
}

impl Tracker {
    fn scope(&self, buff: Option<BuffUid>) -> Scope {
        let mut graph = self.graph.lock().unwrap();
        let depth = graph.len();
        graph.push(buff);
        Scope { graph: Arc::clone(&self.graph), depth }
    }

    fn running_buff(&self) -> Option<BuffUid> {
        self.graph.lock().unwrap().iter().rev().take_while(|b| b.is_some())
            .flatten().copied().find(|b| self.buffs.contains_key(b))
    }

    fn intern(&mut self, p: Producer) -> u32 {
        if let Some(&i) = self.index.get(&p) {
            return i;
        }
        let i = self.producers.len() as u32;
        self.index.insert(p.clone(), i);
        self.producers.push(p);
        i
    }

    pub fn producer_of(&self, buff: BuffUid) -> Option<&Producer> {
        self.buffs.get(&buff).map(|&(i, _)| &self.producers[i as usize])
    }

    pub fn parent_of(&self, buff: BuffUid) -> Option<BuffUid> {
        self.buffs.get(&buff).and_then(|&(_, p)| p)
    }
}

fn producer_json(p: &Producer, classes: &[String], class_of: impl Fn(Uid) -> Option<u16>) -> Value {
    let owner_class = p.owner.and_then(&class_of).and_then(|c| classes.get(c as usize)).map(String::as_str);
    json!({"kind": p.kind, "key": p.key, "owner": p.owner, "owner_class": owner_class})
}

fn row_owner(key: &str) -> String {
    // relic / outer / extra rows: "<source>:<owner>:<row key>[:...]".
    let mut parts = key.splitn(3, ':');
    match (parts.next(), parts.next()) {
        (Some(_), Some(owner)) if !owner.is_empty() => owner.to_string(),
        _ => key.to_string(),
    }
}

impl<S: Sink> Battle<S> {
    /// Observe the actual shared tick order. No tracker means no allocation,
    /// clock or gameplay change. Lifecycle events use the same phase marker.
    pub(crate) fn evidence_tick_phase(&mut self, phase:Option<u8>) {
        if let Some(t)=self.evidence.as_deref_mut(){t.tick_phase=phase;}
    }
    /// Verify the shared imported CharAttr/SquadAttr inputs without applying
    /// them again. Disabled evidence / NullSink never builds this trace.
    pub(crate) fn evidence_import_attributes(&mut self, data: &crate::data::GameData,
        snap: &crate::snapshot::Snapshot, prep: &crate::systems::relics::Prep) {
        if self.evidence.is_none() {return;}
        let proofs=imported_attributes::build(self,data,snap,prep);
        self.evidence.as_deref_mut().unwrap().imported_attributes=proofs;
    }

    pub(crate) fn evidence_scope(&self, buff: Option<BuffUid>) -> Option<Scope> {
        self.evidence.as_deref().map(|t| t.scope(buff))
    }

    /// Observe the real ability state at its ordinary predicate/transition
    /// path. A known false predicate needs no fabricated Buff or window start.
    /// Unknown inputs remain the caller's refusal; they are never `false` here.
    /// Repeated identical states of the same ability/object are coalesced.
    /// Call at every real predicate check, even when a held Buff is unchanged.
    /// End-of-battle coverage retains frame gaps and numeric extrema; skipped
    /// calls cannot establish that a condition remained false.
    pub fn evidence_effect_state(&mut self, owner: Uid, target: Uid, binding: &EffectBinding, active: bool) {
        let Some(tracker)=self.evidence.as_deref_mut() else {return;};
        let phase=tracker.tick_phase;
        let key=(owner,target,binding.item.clone(),binding.effect.clone());
        let check=tracker.condition_checks.entry(key.clone()).or_insert_with(||ConditionChecks {
            binding:binding.clone(),first:self.frame,last:self.frame,frames:1,max_gap:0,
            consistent:binding.condition.is_some(),any_active:false,min:None,max:None,phases:[CheckSpan::default();8],
        });
        check.observe(binding,self.frame,active,phase);
        if tracker.effect_states.get(&key)==Some(&active){return;}
        tracker.effect_states.insert(key,active);
        let mut effect=binding.json(owner);
        // This is the selected ability instance, deliberately not a Buff uid.
        effect["instance"]=json!(format!("ability:{owner}:{}:{}",binding.item,binding.effect));
        effect["state"]=json!({"active":active,"now_raw":self.play_time.raw()});
        self.emit_effect_evidence(owner,target,binding,effect);
    }

    /// Shared evidence-only endpoint API for effects held by a Buff with no
    /// lifetime or by an ordinary ability state. Never starts/stops an effect.
    pub fn evidence_window(&mut self, owner: Uid, target: Uid, binding: &EffectBinding, window: EffectWindow) {
        if self.evidence.is_none() { return; }
        let mut effect = binding.json(owner);
        effect["instance"] = json!(window.instance);
        effect["window"] = json!({"clause":window.clause,"start_raw":window.start.raw(),
            "deadline_raw":window.deadline.raw(),"now_raw":self.play_time.raw(),
            "phase":match window.phase {WindowPhase::Start=>"start",WindowPhase::End=>"end",WindowPhase::Cancel=>"cancel"}});
        self.emit_effect_evidence(owner,target,binding,effect);
    }

    fn emit_effect_evidence(&mut self, owner: Uid, target: Uid, binding: &EffectBinding, effect: Value) {
        let producer = Producer { kind: binding.kind, key: binding.producer.clone(), owner: Some(owner) };
        let ev = json!({"producer":producer_json(&producer,&self.classes,|u|self.unit_class(u)),"effect":effect});
        let event = crate::event::Event { frame:self.frame,kind:Kind::EffectEvidence,
            src:Some(self.world.uref(owner)),dst:Some(self.world.uref(target)),
            payload:Payload::Raw {logic:Map::new(),pre:Map::new(),post:Map::new()},
            ev:Some(ev.as_object().unwrap().clone()) };
        self.sink.emit(&event,&self.classes);
    }

    fn unit_class(&self, uid: Uid) -> Option<u16> {
        ((uid as usize) < self.world.len()).then(|| self.world.uref(uid).class)
    }

    fn derive_producer(&self, spec: SpecId, owner: Uid, source: Option<Uid>) -> Producer {
        let s = &self.buffs.specs[spec as usize];
        let unit = source.unwrap_or(owner);
        let u = unit as usize;
        let tracker = self.evidence.as_deref();
        let op_template = self.world.op.get(u).and_then(|o| o.as_ref()).map(|o| o.template as usize);
        let enemy_key = self.world.enemy.get(u).and_then(|e| e.as_ref())
            .map(|e| self.level.enemies[e.template as usize].key.clone());
        match s.source_kind {
            SourceKind::Skill => match (op_template, enemy_key) {
                (Some(t), _) => Producer {
                    kind: "skill",
                    key: self.ops[t].skill.as_ref().map(|k| k.skill_id.clone()).unwrap_or_default(),
                    owner: Some(unit),
                },
                (None, Some(k)) => Producer {
                    kind: "enemy_skill",
                    key: tracker.and_then(|t| t.last_skill.get(&unit).cloned()).map(|sk| format!("{k}|{sk}")).unwrap_or(k),
                    owner: Some(unit),
                },
                _ => Producer { kind: "skill", key: s.key.clone(), owner: source },
            },
            SourceKind::Talent => Producer {
                kind: "talent",
                key: op_template.map(|t| self.ops[t].char_id.clone()).or(enemy_key).unwrap_or_else(|| s.key.clone()),
                owner: Some(unit),
            },
            SourceKind::EnemyTalent => Producer { kind: "enemy_talent", key: enemy_key.unwrap_or_else(|| s.key.clone()), owner: Some(unit) },
            SourceKind::Relic | SourceKind::Outer | SourceKind::Extra => Producer { kind: s.source_kind.name(), key: row_owner(&s.key), owner: None },
            SourceKind::Tile | SourceKind::Rune | SourceKind::Abnormal | SourceKind::LevelGlobal => {
                Producer { kind: s.source_kind.name(), key: s.key.clone(), owner: source }
            }
        }
    }

    /// Stamp a new Buff instance (called by the shared add path only).
    pub(crate) fn evidence_stamp(&mut self, buff: BuffUid, spec: SpecId, owner: Uid, source: Option<Uid>) {
        let Some(t) = self.evidence.as_deref() else { return };
        let inherited = t.running_buff().and_then(|p| t.buffs.get(&p).map(|&(i, _)| (i, p)));
        let (idx, parent) = match inherited {
            Some((i, p)) => (i, Some(p)),
            None => {
                let p = self.derive_producer(spec, owner, source);
                (self.evidence.as_deref_mut().unwrap().intern(p), None)
            }
        };
        self.evidence.as_deref_mut().unwrap().buffs.insert(buff, (idx, parent));
        let explicit = self.buffs.specs[spec as usize].evidence.clone();
        let binding = explicit.clone().or_else(||
            parent.and_then(|p| self.evidence.as_deref()?.bindings.get(&p).cloned()));
        if let Some(binding) = binding {
            let t = self.evidence.as_deref_mut().unwrap();
            if explicit.is_some() {
                let p = Producer { kind: binding.kind, key: binding.producer.clone(), owner: Some(source.unwrap_or(owner)) };
                let idx = t.intern(p);
                t.buffs.insert(buff, (idx, parent));
            }
            t.bindings.insert(buff, binding);
        }
    }

    /// Producer of a non-Buff effect: its producer Buff, the running Buff,
    /// else none (the judge then falls back to `skill_active`).
    fn effect_producer(&self, producer_buff: Option<BuffUid>) -> Option<(&Producer, Option<BuffUid>)> {
        let t = self.evidence.as_deref()?;
        let via = producer_buff.filter(|b| t.buffs.contains_key(b)).or_else(|| t.running_buff())?;
        t.producer_of(via).map(|p| (p, Some(via)))
    }

    fn skill_active(&self, src: Option<UnitRef>) -> Option<String> {
        let u = src?.uid as usize;
        let op = self.world.op.get(u)?.as_ref()?;
        op.skill.as_ref()?.active?;
        self.ops[op.template as usize].skill.as_ref().map(|s| s.skill_id.clone())
    }

    /// The source's current final attack: damage `atk` / heal `raw` over it is
    /// the effective scale the judge compares with atk_scale / heal_scale text.
    fn src_atk(&self, src: Option<UnitRef>) -> Option<f64> {
        let u = src?.uid as usize;
        Some(self.world.attrs.get(u)?.get(crate::attributes::Attr::Atk).to_f64())
    }

    /// `ev` object of one event, or None (no tracker / nothing to add).
    pub(crate) fn evidence_fields(&mut self, kind: Kind, src: Option<UnitRef>, payload: &Payload) -> Option<Map<String, Value>> {
        self.evidence.as_ref()?;
        let classes = &self.classes;
        let class_of = |u: Uid| self.unit_class(u);
        let mut m = Map::new();
        if matches!(kind,Kind::Death|Kind::Retreat) {
            if let Some(u)=src {
                m.insert("lifecycle".into(),json!({"phase":self.evidence.as_deref().unwrap().tick_phase,
                    "alive":self.world.alive[u.uid as usize]}));
            }
        }
        match (kind, payload) {
            (Kind::BattleEnd, _) => {
                let t=self.evidence.as_deref().unwrap();
                let mut checks:Vec<_>=t.condition_checks.iter().map(|((owner,target,_,_),c)| {
                    let p=Producer {kind:c.binding.kind,key:c.binding.producer.clone(),owner:Some(*owner)};
                    let mut effect=c.binding.json(*owner);
                    effect["instance"]=json!(format!("ability:{owner}:{}:{}",c.binding.item,c.binding.effect));
                    json!({"producer":producer_json(&p,classes,class_of),"effect":effect,
                        "target":target,"first_frame":c.first,"last_frame":c.last,"frames":c.frames,
                        "max_gap":c.max_gap,"consistent":c.consistent,"any_active":c.any_active,
                        "observed_min_raw":c.min,"observed_max_raw":c.max,
                        "phases":c.phases.iter().enumerate().filter(|(_,s)|s.frames>0).map(|(p,s)|
                            json!({"phase":p,"first_frame":s.first,"last_frame":s.last,"frames":s.frames,"max_gap":s.max_gap})).collect::<Vec<_>>()})
                }).collect();
                checks.sort_by_key(|c|c.to_string());
                if !checks.is_empty(){m.insert("condition_checks".into(),json!(checks));}
            }
            (Kind::Deploy, Payload::Deploy { attrs, .. }) => {
                if let Some(op)=src.and_then(|u|self.world.op.get(u.uid as usize)).and_then(|o|o.as_ref()) {
                    if let Some(proofs)=self.evidence.as_deref().unwrap().imported_attributes.get(&(op.template as usize)) {
                        let proofs:Vec<_>=proofs.iter().map(|p| {
                            let mut p=p.clone();
                            if let Some(attr)=p["attribute"].as_str().and_then(crate::attributes::Attr::from_bb_key) {
                                p["observed_raw"]=json!(attrs.raw[attr.idx()].raw());
                            }
                            p
                        }).collect();
                        if !proofs.is_empty(){m.insert("imported_attributes".into(),json!(proofs));}
                    }
                }
            }
            (Kind::SkillStart, Payload::Skill { skill_id, .. }) => {
                if let Some(u) = src {
                    let id = skill_id.clone();
                    self.evidence.as_deref_mut().unwrap().last_skill.insert(u.uid, id);
                }
                return None;
            }
            (Kind::BuffAdd | Kind::BuffRemove | Kind::BuffStack | Kind::BuffRefresh, Payload::Buff(b)) => {
                let t = self.evidence.as_deref().unwrap();
                if let Some(p) = t.producer_of(b.buff) {
                    m.insert("producer".into(), producer_json(p, classes, class_of));
                }
                m.insert("parent".into(), json!(t.parent_of(b.buff)));
                if let Some(binding) = t.bindings.get(&b.buff) {
                    let owner = t.producer_of(b.buff).and_then(|p|p.owner).unwrap_or(self.buffs.insts[b.buff as usize].owner);
                    let mut scope = binding.json(owner);
                    scope["instance"] = json!(b.buff);
                    m.insert("effect".into(), scope);
                }
                let inst = self.buffs.insts[b.buff as usize];
                let spec = &self.buffs.specs[inst.spec as usize];
                m.insert("life".into(), spec.life.map(|l| json!(l.to_f64())).unwrap_or(Value::Null));
                if kind == Kind::BuffAdd {
                    if let (Some(g), Some(v)) = (spec.graph.as_ref(), self.rt_bb.get(&b.buff)) {
                        let bb: Map<String, Value> = g.rt_keys.iter().zip(v.iter())
                            .filter_map(|(k, x)| x.map(|x| (k.clone(), json!(x))))
                            .collect();
                        if !bb.is_empty() {
                            m.insert("bb".into(), Value::Object(bb));
                        }
                    }
                }
            }
            (Kind::DamageSettle, Payload::Damage(d)) => {
                if let Some((p, via)) = self.effect_producer(d.producer.as_ref().map(|p| p.buff)) {
                    m.insert("producer".into(), producer_json(p, classes, class_of));
                    m.insert("via_buff".into(), json!(via));
                }
                if let Some(s) = self.skill_active(src) {
                    m.insert("skill_active".into(), json!(s));
                }
                if let Some(a) = self.src_atk(src) {
                    m.insert("src_atk".into(), json!(a));
                }
            }
            (Kind::Heal | Kind::AbnormalChange | Kind::Spawn | Kind::Death, _) => {
                if let Some((p, via)) = self.effect_producer(None) {
                    m.insert("producer".into(), producer_json(p, classes, class_of));
                    m.insert("via_buff".into(), json!(via));
                }
                if kind == Kind::Heal {
                    if let Some(s) = self.skill_active(src) {
                        m.insert("skill_active".into(), json!(s));
                    }
                    if let Some(a) = self.src_atk(src) {
                        m.insert("src_atk".into(), json!(a));
                    }
                }
            }
            (Kind::AttackStart, _) => {
                if let Some(s) = self.skill_active(src) {
                    m.insert("skill_active".into(), json!(s));
                }
            }
            _ => {}
        }
        (!m.is_empty()).then_some(m)
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod scoped_tests {
    use super::*;
    use crate::{attributes::{Attr,FormulaItem},battle::BattleOpts,buff::BuffSpec,
        data::GameData,event::JsonlSink,fp::Fp,snapshot::Snapshot};
    use std::sync::OnceLock;
    fn field()->(Battle<JsonlSink<Vec<u8>>>,Uid){
        static DATA:OnceLock<GameData>=OnceLock::new();
        let data=DATA.get_or_init(||GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap());
        let mut snap=Snapshot::from_json(include_str!("../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json")).unwrap();
        snap.squad.truncate(1);snap.deploy_script.truncate(1);snap.skill_script.clear();
        snap.roguelike_input.relic_buffs.clear();snap.roguelike_input.outer_buffs.clear();
        let mut b=Battle::new_with(data,&snap,JsonlSink::new(Vec::new()),false,
            BattleOpts {evidence:true,..Default::default()}).unwrap();
        b.cost=999;b.tick();let u=b.cards[0].on_field.unwrap();(b,u)
    }
    fn events(b:&Battle<JsonlSink<Vec<u8>>>)->Vec<Value>{
        String::from_utf8(b.sink.out.clone()).unwrap().lines().map(|l|serde_json::from_str(l).unwrap()).collect()
    }
    // TEXT "攻击力+50%，条件成立时改为+70%". The binding supplies
    // operand identities; only the ordinary Buff applies the actual 70%.
    #[test]
    fn bound_talent_on_skill_host_records_its_actual_channel_and_children() {
        let (mut b, u) = field();
        let cid=b.ops[b.world.op[u as usize].as_ref().unwrap().template as usize].char_id.clone();
        let mut binding=EffectBinding::talent(&cid,0,"ConditionalAttribute");
        binding.condition=Some(EffectCondition::flag("actual_condition",true));
        binding.attributes.push(AttributeBinding {attribute:Attr::Atk,formula:FormulaItem::Multiplier,
            keys:vec!["atk".into(),"high.atk".into()],operation:AttributeOperation::Replace});
        let before=b.world.attrs[u as usize].get(Attr::Atk);
        let mut s=BuffSpec::simple("skill_owned_talent",SourceKind::Skill,None,
            vec![(Attr::Atk,FormulaItem::Multiplier,Fp::from_f32(0.7))]);
        s.evidence=Some(binding);
        let spec=b.buffs.register(s);let id=b.add_buff(spec,u,Some(u)).unwrap();
        assert!(b.world.attrs[u as usize].get(Attr::Atk)>before);
        let e=events(&b).into_iter().find(|e|e["logic"]["buff_uid"]==id&&e["kind"]=="buff_add").unwrap();
        assert_eq!(e["ev"]["producer"]["kind"],"talent");
        assert_eq!(e["ev"]["effect"]["item"],format!("{cid}#talent1"));
        assert_eq!(e["ev"]["effect"]["target"]["uid"],u);
        assert_eq!(e["logic"]["modifiers"][0]["value_raw"],Fp::from_f32(0.7).raw());
        assert!(e["post"]["attribute_state"]["atk"]["modifiers"].as_array().unwrap().iter().any(|m|m["buff_uid"]==id));
    }

    // TEXT "持续1秒". A configured duration is not a completed interval:
    // the endpoint API records both actual clock observations independently.
    #[test]
    fn complete_window_api_records_real_clock_without_changing_battle() {
        let (mut b,u)=field();
        let start=b.play_time;let deadline=start+Fp::ONE;
        let binding=EffectBinding::talent("text_owner",1,"FiniteWindow");
        b.evidence_window(u,u,&binding,EffectWindow {instance:42,clause:"duration".into(),start,deadline,phase:WindowPhase::Start});
        for _ in 0..30 {b.outcome=None;b.tick();}
        let actual=b.play_time;
        b.evidence_window(u,u,&binding,EffectWindow {instance:42,clause:"duration".into(),start,deadline,phase:WindowPhase::End});
        assert_eq!(b.play_time,actual);
        let e:Vec<_>=events(&b).into_iter().filter(|e|e["kind"]=="effect_evidence").collect();
        assert_eq!(e.len(),2);assert_eq!(e[0]["ev"]["effect"]["window"]["now_raw"],start.raw());
        assert_eq!(e[1]["ev"]["effect"]["window"]["now_raw"],actual.raw());
        assert_eq!(e[0]["ev"]["effect"]["instance"],42);
        assert_eq!(e[1]["ev"]["effect"]["window"]["phase"],"end");
    }

    // TEXT "生命低于阈值时才触发". False is an observation of the
    // actual predicate/ability, never a fake start/cancel or a dummy Buff.
    #[test]
    fn inactive_ability_scope_is_observed_without_creating_a_buff() {
        let (mut b,u)=field();
        let count=b.buffs.insts.len();let hp=b.world.hp[u as usize];
        let mut binding=EffectBinding::talent("text_owner",1,"ConditionalWindow");
        binding.condition=Some(EffectCondition::compare("actual_hp_ratio",Fp::from_f32(0.7),"lt","hp_ratio",false));
        b.evidence_effect_state(u,u,&binding,false);
        b.evidence_effect_state(u,u,&binding,false);
        b.evidence_effect_state(u,u,&binding,true);
        let e:Vec<_>=events(&b).into_iter().filter(|e|e["kind"]=="effect_evidence").collect();
        assert_eq!(e.len(),2);assert_eq!(e[0]["ev"]["effect"]["state"]["active"],false);
        assert!(e[0]["ev"]["effect"]["window"].is_null());
        assert!(e[0]["ev"]["effect"]["instance"].as_str().unwrap().starts_with("ability:"));
        assert_eq!(b.buffs.insts.len(),count);assert_eq!(b.world.hp[u as usize],hp);
    }

    // TEXT "生命低于40%时". Every real check counts; equal booleans must
    // retain different HP observations, missed frames and later activation.
    #[test]
    fn condition_coverage_retains_extrema_gaps_and_actual_activation() {
        let (mut b,u)=field();
        let mut binding=EffectBinding::talent("text_owner",1,"ConditionalWindow");
        binding.condition=Some(EffectCondition::compare("hp_ratio",Fp::from_f32(0.7),"lt","hp_ratio",false));
        b.evidence_effect_state(u,u,&binding,false);
        b.frame+=1;
        binding.condition.as_mut().unwrap().observed=Some(Fp::from_f32(0.5));
        b.evidence_effect_state(u,u,&binding,false);
        let key=(u,u,binding.item.clone(),binding.effect.clone());
        let c=&b.evidence.as_deref().unwrap().condition_checks[&key];
        assert_eq!(c.frames,2);assert_eq!(c.max_gap,1);
        assert_eq!(c.min,Some(Fp::from_f32(0.5).raw()));
        assert_eq!(c.max,Some(Fp::from_f32(0.7).raw()));
        assert!(!c.any_active);
        b.frame+=3;
        binding.condition.as_mut().unwrap().active=true;
        b.evidence_effect_state(u,u,&binding,true);
        let c=&b.evidence.as_deref().unwrap().condition_checks[&key];
        assert!(c.any_active);assert_eq!(c.max_gap,3);
    }

    // TEXT "条件未满足，单位在本帧的条件更新之前离场". The shared
    // lifecycle records actual inactivity and stage; it never adds a false
    // predicate observation on the departure frame.
    #[test]
    fn departure_phase_does_not_fabricate_a_final_condition_check() {
        let (mut b,u)=field();
        for _ in 0..120 {
            if b.world.op_state[u as usize]!=crate::systems::combat::OP_BORN {break;}
            b.outcome=None;b.tick();
        }
        let mut binding=EffectBinding::talent("text_owner",0,"LifecycleGate");
        binding.condition=Some(EffectCondition::flag("ordinary_gate",false));
        b.evidence_tick_phase(Some(6));
        b.evidence_effect_state(u,u,&binding,false);
        let first=b.frame;
        b.frame+=1;
        b.evidence_tick_phase(Some(3));
        b.node_damage(crate::systems::damage::NodePacket {src:None,at:u,dst:u,atk:Fp::from_int(100000),
            dtype:crate::data::DamageType::True,attack_type:None,calc:false,skip:false,unhurtable:true,ignore_for_sp:true});
        assert!(!b.world.alive[u as usize]);
        let death=events(&b).into_iter().find(|e|e["kind"]=="death"&&e["src"]["uid"]==u).unwrap();
        assert_eq!(death["ev"]["lifecycle"]["phase"],3);
        assert_eq!(death["ev"]["lifecycle"]["alive"],false);
        let key=(u,u,binding.item.clone(),binding.effect.clone());
        let c=&b.evidence.as_deref().unwrap().condition_checks[&key];
        assert_eq!(c.last,first);assert_eq!(c.frames,1);
        assert_eq!(c.phases[6].last,first);assert_eq!(c.phases[3].frames,0);
    }
}
