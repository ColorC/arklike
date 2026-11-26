//! Unified zero-cost generic event bus, JSONL serializer, and SHA-256 digest sink.
//!
//! Systems emit typed [`Event`] values into a generic [`Sink`] (`NullSink`
//! compiles event construction away completely for headless benchmarks;
//! `JsonlSink` writes canonical JSONL and maintains a streaming SHA-256 hash).

use crate::attributes::{Attr, AttrSet, FormulaItem, ALL_ATTRS};
use crate::buff::{
    ABN_ALLY_TARGET_FREE, ABN_BLOCK_FREE, ABN_CAMOUFLAGE, ABN_COLD, ABN_DISABLE_COMBAT,
    ABN_DISARMED, ABN_FEARED, ABN_FORCE_DISARMED, ABN_FROZEN, ABN_HIDDEN, ABN_INVINCIBLE,
    ABN_INVISIBLE, ABN_LEVITATE, ABN_SILENCED, ABN_SP_MODIFY_STOPPED, ABN_SP_RECOVER_STOPPED,
    ABN_STUNNED, ABN_TARGET_FREE, ABN_UNBALANCE_IMMUNE, ABN_UNMOVABLE,
};
use crate::fp::Fp;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::io::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Ally,
    Enemy,
    Neutral,
}

impl Side {
    pub fn mask(self) -> i64 {
        match self {
            Side::Ally => 1,
            Side::Enemy => 2,
            Side::Neutral => 4,
        }
    }

    /// Resolve a relative side mask (`1 = same, 2 = opposite, 3 = both, _ = all`).
    pub fn target_mask(self, relative: i64) -> i64 {
        Self::convert_target_mask(self.mask(), relative)
    }

    pub fn convert_target_mask(source: i64, relative: i64) -> i64 {
        if source == 0 {
            return relative;
        }
        let same = source;
        let opposite = match source {
            1 => 2,
            2 => 5,
            4 => 2,
            _ => 0,
        };
        match relative {
            1 => same,
            2 => opposite,
            3 => same | opposite,
            _ => 7,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Side::Ally => "ally",
            Side::Enemy => "enemy",
            Side::Neutral => "neutral",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnitRef {
    pub uid: u32,
    pub class: u16,
    pub side: Side,
}

/// Event emission granularity (`Core` for headless runs, `Render` for smooth motion telemetry).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EventLevel {
    #[default]
    Core,
    Render,
}

impl EventLevel {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "core" => Some(EventLevel::Core),
            "render" => Some(EventLevel::Render),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            EventLevel::Core => "core",
            EventLevel::Render => "render",
        }
    }
}

/// Terminal outcome of a battle simulation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Win,
    Lose,
    Timeout,
}

impl Outcome {
    pub fn name(self) -> &'static str {
        match self {
            Outcome::Win => "win",
            Outcome::Lose => "lose",
            Outcome::Timeout => "timeout",
        }
    }
}

/// Rule-pack refusal code contract carried in [`Payload::Refuse`] and [`Payload::End`].
pub trait RefusalCode: Clone + Debug {
    fn code_name(&self) -> String {
        format!("{self:?}")
    }
    fn code_token(&self) -> &'static str {
        ""
    }
}

/// Default core refusal code for standalone simulations.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CoreRefusal(pub String);

impl RefusalCode for CoreRefusal {
    fn code_name(&self) -> String {
        self.0.clone()
    }
}

/// Render hints attached to an attack start event.
#[derive(Clone, Debug, Default)]
pub struct AttackHint {
    pub anim_on_attack: Option<f64>,
    pub anim_duration: Option<f64>,
    pub projectile: Option<&'static str>,
    pub projectile_speed: Option<f64>,
}

fn r6(x: f64) -> Value {
    json!((x * 1_000_000.0).round() / 1_000_000.0)
}

impl AttackHint {
    pub fn write(&self, logic: &mut Map<String, Value>, frame: u32) {
        logic.insert("hit_frame".into(), json!(frame));
        if let Some(t) = self.anim_on_attack {
            logic.insert("anim_on_attack".into(), r6(t));
        }
        if let Some(t) = self.anim_duration {
            logic.insert("anim_duration".into(), r6(t));
        }
        if let Some(p) = self.projectile {
            logic.insert("projectile_key".into(), json!(p));
        }
        if let Some(s) = self.projectile_speed {
            logic.insert("projectile_speed".into(), r6(s));
        }
    }
}

