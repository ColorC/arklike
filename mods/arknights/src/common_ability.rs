//! Unit._commonAbilities EmptyAnimatedAbility, native shared subset.
//! Assets are exact native Unit references, never inferred from object names.
use crate::component::CBuff;
use crate::fp::Fp;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub const COMMON_CAST: u32 = 2048;

#[derive(Clone, Debug)]
pub enum Behaviour {
    During { first: usize, len: usize },
    ToOwner { first: usize, len: usize, event: u8, once: bool },
}

///  registers these receiver/method pairs; and
/// remove them. Ownership is separate from the per-cast coroutine record.
pub const STANDARD_EVENTS: [u8; 4] = [0x14, 0x19, 0x1a, 0x21];

#[derive(Clone, Debug, Default)]
pub struct Lifecycle {
    /// Entity's attached container is updated before the isAttached flag.
    pub registered: bool,
    pub attached: bool,
    pub subscriptions: std::collections::BTreeSet<u8>,
    ///  L38-43 reads BattleController.fixedFrameCnt.
    pub cast_frame: u32,
    /// Reentrant CastDirectly during finish/detach is an explicit Host gap.
    pub transitioning: bool,
        pub clock: Option<crate::common_clock::Clock>,
    /// Standard.OnAttached L43-44 purpose and damage/heal caches.
    pub purpose: crate::ability_purpose::State,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub buffs: Vec<CBuff>,
    pub behaviours: Vec<Behaviour>,
    pub cooldown: f32,
    pub max_scale: f32,
    pub pre_delay: f32,
    pub clip: Option<f32>,
    pub time_mode: u8,
    pub affected_by_slow_down: bool,
    pub interrupt_on_detach: bool,
    pub ignore_palsy_interrupt: bool,
    pub reset_cd_strategy: Option<i32>,
    /// Original +d1 bool read by Check ARM255d1c8.
    pub force_as_damage_or_heal: bool,
}

#[derive(Clone, Debug, Deserialize)]
struct AssetComponent { class: String, fields: Value }
#[derive(Clone, Debug, Deserialize)]
struct Clip { clip: Option<f64>, refused: Option<String> }
#[derive(Clone, Debug, Deserialize)]
struct Asset { class: String, fields: Value, components: Vec<AssetComponent>, timing: Clip }
#[derive(Deserialize)]
struct Assets { abilities: BTreeMap<String, Asset> }
fn assets() -> &'static Assets {
    static DATA: OnceLock<Assets> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut source:Assets=serde_json::from_str(crate::rule_data_str!("common_abilities.json")).expect("source common ability asset schema");
        let more:BTreeMap<String,Asset>=serde_json::from_value(crate::enemy_target_range_selector_hosts::fixed_empty_assets()).expect("fixed empty dependencies");
        source.abilities.extend(more);source
    })
}

