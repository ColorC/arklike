//! C12-E: the enemy state machine (Enemy.States, rule-spec).
//!
//! State values are the ids `Enemy.States.ConstructStateMachine`
//! passes to `HierachyStateMachine.RegisterState` (read off the call
//! arguments, not the enum declaration order): BORN 6, MOVE 1 (the default
//! entry, flag 1), ATTACK 2, STUN 4, COMBAT 3, DEAD 5, REBORN 8, REACH_EXIT 7,
//! UNBALANCE 9, FALL_DOWN 10, DISAPPEAR 11, BLINK 12, FREEZE 13, LEVITATE 14,
//! DIALOG 15, PALSY 16. `Enemy.get_isInAttackState` (== 2) and
//! `get_isInCombatState` (== 3) agree; MoveState.OnTick /
//! AttackState.OnTick switch to 14 / 4 / 13 / 16 on levitate / stun / frozen
//! / palsy, AttackState.OnTick to 1 when its cast ends, MoveState.OnTick to 3
//! with a blocker and to 2 when `_SearchAttackTarget` succeeds, and
//! Enemy.OnTick to 7 on reaching the exit.
//!
//! The per-mode attack slots (UnitMode `_attack` / `_combat` /
//! `_attackTrigger`) come from `data/enemy_attack_cast.json`
//! (`tools/extract_enemy_attack_cast.py` over the rule-spec bindings).

use crate::fp::Fp;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub const MOVE: u8 = 1;
pub const ATTACK: u8 = 2;
pub const COMBAT: u8 = 3;
pub const STUN: u8 = 4;
pub const DEAD: u8 = 5;
pub const BORN: u8 = 6;
pub const REACH_EXIT: u8 = 7;
pub const FALL_DOWN: u8 = 10;
pub const DISAPPEAR: u8 = 11;
/// T07b A-7004: `Enemy.States.ConstructStateMachine` registers
/// FreezeState at 0xd; MoveState / AttackState switch to it
/// while `Entity.get_isFrozen` holds.
pub const FREEZE: u8 = 13;

/// Name of a state id (re-exported from [`td_core::event::unit_state_name`]).
pub use td_core::event::unit_state_name as state_name;

/// g1_vertical.rs advance_enemy_melee_callback).
pub const IS_ZERO_RAW: i64 = 42_950;

#[inline]
pub fn is_zero(v: Fp) -> bool {
    v.raw().abs() < IS_ZERO_RAW
}

/// Native currentStateId=-1, kept outside the positive declared state ids.
pub const STOPPED: u8 = u8::MAX;

/// Enemy.Blackboard.OnReset. Unread Vector2 static remains unknown;
/// Blink consumers require their own source Host rather than receiving zero.
#[derive(Clone, Copy, Debug, Default)]
pub struct NativeEnemyBlackboard {
    pub is_struggling: bool,
    pub unbalance_protect_due: Fp,
    pub blink_distance: f32,
    pub blink_hide_time: f32,
    pub blink_use_anim_time: bool,
    pub blink_pos: Option<(u32, u32)>,
    pub blink_pos_directly: bool,
    pub blink_row: f32,
    pub blink_col: f32,
}
impl NativeEnemyBlackboard {
    pub(crate) fn on_reset(&mut self) {
        self.is_struggling = false;
        self.unbalance_protect_due = Fp::ZERO;
        self.blink_distance = 0.0;
        self.blink_hide_time = 0.0;
        self.blink_use_anim_time = false;
        self.blink_pos = None;
        // Native does not write directly/row/col.
    }
}