/// Human-readable status flag names for abnormal-change events.
pub fn abnormal_names(bits: u32) -> Vec<&'static str> {
    let mut v = Vec::new();
    if bits & ABN_STUNNED != 0 {
        v.push("stun");
    }
    if bits & ABN_FROZEN != 0 {
        v.push("frozen");
    }
    for (b, n) in [
        (ABN_UNBALANCE_IMMUNE, "unbalance_immune"),
        (ABN_INVINCIBLE, "invincible"),
        (ABN_HIDDEN, "hidden"),
        (ABN_UNMOVABLE, "unmovable"),
        (ABN_BLOCK_FREE, "block_free"),
        (ABN_FEARED, "fear"),
        (ABN_CAMOUFLAGE, "camouflage"),
        (ABN_DISARMED, "disarmed"),
        (ABN_TARGET_FREE, "target_free"),
        (ABN_INVISIBLE, "invisible"),
        (ABN_ALLY_TARGET_FREE, "ally_target_free"),
        (ABN_FORCE_DISARMED, "force_disarmed"),
        (ABN_DISABLE_COMBAT, "disable_combat"),
        (ABN_SP_RECOVER_STOPPED, "sp_recover_stopped"),
        (ABN_SP_MODIFY_STOPPED, "sp_modify_stopped"),
        (ABN_COLD, "cold"),
        (ABN_SILENCED, "silence"),
        (ABN_LEVITATE, "levitate"),
    ] {
        if bits & b != 0 {
            v.push(n);
        }
    }
    v
}

/// Canonical unit state machine labels emitted in state-change events.
pub fn unit_state_name(s: u8) -> &'static str {
    match s {
        1 => "MOVE",
        2 => "ATTACK",
        3 => "COMBAT",
        4 => "STUN",
        5 => "DEAD",
        6 => "BORN",
        7 => "REACH_EXIT",
        8 => "REBORN",
        9 => "UNBALANCE",
        10 => "FALL_DOWN",
        11 => "DISAPPEAR",
        12 => "BLINK",
        13 => "FREEZE",
        14 => "LEVITATE",
        15 => "DIALOG",
        16 => "PALSY",
        _ => "DEFAULT",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    ExtraBattleInfo,
    Spawn,
    Deploy,
    BlockChange,
    TargetSelect,
    AttackStart,
    DamageSettle,
    Death,
    Escape,
    LifePointChange,
    Refuse,
    BattleEnd,
    BuffAdd,
    BuffRemove,
    BuffStack,
    BuffRefresh,
    SkillStart,
    SkillEnd,
    Dodge,
    RelicApply,
    CostChange,
    SpChange,
    EpDamage,
    EpBurst,
    Move,
    AbnormalChange,
    Heal,
    Retreat,
    ModeChange,
    FakeDeath,
    Reborn,
    ProjectileEmit,
    ProjectileReach,
    StateChange,
    EnemyInfo,
    BuffTrigger,
    MassChange,
    EffectTrigger,
    EffectEvidence,
    DeviceCounter,
    DeviceRelease,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::ExtraBattleInfo => "extra_battle_info",
            Kind::Spawn => "spawn",
            Kind::Deploy => "deploy",
            Kind::BlockChange => "block_change",
            Kind::TargetSelect => "target_select",
            Kind::AttackStart => "attack_start",
            Kind::DamageSettle => "damage_settle",
            Kind::Death => "death",
            Kind::Escape => "escape",
            Kind::LifePointChange => "life_point_change",
            Kind::Refuse => "refuse",
            Kind::BattleEnd => "battle_end",
            Kind::BuffAdd => "buff_add",
            Kind::BuffRemove => "buff_remove",
            Kind::BuffStack => "buff_stack",
            Kind::BuffRefresh => "buff_refresh",
            Kind::SkillStart => "skill_start",
            Kind::SkillEnd => "skill_end",
            Kind::Dodge => "dodge",
            Kind::RelicApply => "relic_apply",
            Kind::CostChange => "cost_change",
            Kind::SpChange => "sp_change",
            Kind::EpDamage => "ep_damage",
            Kind::EpBurst => "ep_burst",
            Kind::Move => "move",
            Kind::AbnormalChange => "abnormal_change",
            Kind::Heal => "heal",
            Kind::Retreat => "retreat",
            Kind::ModeChange => "mode_change",
            Kind::FakeDeath => "fake_death",
            Kind::Reborn => "reborn",
            Kind::ProjectileEmit => "projectile_emit",
            Kind::ProjectileReach => "projectile_reach",
            Kind::StateChange => "state_change",
            Kind::EnemyInfo => "enemy_info",
            Kind::BuffTrigger => "buff_trigger",
            Kind::MassChange => "mass_change",
            Kind::EffectTrigger => "effect_trigger",
            Kind::EffectEvidence => "effect_evidence",
            Kind::DeviceCounter => "device_counter",
            Kind::DeviceRelease => "device_release",
        }
    }
}