pub fn is_common(path: &str) -> bool { assets().abilities.contains_key(path) || crate::predefined_animated::owns(path) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EventSlot { Compiled(usize), UberEffectEmitter }

/// Standard.OnEvent walks every native Behaviour. Metadata confirms
/// UberEffectEmitter -> AbstractEffectEmitter -> Standard.Behaviour; it is
/// not excluded merely because the old compiler called it presentation.
pub(crate) fn event_slots(path:&str)->Result<Vec<EventSlot>,String>{
    if crate::predefined_animated::owns(path){return crate::predefined_animated::slots(path);}
    let a=assets().abilities.get(path).ok_or("Common event original component input missing")?;
    let mut slots=Vec::new();let mut compiled=0;
    for c in &a.components {
        match c.class.as_str(){
            "EmptyAnimatedAbility"=>{}, // Ability, not Behaviour (metadata)
            "BuffDuringCastingFixed"|"BuffToOwner"=>{slots.push(EventSlot::Compiled(compiled));compiled+=1;},
            "ThreePartOneshotAnimation" if a.fields["_timeMode"]==2 && c.fields["_oneshotAnim"]==""=>{},
            "UberEffectEmitter"=>slots.push(EventSlot::UberEffectEmitter),
            other=>return Err(format!("Common native Behaviour type classification missing: {other}")),
        }
    }
    Ok(slots)
}

fn integer(f: &Value, key: &str) -> Result<i64, String> {
    f.get(key).and_then(Value::as_i64).ok_or_else(|| format!("CommonAbility missing integer {key}"))
}
fn scalar(f: &Value, key: &str) -> Result<f32, String> {
    let n = f.get(key).and_then(Value::as_f64).ok_or_else(|| format!("CommonAbility missing scalar {key}"))? as f32;
    n.is_finite().then_some(n).ok_or_else(|| format!("CommonAbility nonfinite {key}"))
}
fn require(f: &Value, key: &str, value: i64) -> Result<(), String> {
    if integer(f, key)? == value { Ok(()) } else { Err(format!("CommonAbility unsupported {key}")) }
}

/// `bb` must be the native default-mode attack blackboard (Unit.InitCommonAbilities
/// ), including the metadata prefix, not a fabricated empty board.
pub fn compile(path: &str, bb: &dyn Fn(&str) -> Option<f64>) -> Result<Plan, String> {
    if crate::predefined_animated::owns(path){
        let raw=crate::predefined_assets::entity(path.split('/').next().unwrap()).ok_or("mode ability source missing")?;
        return crate::predefined_animated::compile(&crate::predefined_assets::prefab(raw),path,bb);
    }
    if let Some(plan)=crate::enemy_target_range_selector_hosts::fixed_empty_plan(path,bb)?{return Ok(plan);}
    let a = assets().abilities.get(path).ok_or("not an authored Unit._commonAbilities tuple")?;
    if a.class != "EmptyAnimatedAbility" { return Err("CommonAbility nonempty leaf".into()); }
    if let Some(refused) = &a.timing.refused { return Err(refused.clone()); }
    let f = &a.fields;
    if f["_overrideSignalId"].as_str() != Some("") {
        return Err("CommonAbility override animation signal Host".into());
    }
    if !f["_selector"].is_null() { return Err("CommonAbility selector Host".into()); }
    if f["_metadata"]["blackboardPrefix"].as_str() != Some("") {
        return Err("CommonAbility metadata blackboard prefix Host".into());
    }
    // No-target/direct-source ordinary cast. Other target-selection branches
    // retain their explicit refusal rather than passing an empty target list.
    require(f, "_allowNoTarget", 1)?;
    require(f, "_selectTargetSource", 2)?;
    require(f, "_selectTargetTiming", 0)?;
    require(f, "_waitForAttackEvent", 0)?;
    require(f, "_interuptIfTargetDead", 0)?;
    require(f, "_ignoreIfOwnerDead", 0)?;
    require(f, "_forceAsDmgOrHealAbility", 0)?;
    require(f, "_alwaysIncludeTarget", 0)?;
    // EmptyAnimatedAbility overrides AbstractAnimatedAbility's serialized
    // flag: current81 get_ignorePalsyInterrupt always returns true.
    require(f, "_onlyPlayEndAnimWhenIsLastAbility", 0)?;
    require(f, "_interruptAbilityOnDetach", 0)?;
    if f["_activeBuffs"].as_array().is_none_or(|a| !a.is_empty()) {
        return Err("CommonAbility _activeBuffs not hosted".into());
    }
    for key in ["_endAnimKey", "_downAnimKey", "_downEndAnimKey", "_upAnimKey", "_upEndAnimKey"] {
        if f[key].as_str() != Some("") { return Err(format!("CommonAbility directional/end animation {key}")); }
    }
    // No target => face-to-target has no candidate. Other forced directions
    // have a real state effect and are not silently dropped.
    for key in ["_faceToDefault", "_faceToFront", "_faceToFirstCastTarget", "_checkFaceToFirstCastTargetDownAttack", "_forceFaceToDirection"] {
        require(f, key, 0)?;
    }
    let mode = integer(f, "_timeMode")?;
    if !(0..=3).contains(&mode) { return Err(format!("CommonAbility _timeMode {mode}")); }
    let key = f["_cooldownKey"].as_str().ok_or("CommonAbility missing cooldown key")?;
    let cooldown = if key.is_empty() { scalar(f, "_cooldown")? } else {
        bb(key).map(|n| n as f32).unwrap_or(scalar(f, "_cooldown")?)
    };
    if !cooldown.is_finite() { return Err("CommonAbility nonfinite bound cooldown".into()); }
    let mut plan = Plan {
        buffs: vec![], behaviours: vec![], cooldown,
        max_scale: scalar(f, "_maxAnimScale")?, pre_delay: scalar(f, "_preDelay")?,
        clip: a.timing.clip.map(|n| n as f32), time_mode: mode as u8,
        affected_by_slow_down: integer(f, "_affectedBySlowDown")? != 0,
        force_as_damage_or_heal: integer(f, "_forceAsDmgOrHealAbility")? != 0,
        interrupt_on_detach: false,
        ignore_palsy_interrupt: true,
        reset_cd_strategy: {
            Some(i32::try_from(integer(f, "_resetCdStrategy")?).map_err(|_| "CommonAbility invalid reset strategy")?)
        },
    };
    for c in &a.components {
        let cf = &c.fields;
        match c.class.as_str() {
            "EmptyAnimatedAbility" => {},
            cls if crate::component::is_presentation(cls) => {},
            "BuffDuringCastingFixed" | "BuffToOwner" => {
                let first = plan.buffs.len();
                let raw = cf["_buffs"].as_array().ok_or("casting behaviour missing original _buffs")?;
                for b in raw {
                    // Reuse the native asset adapter and the production BuffStore
                    // compiler; never duplicate a buff implementation here.
                    if let Some(b) = crate::component::bind_buff(&crate::prefab::buff_of(b), bb, true, true)? {
                        plan.buffs.push(b);
                    }
                }
                let len = plan.buffs.len() - first;
                if c.class == "BuffDuringCastingFixed" {
                    plan.behaviours.push(Behaviour::During { first, len });
                } else {
                    // : with extraCondition NONE, its timing/max-target
                    // fields are not read. Preserve these facts in the asset.
                    require(cf, "_extraCondition", 0)?;
                    let event = integer(cf, "_runActionOnEvent")?;
                    if !(2..=5).contains(&event) { return Err(format!("BuffToOwner event {event}")); }
                    plan.behaviours.push(Behaviour::ToOwner { first, len, event: event as u8,
                        once: integer(cf, "_onlyRunOnce")? != 0 });
                }
            }
            cls => return Err(format!("CommonAbility behaviour {cls} not hosted")),
        }
    }
    Ok(plan)
}

impl Plan {
    ///  +: arithmetic is Single until the native explicit
    /// FP conversion points. Do not substitute the older FP Timing formula.
    pub fn times(&self, attack_time: Fp, slow_down: Fp, anim_slow_down: Fp) -> Result<(Fp, Fp), String> {
        let slow = self.affected_by_slow_down && slow_down != Fp::ONE;
        let anim = anim_slow_down.as_f32() as f32;
        if !anim.is_finite() || anim <= 0.0 { return Err("CommonAbility invalid animation slowdown Host".into()); }
        let period = match self.time_mode {
            0 => attack_time,
            1 if slow => Fp::from_data((self.cooldown / anim) as f64),
            1..=3 => Fp::from_data(self.cooldown as f64),
            _ => return Err("CommonAbility unknown time mode".into()),
        };
        let mut scale = 1.0f32;
        let mut duration = period;
        if let Some(mut clip) = self.clip {
            if !clip.is_finite() || clip <= 0.0 { return Err("CommonAbility nonpositive clip conversion Host".into()); }
            if slow && self.time_mode == 1 { clip /= anim; }
            // IEEE-754 division (including zero-clip infinity/NaN) is native.
            scale = period.as_f32() as f32 / clip;
            if scale <= 0.1f32 { scale = 0.1f32; }
            if self.max_scale >= 0.0 {
                let cap = if slow { (self.max_scale / anim).min(2.5f32) } else { self.max_scale };
                if cap <= scale { scale = cap; }
            }
            duration = Fp::from_data((clip * scale) as f64);
        }
        let pre = duration.min(Fp::from_data((self.pre_delay * scale) as f64));
        Ok((duration, pre))
    }
}

/// Native FP WaitForFixedSeconds captures the current deltaPlayTime Single
/// once, then yields a frame counter; zero still yields once.
pub fn wait_frames(duration: Fp, delta_play_time: f32) -> Result<u32, String> {
    if !delta_play_time.is_finite() || delta_play_time <= 0.0 { return Err("native deltaPlayTime is unavailable".into()); }
    let ratio = duration.checked_div(Fp::from_data(delta_play_time as f64))
        .ok_or("native wait ratio outside translated FP range")?;
    let n = crate::g3f::round_fp_to_i32(ratio);
    Ok(if n < 2 { 1 } else { n as u32 })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase { Pre, Post }

#[derive(Clone, Debug)]
pub struct Cast {
    pub id: u64,
    pub owner: crate::world::Uid,
    pub ability: u16,
    pub phase: Phase,
    pub frames_left: u32,
    pub real_start: Fp,
    pub duration: Fp,
    pub held: Vec<Vec<u32>>,
    pub ran: Vec<bool>,
    pub live: bool,
    /// Adapter refusal bookkeeping; not a native casting/finish field.
    /// A missing Host must not replay already-executed callbacks next tick.
    pub failure: Option<String>,
}

/// One shared global queue, preserving insertion order across the translated
/// owners. A second queue would change coroutine callback order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeCoroutineTarget {
    Opera,
    BObjectRecycle(crate::world::Uid),
    CastingLeaf{owner:crate::world::Uid,key:usize,cast_id:u64},
    OperatorSkill(crate::world::Uid),
    OperatorAttackCast(crate::world::Uid),
    SkillCastHold(crate::world::Uid),
    AppearSkill(crate::world::Uid),
    Enemy(crate::world::Uid),
    Common { owner: crate::world::Uid, ability: u16 },
    ActiveBuff { owner: crate::world::Uid, skill: usize },
    /// EasyToStartAbility._OnWaitForPreDelay d__16: the normal attack's
    /// pre-delay wait of an operator / enemy cast; the strike resumes in
    /// the shared FIFO phase, after every unit's tick (P3 D14).
    OperatorStrike(crate::world::Uid),
    EnemyStrike(crate::world::Uid),
}

/// Native Buff event names whose event index cannot be an Ability callback.
/// Unknown nonempty events stay unproven even if an older compiler skipped
/// them as presentation-only lists. This guard is intentionally conservative.
const NON_ABILITY_EVENTS: &[&str] = &[
    "ON_GAME_OVER",
    "ON_BUFF_START", "ON_BUFF_FINISH", "ON_BUFF_TRIGGER", "ON_BUFF_ENABLE", "ON_BUFF_DISABLE", "ON_BUFF_LATE_ENABLE",
    "ON_OWNER_KILLED_BY_MAIN_TARGET", "ON_OUTPUT_MODIFIER", "ON_OWNER_KILLED", "ON_OWNER_DYING", "ON_TARGET_KILLED", "ON_AFTER_OUTPUT_DAMAGE", "ON_OWNER_BLOCKEE_CHANGED",
    "ON_CALCULATE_DAMAGE", "ON_BEFORE_ATTACK", "ON_BEFORE_APPLYING_MODIFIER", "ON_APPLYING_MODIFIER", "ON_APPLIED_MODIFIER",
    "ON_BEFORE_DISAPPEAR", "ON_BEFORE_APPEAR", "ON_OWNER_FINISH", "ON_OWNER_BORN", "ON_OWNER_REACH_EXIT", "ON_OWNER_ROOT_TILE_CHANGED",
    "ON_MOTION_MODE_CHANGED", "ON_BEFORE_TRY_SET_HP_ZERO", "ON_POST_TRY_SET_HP_ZERO", "ON_ABNORMAL_FLAG_DIRTY",
    "ON_TAKE_DAMAGE", "ON_OUTPUT_DAMAGE", "ON_BEFORE_TARGET_APPLY_MODIFIER",
];

/// Proof from the complete original template, not from the compiled graph's
/// absence of an event. Missing body / unknown nonempty event => false.
pub fn original_has_no_ability_events(body: &Value) -> bool {
    let Some(events) = body.get("eventToActions").and_then(Value::as_object) else { return false; };
    events.iter().all(|(event, list)| {
        if list.is_null() { return true; }
        let Some(actions) = list.as_array() else { return false; };
        actions.is_empty() || NON_ABILITY_EVENTS.contains(&event.as_str())
    })
}

pub fn template_has_no_ability_events(key: &str) -> bool {
    crate::prefab::template_info(key).and_then(|t| t.body.as_ref())
        .is_some_and(original_has_no_ability_events)
}