/// Runtime state of one enemy's state machine.
#[derive(Clone, Copy, Debug)]
pub struct EnemySm {
    pub cached_duration: Fp,
    pub reset_cd_strategy: Option<u8>,
    pub state: u8,
    pub native_blackboard: NativeEnemyBlackboard,
    pub(crate) tick_observed: bool,
    /// Remaining cast time of the running attack-slot ability (ATTACK).
    pub cast_left: Fp,
    /// The cast started this frame: the ability loop skips it
    /// (Entity.OnTick -> Ability.IsOnFirstCastFrame ).
    pub first_frame: bool,
    /// C13: which slot is casting (0 none, ATTACK, COMBAT).
    pub casting: u8,
    pub cast_mode: u8,
    /// Identity in the original-order native coroutine pending queue (0 none).
    pub native_coroutine_id: Option<u64>,
    /// C13: the slot `first_frame` refers to (the ability loop skips only
    /// the ability on its first cast frame).
    pub first_slot: u8,
    /// C13: Enemy+0x508 -- `CombatWrapper.CombatFinishCallback`
    /// writes fixedPlayTime + ability.escapeTime at every COMBAT cast end;
    /// COMBAT returns to MOVE without a target only once fixedPlayTime >= it.
    pub escape_end: Fp,
    /// C13: the `_combat` ability's own cooldown (each Ability has its
    /// m_cooldownTimer, ticked by `Ability.OnTick` in the
    /// Entity.OnTick ability loop); `_attack` keeps `World::attack`.
    pub combat_cd: Fp,
    /// C17 (`2`): the remaining pre-delay of the running
    /// cast and its strike still to come.
    pub hit_left: Fp,
    /// A found-zero clip still yields the native PRE and POST coroutines.
    /// This phase is separate from m_attackTime, which remains exactly 0.
    pub zero_clip_wait: ZeroClipWait,
    pub(crate) pending: Option<EnemyHit>,
    /// P3 D14: the ordinary cast's pre-delay coroutine and its due strike.
    pub strike_co: Option<u64>,
    pub strike_due: bool,
    /// C22 (`1`): the enemy skill ability (component index)
    /// the casting slot runs instead of its own ability (AttackWrapper /
    /// CombatWrapper.AssignAbility), and whether its spell (events 4 / 5 at
    /// `skill_hit_left`) is still to come.
    pub skill: Option<u16>,
    pub skill_hit: bool,
    pub skill_hit_left: Fp,
    /// attack/combat groups own their child timers independently of
    /// the wrapper timer. Each mode attaches a new set of child abilities.
    pub groups: [GroupRuntime; 2],
    /// A6 g5b: RangedHeal m_castTargets chosen by UpdateTargets at
    /// CastToTarget (5fbe40), handed by the cast caller to `sm_cast`, which
    /// moves them into the pending `EnemyHit`.
    pub(crate) heal_cast_targets: crate::enemy_ranged_heal_slot::CastTargets,
}

/// Native zero-duration coroutine continuations (/6dc/6e8):
/// both fixed-second wait 0 and event wait timeout 0 yield once before
/// resuming. These are scheduler phases, never replacement clip lengths.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ZeroClipWait {
    #[default]
    None,
    Pre,
    Post,
}

/// Storage limit only: larger source groups explicitly refuse compilation.
pub const MAX_GROUP_CHILDREN: usize = 8;

#[derive(Clone, Copy, Debug)]
pub struct GroupRuntime {
    pub mode: u8,
    /// Reset caches random_range_num; negative values remain
    /// negative: uniform Range rejects them; sequential uses signed remainder.
    pub random_range_num: Option<i32>,
    /// Reset L59 / _GetAbilityInternal ARM L44-50.
    pub loop_index: i32,
    /// Last selected child (diagnostic), including a failed readiness check.
    pub last: Option<u8>,
    /// The child whose cast currently owns the group's finish callback.
    pub current: Option<u8>,
    pub cooldowns: [Fp; MAX_GROUP_CHILDREN],
}
impl Default for GroupRuntime {
    fn default() -> Self {
        Self { mode: u8::MAX, random_range_num: None, loop_index: 0, last: None, current: None, cooldowns: [Fp::ZERO; MAX_GROUP_CHILDREN] }
    }
}

/// AbilityRandomGroup.Reset + Blackboard.TryGetInt:
/// the numeric value narrows to binary32, then truncates to int32 ( raw C40-58, rule engine); missing
/// is zero, zero selects the full array, nonzero uses MathUtil.Min.
pub use crate::attack_group::reset_range_num as group_random_range_num;

/// C22: `EnemySm::first_slot` of an enemy skill cast (neither slot ability
/// is on its first cast frame).
pub const SKILL_SLOT: u8 = 0x80;

/// C17: the strike of an enemy attack-slot cast, fixed at the cast start.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EnemyHit {
    pub target: crate::world::Uid,
    /// UnitMode of the actual ability; a non-interrupting detach may
    /// leave this cast running after the owner's current mode changes.
    pub mode: u8,
    pub extra_hits: u32,
    pub split: bool,
    pub dtype: crate::data::DamageType,
    pub proj: crate::systems::combat::EnemyProj,
    /// `_selectTargetTiming` 1: the target is searched again at the spell.
    pub reselect: bool,
    /// AnimatedActionToOwnerAbility with an asset-proven empty action list:
    /// the base spell validates the target, but performs no damage action.
    pub owner_actions: bool,
    /// A6 g5b: RangedHeal `_selectTargetTiming` 0 cast-start m_castTargets.
    pub cast_targets: crate::enemy_ranged_heal_slot::CastTargets,
}