#[derive(Clone, Debug)]
pub struct DamageStages {
    pub attack_type: Option<i32>,
    pub producer: Option<DamageProducer>,
    pub damage_type: &'static str,
    pub atk: Fp,
    pub def: Fp,
    pub res: Fp,
    pub penetrate_ratio: Fp,
    pub penetrate_fixed: Fp,
    pub formula: Fp,
    pub after_scale: Fp,
    pub shield_absorbed: Fp,
    pub hp_damage: Fp,
    pub hp_pre: Fp,
    pub hp_post: Fp,
}

#[derive(Clone, Debug)]
pub struct DamageProducer {
    pub buff: u32,
    pub effect: String,
    pub source_kind: &'static str,
    pub owner: u32,
    pub source: Option<u32>,
    pub trigger: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct BuffEvent {
    pub buff: u32,
    pub key: String,
    pub source_kind: &'static str,
    pub override_type: &'static str,
    pub stack_pre: i32,
    pub stack_post: i32,
    pub remaining: Option<Fp>,
    pub enabled: bool,
    pub reason: &'static str,
    pub abnormal: u32,
    pub attrs: Vec<(Attr, Fp, Fp)>,
    pub modifiers: Vec<(Attr, FormulaItem, Fp)>,
    pub attribute_state: Vec<BuffAttributeState>,
}

#[derive(Clone, Debug)]
pub struct BuffAttributeState {
    pub attr: Attr,
    pub raw: Fp,
    pub value: Fp,
    pub bounds: (Fp, Fp),
    pub modifiers: Vec<(u32, FormulaItem, Fp)>,
}

#[derive(Clone, Debug)]
pub enum Payload<R: RefusalCode = CoreRefusal> {
    Spawn {
        route: usize,
        x: Fp,
        y: Fp,
        hp: Fp,
        action: (usize, usize, usize),
        attrs: AttrSet,
        summoner: Option<u32>,
    },
    Deploy {
        row: i32,
        col: i32,
        dir: &'static str,
        cost_pre: i64,
        cost_post: i64,
        hp: Fp,
        attrs: AttrSet,
    },
    Block {
        blocked: bool,
        used_pre: i64,
        used_post: i64,
        capacity: i64,
    },
    Target {
        selector: &'static str,
        candidates: u32,
        key: Fp,
        blocked_by_self: bool,
    },
    Attack {
        interval: Fp,
        sp_pre: Fp,
        sp_post: Fp,
        skill: bool,
        scale: Fp,
        times: u32,
        targets: u32,
        hint: Option<Box<AttackHint>>,
    },
    Buff(Box<BuffEvent>),
    Skill {
        skill_id: String,
        family: &'static str,
        trigger: &'static str,
        sp_pre: Fp,
        sp_post: Fp,
        charges: u32,
        duration: Fp,
        anim: Option<String>,
        cast_ticks: u32,
    },
    SkillEnd {
        skill_id: String,
        reason: &'static str,
    },
    Damage(DamageStages),
    Death {
        reason: &'static str,
    },
    Dodge {
        prob: Fp,
        rule: &'static str,
    },
    Escape {
        remaining_hp: Fp,
    },
    State {
        from: u8,
        to: u8,
    },
    Life {
        pre: i64,
        post: i64,
        delta: i64,
    },
    Refuse {
        mech: R,
        detail: String,
    },
    End {
        result: &'static str,
        life: i64,
        killed: u32,
        escaped: u32,
        spawned: u32,
        refused: Vec<(R, String)>,
    },
    Raw {
        logic: Map<String, Value>,
        pre: Map<String, Value>,
        post: Map<String, Value>,
    },
}

#[derive(Clone, Debug)]
pub struct Event<R: RefusalCode = CoreRefusal> {
    pub frame: u32,
    pub kind: Kind,
    pub src: Option<UnitRef>,
    pub dst: Option<UnitRef>,
    pub payload: Payload<R>,
    pub ev: Option<Map<String, Value>>,
}

/// Zero-cost event consumer interface.
pub trait Sink<R: RefusalCode = CoreRefusal> {
    const ENABLED: bool;
    fn emit(&mut self, ev: &Event<R>, classes: &[String]);
}

/// No-op sink for headless simulation benchmarks.
pub struct NullSink;

impl<R: RefusalCode> Sink<R> for NullSink {
    const ENABLED: bool = false;
    fn emit(&mut self, _: &Event<R>, _: &[String]) {}
}

fn f(v: Fp) -> Value {
    let x = v.to_f64();
    json!((x * 1_000_000.0).round() / 1_000_000.0)
}

fn unit(u: &Option<UnitRef>, classes: &[String]) -> Value {
    match u {
        None => Value::Null,
        Some(u) => json!({
            "uid": u.uid,
            "class": classes.get(u.class as usize).map(String::as_str).unwrap_or("?"),
            "side": u.side.name()
        }),
    }
}

pub fn attrs_json(a: &AttrSet) -> Value {
    let mut m = Map::new();
    for x in ALL_ATTRS {
        if matches!(x, Attr::Cost | Attr::SpRecoverRatio | Attr::SlowDown)
            && a.get(x) == a.raw[x.idx()]
        {
            continue;
        }
        if x == Attr::BaseForceLevel && a.get(x) == Fp::ZERO {
            continue;
        }
        if x == Attr::OneMinusStatusResistance && a.get(x) == Fp::ONE {
            continue;
        }
        if matches!(
            x,
            Attr::DefPenetrate | Attr::HpRecoveryPerSec | Attr::HpRecoveryPerSecByMaxHpRatio
        ) && a.get(x) == Fp::ZERO
        {
            continue;
        }
        m.insert(x.bb_key().into(), f(a.get(x)));
    }
    Value::Object(m)
}

fn wire_index(index: usize) -> u64 {
    if index == usize::MAX {
        u64::MAX
    } else {
        index as u64
    }
}

/// Serialize one [`Event`] into canonical JSON.
pub fn to_json<R: RefusalCode>(ev: &Event<R>, classes: &[String]) -> Value {
    let mut logic = Map::new();
    let mut pre = Map::new();
    let mut post = Map::new();
    match &ev.payload {
        Payload::Spawn {
            route,
            x,
            y,
            hp,
            action,
            attrs,
            summoner,
        } => {
            post.insert("attrs".into(), attrs_json(attrs));
            if let Some(s) = summoner {
                logic.insert("summoner".into(), json!(s));
            }
            logic.insert("route".into(), json!(wire_index(*route)));
            logic.insert(
                "action".into(),
                json!([
                    wire_index(action.0),
                    wire_index(action.1),
                    wire_index(action.2)
                ]),
            );
            post.insert("x".into(), f(*x));
            post.insert("y".into(), f(*y));
            post.insert("hp".into(), f(*hp));
        }
        Payload::Deploy {
            row,
            col,
            dir,
            cost_pre,
            cost_post,
            hp,
            attrs,
        } => {
            post.insert("attrs".into(), attrs_json(attrs));
            logic.insert("tile".into(), json!({"row": row, "col": col}));
            logic.insert("direction".into(), json!(dir));
            pre.insert("cost".into(), json!(cost_pre));
            post.insert("cost".into(), json!(cost_post));
            post.insert("hp".into(), f(*hp));
        }
        Payload::Block {
            blocked,
            used_pre,
            used_post,
            capacity,
        } => {
            logic.insert("blocked".into(), json!(blocked));
            logic.insert("capacity".into(), json!(capacity));
            pre.insert("block_used".into(), json!(used_pre));
            post.insert("block_used".into(), json!(used_post));
        }
        Payload::Target {
            selector,
            candidates,
            key,
            blocked_by_self,
        } => {
            logic.insert("selector".into(), json!(selector));
            logic.insert("candidates".into(), json!(candidates));
            logic.insert("blocked_by_self".into(), json!(blocked_by_self));
            logic.insert("remaining_distance".into(), f(*key));
        }
        Payload::Attack {
            interval,
            sp_pre,
            sp_post,
            skill,
            scale,
            times,
            targets,
            hint,
        } => {
            logic.insert("interval".into(), f(*interval));
            if let Some(h) = hint {
                h.write(&mut logic, ev.frame);
            }
            if *skill || *scale != Fp::ONE || *times != 1 || *targets != 1 {
                logic.insert("skill_attack".into(), json!(skill));
                logic.insert("atk_scale".into(), f(*scale));
                logic.insert("times".into(), json!(times));
                logic.insert("targets".into(), json!(targets));
            }
            pre.insert("sp".into(), f(*sp_pre));
            post.insert("sp".into(), f(*sp_post));
        }
        Payload::Buff(b) => {
            logic.insert("buff_uid".into(), json!(b.buff));
            logic.insert("buff_key".into(), json!(b.key));
            logic.insert("source_kind".into(), json!(b.source_kind));
            logic.insert("override_type".into(), json!(b.override_type));
            logic.insert("reason".into(), json!(b.reason));
            logic.insert("enabled".into(), json!(b.enabled));
            logic.insert(
                "modifiers".into(),
                Value::Array(
                    b.modifiers
                        .iter()
                        .map(|(a, item, value)| {
                            json!({"attribute": a.bb_key(), "formula": item.name(), "value_raw": value.raw()})
                        })
                        .collect(),
                ),
            );
            if b.abnormal != 0 {
                logic.insert("abnormal".into(), json!(b.abnormal));
            }
            logic.insert("remaining".into(), b.remaining.map(f).unwrap_or(Value::Null));
            pre.insert("stack".into(), json!(b.stack_pre));
            post.insert("stack".into(), json!(b.stack_post));
            for (a, x, y) in &b.attrs {
                pre.insert(a.bb_key().into(), f(*x));
                post.insert(a.bb_key().into(), f(*y));
            }
            let mut state = Map::new();
            for a in &b.attribute_state {
                state.insert(
                    a.attr.bb_key().into(),
                    json!({
                        "raw": a.raw.raw(),
                        "value_raw": a.value.raw(),
                        "min_raw": a.bounds.0.raw(),
                        "max_raw": a.bounds.1.raw(),
                        "modifiers": a.modifiers.iter().map(|(uid, item, value)| {
                            json!({"buff_uid": uid, "formula": item.name(), "value_raw": value.raw()})
                        }).collect::<Vec<_>>()
                    }),
                );
            }
            post.insert("attribute_state".into(), Value::Object(state));
        }
        Payload::Skill {
            skill_id,
            family,
            trigger,
            sp_pre,
            sp_post,
            charges,
            duration,
            anim,
            cast_ticks,
        } => {
            logic.insert("skill_id".into(), json!(skill_id));
            logic.insert("cast_ticks".into(), json!(cast_ticks));
            if let Some(a) = anim {
                logic.insert("anim".into(), json!(a));
            }
            logic.insert("family".into(), json!(family));
            logic.insert("trigger".into(), json!(trigger));
            logic.insert("duration".into(), f(*duration));
            pre.insert("sp".into(), f(*sp_pre));
            post.insert("sp".into(), f(*sp_post));
            post.insert("charges".into(), json!(charges));
        }
        Payload::SkillEnd { skill_id, reason } => {
            logic.insert("skill_id".into(), json!(skill_id));
            logic.insert("reason".into(), json!(reason));
        }
        Payload::Damage(d) => {
            logic.insert("attack_type".into(), json!(d.attack_type));
            if let Some(p) = &d.producer {
                logic.insert("effect".into(), json!(p.effect));
                logic.insert("source_kind".into(), json!(p.source_kind));
                logic.insert("producer_buff_uid".into(), json!(p.buff));
                logic.insert("producer_owner_uid".into(), json!(p.owner));
                logic.insert("producer_source_uid".into(), json!(p.source));
                if let Some(id) = p.trigger {
                    logic.insert("trigger_id".into(), json!(id));
                }
            }
            logic.insert("damage_type".into(), json!(d.damage_type));
            logic.insert("atk".into(), f(d.atk));
            logic.insert("def".into(), f(d.def));
            logic.insert("magic_resistance".into(), f(d.res));
            logic.insert("penetrate_ratio".into(), f(d.penetrate_ratio));
            logic.insert("penetrate_fixed".into(), f(d.penetrate_fixed));
            logic.insert(
                "stages".into(),
                json!({
                    "formula": f(d.formula),
                    "after_fragile_protect": f(d.after_scale),
                    "shield_absorbed": f(d.shield_absorbed),
                    "hp_damage": f(d.hp_damage),
                    "hp_damage_raw": d.hp_damage.raw(),
                }),
            );
            pre.insert("hp".into(), f(d.hp_pre));
            post.insert("hp".into(), f(d.hp_post));
            post.insert("hp_raw".into(), json!(d.hp_post.raw()));
        }
        Payload::Death { reason } => {
            logic.insert("reason".into(), json!(reason));
        }
        Payload::Dodge { prob, rule } => {
            logic.insert("prob".into(), f(*prob));
            logic.insert("rule".into(), json!(rule));
        }
        Payload::Escape { remaining_hp } => {
            pre.insert("hp".into(), f(*remaining_hp));
        }
        Payload::State { from, to } => {
            pre.insert("state".into(), json!(unit_state_name(*from)));
            post.insert("state".into(), json!(unit_state_name(*to)));
            logic.insert("from".into(), json!(from));
            logic.insert("to".into(), json!(to));
        }
        Payload::Life {
            pre: p,
            post: q,
            delta,
        } => {
            logic.insert("delta".into(), json!(delta));
            pre.insert("life_point".into(), json!(p));
            post.insert("life_point".into(), json!(q));
        }
        Payload::Refuse { mech, detail } => {
            logic.insert("mechanism".into(), json!(mech.code_name()));
            logic.insert("token".into(), json!(mech.code_token()));
            logic.insert("detail".into(), json!(detail));
        }
        Payload::End {
            result,
            life,
            killed,
            escaped,
            spawned,
            refused,
        } => {
            logic.insert("result".into(), json!(result));
            logic.insert(
                "refused".into(),
                Value::Array(
                    refused
                        .iter()
                        .map(|(m, d)| json!({"mechanism": m.code_name(), "detail": d}))
                        .collect(),
                ),
            );
            post.insert("life_point".into(), json!(life));
            post.insert("killed".into(), json!(killed));
            post.insert("escaped".into(), json!(escaped));
            post.insert("spawned".into(), json!(spawned));
        }
        Payload::Raw { .. } => {}
    }
    if let Payload::Raw {
        logic: l,
        pre: p,
        post: q,
    } = &ev.payload
    {
        logic = l.clone();
        pre = p.clone();
        post = q.clone();
    }
    let mut line = json!({
        "frame": ev.frame,
        "kind": ev.kind.name(),
        "src": unit(&ev.src, classes),
        "dst": unit(&ev.dst, classes),
        "logic": Value::Object(logic),
        "pre": Value::Object(pre),
        "post": Value::Object(post),
    });
    if let Some(e) = &ev.ev {
        line["ev"] = Value::Object(e.clone());
    }
    line
}

/// Writes canonical JSONL events and hashes the exact bytes emitted.
pub struct JsonlSink<W: Write> {
    pub out: W,
    pub hasher: Sha256,
    pub lines: u64,
    pub per_kind: BTreeMap<&'static str, u64>,
}

impl<W: Write> JsonlSink<W> {
    pub fn new(out: W) -> Self {
        Self {
            out,
            hasher: Sha256::new(),
            lines: 0,
            per_kind: BTreeMap::new(),
        }
    }

    pub fn digest_hex(&self) -> String {
        let d = self.hasher.clone().finalize();
        d.iter().map(|b| format!("{b:02x}")).collect()
    }
}

impl<W: Write, R: RefusalCode> Sink<R> for JsonlSink<W> {
    const ENABLED: bool = true;
    fn emit(&mut self, ev: &Event<R>, classes: &[String]) {
        let mut line = serde_json::to_vec(&to_json(ev, classes)).expect("event json");
        line.push(b'\n');
        self.hasher.update(&line);
        self.out.write_all(&line).expect("event log write");
        self.lines += 1;
        *self.per_kind.entry(ev.kind.name()).or_default() += 1;
    }
}