impl Default for EnemySm {
    fn default() -> Self {
        EnemySm { cached_duration:Fp::ZERO,reset_cd_strategy:None,state: MOVE, native_blackboard: NativeEnemyBlackboard::default(), tick_observed: false, cast_left: Fp::ZERO, first_frame: false, casting: 0, cast_mode: 0, native_coroutine_id: None, first_slot: 0, escape_end: Fp::ZERO, combat_cd: Fp::ZERO, hit_left: Fp::ZERO, zero_clip_wait: ZeroClipWait::None, pending: None, strike_co: None, strike_due: false, skill: None, skill_hit: false, skill_hit_left: Fp::ZERO, groups: [GroupRuntime::default(); 2], heal_cast_targets: Default::default() }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RawAbility {
    pub class: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub anim_key: Option<String>,
    #[serde(default)]
    pub max_anim_scale: Option<f64>,
    #[serde(default)]
    pub damage_type: Option<i64>,
    #[serde(default)]
    pub clip: Option<f64>,
    #[serde(default)]
    pub projectile: Option<String>,
    /// C13: `_escapeTime` (AbstractAnimatedAbility.get_escapeTime
    /// returns FP(float @+0x18c); the base Ability returns 0).
    #[serde(default)]
    pub escape_time: Option<f64>,
    #[serde(default)]
    pub owner_actions_empty: bool,
    #[serde(default)]
    pub interrupt_on_detach: Option<bool>,
    #[serde(default)]
    pub group: Option<RawGroup>,
    /// Exact child timing read from this child's serialized fields/Spine
    /// asset, rather than the parent group's absent animation.
    #[serde(default)]
    pub timing: Option<crate::attack_timing::Rec>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RawGroup {
    pub options: BTreeMap<String, serde_json::Value>,
    pub children: Vec<Option<RawAbility>>,
    #[serde(default)]
    pub unsupported: Option<String>,
    #[serde(default)]
    pub configs: Vec<RawSelectableConfig>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RawSelectableConfig {
    pub trigger: Option<RawGroupTrigger>,
    #[serde(default)]
    pub use_input_target: serde_json::Value,
}
#[derive(Clone, Debug, Default, Deserialize)]
pub struct RawGroupTrigger { pub class: String, pub fields: serde_json::Value }

#[derive(Clone, Debug)]
pub struct SelectableConfig { pub trigger: crate::selectable_group::Trigger, pub use_input_target: bool }

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RawMode {
    pub attack: Option<RawAbility>,
    pub combat: Option<RawAbility>,
    pub trigger: Option<String>,
    /// C14: the mode's own PassiveBuffAbility carries an INFINITY buff with
    /// abnormal flag DISARMED (11) (tools/extract_enemy_attack_cast.py).
    #[serde(default)]
    pub self_disarmed: bool,
}

#[derive(Deserialize)]
struct RawFile {
    #[serde(default)]
    idle_when_born: BTreeMap<String, bool>,
    #[serde(default)]

    enemies: BTreeMap<String, Vec<Option<RawMode>>>,
}


fn raw_data() -> &'static RawFile {
    static D: OnceLock<RawFile> = OnceLock::new();
    D.get_or_init(|| serde_json::from_str::<RawFile>(crate::rule_data_str!("enemy_attack_cast.json")).expect("enemy_attack_cast.json"))
}

pub fn data() -> &'static BTreeMap<String, Vec<Option<RawMode>>> {
    &raw_data().enemies
}

/// Serialized root Enemy._idleWhenBorn; no value is manufactured for an
/// asset missing from the bindings. MoveState.OnEnter consumes it only on
/// its source BORN-to-MOVE branch.
pub fn idle_when_born(key: &str) -> Option<bool> {
    raw_data().idle_when_born.get(key).copied()
}

/// What one attack slot does when it casts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SlotKind {
    /// No ability, or an Empty* ability: nothing to cast (no damage).
    None,
    /// MeleeAttack / MultiMeleeAttack: settles at once.
    Melee,
    /// RangedAttack: its projectile (when the prefab names one).
    Ranged(Option<&'static str>),
    /// AnimatedActionToOwnerAbility whose serialized _actions is /null
    /// and _activeBuffs is empty. It casts (including events and cooldown),
    /// and OnSpellStart performs no action and returns true.
    OwnerActions,
    /// A6 g9b: AnimatedActionToOwnerAbility whose serialized `_actions` is a
    /// non-empty list (`enemy_owner_action_slot::eligible`). rule-spec
    /// AnimatedActionToOwnerAbility.OnSpellStart f40070 L31-35 runs the base
    /// AbilityStandard.OnSpellStart 5ffc20, L36-43 sets the context
    /// ability / target / source = owner, L48-90 RunActions(_actions, 2,
    /// ability blackboard). The compiled list is per template
    /// (`CompPlan::owner_action_programs`); no damage packet.
    OwnerActionList,
    /// A6 g5b: InstantActionToOwnerAbility (EmptyAbility) whose serialized
    /// `_actions` is a non-empty list (`enemy_instant_owner_action_slot`).
    /// OnSpellStart f4d990 runs them on target = source = owner after one
    /// pre-delay coroutine step; no animation, facing, cooldown or damage.
    /// Hosted on `_combat` only.
    InstantOwnerActions,
    /// A6 g5b: RangedHeal (`enemy_ranged_heal_slot`): heal projectiles on
    /// the ability selector's cast-start targets (CompPlan::ranged_heal_plans).
    RangedHeal,
    /// AbilityRandomGroup's ordinary uniform or sequential branch. Children keep
    /// their own cast timing and cooldown; the group is never a melee alias.
    RandomGroup,
    /// Another class: the slot cannot be compiled.
    Refused(&'static str),
}

#[derive(Clone, Debug)]
pub struct Slot {
    /// Exact serialized receiver identity, including abilities without animation fields.
    pub class: &'static str,
    pub kind: SlotKind,
    pub path: String,
    pub interrupt_on_detach: Option<bool>,
    /// `_damageType` (1 PHYSICAL, 2 MAGICAL, 3 TRUE); None -> the unit's.
    pub damage_type: Option<i64>,
    /// Spine clip length of the slot's `_animKey` (seconds).
    pub clip: Option<Fp>,
    /// `_maxAnimScale` (< 0: no cap).
    pub max_anim_scale: Fp,
    /// C13 `_escapeTime` (0 when unset).
    pub escape_time: Fp,
    /// C17: the slot's cast timing (`attack_timing.rs`, by `path`; None:
    /// refused there).
    pub timing: Option<crate::attack_timing::Timing>,
        /// several OnAttack events.

    pub group: Option<std::sync::Arc<GroupSpec>>,
    pub group_refusal: Option<String>,
}

#[derive(Clone, Debug)]
pub struct GroupSpec {
    pub children: Vec<Slot>,
    /// _GetAbilityInternal L48-91: sequential dispatch has priority.
    pub selection: GroupSelection,
    pub configs: Vec<SelectableConfig>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupSelection { Uniform, Sequential, Selectable }

/// One UnitMode's slots.
#[derive(Clone, Debug)]
pub struct ModeSpec {
    /// `_attack` with a SelectorTrigger `_attackTrigger`: the ATTACK state is
    /// reachable (NeverTrigger / none -> `_SearchAttackTarget` never succeeds).
    pub attack: Option<Slot>,
    /// `_combat`, else `_attack` (Enemy.GetCurrentAttackOrCombatAbility
    /// : isInCombat && combat != null -> combat, else attack) --
        pub combat: Option<Slot>,
    /// C13: `_combat` only. COMBAT casts `Unit.get_combat` (the
    /// override slot +0x218, else currentMode._combat); there is no fallback
    /// to `_attack` (`CombatWrapper.get_isValid` = hasCombat &&
    /// canUseAtkOrCbt, `UnitMode.get_hasCombat` = _combat != null).
    pub combat_own: Option<Slot>,
    /// C14: DISARMED for as long as the mode is active (its own INFINITY
    /// passive buff, attached with the mode): `canUseAtkOrCbt` = canUseAbility
    /// && !disarmed (rule-spec) is false, so neither `_SearchAttackTarget`
    ///  nor `CombatWrapper.PickCombatAbility`
    /// (isValid) ever casts its `_attack` / `_combat`.
    pub self_disarmed: bool,
    /// A6 g9b: `_attackTrigger` is an AlwaysTrigger and `attack` is its
    /// admitted owner-action slot. AlwaysTrigger.Search a82240 returns
    /// true, AlwaysTrigger.get_target a823c0 returns null, so
    /// AttackWrapper.SearchTarget ad3d50 succeeds as soon as the `_attack`
    /// ability isReady, with curTarget null (no range search).
    pub attack_always: bool,
}

pub(crate) fn group_of(a: &'static RawAbility) -> Result<GroupSpec, String> {
    let g = a.group.as_ref().ok_or("AbilityRandomGroup missing serialized configuration")?;
    if let Some(why) = &g.unsupported { return Err(why.clone()) }
    let opt = |k: &str| g.options.get(k).and_then(serde_json::Value::as_i64);
    //  L48-91: the sequential branch ignores random-only flags.
    let selection = match opt("_selectMethod") {
        Some(0) => GroupSelection::Uniform,
        Some(1) => GroupSelection::Sequential,
        other => return Err(format!("AbilityRandomGroup _selectMethod {other:?}, supported 0/1")),
    };
    if selection == GroupSelection::Uniform {
        for k in ["_isConfigurableProb", "_diffFromLastOneIfNotFirst", "_selectAllAtLeastOnce"] {
            if opt(k) != Some(0) { return Err(format!("AbilityRandomGroup {k} {:?}, supported 0", opt(k))); }
        }
    }
    for (k, want) in [("_timeMode", 0),
        ("_clearInternalCooldownWhenFinish", 1), ("_updateCooldownAfterSubAbilitiesAttached", 0)] {
        if opt(k) != Some(want) { return Err(format!("AbilityRandomGroup {k} {:?}, supported {want}", opt(k))) }
    }
    // AbilityRandomGroup.OnCastEnd L42-61: a cast ending with
    // reason 1 interrupts every child when `_alsoInterruptCurrentSubAbility`
    // (+0x128) is set. M1 tracks children as slots rather than attached
    // ability instances, so a set flag refuses instead of being ignored
    // (A-6307).
    if opt("_alsoInterruptCurrentSubAbility").unwrap_or(0) != 0 {
        return Err(format!("AbilityRandomGroup _alsoInterruptCurrentSubAbility {:?}, supported 0", opt("_alsoInterruptCurrentSubAbility")));
    }
    if g.children.is_empty() || g.children.len() > MAX_GROUP_CHILDREN {
        return Err(format!("AbilityRandomGroup child count {} outside 1..={MAX_GROUP_CHILDREN}", g.children.len()));
    }
    if !opt("_coolDownAbilityIndex").is_some_and(|i| i >= 0 && (i as usize) < g.children.len()) {
        return Err("AbilityRandomGroup _coolDownAbilityIndex outside serialized child array".into());
    }
    let mut children = Vec::new();
    for (i, child) in g.children.iter().enumerate() {
        let child = child.as_ref().ok_or_else(|| format!("AbilityRandomGroup child {i} unresolved reference"))?;
        let slot = slot_of(child);
        if !matches!(slot.kind, SlotKind::Melee | SlotKind::Ranged(_)) {
            return Err(format!("AbilityRandomGroup child {i} unsupported class {:?}", child.class));
        }
        if slot.timing.is_none() {
            let why = crate::attack_timing::compile_enemy(child.timing.as_ref()).err().unwrap_or_default();
            return Err(format!("AbilityRandomGroup child {i} timing: {why}"));
        }
        children.push(slot);
    }
    Ok(GroupSpec { children, selection, configs: Vec::new() })
}

/// Ordinary config/child Host only; no class-wide support claim.
///  L108-140 / ARM L19-57 / L48-98.
pub(crate) fn selectable_group_of(a: &'static RawAbility) -> Result<GroupSpec, String> {
    let raw = a.group.as_ref().ok_or("selectable config asset missing")?;
    if let Some(why)=&raw.unsupported { return Err(why.clone()); }
    let flag=|k:&str,w:i64| if raw.options.get(k).and_then(serde_json::Value::as_i64)==Some(w) {Ok(())} else {Err(format!("selectable {k} outside ordinary Host"))};
    for k in ["m_Enabled","_interruptAbilityOnDetach","_clearInternalCooldownWhenFinish","_resetSubAbilityCooldown"] {flag(k,1)?;}
    for k in ["_timeMode","_updateCooldownBySubAbilityCooldownDuringCasting","_updateSubAbilitiesWhenExtendUpdated","_updateCooldownAfterSubAbilitiesAttached","_selectAbilitySequentially","_useSubAbilityEscapeTime","_firstAttackIfAbilityChanged","_resetSubAbilities","_useCurAbCheckAtPreCastPhase","_checkIAlwaysTriggerBySubAbility","_finishByCbOnlyFromSubAbility"] {flag(k,0)?;}
    if raw.children.is_empty() || raw.children.len()>MAX_GROUP_CHILDREN || raw.configs.len()!=raw.children.len() {return Err("selectable config count Host".into());}
    if !raw.options.get("_coolDownAbilityIndex").and_then(serde_json::Value::as_u64).is_some_and(|i|(i as usize)<raw.children.len()) {return Err("selectable cooldown child index Host".into());}
    let mut children=Vec::new();let mut configs=Vec::new();let mut paths=std::collections::BTreeSet::new();
    for (child,cfg) in raw.children.iter().zip(&raw.configs) {
        let child=child.as_ref().ok_or("selectable unresolved child")?;
        let slot=slot_of(child);
        if child.escape_time!=Some(0.0) || !matches!(child.damage_type,Some(1|2|3)) || slot.kind!=SlotKind::Melee || slot.timing.is_none() || slot.escape_time!=Fp::ZERO || child.timing.as_ref().is_none_or(|t|t.select_timing!=0) {return Err("selectable requires ordinary input-target melee child Host".into());}
        if !paths.insert(slot.path.clone()) {return Err("selectable aliased child lifecycle Host".into());}
        let t=cfg.trigger.as_ref().ok_or("selectable unresolved trigger")?;
        let trigger=match t.class.as_str() {
            "AlwaysTrigger"=>crate::selectable_group::Trigger::Always,
            "BuffTrigger"=>{
                let keys=t.fields["_buffKeys"].as_array().ok_or("BuffTrigger null keys")?.iter().map(|k|k.as_str().map(str::to_string).ok_or("BuffTrigger null/non-string key".to_string())).collect::<Result<Vec<_>,_>>()?;
                let check_type=t.fields["_checkType"].as_i64().ok_or("BuffTrigger check type source missing")?;
                crate::selectable_group::Trigger::Buff{keys,check_type}
            }
            _=>return Err(format!("selectable {} actual trigger Host pending",t.class)),
        };
        let use_input_target=match cfg.use_input_target.as_i64() {Some(0)=>false,Some(1)=>true,_=>return Err("selectable input-target flag missing".into())};
        children.push(slot);configs.push(SelectableConfig{trigger,use_input_target});
    }
    Ok(GroupSpec{children,selection:GroupSelection::Selectable,configs})
}

fn slot_of(a: &'static RawAbility) -> Slot {
    let mut group = None;
    let mut group_refusal = None;
    let class = a.class.as_deref().unwrap_or("");
    let kind = match class {
        "" | "EmptyAbility" | "EmptyActiveAbility" | "EmptyAnimatedAbility" => SlotKind::None,
        "MeleeAttack" | "MultiMeleeAttack" => SlotKind::Melee,
        // DuoRangedAttack extends RangedAttack (its cast-count overrides live in
        // enemy_mode_selectors::duo_repeat_last).
        "RangedAttack" | "MultiChargeRangedAttack" | "DuoRangedAttack" => SlotKind::Ranged(a.projectile.as_deref().filter(|s| !s.is_empty())),
        "AnimatedActionToOwnerAbility" if a.owner_actions_empty => SlotKind::OwnerActions,
        // A6 g9b: a non-empty `_actions` list is admitted only through its
        // complete serialized fields; anything else keeps the class refusal.
        "AnimatedActionToOwnerAbility" if crate::enemy_owner_action_slot::eligible(a.path.as_deref().unwrap_or("")).is_ok() => SlotKind::OwnerActionList,
        // A6 g5b: admitted only through the complete serialized fields; any
        // other profile keeps the class refusal text.
        "InstantActionToOwnerAbility" if crate::enemy_instant_owner_action_slot::eligible(a.path.as_deref().unwrap_or("")).is_ok() => SlotKind::InstantOwnerActions,
        "RangedHeal" if crate::enemy_ranged_heal_slot::eligible(a.path.as_deref().unwrap_or("")).is_ok() => SlotKind::RangedHeal,
        "AbilityRandomGroup" => match group_of(a) {
            Ok(g) => { group = Some(std::sync::Arc::new(g)); SlotKind::RandomGroup }
            Err(why) => { group_refusal = Some(why); SlotKind::Refused("AbilityRandomGroup") }
        },
        // : admit only installed actual trigger/child Hosts.
        // Other profiles keep the historical refusal text, not label-only changes.
        "AbilitySelectableGroup" => match selectable_group_of(a) {
            Ok(g)=>{group=Some(std::sync::Arc::new(g));SlotKind::RandomGroup}
            Err(_)=>SlotKind::Refused("AbilitySelectableGroup"),
        },
        other => SlotKind::Refused(other),
    };
    Slot {
        class,
        kind,
        path: a.path.clone().unwrap_or_default(),
        interrupt_on_detach: a.interrupt_on_detach,
        damage_type: a.damage_type,
        clip: a.clip.filter(|c| c.is_finite() && *c >= 0.0).map(Fp::from_data),
        max_anim_scale: Fp::from_data(a.max_anim_scale.unwrap_or(-1.0)),
        escape_time: Fp::from_data(a.escape_time.unwrap_or(0.0)),
        // A6 g5b: an EmptyAbility has no animation record; its pre / post
        // delays are one coroutine step each (EmptyAbility 611140 / 611060).
        timing: if kind == SlotKind::InstantOwnerActions { Some(crate::enemy_instant_owner_action_slot::timing()) }
            else { match a.timing.as_ref() { Some(r) => crate::attack_timing::compile_enemy(Some(r)).ok(), None => a.path.as_deref().and_then(|p| crate::attack_timing::compile_enemy(crate::attack_timing::lookup_path(p)).ok()) } },

        group,
        group_refusal,
    }
}

/// Mode specs of an enemy key (empty when the prefab has no `_modes`).

/// the old extraction ignored any receiver whose exact class was
/// the newly restored serialized Unit._modes from the default runtime.
pub fn modes_of(key: &str) -> Vec<ModeSpec> {
    let key = crate::prefab::base_key(key);

    let Some(ms) = data().get(key) else { return Vec::new() };
    ms.iter()
        .map(|m| {
            let Some(m) = m else { return ModeSpec { attack: None, combat: None, combat_own: None, self_disarmed: false, attack_always: false } };
            // A6 g9b: an AlwaysTrigger `_attack` is reachable (Search a82240
            // is true); only the owner-action-list slot has its null-target
            // cast hosted. Every other AlwaysTrigger `_attack` (35 of the 37
            // modes, A6 g9b census) keeps its previous unreached status.
            let always = m.trigger.as_deref() == Some("AlwaysTrigger");
            let attack = m.attack.as_ref().filter(|_| m.trigger.as_deref() == Some("SelectorTrigger") || always).map(|a| slot_of(a)).filter(|s| s.kind != SlotKind::None)
                .filter(|s| !always || s.kind == SlotKind::OwnerActionList)
                // A6 g5b: only the `_combat` (blocked) InstantActionToOwnerAbility
                // cast is hosted; an `_attack` one keeps the class refusal.
                .map(|s| if s.kind == SlotKind::InstantOwnerActions { Slot { kind: SlotKind::Refused("InstantActionToOwnerAbility"), ..s } } else { s });
            let attack_always = always && attack.is_some();
            let combat = m.combat.as_ref().or(m.attack.as_ref()).map(|a| slot_of(a));
            let combat_own = m.combat.as_ref().map(|a| slot_of(a));
            ModeSpec { attack, combat, combat_own, self_disarmed: m.self_disarmed, attack_always }
        })
        .collect()
}

/// Cast length of an attack-slot ability: the clip played to fill the
/// attack time -- AbstractAnimatedAbility.UpdatePlaybackSpeed (rule-spec va
/// / advance_enemy_melee_callback): scale = max(period / clip, 0.1), then
/// min(scale, `_maxAnimScale`) when that is >= 0; cast = clip x scale.
pub fn cast_length(period: Fp, clip: Fp, max_anim_scale: Fp) -> Fp {
    if clip == Fp::ZERO {
        return crate::attack_timing::zero_clip_attack_time(period, max_anim_scale);
    }
    let tenth = Fp::from_ratio(1, 10);
    let mut scale = period.div(clip).max(tenth);
    if max_anim_scale >= Fp::ZERO {
        scale = scale.min(max_anim_scale);
    }
    clip.mul(scale)
}
