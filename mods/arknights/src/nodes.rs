//! C8 buff-template node interpreter: compile side.
//!
//! A buff template (`buff_template_data.json`) maps events to action-node
//! lists. C3 (`template.rs`) bound four effect nodes into a flat
//! `(trigger, node)` program; C8 adds a general interpreter: a template
//! whose node kinds are all in [`KINDS`] compiles to a [`Graph`] -- per
//! event an ordered list of [`Op`]s with their blackboard values bound --
//! and `systems/nodes.rs` runs it on the existing BuffStore and event bus.
//! Adding a node means adding one `Op` variant, its compile arm here and its
//! run arm there.
//!
//! List semantics (`ActionUtil.RunActions`, rule-spec; spec
//! rule spec): the result
//! starts true; for each node, `ActionUtil.CheckExecute(node, result)`
//! (ActionUtil__CheckExecute.c) reads `node.executeCondition`: 0 -> run,
//! 1 (ActionNode default) -> run iff result, 2 (IfNot) -> run iff !result;
//! a node that may not run ends the list with false, else result =
//! node.Execute. The list returns the last result. (C8 first round
//! assumed "false ends the list", which is the same for condition-1 nodes.)
//!
//! A template is compiled whole or not at all: an unknown node kind, event,
//! option or missing blackboard key refuses the buff (and with it the
//! prefab object), never a partial list.

use crate::component::TargetFilter;
use crate::data::DamageType;
use crate::fp::Fp;
use serde_json::Value;

/// Node kinds the interpreter compiles (besides inert kinds, skipped).
pub const KINDS: &[&str] = &["FilterCharacterLastDeathReason", "DamageViaCurHpRatio", "CheckBlockMode", "AssignBuffExistingTimeIntoBlackboard", "CheckIfDamageHasSharedFlags", "TriggerBuffsByKeys", "IfTargetSide", "AssignBuffCountIntoBlackboard", "TriggerTileInRange", "SwitchDynamicBuffTileMode", "RewriteTileOptions", "AOEDamage", "NoSourceDamage", "CreateBuff", "CheckAbnormalFlag", "CheckAbnormalFlags", "FinishBuffsById", "CheckContainsBuff", "IfNot", "IfElse", "FinishBuff", "FilterByTargetHpRatio", "CheckBlocked", "FilterByBuffStackCount", "CheckTileCntInAttackRange", "EmitProjectile", "AdvancedApplyDamage", "Knockback", "SwitchMode", "AlwaysNext", "DamageViaAttr", "ModifyLifePoint", "CreateBuffs", "FinishDerivedBuff", "TriggerBuff", "AttachAsDerivedBuffById", "AtkScaleUp", "TriggerAbility", "CheckUnitAlive", "CheckEntityDisappeared", "CheckEnemyUnbalanced", "FilterByBlackboardValue", "CheckContainsDerviedBuff", "CheckAbnormalImmune", "CheckAbnormalComboImmune", "CheckAbnormalCombo", "Act46SideAvalancheForCharacterFromOutside", "SaveHpToDynamicVar", "CheckFilterTag", "FilterTargetWithPlayerSide", "FilterDamageModifer", "IsIgnoreForSp", "CreateBuffToUnitInCurrentMapLayer", "Withdraw"];

/// T10b (`1024`, `2048`): the node kinds this batch adds.
pub const T10B_KINDS: &[&str] = &["IsMimicEnemy", "InterruptAbility"];

pub const R4_KINDS: &[&str] = &["FinishCurrentWave", "ModifyAttackMaxTileNum", "ModifyEnemySkillMaxTarget"];

/// L1 (`4`): the three state-predicate kinds added on top of the C16 set.
pub const L1_CHECK_KINDS: &[&str] = &["CheckUnitAlive", "CheckEntityDisappeared", "CheckEnemyUnbalanced"];

/// L1 (`8`): the buff-state predicate kinds.
pub const L1_PRED_KINDS: &[&str] = &["FilterByBlackboardValue", "CheckContainsDerviedBuff", "CheckAbnormalImmune"];

/// C9: kinds the C3 subset (`template.rs`) also binds; a template made of
/// these only whose events are C3 events stays on the C3 path.
pub const G2A_FACING_KINDS: &[&str] = &["CheckDirection", "CheckIfSourceGridPosFaceTargetGridPos", "CheckEnemyFaceAndMoveDir", "DisableEnemySwitchFaceByMove", "FaceToLOrRViaMoreTargets", "SetBodyDirection"];
pub const G2A_MOTION_KINDS: &[&str] = &["ChangeMotionMode", "IfEnemyIsMovingBySelf", "ReleaseFromBlocker", "UpdateEnemyCurrentTile", "AssignAttributeRawDataIntoBlackboard"];
pub const G2A_ENV_KINDS: &[&str] = &["TriggerEnvSystem"];

pub const G2A_MODIFIER_KINDS: &[&str] = &["CancelModifier"];

pub const G2A_DETECTION_KINDS: &[&str] = &["CreateBuffStacked", "CheckTargetRootTileInfoMask"];

pub const G2A_RUNTIME_ROUTE_KINDS: &[&str] = &["SummonEnemyWithRuntimeRoute"];

/// A6 g6b (trap_134_condtr side shield): Nodes.CheckCharacterDefaultDirection
///  -- Character.m_direction against a serialized /
/// blackboard SharedConsts.Direction.
pub const G6B_DIRECTION_KINDS: &[&str] = &["CheckCharacterDefaultDirection"];

pub const C3_KINDS: &[&str] = &["DamageScale", "Evade", "ModifySp", "SwitchMode", "CheckBlocked", "IfNot"];

/// Buff events the interpreter runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ev {
    /// ON_BUFF_START: the buff was added (a new instance).
    BuffStart,
    /// ON_BUFF_FINISH: the buff finished (time up, removed, IMMEDIATELY).
    BuffFinish,
    /// ON_BUFF_TRIGGER: the buff's periodic trigger fired (Buff.OnTick
    /// : PeriodicTimer update -> Next -> OnTrigger).
    BuffTrigger,
    /// Buff.set_isEnabled -> _UpdateIsEnabledIfNotFinished
    ///  -> OnEnable / OnDisable (events24/25).
    BuffEnable,
    BuffDisable,
    /// C9 ON_OWNER_KILLED: Buff.OnOwnerFinish (rule-spec) with a
    /// dead finish reason runs event 3 with setMeAsTarget = true (before
    /// the owner's buffs are cleared; `systems/damage.rs` kill).
    OwnerKilled,
    /// C9 ON_AFTER_OUTPUT_DAMAGE: BuffContainer.OnAfterOutputDamage
    ///  sets the context modifier (ChangeGuard.set_modifier) then
    /// Buff.OnAfterOutputDamage runs event 0x15 with
    /// setMeAsTarget = true, on the damage source's buffs after the packet
    /// settled.
    AfterOutputDamage,
    /// C9 ON_OWNER_BLOCKEE_CHANGED: Buff.OnOwnerBlockeeChanged,
            /// buffs when its blocked list gains or loses an enemy.
    OwnerBlockeeChanged,
    /// C11 ON_CALCULATE_DAMAGE: Buff.OnCalculateDamage (rule-spec
    /// spec) runs event 0xe on the damage source's buffs and copies
    /// the snapshot's AttackInfo back (Entity.OnCalculateDamage
    /// -> BuffContainer.OnCalculateDamage(target, ref atkInfo) );
    /// RunActions without setMeAsTarget, so TARGET is the context target,
    /// the damage target (C12-E, P1 report §4: the container sets the
    /// ChangeGuard target to the passed damage target, then runs each
    /// unfinished enabled buff after set_atkInfo). Only
    /// enemy-owned buffs (operator-side buffs refuse the event: C11-O).
    CalculateDamage,
    /// C11 ON_BEFORE_ATTACK: Enemy.OnBeforeAttack (rule-spec
    /// spec: the current mode's abilities first, then the buff
    /// container) -> Buff.OnBeforeAttack: event 0x1a with
    /// setMeAsTarget = true; at the enemy normal attack's start
    /// (`systems/combat.rs` enemy_attack). Only enemy-owned buffs.
    BeforeAttack,
    /// C19 (`1`) ON_BEFORE_APPLYING_MODIFIER (Buff.Event 5):
    /// Entity.ApplyModifier -> `_OnBeforeApplyingModifier`
    ///  on the target's buffs (context modifier set,
    /// setMeAsTarget) before the packet settles.
    BeforeApplyingModifier,
    /// C19 (`1`) ON_APPLIED_MODIFIER (Buff.Event 7):
    /// Entity.OnAppliedModifier -> BuffContainer.OnAppliedModifier
    ///  (per unfinished enabled buff: ChangeGuard.set_modifier,
    /// Buff.OnAppliedModifier = RunActions(7, setMeAsTarget))
    /// on the target's buffs after the packet settled (not for a cancelled
    /// packet, nor with SKIP_MODIFIER_EVENT).
    AppliedModifier,
    /// C19 (`2`) ON_OWNER_FINISH (Buff.Event 4): Buff.OnOwnerFinish
    ///  runs it last for every finish reason (after event 3 for a
    /// dead reason), setMeAsTarget.
    OwnerFinish,
    /// C19 (`2`) ON_BEFORE_TRY_SET_HP_ZERO (Buff.Event 27).
    BeforeTrySetHpZero,
    /// C19 (`4`) ON_OWNER_BORN (Buff.Event 12):
    /// Entity.OnBorn (StateMachine.Start, event 0, then
    /// BuffContainer.OnOwnerBorn -> Buff.OnOwnerBorn =
    /// RunActions(0xc, setMeAsTarget)).
    OwnerBorn,
    /// C19 (`4`) ON_OWNER_REACH_EXIT (Buff.Event 34):
    /// Buff.OnOwnerFinish with reason REACH_EXIT (1) runs 0x22
    /// before ON_OWNER_FINISH.
    OwnerReachExit,
    /// C19 (`4`) ON_OWNER_ROOT_TILE_CHANGED (Buff.Event 44):
    /// Enemy.OnRootTileChanged (root tile written, event 0x31,
    /// BuffContainer -> Buff.OnOwnerRootTileChanged =
    /// RunActions(0x2c, setMeAsTarget)).
    OwnerRootTileChanged,
    /// Buff.OnMotionModeChanged, native event 0x3b.
    OwnerMotionModeChanged,
    /// C21 (`4`) ON_POST_TRY_SET_HP_ZERO (Buff.Event 0x52):
    /// BuffContainer.OnPostTrySetHpZero -> Buff.OnPostTrySetHpZero
    /// (RunActions(0x52, setMeAsTarget)) on every unfinished enabled buff,
    /// the consumer buff in the context.
    PostTrySetHpZero,
    /// A6 G4 ON_BEFORE_TRY_SET_EP_ZERO (Buff event 0x2e): Entity.SetEpInternal
    ///  (pc 72e010) with value <= 0 -> BuffContainer.OnBeforeTrySetEpZero
    ///  (pc 6bc380) -> Buff.OnBeforeTrySetEpZero (rule-spec
    /// L41-43, pc 6d14f0: RunActions(0x2e, setMeAsTarget)) on every unfinished
    /// enabled buff of the EP owner, before the store and the element break.
    BeforeTrySetEpZero,
    /// C23 (`2`) ON_TAKE_DAMAGE (Buff.Event 10): Unit.OnTakeDamage
    ///  -> Entity.OnTakeDamage (inside
    /// `_OnApplyingModifier`, before the hp is set: unhurtable / miss
    /// cancel the modifier, SpController.OnTakeDamage, then
    /// BuffContainer.OnTakeDamage -> Buff.OnTakeDamage
    /// = RunActions(10, setMeAsTarget) with the modifier context) on the
    /// target's buffs. Enemy-owned buffs only; the run is the one
    /// `systems/damage.rs` emit point (`take_damage_event`) shared by the
    /// attack and node packets.
    TakeDamage,
    /// C26 (`2`) ON_OUTPUT_DAMAGE (Buff.Event 11; current):
    /// Entity.ApplyModifier runs the target's
    /// ON_BEFORE_APPLYING_MODIFIER, then the source's OnOutputModifier ->
    /// `_OnOutputDamage` (BuffContainer.OnOutputDamage: every
    /// unfinished enabled buff, ChangeGuard modifier set, RunActions with
    /// setMeAsTarget), then the target's OnTakeDamage. Operator-owned
    /// buffs only (an enemy-owned ON_OUTPUT_DAMAGE graph refuses as
    /// before); `systems/damage.rs` `output_damage_event`.
    OutputDamage,
    /// ON_TARGET_KILLED: Buff.OnTargetKilled runs event 9
    /// with setMeAsTarget=false. BuffContainer.OnTargetKilled
    /// supplies the killed entity as TARGET, before its buffs are cleared.
    TargetKilled,
    /// Buff.OnEvadeDamage: event15, modifier context, TARGET=owner.
    EvadeDamage,
    /// BasicSkill -> Character -> BuffContainer, native Buff events33/20 (/).
    /// Only context-independent ordinary environment lists are hosted here.
    SkillStart,
    SkillFinish,
    /// T11a: ON_OWNER_POST_BORN (Buff.Event 0x23 = 35): `Buff.
    /// OnOwnerPostBorn ` runs event 0x23 with setMeAsTarget = 1,
    /// from `BuffContainer.OnOwnerPostBorn ` over the unit's
    /// buffs after its born finished (e.g. the `deploy_damage` global buff's
    /// `DamageViaMaxHpRatio`).
    OwnerPostBorn,
    /// Buff event6, L42-46. Entity L50-88 dispatches
    /// this before OnTakeDamage/OnTakeHeal. Only HP-guarded lists compile;
    /// generic SP/EP modifier callbacks remain an explicit Host gap.
    ApplyingModifier,
    /// A6 group 6: Entity.OnApplyingSkippedModifer
    /// -> BuffContainer.OnApplyingSkippedModifier  ->
    /// Buff.OnApplyingSkippedModifier: a SKIP_MODIFIER_EVENT
    /// packet on the target's buffs, after the SKIP_MODIFIER_CONSIDER_
    /// UNHURTABLE cancel. Only damage-guarded lists compile (heal / SP / EP
    /// skipped modifiers have no dispatch Host).
    ApplyingSkippedModifier,
    ///  L45-49: Buff.OnAfterAttack event23, TARGET=owner.
    AfterAttack,
    AbilityCastOnTarget,
    BuffLateEnable,
    OwnerDying,
    OutputAtkOrHeal,
    AbilityInterrupted,
    EnterMagicCircuit,
    LeaveMagicCircuit,
    OutputModifier,
    OwnerKilledByMainTarget,
    GameOver,
    /// ON_OWNER_OVERLAPPED: an operator was deployed on top of the owner
    /// Trap (roguelike deify candles); TARGET is that operator
    /// (`roguelike_game_mode.rs` game_mode_deployed).
    OwnerOverlapped,
    /// Entity.set_direction brackets the actual direction write.
    BeforeDirectionChange,
    DirectionChanged,
    /// Buff.OnAbilityStart: event16, owner as TARGET.
    AbilityStart,
    /// ON_BEING_CALCULATE_DAMAGE (Buff.OnBeingCalculateDamage,
    /// event 0x49): fan rows only (`fan_only.rs`).
    BeingCalculateDamage,
    /// ON_TAKE_EP_DAMAGE (Buff.OnTakeEPDamage, event 0x44,
    /// setMeAsTarget): Entity._OnApplyingModifier  runs it for
    /// an element-damage modifier right after the target's
    /// ON_APPLYING_MODIFIER (not for a forced packet: EPFreeAll / unhurtable
    /// cancel first). Fan rows only (`systems/fan_only.rs`).
    TakeEpDamage,
    /// ON_EP_BREAK_START / ON_EP_BREAK_FINISH (Buff.OnEPBreakStart pc
    ///  event 0x45 / OnEPBreakFinish event 0x46, both
    /// setMeAsTarget): EPController.set_isInBreakRecovery  on
    /// the owner's buffs when its break recovery starts (after the broken
    /// buff, OnElementBreak ) / ends. Fan rows only.
    EpBreakStart,
    EpBreakFinish,
    OtherBuffStart,
    OtherResistableBuffStart,
}

/// `Nodes.ActionTargetType` roles resolved by `Nodes.GetActionTarget`
/// (current81, offline bytes and switch in
/// data/action_target_contract.json; the old C span is incomplete):
/// TARGET = Snapshot+0x08, SOURCE = Snapshot+0x00,
/// BUFF_SOURCE / BUFF_OWNER = the snapshot buff's source / owner,
/// MODIFIER_TARGET / MODIFIER_SOURCE = the snapshot modifier's target /
/// source, PROJECTILE_SOURCE / PROJECTILE_TRACETARGET = the snapshot
/// projectile's source / trace target (a dead projectile -> none).
/// Buff._RunActions fills the snapshot: buff = this, SOURCE =
/// buff.source, and with setMeAsTarget TARGET = buff.owner (every event the
/// interpreter runs passes true). MAIN_TARGET is hosted for native projectile
/// event snapshots; other producers and ABILITY_OWNER
/// still need their complete context/identity Hosts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    BuffOwner,
    BuffSource,
    /// [STUB CreateBuffToHost] Module token producer's actual summoner.
    ModuleBuffSourceHost,
    Target,
    Source,
    ModifierTarget,
    ModifierSource,
    ProjectileSource,
    ProjectileTraceTarget,
    ///  PCs /30 -> return: Snapshot+0xb8, no alive test.
    MainTarget,
    ///  reads the source of Snapshot.mainBuff (+0xf8).
    MainBuffSource,
}

/// C9 compile context: which snapshot fields the list's runner fills.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cx {
    /// A buff is the context (buff event lists).
    pub buff: bool,
    /// Character skill callbacks push BasicSkill.ability (PC6c6d70/6c66d0).
    /// That snapshot is not yet represented; specific readers must refuse.
    /// Keep the dependency while compiling nested lists and child Buffs.
    pub character_skill_callback: bool,
    /// The context modifier is set (ON_AFTER_OUTPUT_DAMAGE).
    pub modifier: bool,
    /// This event can write the current ordinary native damage Modifier.
    pub active_modifier: bool,
    /// A projectile is the context (projectile hit actions).
    pub projectile: bool,
    /// C11: the AttackInfo is the context (ON_CALCULATE_DAMAGE).
    pub calc: bool,
    /// C21: the context modifier is the TrySetHpZero one
    /// (ON_BEFORE_TRY_SET_HP_ZERO).
    pub hpzero: bool,
    pub applied: bool,
    pub main_target: bool,
}

impl Cx {
    pub const BUFF: Cx = Cx { character_skill_callback: false, buff: true, modifier: false, active_modifier: false, projectile: false, calc: false, hpzero: false, applied: false, main_target: false };
}

/// C9 projectile flight and hit (`systems/projectile.rs`).
#[derive(Clone, Debug, PartialEq)]
pub struct ProjSpec {
    /// Projectile prefab key.
    pub key: String,
    /// Movement `_speed` (tiles / s, projectile prefab).
    pub speed: Fp,
    /// HitBehaviour: `_onlyCheckHitWhenReachTarget` with a CircleCollider2D
    /// radius -> every unit inside the radius at reach passing `filter`;
    /// None -> the trace target only.
    pub area: Option<(Fp, TargetFilter)>,
    /// Hit actions (projectile context).
    pub actions: Vec<Op>,
    /// ActionController.OnProjectileReached: event1, once before
    /// hit behaviour. The list must already be bound by a supported producer.
    /// Ability/ActionController registration is not inferred by this Host.
    pub reached_actions: Vec<Op>,
    /// Review round 3: a normal attack's projectile hit behaviours
    /// (`projectile_hits.rs`); when set it replaces `area` / the trace-only
    /// hit of a packet payload.
    pub hits: Option<std::sync::Arc<crate::projectile_hits::HitPlan>>,
}

/// AOEDamage area (`_TryGetEntities`).
#[derive(Clone, Debug, PartialEq)]
pub enum Area {
    /// `_useRadius`: circle of bb[`_radius` key] (else `_radius`) around the
    /// target's map position (LitePhysicsUtil.FindTargetsInCircle).
    Circle(Fp),
    /// rangeId (bb `range_id`, else `_rangeId`) grids around the target's
    /// grid position (LitePhysicsUtil.FindTargetsInBox).
    Range(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Act46(std::sync::Arc<crate::act46_environment::Action>),
    /// [STUB CheckBlockMode] Fire only damages a Character in the declared motion mode.
    CheckBlockMode { at:Role, mode:i64 },
    CastingSequenceSummon(Box<crate::enemy_casting_animation_sequence_hosts::Summon>),
    AttackPayload(Box<crate::enemy_attack_payload_hosts::Node>),
    /// [STUB ToggleablePassiveBuffAbility] Ordinary Buff event effects.
    EnemyToggle(Box<crate::enemy_toggle_checkers::Node>),
    Act44(Box<crate::act44_environment_battle::Plan>),
    NativeCardRecharge(Box<crate::card_respawn_timer::RechargePlan>),
    /// [STUB BslimeTalent_1] Emission by the ordinary owning Buff event.
    EnemyProjectilePayload {src:Role,at:Role,plan:std::sync::Arc<crate::enemy_projectile_payload_hosts::Plan>,actions:Vec<Op>,inherit_bb:bool},
    EnemyProjectileTalent(std::sync::Arc<crate::enemy_projectile_talents::Emission>),
    EmptyAnimated(Box<crate::enemy_empty_animated::Effect>),
    /// [STUB BuffTemplateNodes] Bound literal relic callback on the ordinary event bus.
    RelicEvent { key:String, bb:crate::relic::Bb, event:Ev },
    /// [STUB ] Interrupt only the target Enemy's COMBAT cast;
    /// keep its state, blocker and cooldown. Original body missing, A-9802.
    InterruptEnemyCombat { at: Role },
    /// [STUB ] A-9807: read the current buff's triggerable byte.
    CheckTriggerable,
    /// [STUB ] A-9811: owner skill's actual affecting binding.
    CheckSkillAffecting { at: Role },
    /// Source custom-key metadata is retained on a literal damage node.
    /// Key-dependent consumers remain unsupported; this is not their Host.
    NamedDamage { key: String, damage: Box<Op> },
    /// rule engine raw C L46-88; all exclusion flags are independent.
    TriggerBuffsByKeys { at: Role, keys: Vec<String>, exclude: bool, exclude_all: bool, force: bool, all: bool },
    /// Current81 IfTargetSide.Execute PC3106270-310627c: exact Entity.sideType equality.
    IfTargetSide { at: Role, side: i64 },
    RootTileInfoMask { at: Role, mask: u32 },
    /// TriggerEnvSystem, ordinary no-event/no-runtime-load branch.
    TriggerEnvironment {key:String,at:Role},
    /// LogExtraBattleInfoForTotalEnemyCnt.Execute: real Entity.id,
    /// node key and Scheduler.totalEnemiesCnt, overwrite=true.
    LogEnemyTotal { at: Role, key: String },
    LogExtra { at:Role, key:String, value:Option<BbRef>, default:i64, host:bool, kind:String, attribute:String },
    /// CreateBuffUseAbilitySelector.Execute/GatherBuffs /2a.
    BuffViaSelector { source: Role, centre: Role, ability_from: Option<Role>, name: String,
        override_source: bool, buff_source: Role, exclude: Option<Role>, buff: Option<ChildBuff>,
        derived: bool, finish_if_parent_done: bool, fail_if_empty: bool, target_count:Option<u8> },
    Trap(crate::trap_runtime::TrapOp),
    Branch(crate::branch_runtime::BranchOp),
    RandomBranch(crate::branch_runtime::RandomBranchOp),
    BounceForce(crate::enemy_bounce_physics_hosts::ForceNode),
    EnvironmentTile(Box<crate::enemy_environment_tile_condition_hosts::Plan>),
    CastingNative(Box<crate::enemy_casting_nodes::Plan>),
    CastingCard(Box<crate::enemy_casting_card::Plan>),
    /// Roguelike duel / deify game mode nodes (`roguelike_game_mode.rs`).
    GameMode(Box<crate::roguelike_game_mode::Plan>),
    CastingCleanup(Box<crate::enemy_casting_cleanup::Plan>),
    PassiveBlackboard(Box<crate::enemy_passive_blackboard::Plan>),
    PassiveAppearance(Box<crate::enemy_passive_attachment_appearance_hosts::Node>),
    PassiveEvent(Box<crate::enemy_passive_event_hosts::Plan>),
    DamageEventHost(Box<crate::enemy_damage_event_hosts::Plan>),
    /// A6 group 6 passive Buff template nodes (`g6_passive_hosts.rs`).
    G6Passive(Box<crate::g6_passive_hosts::Plan>),
    /// A6 G4 IsElementDamage / ModifierScaleUp (`ep_modifier_events.rs`).
    EpModifier(Box<crate::ep_modifier_events::Node>),
    ModifierDamageHost(Box<crate::enemy_modifier_damage_event_hosts::Plan>),
    BuffLifecycle(Box<crate::enemy_buff_lifecycle_hosts::Plan>),
    /// Native kinds hosted for fan rows only (`fan_only.rs`).
    FanOnly(Box<crate::fan_only::Plan>),
    TileDeployment(Box<crate::enemy_tile_cast_deployment_hosts::Node>),
    RouteMovement(Box<crate::enemy_route_movement_lifecycle_hosts::Plan>),
    CastingRope(std::sync::Arc<crate::enemy_casting_rope::Plan>),
    /// A6 g9c: Nodes.AOEElementDamage / AssignCurrentBlockVolumnToBB
    /// (`enemy_element_block_nodes.rs`).
    ElementBlock(Box<crate::enemy_element_block_nodes::Plan>),
    CastingSeal(Box<crate::enemy_casting_seal::Plan>),
    CastingSui(Box<crate::enemy_casting_sui::Plan>),
    CastingTrace(Box<crate::enemy_casting_trace::Plan>),
    CastingComplex(Box<crate::enemy_casting_complex::Plan>),
    AdjustEnemyRootHeight { at: Role, instant: bool },
    OwnerAction(Box<crate::enemy_casting_owner_action_hosts::Node>),
    TemplateSummon(Box<crate::enemy_template_summon_action_hosts::Node>),
    CastingAdjacent(Box<crate::enemy_casting_adjacent::Plan>),
    CastingEnd(Box<crate::enemy_casting_end::Plan>),
    CastingBridge(Box<crate::enemy_casting_bridge::Plan>),
    CastingSide(Box<crate::enemy_casting_side::Plan>),
    TileSpatialNode(Box<crate::enemy_tile_spatial_nodes::Plan>),
    Transport(crate::enemy_casting_transport::ReleaseOp),
    TransportCheck(crate::enemy_casting_transport::CheckOp),
    AuraPush(Box<crate::enemy_aura_runtime::PushPlan>),
    GlobalAuraNode(Box<crate::enemy_global_aura_runtime::Plan>),
    AssignBuffStack {at:Role,key:String,out:u8,peeling:i32},
    AssignBuffStackValid {at:Role,key:String,out:u8,peeling:i32,first:bool,valid:bool,source_only:bool},
    TriggerTiles { at:Role, range:String, keys:Option<Vec<String>> },
    RewriteTileBuildOptions(crate::tile_build_options::BuildPatch),
    SwitchTileMode { operation:u8, index:i32, decrement:i32, owner_root:bool, use_result:bool, reed_only:bool },
    /// Nodes.AOEDamage (rule-spec spec Execute,
    /// _TryGetEntities, _DoAoeBuffAndDamage,
    /// _DealDamageAndEffect, _GetModifier ): the
    /// units in `area` around `at` that pass `filter` (side relative to the
    /// source's side, `_useAbilitySourceSide`), minus `at` itself when
    /// `exclude_at`, take a packet of `src` atk x `scale` (bb[`_damageScale`]
    /// or 1, GetFpOrDefault(key, 1)) of `dtype`
    /// (BattleUtil.CalculateDamageBySource); returns true.
    /// A6 g9c (rule-spec): `radius_bb` -- `_TryGetEntities` 10f3cb0 L132-135
    /// reads bb.GetFloatOrDefault("range_radius", `_radius`) at Execute
    /// time, so a key the buff's run-time family writes is its live slot
    /// (`area` keeps `_radius`, the default); `bb_damage` -- `_GetModifier`
    /// 10f3990 with `_useDamageFromBB` takes atk = bb.GetFpOrDefault(
    /// `_damageKey`, 0) through CalculateDamageByAtkWithSourceNoOnCalDmg
    /// (x `scale`, no ON_CALCULATE_DAMAGE).
    AoeDamage { src: Role, at: Role, dtype: DamageType, scale: Fp, area: Area, filter: TargetFilter, exclude_at: bool, buffs:Vec<ChildBuff>, attack:Option<crate::damage_context::SourceAttackType>, radius_bb: Option<BbRef>, bb_damage: Option<BbRef> },
    /// Nodes.NoSourceDamage (class + serialized fields; rule-spec spec has
    /// only.ctor / PreprocessForProjectile ): the buff
    /// owner takes a sourceless packet of bb[`_damageKey`] of `_damageType`
    /// (`_attackType` BUFF); only PURE with `_damageWithoutModify` (no
    /// damage modifier, no def / res: the packet is the value), evasion not
    /// rolled 假设：; `_ignoreForSp`: no SP on hit
    /// taken; returns true.
    NoSourceDamage { value: Fp, ignore_for_sp: bool },
    /// 81 Execute: ordinary modifier flags and environment damage.
    NoSourceDamageConfigured { value: Fp, dtype: DamageType, attack_type: Option<crate::damage_context::SourceAttackType>, ignore_for_sp: bool,
                skip: bool, environment: bool, undeadable: bool, without_modify: bool },
    /// C11 Nodes.ModifyLifePoint.Execute (rule-spec spec):
    /// source = GetActionTarget(`_sourceType`); v = bb.GetIntOrDefault(
    /// `_blackboardKey`, 1) (floor); default game-mode path:
    /// BattleController.ModifyLifePoint(`_isSub` ? -v: v, source, side 0,
    /// `_isReachExit`); returns its result. `delta` is bound at compile.
    /// The controller body is not read: the life point moves by `delta`
    /// like an escape (`movement.rs` enemy_escape) 假设：; a gain
    /// (delta > 0: cap rule unread) and `_isReachExit` refuse.
    ModifyLifePoint { src: Role, delta: i64 },
    /// [STUB ModifyLifePoint] Contact removal charges the same ordinary life
    /// ledger as reaching an exit, including roguelike temporary life.
    ReachExitLifePoint { src: Role, delta: i64 },
    /// C20 (`2`) Nodes.ModifyCost.Execute: the
    /// player's cost moves by `delta` = bb.GetIntOrDefault(`_blackboardKey`,
    /// 0), source = GetActionTarget(`_sourceType`) (systems/nodes.rs: capped
    /// at the max cost, not below 0 假设：); returns true.
    ModifyCost { src: Role, delta: i64 },
    /// Nodes.CreateBuff.Execute (rule-spec spec): `owner` =
    /// GetActionTarget(`_buffOwner`), none -> false; source = the context
    /// buff's source, or GetActionTarget(`_specialBuffSource`) when
    /// `_useSpecialBuffSource`; the new buff's blackboard is a copy of the
    /// context blackboard (bound at compile: `buff` was bound against the
    /// parent's blackboard); Entity.AddBuff; `_isDerivedBuff` ->
    /// parent.AddDerivedBuffSafe(child, `_finishDerivedBuffIfParentFinish`);
    /// returns true. C11: `count` copies are added in turn (CreateBuff: 1;
    /// Nodes.CreateBuffs.Execute: the `_buffPair` count).
    /// C11 Buff.AddDerivedBuffSafe (rule-spec spec): a parent
    /// that is not finished records the child (AddDerivedBuff,
    /// the flag is not stored) and Buff.OnFinish ->
    /// ClearDerivedBuffsIfNot(true) finishes every recorded child, so
    /// `derived` = `_isDerivedBuff` alone (C8 required both flags); a parent
    /// already finished records nothing and the child finishes at once only
    /// when `finish_if_parent_done` (= `_finishDerivedBuffIfParentFinish`).
    CreateBuff { buff: ChildBuff, owner: Role, source: Option<Role>, derived: bool, finish_if_parent_done: bool, count: u32 },
    /// [STUB CreateBuff] Only an edge back into the active parse stack is lazy.
    DeferredCreateBuff(Box<crate::enemy_casting_lazy::Plan>),
    /// /177e3: copy context BB, resolve count at Execute, and call
    /// AddBuff once per STACK count (or explicit disableOverride case).
    /// Non-STACK ordinary data call AddBuff once regardless of count.
    CreateBuffStacked { buff: ChildBuff, owner: Role, derived: bool,
        finish_if_parent_done: bool, count: Option<BbRef>, default_count: i32,
        repeated: bool },
    /// C11 Nodes.FinishDerivedBuff.Execute (rule-spec spec):
    /// no context buff -> false; else context buff ClearDerivedBuffsIfNot
    /// (`_updateOverrideMap`): every recorded derived child still
    /// unfinished is marked finished and the list is cleared; returns true
    /// (`_updateOverrideMap` false refuses).
    FinishDerivedBuff,
    /// A7: Nodes.TriggerBuff.Execute: no context Buff -> false;
    /// else Buff.Trigger(`_force`) on the context Buff, or (with
    /// `_triggerDerivedBuffs`) on each live derived child, OR-ing results.
    TriggerBuff { force: bool, derived: bool },
    /// [STUB AttachAsDerivedBuffById] Link this Buff to the named source
    /// marker, so ordinary parent cleanup also removes the target effect.
    AttachDerivedById { source: Role, key: String, finish_without_parent: bool },
    /// C11: CreateBuff of an IMMEDIATELY buff without actions (empty
    /// template, e.g. upeople_t_1[Audio], an audioSignal only) and without
    /// an override key: Buff.Reset gives it lifetime 0, so it starts and
    /// finishes inside Entity.AddBuff and leaves no state (its override
    /// group is its own key). Same owner check as CreateBuff (none / dead
    /// -> false), else true.
    CreateInstantBuff { owner: Role },
    /// C11 Nodes.AtkScaleUp.Execute (rule-spec spec; field
    /// offsets read off the body: +0x30 `_atkScaleKey`, +0x10
    /// `_filterApplyWay`, +0x18 `_filterProjectileKey`, +0x20 `_applyWay`,
    /// +0x24 `_defaultValue`, +0x28 `_filterNoneApplyWay`, +0x29
    /// `_cancelIfAtkScaleZero`, +0x38 `_overwriteAtkScale`): empty key ->
    /// false; atkInfo.atkScale = BattleUtil.MergeScale(atkScale, bb.GetFp(
    /// key, `_defaultValue`)) = max(0, atkScale x v) (MergeScale rule-spec
    /// ); returns true. `scale` is bound at compile; only inside
    /// ON_CALCULATE_DAMAGE; the apply-way / projectile filters, overwrite and
    /// cancel-if-zero refuse (M1 hands the formula atk x scale already
    /// merged, so the base scale itself is not at hand).
    AtkScaleUp { scale: BbRef, default: Fp },
    /// Nodes.CheckAbnormalFlag.Execute: target =
    /// GetActionTarget(`_targetType`), none -> false; flag = bb
    /// GetIntOrDefault(`_abnormalFlagKey`, `_abnormalFlag`) (literal only
    /// here); returns `_isUnset` != target.GetAbnormalFlag(flag).
    CheckAbnormal { at: Role, bit: u32, unset: bool },
        CheckNativeAbnormal { at: Role, flag: i32, unset: bool },
    /// Nodes.CheckAbnormalFlags.Execute L51-84 (rule-spec loaded-c):
    /// target = Nodes.GetActionTarget (snapshot, `_targetType`
    /// +0x18, 0), none -> false; the list `_abnormalFlags` (+0x10) null or
    /// empty -> false; else the enumeration (L64-83) returns true as soon as
    /// ONE listed flag is set -- MoveNext, then
    /// Attributes.GetAbnormalFlag(target.get_attributes, current), the loop
    /// repeats while that is false, and running out of entries returns false.
    /// `mask` is the OR of the listed flags' M1 bits; a flag this
    /// interpreter binds no producer for (`buff::abn_from_native` None: every
    /// buff row carrying it refuses in component.rs bind_buff) can never be
    /// set in a run, so it adds no bit -- the rule CheckAbnormalFlag above
    /// already applies to SILENCED / FROZEN.
    CheckAnyAbnormal { at: Role, mask: u32 },
    /// : original list order and native GetAbnormalFlag short-circuit.
    CheckNativeAnyAbnormal { at: Role, flags: Vec<i32>},
    /// Nodes.Withdraw.Execute L51-84 (rule-spec loaded-c): the target
    /// is `snapshot.source` when `_withdrawSource` (+0x10) else
    /// `snapshot.target`; the cast check is the `Character` class
    /// (`_DAT_0cb820d8`), so an Enemy / non-Character -> false. Then
    /// `_force` (+0x12) skips `Character.get_withdrawable` L42
    /// (`+0x36e == 0`; `Character.BuildAsPredefined` L100 sets
    /// +0x36e = 1, `Trap.get_withdrawable` L37-46 re-allows the
    /// Trap ctor's +0x578 = 1), the refund runs when
    /// `get_allowWithdrawGainCost` L41-51 allows (Token override
    ///  has no body -> false), and L161-178 chooses the finish
    /// code: `_switchToDeadState` -> 5 DEADLIKE_WITHDRAW, else manual ? 4
    /// WITHDRAW: 6 SILENT_WITHDRAW (this node passes manual 0). `_needLog`
    /// (+0x13) only selects the auto-withdraw log line.
    Withdraw { at: Role, switch_to_dead: bool, force: bool, need_log: bool },
    /// Historical shared-only shapes of FilterDamageModifer.
    /// Graph cancellation/attack/damage options use FilterDamageContext;
    /// `_checkHasScource` wraps either shape (FilterModifierHasSource);
    /// modifier-source/applyWay remain unhosted and refused.
    FilterSharedFlag { mask: u32 },
    /// A6 g6b: FilterDamageModifer ( L202-211) `_checkHasScource`
    /// (+0x38): after every other filter of the same node (`filter`, a
    /// FilterDamageContext / FilterSharedFlag of the remaining fields) the
    /// result is `(Modifier.source == null) == _isNoSource` (+0x39).
    FilterModifierHasSource { filter: Box<Op>, no_source: bool },
    CheckDamageShared {mask:u32,unset:bool},
    AdvancedDamageTyped{src:Role,at:Role,dtype:DamageType,scale:BbRef,default:Fp,attack:crate::damage_context::SourceAttackType,ignore_for_sp:bool},
    ///  L62-110: damage, optional cancellation, attack/damage masks, shared flag.
    FilterDamageContext { exclude_cancelled: bool, attack: Option<crate::damage_context::SourceAttackType>, damage: Option<crate::damage_context::DamageMask>, shared: Option<u32> },
    /// FilterEPBreakRecoveryType: read the currently active EP recovery type.
    FilterEpBreakRecovery { at: Role, element: usize },
    /// Nodes.IfNot (rule-spec spec Nodes.IfNot__Execute.c: returns true;
    /// get_executeCondition: 2 -> runs only after a false result).
    IfNot,
    /// Nodes.IfElse.Execute (rule-spec): `_conditionNode` null ->
    /// false; else its Execute picks `_succeedNodes` (true) or `_failNodes`,
    /// run as a list (RunActions; an empty list returns true).
    IfElse { cond: Box<Op>, then: Vec<Op>, els: Vec<Op> },
    /// Nodes.FinishBuff.Execute: the context buff MarkFinish
    /// (`_decCntIfStack`: see DecStackOrFinish); returns true.
    FinishBuff,
    /// C11 Nodes.FinishBuff with `_decCntIfStack` (Execute ->
    /// Buff.DecStackCntOrMarkFinish (updateOverrideMap, false, 1),
    /// rule-spec spec): stack = max(stack - 1, 0); > 0 -> the remaining
    /// time restarts at the lifetime and the stack updates, else MarkFinish;
    /// no context buff -> false, else true.
    DecStackOrFinish,
    /// Nodes.FinishBuffsById.Execute: target =
    /// GetActionTarget(`_targetType`), none -> false; Entity.RemoveBuffs
    /// (target, `_buffKey`): every instance of the key on the target
    /// finishes; returns true (blackboard key, source check, host buff
    /// refuse). C11 `_decCntIfStack`: Execute passes (decCntIfStack,
    /// `_updateOverrideMap`, bb.GetIntOrDefault(`_decCntKey`, `_decCnt`)) to
    /// Entity.RemoveBuffs; `dec` = that count: each instance takes
    /// Buff.DecStackCntOrMarkFinish(count) (C12-E, P1 report §4:
    /// Entity.RemoveBuffs -> BuffContainer.
    /// DecStackCntBuffsOrMarkFinish, every same-key instance once).
    FinishBuffsById { at: Role, key: String, dec: Option<i64> },
    /// Nodes.CheckContainsBuff.Execute / _CheckContainsBuffInternal
    /// : target = GetActionTarget(`_targetType`), none or no keys
    /// -> false; `isAND`: every key, else any. selects
    /// ContainsBuffFromCertainSource when `_checkBuffSource` is set.
    CheckContainsBuff { at: Role, keys: Vec<String>, all: bool, source: Option<Role> },
    /// [STUB CheckAbnormalCombo] Enabled combo after its immunity counters.
    CheckCombo { at: Role, combo: u8, unset: bool },
    /// [STUB Act46SideAvalancheForCharacterFromOutside] Push the actual victim.
    OwnerBuffPush { source: Role, target: Role, force: Fp },
    OwnerSaveLostHp { source: Role, out: u8, always: bool },
    /// Nodes.CheckFilterTag: exact tag (blackboard string override).
    CheckFilterTag { at: Role, tag: String },
    /// original, native grid and virtual animator faceSign.
    GridFace { source: Role, target: Role, offset: f32, want: crate::facing::FaceType, same: crate::facing::FaceType },
    /// Nodes.CheckDirection.Execute. `judge` is a
    /// local code: 0 EQUAL, 1 OPPOSITE, 2 VERTICAL, 3 FACE_TARGET (native
    /// JudgeType ordinals are OPPOSITE 0 / EQUAL 1 / VERTICAL 2 / FACE_TARGET 3).
    CheckDirection { source: Role, target: Role, judge: u8 },
    /// A6 g6b: Nodes.CheckCharacterDefaultDirection.Execute
    /// : GetActionTarget(`_target`) isinst Character (null or
    /// not a Character -> false); want = `_direction`, or with `_useBB`
    /// Blackboard.GetIntOrDefault(`_bbKey`, `_direction`); result
    /// Entity.get_direction (m_direction, ) == want.
    CheckDefaultDirection { at: Role, direction: i32, bb: Option<BbRef> },
    /// CancelModifier calls Cancel(reason), discards its bool, returns true.
    CancelModifier { reason: crate::systems::nodes::CancelReason },
    ///  finite non-stacking packet value branch. Ordinary C3
    /// templates keep their existing program; mixed graphs use real events.
    PacketDamageScaleCached{scale:Box<Op>,out:u8},
    PacketDamageScale { mask: Option<crate::template::DamageMask>, value: BbRef, one_minus: bool },
    ///  `_isStackable`: n = the executing buff's stackCnt, or validStackCnt
    /// (min with maxValidStackCnt) when `valid`; scale 1 + max(0, v) * n, one-minus max(0, 1 - v * n).
    PacketDamageScaleStack { mask: Option<crate::template::DamageMask>, value: BbRef, one_minus: bool, valid: bool },
    EnemyFaceMove { at: Role, opposite: bool },
    DisableMoveFace { at: Role, disabled: bool },
    MoreTargetsFace { at: Role, filter: TargetFilter, profession_mask: u32 },
    SetBodyDirection { at: Role, direction: i32, value: Option<BbRef>, source: Option<Role>, include_face: bool, only_face: bool, force: bool },
    ChangeMotionMode { at: Role, mode: i32, value: Option<BbRef>, reset: bool },
    EnemyMovingBySelf { at: Role },
    ReleaseFromBlocker { at: Role },
    UpdateEnemyCurrentTile { at: Role, force: bool },
    /// Nodes.FilterByTargetHpRatio.Execute (rule-spec): target =
    /// GetActionTarget(`_targetType`), none -> false; returns
    /// cmp(`_condType`)(target hp / max hp, bb.GetFpOrDefault(key,
    /// `_value`)), key = `_blackboardPrefix` + "hp_ratio" (C9: the literal
    ///  reads "hp_ratio"; only an empty prefix compiles).
    FilterHpRatio { at: Role, cmp: Cmp, value: Fp },
    /// Nodes.FilterTargetWithPlayerSide.Execute L49-99: target =
    /// GetActionTarget(`_target` +0x10), none -> false. `filterMapLayer`
    /// (+0x18): the target's map layer belongs to the local player
    /// (Map.GetPlayerSide L40-55 = playerSide != 0 ? layer + 1: 0,
    /// compared with BattleController.get_playerSide );
    /// `filterTargetPlayerSide` (+0x19): target.isMine (vslot +0x3b0 = slot 39
    /// = Entity.get_isMine / Character.get_isMine,
    /// virtual-dispatch); `filterSourcePlayerSide` (+0x1a): source =
    /// GetActionTarget(`_source` +0x14), a null source keeps the result, else
    /// the result is false when the two BObject.playerSide fields (+0x20)
    /// differ (L83-95).
    FilterPlayerSide { at: Role, src: Option<Role>, map_layer: bool, target_side: bool, source_side: bool },
    /// Nodes.CheckBlocked.Execute (C12-E, P1 report §4): target =
    /// GetActionTarget(`_targetType`) as Unit; none or not isInCombat ->
    /// false. C16 read: the call is virtual hook = slot 153 (base 0x140, as
    /// get_hasCombat slot 149 = 0xa90), i.e. `get_isInCombat`, not
    /// `get_isInCombatState` (slot 155); Character.get_isInCombat
    /// = BlockManager(+0x510).blockEnemyCnt > 0 and Enemy.get_isInCombat
    ///  = blocker != null || its own blockEnemyCnt > 0 (rule-spec
    /// spec) -- so an operator is in combat while it blocks an enemy
    /// and an enemy while blocked (enemies block nothing in M1), as M1 had
    /// it. `_checkBlockedBySource`: an Enemy target needs
    /// blocker == source (or source in its blockedEnemies -- enemies block
    /// nothing in M1), a Character target needs source in its
    /// blockedEnemies. `_checkBlockedCount` (`count` = (min, max), bb
    /// `min_cnt` default 1, `max_cnt` default -1): the target canBlockEnemies
    /// and min <= blockedEnemies.Count and (max < 0 or Count <= max); else
    /// true. `_checkBlockedBySourceToken` refuses (no M1 tokens).
    CheckBlocked { at: Role, by: Option<Role>, count: Option<(i64, i64)> },
    /// L1 Nodes.CheckUnitAlive.Execute (rule-spec spec): target =
    /// GetActionTarget(`_ownerType`, field +0x10), cast to Entity (a Unity-null or
    /// other object -> false); returns the virtual call at virtual hook =
    /// `Entity.get_alive` (the slot the C13 FallDown gate reads).
    CheckAlive { at: Role },
    /// [STUB CheckUnitInRebornState] Query the real lifecycle, not HP/mode.
    CheckReborn { at: Role },
    /// [STUB SwitchToRebornState] Manual talents use the same death-state host.
    ManualReborn { at: Role, force: bool },
    /// L1 (`8`) Nodes.FilterByBlackboardValue.Execute (rule-spec
    /// spec ): target = GetActionTarget(`_targetType`), none or an empty
    /// key -> false; else cmp(`_condType`)(bb[`_blackboardKey`], `_valueToCompare`
    /// or bb[`_anotherKeyToCompare`]) -- decided at compile (`pass`), the blackboard
    /// is static; `_anotherBuff` / `_blackboardKeyFromBb` refuse. The comparison
    /// delegate table (BattleUtil, unread) is taken by the enum names, the blackboard
    /// value on the left 假设：.
    FilterBbValue { at: Role, pass: bool },
    /// L1 (`8`) Nodes.CheckContainsDerviedBuff.Execute (rule-spec spec):
    /// no context buff -> false; empty `_derviedBuffKey` ->
    /// Buff.ContainsAnyDerivedBuff, else Buff.ContainsDerivedBuff(key): a recorded
    /// derived child (16-byte reference entries, buff + id) whose `key` matches. A
    /// reference is taken as valid while the child is not finished 假设：
    ///.
    CheckDerived { key: Option<String> },
    /// CheckTileCntInAttackRange counts authored target tiles and, when the
    /// native flag is set, excludes tiles currently occupied by Characters.
    CheckTileCntInAttackRange { cmp: Cmp, value: BbRef, ignore_contains: bool },
    /// L1 (`8`) Nodes.CheckAbnormalImmune.Execute (rule-spec spec
    /// ; +0x10 `_abnormalFlag`, +0x14 `_targetType`, +0x18 `_isUnset`):
    /// target none -> false; result = `_isUnset` != Attributes.GetAbnormalImmune(flag)
    /// (an immune counter > 0). The immune counters are the enabled buffs' executed
    /// `abnormalImmunes` bits (`BuffStore::owner_immune`); a flag whose immunes the
    /// sim drops (not an executed bit) refuses, and the unit's own base immunes are
    /// taken as none 假设：.
    CheckImmune { at: Role, bit: u32, unset: bool },
    ///  ->: retain native index independently of the legacy bit.
    CheckNativeImmune { at: Role, flag: i32, unset: bool },
    /// T08a Nodes.CheckAbnormalComboImmune.Execute (+0x10
    /// `_abnormalCombo`, +0x14 `_targetType`, +0x18 `_isUnset`): target none
    /// -> false; result = `_isUnset` != Attributes.CheckAbnormalComboImmune
    /// (the AbnormalComboManager counter > 0, / ), whose
    /// sources are the enabled buffs' `abnormalComboImmunes`
    /// (`combo_immune.rs`).
    CheckComboImmune { at: Role, combo: u8, unset: bool },
    /// L1 Nodes.CheckEntityDisappeared.Execute: target =
    /// GetActionTarget(`_targetType`); none -> false, else `BObject.isDisappeared`
    /// (+0x26, `get_isDisappeared`; set by `BObject.SetDisappeared`
    ///  from the DISAPPEAR / APPEAR_AT_POS checkpoints' OnBegin).
    CheckDisappeared { at: Role },
    /// L1 Nodes.CheckEnemyUnbalanced.Execute: target =
    /// GetActionTarget(`_targetType`) as Enemy (none or not an Enemy -> false);
    /// returns `Enemy.get_isUnbalanced` = stateMachine.currentState == 9.
    CheckUnbalanced { at: Role },
    /// Nodes.FilterByBuffStackCount.Execute (rule-spec; fields
    /// 0x10 `_targetType`, 0x18 `_buffKey`, 0x20 `_stackCount`, 0x28
    /// `_stackCountKey`, 0x30 `_stackCountPeeling`, 0x34 `_condType`):
    /// target none or empty key -> false; threshold = `_stackCount` (or
    /// bb.GetIntOrDefault(`_stackCountKey`)) + `_stackCountPeeling`; value =
    /// Entity.GetBuffStackCount (BuffContainer.TryGetFirstBuffStackCount:
    /// the first instance of the key, 0 if none); cmp(`_condType`)(value,
    /// threshold). `_checkFromUnoverridableBuffCount` /
    /// `_checkSnapshotBuff` / `_checkBuffSource` / `_checkTargetHost` refuse.
    FilterStackCount { at: Role, key: String, threshold: i64, cmp: Cmp, instances: bool },
    /// C9 Nodes.EmitProjectile.Execute (rule-spec spec):
    /// source = GetActionTarget(`_sourceType`), none -> false; key =
    /// bb.GetStringOrDefault("projectile" [literal not read;
    /// the shipped blackboards name the projectile under `projectile`],
    /// `_projectileKey`), empty -> false (refused at compile); trace target
    /// = GetActionTarget(`_targetType`) (_TryGetProjectileTarget: none ->
    /// false); BattleController.CreateProjectile(key, source, start,
    /// target); RegisterActions(`_ev`, `_actions`, !`_overwriteActions`);
    /// returns true. `_ev` ON_HIT_OBJECT compiles with `_overwriteActions`
    /// and own `_actions` (the ability's GetProjectileActions is read only by
    /// the BslimeTalent_1 component, `systems/components.rs`); `_ev`
    /// ON_REACHED_TARGET compiles when no actions are registered for that
    /// event (RegisterActions with an empty list: the node only
    /// creates the projectile, and the reach event is already emitted);
    /// a non-empty reach list needs ActionController._RunActions;
    /// start = the source map position 假设：
    ///.
    EmitProjectile { src: Role, at: Role, proj: std::sync::Arc<ProjSpec>, stop:Option<std::sync::Arc<crate::projectile_stop_buffs::Plan>> },
    /// C9 Nodes.AdvancedApplyDamage (rule-spec spec
    /// Nodes.AdvancedApplyDamage__Execute.c): GetActionTarget(`_targetType`)
    /// takes a packet of GetActionTarget(`_sourceType`) atk x bb
    /// [`_atkScaleVar`] (else `_defaultAtkScale`) of `_damageType`
    /// (BattleUtil damage pipeline); none -> false; returns true. Only the
    /// plain flag set compiles (no host atk, cached atk, modifier key,
    /// assign-to-bb, no-source, shared flag, miss / cancel options).
    AdvancedApplyDamage { src: Role, at: Role, dtype: DamageType, scale: Fp },
    AdvancedApplyDamageRt { src:Role,at:Role,dtype:DamageType,scale:BbRef,default:Fp },
    /// C10 Nodes.AlwaysNext (rule-spec spec Nodes.AlwaysNext__Execute.c:
        /// whatever the previous result, so the list goes on.
    AlwaysNext,
    /// A6 g9j talent selector-cast Host (talent_selector_cast.rs): the
    /// TriggerAbilityUseSelectorMergeBB / UpdateAbilityCoolDown /
    /// ModifyAbilityBlackboard nodes that address its talent RangedAttack.
    TalentSelectorCast(Box<crate::talent_selector_cast::Node>),
        /// nodes/damage.rs DamageViaAttr): t = GetActionTarget(`_targetType`),
    /// s = GetActionTarget(`_sourceType`); t none -> false; with
    /// `_getAttrFromTarget` the value is read from s (sic, as spec;
    /// s none -> false): v = s.attributes[`_attributeType`]; packet from s
    /// with atk v x bb[`_blackboardKey`], `_damageType`, `_ignoreForSp`;
    /// returns true (the ApplyModifier result is not modelled, as
    /// AdvancedApplyDamage).
    DamageViaAttr { src: Role, at: Role, attr: crate::attributes::Attr, dtype: DamageType, scale: Fp, ignore_for_sp: bool },
    /// C9 Nodes.SwitchMode.Execute (rule-spec spec; fields
    /// 0x10 `_modeIndex`, 0x14 `_loadModeFromBlackboard`, 0x15
    /// `_restoreDefault`, 0x16 `_restartFSM`, 0x18 `_targetType`): target =
    /// GetActionTarget(`_targetType`) as Unit, none -> false; mode =
    /// `_modeIndex`, or bb.TryGetInt("mode" -- literal read with
    /// scripts/runtime/resolve_81_literal.py) when `_loadModeFromBlackboard`
    /// (absent -> `_modeIndex`); `_restoreDefault` -> Unit.SwitchToDefaultMode
    /// (`_restartFSM`) 假设：, else
    /// Unit.SwitchMode(index, `_restartFSM`) -> SwitchMode(index,
    /// force false, isInit false, restartFSM) ( packed in both the
    /// static and the C9 re-run) -> SwitchMode(UnitMode) (loaded
    /// plaintext): same mode -> nothing; else InactiveMode(current),
    /// ActivateMode(next), OnSwitchMode(next, last, restartFSM) (Unit
    /// : restartFSM restarts the FSM in its current state);
    /// returns true.
    SwitchMode { at: Role, mode: u8, restart: bool },
    /// Knockback.Execute, relative-position branch.
    KnockbackRelative { source: Role, target: Role, force: Fp },
    /// C16 Nodes.TriggerAbility.Execute (rule-spec spec,
    /// rule spec): owner = GetActionTarget(
    /// `_ownerType`) as an Entity (none -> false); target =
    /// GetActionTarget(`_targetType`); the ability `name` (bb string, else
    /// `_abilityName`) found by Entity.TryFindFirstAttachedAbility(owner,
    /// name, `_useFirstActiveAbility`); `_castDirectly` -> virtual hook
    /// AbilityStandard.CastDirectly (else 0x350 CastToTarget);
    /// returns !`_useCastResult` || the cast result. Only the
    /// `_castDirectly` form without the flag / host / interrupt options
    /// compiles (the rest refuse); the named ability must be a compiled
    /// ActionToTarget of the owner's prefab (component.rs), else the owner
    /// object refuses. No ability found -> false.
    TriggerAbility { owner: Role, target: Role, name: String },
    /// [STUB TriggerAbility] CastToTarget keeps the actual selected input UID.
    TriggerAbilityTargeted { owner: Role, target: Role, name: String, checked: bool },
    TileBlackboard(Box<crate::tile_blackboard_nodes::Plan>),
    /// C22 (`1`) Nodes.TriggerEnemySkill.Execute
    /// (rule-spec loaded-c): owner = GetActionTarget(+0x1c `_ownerType`) as an
    /// Enemy (none -> false); skill name = bb.GetStringOrDefault(<literal>,
    /// +0x10 `_skillName`) (empty -> false); Enemy.TryFindFirstEnabledEnemySkill
    ///  (data-bound list; checkActivate=false); target =
    /// GetActionTarget(+0x20 `_targetType`); when the target is not null or
    /// +0x29 `_tryCastDirectlyWhenNoTarget`: +0x28 removes the PALSYING
    /// buffs, the last attack / combat ability is interrupted (virtual hook)
    /// with +0x24 `_interruptCurAbility` (`interrupt` 1), or with +0x25 when
    /// it is not the skill's ability (`interrupt` 2), then
    /// Enemy.TriggerEnemySkill (ability, target, skill, +0x26).
    /// M1: enemy-owned buffs only; `_checkSkillActive` / `_checkSkillReady` /
    /// `_assignCombatAbility` / `_forceFindTargetBySkillSelector` refuse; the
    /// skill must be a compiled SkillCast of the owner's prefab (component.rs).
    TriggerEnemySkill { owner: Role, target: Role, name: String, interrupt: u8, try_direct: bool },
    /// C23 (`2`) Nodes.SummonEnemiesFollowMyRoute.Execute
    ///  (rule-spec loaded-c) with Scheduler d__129: see
    /// [`SummonSpec`] and `systems/scheduler.rs` `summon_follow_route`.
    Summon(std::sync::Arc<SummonSpec>),
    CharacterRootHeight { at: Role, height: i64, unset: bool },
    EnemyId { at: Role, ids: Vec<String>, unset: bool },
    EnemyTalentKey { at: Role, key: String },
    GlobalUnitStatus(crate::global_unit_status::Action),
    ///  / Scheduler: build a fresh route and spawn
    /// immediately, then add the node's buffs to the summoned enemy.
    RuntimeSummon(std::sync::Arc<RuntimeSummonSpec>),
    /// C23 (`2`) Nodes.EnemyHasValidToken.Execute:
    /// host = GetActionTarget(+0x10 `_target`) as an Enemy (none -> false);
    /// true when a unit of the unit manager is an Enemy, valid, alive
    /// (virtual hook) and its hostUid (Enemy.get_hostUid, set by
    /// d__129) is the host's uid; else false.
    HasToken { at: Role },
    /// C23 (`2`) Nodes.EnemyKillToken.Execute: the same
    /// walk, each match Entity.Suicide(noSource false, skipReborn true)
    /// ; true (false when the host is none).
    KillToken { at: Role },
    /// C19 (`1`) Nodes.IsDamage.Execute (rule-spec, C19
    /// capture run c19-b; same as the rule-spec body): returns
    /// Modifier.get_isDamage (rule offset) of the snapshot modifier (+0x20);
    /// get_isDamage (rule-spec) = damageType not NONE / HEAL and
    /// targetType HP. get_allowedSource 0x3f. Only where the context
    /// modifier is set (ON_BEFORE_APPLYING / ON_APPLIED_MODIFIER,
    /// ON_AFTER_OUTPUT_DAMAGE).
    IsDamage,
    /// C19 (`1`) Nodes.IsHeal.Execute (rule-spec, capture
    /// c19-b): Modifier.get_isHeal (rule offset) = damageType
    /// HEAL (4); get_allowedSource.
    IsHeal,
    /// T07a Nodes.IsIgnoreForSp.Execute (rule-spec loaded-c):
    /// `return *(byte *)(snapshot + 0x48)`, i.e. the context modifier's
    /// `ignoreForSp` (Modifier +0x38, set by Modifier.NewDamageModifier-
    /// AfterCalculate for every packet the pipeline builds). No
    /// fields, no action target; false outside a modifier event. `ds2`
    /// bit 1 (`IGNORE_FOR_SP`) makes it not an interpreter kind again.
    IsIgnoreForSp,
    /// C19 (`1`) Nodes.HealViaMaxHpRatio.Execute
    /// (rule-spec spec; +0x10 `_healTarget`, +0x14 `_getMaxHpFromTarget`,
    /// +0x15 `_ignoreHealFree`, +0x16 `_skipModifierEvent`): target =
    /// GetActionTarget(`_healTarget`), none -> false; value = bb["hp_ratio"
    /// (literal )] x target.maxHp; Modifier.NewHeal(value, source
    /// = snapshot SOURCE, target); `_skipModifierEvent` -> shared flag
    /// SKIP_MODIFIER_EVENT (no ON_BEFORE_APPLYING / ON_APPLIED_MODIFIER);
    /// returns target.ApplyModifier(heal, force = `_ignoreHealFree`).
    /// `_getMaxHpFromTarget` (max hp of the snapshot SOURCE, 3 templates)
    /// refuses. A HEAL_FREE target takes no unforced heal 假设：
    ///.
    HealViaMaxHpRatio { at: Role, ratio: Fp, force: bool, skip_events: bool },
    /// [STUB ApplyCacheAtkDamageFromBuff] Instance attack snapshot, live scale.
    CachedBuffDamage { cache: u8, scale: BbRef, dtype: DamageType },
    /// C19 (`2`) Nodes.InstantKill.Execute (rule-spec
    /// spec; +0x10 `_targetType`, +0x14 `_killSource`, +0x15
    /// `_noSource`, +0x16 `_withdrawIfRallyPoint`, +0x17
    /// `_resultIfInRallyPointMode`, +0x18 `_skipReborn`, +0x19 `_noReason`,
    /// +0x1a `_markReachExit`, +0x1b `_switchState`): target =
    /// `_killSource` ? snapshot SOURCE: GetActionTarget(`_targetType`);
    /// Entity.Suicide(`_noSource`, `_skipReborn`): alive ->
    /// SetHpInternal(0, force, noSource, skipReborn) (force: the
    /// ON_BEFORE_TRY_SET_HP_ZERO cancel is ignored) -> OnHpZero -> (reborn
    /// check unless skipReborn) FinishMe(noSource ? HP_ZERO_WITH_NO_SOURCE:
    /// HP_ZERO); returns target.get_alive afterwards (so false once killed).
    /// The rally-point, no-reason, reach-exit options refuse. The killer
    /// of a Suicide is taken as none 假设：
    ///.
    InstantKill { at: Role, no_source: bool, skip_reborn: bool },
    InstantKillNoReason {at:Role,skip_reborn:bool},
    InstantExit {at:Role},
    InstantExitSwitchState {at:Role},
    BuffExistingTime {slot:u8},
    /// R4 Nodes.FinishCurrentWave.Execute (rule-spec body not
    /// spec; rule-spec `Nodes.FinishCurrentWave__Execute` read,
    /// fields from the buff table: +0x10 `_finishAndSkip`, +0x11
    /// `_trackSourceAtNextWave`, +0x14 `_trackSourceAtWaveDelta`, +0x18
    /// `_trackAllManagedEnemiesAtNextWave`, +0x1c `_sourceType`): two game
    /// mode casts that may return early (neither is the roguelike / default
    /// mode 假设：); with a blackboard, the optional
    /// TrackEnemyAtNextWave uses CastingCleanup::FinishWaveTrack;
    /// TrackAllManagedEnemiesAtNextWave still refuses. Then
    /// Scheduler.FinishCurrentWave(false) (rule-spec
    /// read: `m_managedWaveEnemies` (+0xc0) List.Clear) and, with
    /// `_finishAndSkip`, SkipCurrentWave (refused at compile); returns true.
    FinishCurrentWave,
    /// [STUB ] Text: half HP adds one ice column. The real
    /// BuffUID owns the max_cnt override; removal restores the base.
    ModifyAttackMaxTileNum { at: Role, count: usize, mode: i64 },
    /// [STUB ] Text: half HP adds one Nature Surge target.
    ModifyEnemySkillMaxTarget { at: Role, skill: String, count: usize, check_active: bool },
    /// C19 (`2`) Nodes.FilterDeathReason.Execute (rule-spec
    /// spec; +0x10 `_source`, +0x14 `_finishReason`): target =
    /// GetActionTarget(`_source`), none -> false; returns
    /// target.finishReason == `_finishReason` (world::finish codes).
    FilterDeathReason { at: Role, reason: u8 },
    /// [STUB FilterCharacterLastDeathReason] Read previous Character finish, not current death.
    FilterCharacterLastDeathReason { at: Role, reason: u8 },
    /// C19 (`16`) Nodes.CheckUnitCurrentMode.Execute
    /// (rule-spec spec; +0x10 `_targetType`, +0x14 `_checkCurModeIndex`,
    /// +0x18 `_loadCurModeBbKey`): target = GetActionTarget(`_targetType`)
    /// as a Unit (not a Unit -> none); mode = `_checkCurModeIndex`, or
    /// bb.GetIntOrDefault(`_loadCurModeBbKey`, index) when the key is set
    /// (bound at compile); returns the target exists and
    /// Unit.get_currentModeIndex == mode. M1's current mode is the
    /// known component state (SwitchMode writes it); a known null currentMode
    /// reads -1 (Unit ), an unknown producer explicitly refuses.
        ///.
    CheckCurMode { at: Role, mode: i64 },
    /// G1 / get_professionGroup / CheckProfessionMask
    /// . Static profession-array subset; runtime enum/sub-prof refuse.
    CheckProfession { at: Role, mask: u32 },
    /// G1: Character.data.characterKey ordinal equality.
    FilterCharacterKey { at: Role, key: Option<String> },
    ///  (token ): GetActionTarget(`_sourceType`) cast to
    /// Character (else / null false); Character.data.evolvePhase == `_phaseLevel`.
    FilterEvolvePhase { at: Role, phase: i64 },
    /// G1 -> BattleUtil.IsCharacter: Character cast AND
    /// profession subset of 0x27f; Token/Trap inheritance alone is insufficient.
    IsCharacter { at: Role },
    /// [STUB CheckCharacterInBornState] The existing Character FSM BORN state.
    CharacterInBornState { at: Role },
    /// T10b (`1024`) Nodes.IsMimicEnemy.Execute
    /// (+0x10 `_targetType`): target = GetActionTarget(`_targetType`), none
    /// -> false; only in a RoguelikeGameMode (`get_gameModeType` case 0x9b9
        /// and then `RoguelikeBattleUtil.CheckIsMimicEnemy` = the
    /// target's `Entity.get_id` is a member of the topic's gameConst
    /// `mimicEnemyIds` (`data/roguelike_retain.json`, the same table the K3
    /// retain branch reads). The leading `isinst` of the target is read as
    /// "a registered unit" 假设：; its class pointer is unresolved
    /// and the node's only shipped use (buff template `vultres_t`, target
    /// BUFF_OWNER under an enemy-only aura) cannot tell Entity from Enemy.
    IsMimicEnemy { at: Role },
    /// T10b (`2048`) Nodes.InterruptAbility.Execute
    /// (+0x10 `_ownerType`, +0x18 `_abilityName`, +0x22 `_emitAttackFinishOnly`,
    /// +0x21 `_stopAffect`, +0x23 `_useCurrentAbility`, +0x24
    /// `_useBlackboardCardUidAsOwner`): owner = GetActionTarget(`_ownerType`),
    /// none -> false; the ability named `_abilityName`
    /// (`Entity.TryFindFirstAttachedAbility`) found -> InterruptIfNot
    /// (+0x380 -> slot36 ->, virtual-dispatch) and its result. T13b also
    /// hosts the compiled CommonAnimated lifecycle; the older infinite
    /// ActiveAbilityWrapper path detaches its wrapped abilities.
    /// Current/context/card/emit-only and blackboard names still refuse.
    InterruptAbility { owner: Role, name: String },
    ///  L111-144: _stopAffect invokes slot41 then returns true, even
    /// when the ability is idle. Runtime requires a real translated Host.
    StopAffectAbility { owner: Role, name: String },
    /// G1: actual target, motion mask, optional alive/type checks;
    /// apply-way and target/motion-free getter options remain whole refusals.
    IfTarget { at: Role, motion: u32, alive: bool, unit_type: Option<u8>, target_free: bool },
    /// G1 -> MathUtil.IsZero(FP), missing key defaults FP0.
    BlackboardZero { value: BbRef },
    /// G1 -> Attributes.OverwriteRawData (refresh true).
    OverwriteRawAttribute { at: Role, attr: crate::attributes::Attr, value: BbRef },
    /// G1 Nodes.AssignAttributeToBB.Execute / Blackboard.Assign(FP)
    /// . Context blackboard slot, actual target Attributes.GetValue,
    /// optional scale GetFpOrDefault(key,1), FP multiply then native AsFloat.
    BbAssignAttribute { at: Role, attr: crate::attributes::Attr, scale: Option<BbRef>, out: u8 },
    /// : EnsureKey, target Attributes.GetRawValue, SetFP.
    /// Reads raw data rather than the final attribute modifier cache.
    BbAssignRawAttribute { at: Role, attr: crate::attributes::Attr, out: u8 },
    /// G1 Nodes.FilterByExecuteBlackboardValue: reads the EXECUTE
    /// blackboard, without resolving an action target or another buff.
    FilterExecuteBb { left: BbRef, right: Option<BbRef>, value: Fp, cmp: Cmp },
    /// G1 Nodes.FinishDerivedBuffById -> Buff.FinishDerivedBuff
    /// . The original derived list remains attached after marking.
    FinishDerivedById { key: Option<String>, decrement: bool },
    /// ; supported parent modifier cache is non-stack/uncapped.
    AttributeByBuffCount { at: Role, attr: crate::attributes::Attr, formula: u8, max: i32, key: String, value: BbRef, one_min: bool, out: Option<u8> },
    RemainingRatioAttribute { attr: crate::attributes::Attr, formula: u8, inversed: bool, end_time: Fp, value: BbRef },
    /// C21 (`1`) Nodes.BlackboardAdd.Execute (rule-spec
    /// spec; +0x10 `_blackboardKey`, +0x18 `_blackboardKeyFromBb`, +0x20
    /// `_addition`, +0x28 `_additionKey`, +0x30 `_isFloat`, +0x38 `_outputKey`,
    /// +0x40 `_maxKey`): key = `_GetBlackboardKeys` (bb string
    /// `_blackboardKeyFromBb`, default `_blackboardKey`; resolved at compile);
    /// no blackboard or an empty key -> false. Int: v = GetIntOrDefault(key,
    /// 0) + (additionKey ? GetIntOrDefault(additionKey, `_addition`):
    /// `_addition`); with `_maxKey` m = GetIntOrDefault(maxKey, v), m <= v ->
    /// v = m; float likewise with GetFloatOrDefault. Assign(`_outputKey` or
    /// key, (float)v); true.
    BbAdd { key: BbRef, add: Option<BbRef>, addition: i32, max: Option<BbRef>, out: u8, float: bool },
    /// C21 (`1`) Nodes.ModifyBlackboard.Execute (+0x10
    /// `_blackboardKeys`, +0x18 `_fromBlackboardKeys`, +0x20 `_value`, +0x24
    /// `_addBasedOriginValue`, +0x25 `_checkFromBlackboardValue`): empty key ->
    /// false; `_checkFromBlackboardValue` and the from key missing -> false;
    /// from key set and TryGetFP(from) -> v = that FP (+ FP(GetFloatOrDefault(
    /// key, 0)) when `_addBasedOriginValue`), Assign(key, v); otherwise
    /// Assign(key, `_value`); true.
    BbModify { key: u8, from: Option<BbRef>, value: f32, add_based: bool, check_from: bool },
    /// C21 (`1`) Nodes.AssignValueToBB.Execute (+0x10
    /// `_blackboardKey`, +0x18 `_value`, +0x20 `_copyFromKey`, +0x28
    /// `_assignString`): empty key -> false; v = `_copyFromKey` ?
    /// GetFloatOrDefault(copy, `_value`): `_value`; Assign(key, v); true
    /// (`_assignString` refuses).
    BbAssign { key: u8, copy: Option<BbRef>, value: f32 },
    /// C21 (`1`) Nodes.CalculateBlackboardValueViaParams.Execute
    ///  (+0x10 `_inputKey`, +0x18 `_outputKey`, +0x20
    /// `_multiplyParamKey`, +0x28 `_dividedParamKey`, +0x30 `_useRemainder`,
    /// +0x38 `_addParamKey`, +0x40 `_minusParamKey`, +0x48 `_minValueKey`, +0x50
    /// `_maxValueKey`, +0x58 `_finalAbs`, +0x59 `_finalCeil`, +0x5a
    /// `_finalFloor`, +0x5b `_finalRound`, +0x5c `_useAbilityBlackboard`):
    /// input missing or empty output -> false; x = input (float), m = mul key
    /// or 1, d = div key or 1; d > 0 -> x = rem ? fmod(x m, d): x m / d, +
    /// add (if != 0), - minus (if != 0), abs, ceil, floor, round (half to
    /// even), min key: x <= min -> min, max key: max <= x -> max,
    /// Assign(output, x); d <= 0 assigns nothing; true. Float arithmetic.
    /// The ceil / floor casts are read as Mathf.CeilToInt / FloorToInt (the
    /// spec shows the int conversion only). `_useAbilityBlackboard`
    /// refuses.
    BbCalc { input: BbRef, out: u8, mul: Option<BbRef>, div: Option<BbRef>, add: Option<BbRef>, minus: Option<BbRef>, min: Option<BbRef>, max: Option<BbRef>, rem: bool, abs: bool, ceil: bool, floor: bool, round: bool },
    /// C21 (`1`) Nodes.FilterByBlackboardValue.Execute
    /// with a run-time operand: target none -> false; cmp(GetFpOrDefault(key,
    /// 0), `_anotherKeyToCompare` ? GetFpOrDefault(another, `_valueToCompare`)
    /// : `_valueToCompare`).
    FilterBbRt { at: Role, left: BbRef, right: Option<BbRef>, value: Fp, cmp: Cmp },
    /// C21 (`2`) Nodes.FixedValueDamage.Execute (fields
    /// per rule-symbols: +0x10 `_damageType`, +0x18 `_damageKey`, +0x20
    /// `_atkScaleKey`, +0x28 `_ignoreForSp`, +0x2c `_attackType`, +0x30
    /// `_skipModifierEvent`, +0x31 `_considerUnhurtable`, +0x32
    /// `_noSourceDamage`, +0x34 `_targetType`, +0x3a `_multiplierByKey`,
    /// +0x40 `_multiplierKey`, +0x48 `_damageSourceType`, +0x4c
    /// `_damageTargetType`, +0x50 `_triggerOnCalculateDamage`): t =
    /// GetActionTarget(`_targetType`), d = (`_damageTargetType`), s =
    /// (`_damageSourceType`); t or d none -> false; v = GetFpOrDefault(key,
    /// 0) (x FP(GetFloatOrDefault(mul key, 1)) when `_multiplierByKey`),
    /// scale = GetFpOrDefault(atk scale key, 1); the packet is made against
    /// t (NoSource when s is none or `_noSourceDamage`, else WithSource with
    /// / without ON_CALCULATE_DAMAGE) and applied to d; returns the
    /// ApplyModifier result. `src` None = the NoSource form.
    FixedDamage { attack_type: Option<crate::damage_context::SourceAttackType>, at: Role, dst: Role, src: Option<Role>, value: BbRef, mult: Option<BbRef>, scale: BbRef, dtype: DamageType, calc: bool, skip: bool, unhurtable: bool, ignore_for_sp: bool },
    EnvironmentFixedDamage { attack_type: Option<crate::damage_context::SourceAttackType>, at: Role, dst: Role, src: Option<Role>, value: BbRef, mult: Option<BbRef>, scale: BbRef, dtype: DamageType, calc: bool, skip: bool, unhurtable: bool, ignore_for_sp: bool },
    /// C21 (`2`) Nodes.DamageViaMaxHpRatio.Execute
    /// (+0x10 `_targetType`, +0x14 `_getMaxHpFromTarget`, +0x18
    /// `_damageType`, +0x20 `_ignoreForSp`, +0x28 `_skipModifierEvent`,
    /// +0x29 `_multiplyByKey`, +0x30 `_multiplierKey`, +0x38
    /// `_noSourceDamage`): t none -> false; max hp of t (of the snapshot
    /// source when `_getMaxHpFromTarget`, sic) x GetFpOrDefault("hp_ratio",
    /// 0) (x FP(GetIntOrDefault(mul key, 1))), the snapshot source as the
    /// packet source (NoSource when none or `_noSourceDamage`; never
    /// ON_CALCULATE_DAMAGE), applied to t.
    MaxHpDamage { attack_type: Option<crate::damage_context::SourceAttackType>, undeadable:bool, at: Role, hp_from_source: bool, ratio: BbRef, mult: Option<BbRef>, no_source: bool, dtype: DamageType, skip: bool, ignore_for_sp: bool },
    /// [STUB DamageViaCurHpRatio] Same ordinary damage packet, based on current HP.
    CurHpDamage { attack_type: Option<crate::damage_context::SourceAttackType>, undeadable:bool, at: Role, hp_from_source: bool, ratio: BbRef, mult: Option<BbRef>, no_source: bool, dtype: DamageType, skip: bool, ignore_for_sp: bool },
    /// C21 (`2`) Nodes.HealViaDamage.Execute (+0x10
    /// `_filterModifierCancelled`, +0x14 `_healType` FIXED 0 / DAMAGE_SCALE
    /// 1): the context modifier; cancelled and filtered -> false; a damage
    /// modifier heals the snapshot source by value x GetFpOrDefault(
    /// "heal_scale", 0) (DAMAGE_SCALE) or GetFpOrDefault("value", 0)
    /// (FIXED) when > 0 (CalculateHeal at scale 1, Modifier.NewHeal source =
    /// target = the snapshot source); true. `scale` None = FIXED.
    HealViaDamage { scale: Option<BbRef>, value: BbRef, filter_cancelled: bool },
    /// C21 (`2`) Nodes.ApplyElementDamage.Execute /
    /// CreateElementDamageModifier (+0x10 `_elementDamageType`,
    /// +0x14 `_sourceType`, +0x18 `_isFixedEpDamage`, +0x20
    /// `_fixedEpDamageKey`, +0x28 `_fixedEpDamage`, +0x2e
    /// `_multiplyWithBuffValidStackCnt`, +0x30 `_buffKey`, +0x38
    /// `_buffSourceType`, +0x3c `_targetType`, +0x48 `_fixedEpDamageScale`,
    /// +0x50 `_epDamageScale`): target none (or source none) -> false;
    /// fixed: CalculateElementDamage(max(GetFpOrDefault(key, FP(fixed)), 0),
    /// target) x GetFpOrDefault(fixed scale key, 1) when the key is set;
    /// else ratio = GetFpOrDefault(`_epDamageScale`, 0) (x max(0, valid
    /// stack count of `_buffKey` on `_buffSourceType`)),
    /// CalculateElementDamage(source atk x ratio x 1, target); the element
    /// modifier is applied to the target.
    ElementDamage { src: Role, at: Role, element: u8, fixed: Option<(BbRef, Fp, Option<BbRef>)>, ratio: BbRef, stack: Option<(Role, String)> },
    /// [STUB ApplyElementDamage] Fixed environmental damage has no actor.
    EnvironmentElementDamage { at: Role, element: u8, fixed: (BbRef, Fp, Option<BbRef>) },
    /// [STUB ApplyElementDamage] Ratio uses the source enemy's real host ATK.
    EnemyHostElementDamage { src: Role, at: Role, element: u8, fixed: Option<(BbRef, Fp, Option<BbRef>)>, ratio: BbRef, stack: Option<(Role, String)> },
    /// C21 (`4`) Nodes.ConsumeTrySetHpZeroModifier.Execute
    ///  (+0x10 `_blockThisHpSet`, +0x11
    /// `_dontConsumeWhenUndeadable`): the context modifier is a TrySetHpZero
    /// one (targetType 8) and not cancelled, else false; with
    /// `_dontConsumeWhenUndeadable` an undeadable BUFF_OWNER -> false (no
    /// UNDEADABLE source compiles in M1); the modifier's delta (+0x38) <-
    /// 0 (`_blockThisHpSet`) or its finalDelta; Cancel; true.
    ConsumeHpZero { block: bool, dont_when_undeadable: bool },
    /// C21 (`4`) Nodes.IsConsumerOfTrySetHpZeroModifier.Execute
    /// : the context consumer buff (snapshot +0xe8) is the
    /// context buff (+0x10).
    IsConsumerHpZero,
    /// C21 (`8`) Nodes.CheckHasSp.Execute (+0x10
    /// `_ownerType`, +0x14 `_checkHasSp`, +0x18 `_checkKey`, +0x20
    /// `_condType`): no context buff -> false; entity =
    /// GetActionTarget(`_ownerType`) (none -> false); returns
    /// cmp(entity.sp, FP(bb.GetIntOrDefault(`_checkKey`, `_checkHasSp`))).
    CheckHasSp { at: Role, cmp: Cmp, value: Fp },
    /// C21 (`8`) Nodes.FilterByTargetSpRatio.Execute
    /// (+0x10 `_targetType`, +0x14 `_condType`, +0x18 `_spRatio`): target
    /// none -> false; cmp(Entity.spRatio (: Clamp01(sp / maxSp)),
    /// bb.GetFpOrDefault("sp_ratio" -- literal, FP(`_spRatio`))).
    FilterSpRatio { at: Role, cmp: Cmp, value: Fp },
    /// C21 (`8`) Nodes.ModifySp.Execute: target =
    /// GetActionTarget(`_targetType`) (none -> false); unless
    /// `_dontCheckSpType`, `_spMask` & the target's SpController spType == 0
    /// -> false; the value (`SpVal`), negated with `_isMinis`; Modifier.NewSp
    /// applied by Entity.ApplyModifier with force = bb.GetBoolOrDefault(
    /// "force_flag" -- literal, `_forceFlag`); returns its result.
    ModifySp { at: Role, mask: Option<u32>, val: SpVal, minus: bool, force: bool, dont_show_ui: bool },
    /// [STUB ClearCharacterSp] Extinguish text: clear the actual Character SP controller.
    ClearCharacterSp { at: Role, force: bool },
    /// C21 (`32`) Nodes.CheckUnitInAttackState.Execute
    ///  (+0x10 `_ownerType`, +0x14 `_isUnset`): the target as a
    /// Unit (none -> false); `_isUnset` XOR virtual hook = slot 154
    /// `get_isInAttackState` (Enemy / Character:
    /// stateMachine (+0x38) current state (+0x48) == 2 ATTACK).
    CheckInAttackState { at: Role, unset: bool },
    /// C26 (`1`) Nodes.TriggerAbilityUseSelector.Execute
    ///  (+0x10 `_sourceType`, +0x14 `_targetType`, +0x18
    /// `_abilityName`, +0x20 `_excludeTarget`, +0x24 `_excludeTargetType`,
    /// +0x28 `_checkCanUseAbilityFlag`, +0x29 `_returnFalseIfNoTarget`):
    /// owner = GetActionTarget(`_sourceType`) as Entity and target =
    /// GetActionTarget(`_targetType`), either none -> false; the ability
    /// named `_abilityName` on the owner (Entity.TryFindFirstAttachedAbility
    /// , by searchName), none -> false; its selector's
    /// FindTargets(target) and each found unit gets CastToTarget(t, 0,
    /// true) (virtual hook, AbilityStandard.CastToTarget: an
    /// ability that cannot cast -- casting -- returns false); returns
    /// !`_returnFalseIfNoTarget` || a target was found. M1: enemy-owned
    /// buffs, the named ability a compiled HostLink (component.rs) of the
    /// same prefab; `_checkCanUseAbilityFlag`, `_excludeTarget` and a
    /// blackboard name refuse.
    TriggerUseSelector { owner: Role, target: Role, name: String, ret_false: bool },
    /// C26 (`1`) Nodes.IsSummonerAlive.Execute:
    /// `_token` = GetActionTarget as Enemy (not an enemy -> false); hostUid
    /// 0 -> false; true when a valid live unit has uid == hostUid.
    IsSummonerAlive { at: Role },
    /// C26 (`2`) Nodes.Dice.Execute:
    /// BattleRandomWrapper.Dice(bb.GetFpOrDefault(`_probKey`, 0)) (the
    /// battle random stream, `Battle::roll`).
    Dice { p: Fp },
    ///  C55-65 reads the current blackboard, including writes made
    /// by AssignBuffBlackboardFromOthers earlier in this action list.
    DiceValue { p: BbRef },
    /// C26 (`2`) Nodes.CreateBuffToCertainSideUnits.Execute
    ///  / GatherBuffs (+0x10 `_sideMask`, +0x18
    /// `_buff`, +0x20 `_isDerivedBuff`, +0x21 `_noSource`, +0x22
    /// `_finishDerivedBuffIfParentFinish`): no context buff and not
    /// `_noSource` -> false; every unit of the absolute side `_sideMask`
    /// (BattleController.GetUnitsBySingleSide; `enemy` = ENEMY) gets
    /// Entity.AddBuff(copy of the context blackboard, source = the context
    /// buff's source), derived as CreateBuff; returns true.
    /// [STUB CreateBuffToCertainSideUnits] `_noSource` keeps an absent source.
    CreateBuffSide { buffs: [Result<ChildBuff,String>;2], enemy: bool, no_source: bool, derived: bool, finish_if_parent_done: bool },
    /// T07a (`ds2` block 3) Nodes.CreateBuffToUnitInCurrentMapLayer.Execute
    ///  (+0x10 `_source`, +0x18 `_targetOptions`, +0x78 `_buff`):
    /// source = GetActionTarget(`_source`); the snapshot's SOURCE must exist
    /// (param_4+0x10 != 0) and the target must resolve, else false.
    /// TargetOptions.Init /43 initialises the options against that
    /// source (`m_sourceSide` / `m_sourcePlayerSideMask`), then a
    /// UnitManager.allUnits enumeration (UnitManager +0x10) keeps the units
    /// that pass it -- i.e. the units on the source's map layer (playerSide)
    /// -- and `_AddBuff(source, unit, snapshot, blackboard)` adds `_buff`
    /// bound to a copy of the context blackboard; true when at least one
    /// candidate exists (the loop's own return). `_AddBuff `
    /// body is missing (need-bodies), so the application follows
    /// CreateBuff's AddBuff path 假设：; the layer filter is
    /// target playerSide == source playerSide 假设：.
    CreateBuffLayer { source: Role, buffs: [Result<ChildBuff,String>;2], filter: crate::component::TargetFilter },
    /// C26 (`2`) Nodes.FinishBuffsById with
    /// `_checkBuffSource` (Execute ): target =
    /// GetActionTarget(`_targetType`) (none -> false), source =
    /// GetActionTarget(`_sourceType`); a source -> Entity.
    /// RemoveBuffsByBuffSource(target, source, `_buffKey`,
    /// `_alsoClearNullSource`): the key's instances whose source is it
    /// finish; returns true (`_alsoClearNullSource` / `_decCntIfStack`
    /// refuse).
    FinishBuffsBySource { at: Role, key: String, by: Role },
    /// C26 (`2`) Nodes.AssignBuffBlackboardFromOthers.Execute
    ///  (+0x10 `_targetType`, +0x18 `_blackboardKey`, +0x20
    /// `_valueKey`, +0x28 `_buffKey`, +0x30 `_filterBuffSource`, +0x34
    /// `_sourceType`): target none or a key empty -> false; the target's
    /// first `_buffKey` buff (GetFirstBuffByKey); found -> the context
    /// blackboard's `_blackboardKey` (run-time slot `slot`) = that buff's
    /// `_valueKey` when it carries a number, else 0; returns true. The
    /// other buff's value is its bound value (`CBuff::peek`).
    /// `_filterBuffSource` refuses.
    AssignBbOthers { at: Role, slot: u8, key: String, value_key: String, dynamic: bool, filter_source: Option<Role> },
}

/// C21: the ModifySp amount (fields +0x14 `_modifyByRatio`, +0x18
/// `_modifyRatio`, +0x1c `_modifyByRatioBasedOnCurSP`, +0x1d
/// `_modifyBySpCost`, +0x28 `_modifyValue`, +0x30 `_spString`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpVal {
    /// RoundToInt(FP(maxSp) x bb.GetFpOrDefault(key, FP(`_modifyRatio`))).
    MaxRatio(Fp),
    /// RoundToInt(sp x bb.GetFpOrDefault(key, FP(0))).
    CurRatio(Fp),
    /// The SpController spCost.
    Cost,
    /// bb.GetIntOrDefault(key, `_modifyValue`).
    Int(i64),
}

/// Native profession bits of the represented Character.data declarations.
/// Unknown strings are unsupported, never silently NONE. ALL's serialized
/// alias is not accepted until its original enum constant is resolved.
pub fn source_profession_bit(p:&str)->Option<u32> {
    match p {"NONE"=>Some(0),"WARRIOR"=>Some(1),"SNIPER"=>Some(2),"TANK"=>Some(4),"MEDIC"=>Some(8),"SUPPORT"=>Some(16),"CASTER"=>Some(32),"SPECIAL"=>Some(64),"TOKEN"=>Some(128),"TRAP"=>Some(256),"PIONEER"=>Some(512),_=>None}
}

/// `_condType` comparators (target value on the left).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmp {
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
}

impl Cmp {
    /// MathUtil.GetCompareFuncFP @0950f920,.cctor:
    /// LT/LE/GT/GE delegate to 0950ebb0/ec5c/e944/eb04; Equals to
    /// 0950f418. Epsilon is FP.One / 100000 (FP.cctor +0x78), raw42950.
    /// LE/GE still use strict primitive < / > after adding/subtracting eps.
    pub fn test_source(self, a: Fp, b: Fp, source: bool) -> bool {
        if !source { return self.test(a,b); }
        let e=Fp::from_raw(42_950);
        match self {
            Self::Lt=>a < b-e, Self::Le=>a < b+e,
            Self::Gt=>a > b+e, Self::Ge=>a > b-e,
            Self::Eq=>(a-b).abs() < e,
        }
    }
    pub fn test(self, a: Fp, b: Fp) -> bool {
        match self {
            Cmp::Lt => a < b,
            Cmp::Le => a <= b,
            Cmp::Gt => a > b,
            Cmp::Ge => a >= b,
            Cmp::Eq => a == b,
        }
    }
}

impl Op {
    /// `ActionNode.executeCondition` (see the module doc).
    pub fn exec_condition(&self) -> u8 {
        match self {
            Op::IfNot => 2,
            Op::AlwaysNext => 0,
            _ => 1,
        }
    }
}

/// A CreateBuff child buff, bound at compile; compared by key (Op equality
/// is for tests).
#[derive(Clone, Debug)]
pub struct ChildBuff(pub std::sync::Arc<crate::component::CBuff>);

impl Op {
    pub(crate) fn child_buffs(&self) -> Vec<&ChildBuff> {
        match self {
            Op::EmitProjectile{stop:Some(plan),..}=>plan.buffs.iter().collect(),
            Op::AoeDamage{buffs,..}=>buffs.iter().collect(),
            Op::TileSpatialNode(plan)=>match &**plan{crate::enemy_tile_spatial_nodes::Plan::NoSourceBuff{buffs,..}=>buffs.iter().filter_map(|b|b.as_ref().ok()).collect(),_=>vec![]},
            Op::EnvironmentTile(plan)=>match &**plan {crate::enemy_environment_tile_condition_hosts::Plan::Loop{body,..}=>body.iter().flat_map(Op::child_buffs).collect(),_=>vec![]},
            Op::BuffLifecycle(plan)=>plan.buffs(),
            Op::TileDeployment(plan)=>plan.buffs(),
            Op::TemplateSummon(plan)=>match &**plan{crate::enemy_template_summon_action_hosts::Node::Apopsis(spec)=>spec.buffs.iter().collect(),crate::enemy_template_summon_action_hosts::Node::TileBinding{buff:Some(buff),..}=>vec![buff],_=>vec![]},
            Op::AttackPayload(plan)=>match &**plan{crate::enemy_attack_payload_hosts::Node::AuraProjectile{buffs,..}=>buffs.iter().collect(),_=>Vec::new()},
            Op::CastingCleanup(plan)=>plan.buffs(),
            Op::CastingCard(plan)=>match &**plan{crate::enemy_casting_card::Plan::Area{buff,..}=>vec![buff],_=>Vec::new()},
            Op::CreateBuff {buff,..} | Op::CreateBuffStacked {buff,..} | Op::BuffViaSelector {buff:Some(buff),..} => vec![buff],
            Op::CreateBuffSide {buffs,..} | Op::CreateBuffLayer {buffs,..} => buffs.iter().filter_map(|b|b.as_ref().ok()).collect(),
            _ => Vec::new(),
        }
    }
}

impl PartialEq for ChildBuff {
    fn eq(&self, o: &Self) -> bool {
        self.0.key == o.0.key
    }
}

/// Unit.OnInit L45-60 activates the initial mode before birth;
/// Entity.OnBorn L50-54 emits Born before Unit.OnBorn
/// L37-48 registers/attaches common and root-dynamic abilities and emits
/// PostBorn. Character.OnBorn has a later derived attachment tail.
/// Ordinary birth callers host these stages separately. Only calls without
/// the producing phase retain a lifecycle refusal.
pub(crate) const OWNER_POST_BORN_HOST_GAP: &str =
    "ON_OWNER_POST_BORN: Unit.OnBorn 0x06012f86 requires Entity.OnBorn -> registration -> common/root-dynamic attachment before PostBorn";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Graph {
    pub disable_on_status: Vec<i32>,
    pub before_fall: Vec<Op>,
    pub before_exit_unbalanced: Vec<Op>,
    /// [STUB ON_OWNER_BEFORE_DEAD] The lethal attack's actual killer is SOURCE.
    pub before_dead: Vec<Op>,
    pub ability_finish: Vec<Op>,
    pub bound_strings: Vec<(String,String)>,
    pub before_disappear: Vec<Op>,
    /// [STUB ON_BEFORE_APPEAR] The ordinary hidden-to-visible transition.
    pub before_appear: Vec<Op>,
    /// [STUB ON_ABNORMAL_FLAG_DIRTY] Literal status callback, kept separate
    /// from the native wrapper's event argument table.
    pub abnormal_dirty: Vec<Op>,
    /// [STUB AbnormalAnti] Enabled owner Buffs reject and remove matching
    /// ordinary status Buffs for their exact lifetime.
    pub literal_anti: u32,
    pub literal_durable: bool,
    pub before_target_modifier: Vec<Op>,
    pub ability_spell: Vec<Op>,
    pub events: Vec<(Ev, Vec<Op>)>,
    pub ability_events_hosted:bool,
    /// ON_BUFF_TRIGGER timing from the buff data: (first delay, interval);
    /// set by `component::bind_buff`.
    pub trigger: Option<(Fp, Fp)>,
    /// C10: a finite trigger count (Buff.Reset count > 0): OnTrigger
    /// decrements it after the actions, Buff.OnTick stops at 0; None =
    /// unlimited. Set by `component::bind_buff`.
    pub trigger_count: Option<u32>,
    /// C21 (`1`): the run-time blackboard of an instance (one
    /// slot per key its family writes, `RtFamily`); empty = none. Set by
    /// `component::bind_buff`.
    pub rt: Vec<RtInit>,
    /// Names of the family slots, needed when another buff reads this instance.
    pub rt_keys: Vec<String>,
}

/// C21: a run-time blackboard slot's start value: the bound value (own
/// data, else the creator's; None = missing) and whether the buff data
/// itself carries the key (a CreateBuff child keeps an own value, else it
/// takes the parent instance's run-time value) 假设：
///.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RtInit {
    pub init: Option<f32>,
    pub own: bool,
}

/// C21: a blackboard operand of a run-time node: a run-time slot of the
/// context buff, or a value bound at compile (None = the key is missing).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BbRef {
    Rt(u8),
    Lit(Option<f32>),
}

/// C21 run-time blackboard family of the buff tree being bound: the keys
/// its templates write (`rt_write_keys`), the first compile-time read of
/// one of them (`violation`), and whether reads are run-time reads now.
#[derive(Debug, Default)]
pub struct RtFamily {
    pub keys: Vec<String>,
    /// Read slots do not make an authored constant mutable. Only actual
    /// writer nodes invalidate a compile-time read of the same key.
    pub writes: Vec<String>,
    /// C26: the `_valueKey`s the family's AssignBuffBlackboardFromOthers
    /// nodes read off other buffs, and the buff keys the family creates
    /// (CreateBuff / CreateBuffs / CreateBuffById / CreateBuffToCertainSideUnits).
    pub peek: Vec<String>,
    pub created: Vec<String>,
    pub violation: Option<String>,
    pub allow: u32,
}

thread_local! {
    static RT: std::cell::RefCell<Option<RtFamily>> = const { std::cell::RefCell::new(None) };
}

/// C21: the writer node kinds and the key field each writes.
pub const RT_WRITERS: &[&str] = &["Act46SideAssignAvalancheAreaIndexToBB","AssignEnemyLastMoveDirectionToBB","AssignDirectionToBB","Act35SideAssignGemsCountToBlackboard","AssignGoldToBlackboard","AssignNearestReachableTileToBB","AssignModifierValueIntoBlackboard","AssignGiantBossColRangeToBB","AssignLocationPosToBlackboard","AssignUidToBlackBoard","AssignGlobalBlackboardToBlackboard","AssignCardRemainingCntToBlackboard","AssignAttributeAsDynamicVarToBB","AssignBuffExistingTimeIntoBlackboard", "LegionModeOnlyAssignCardCntToBB", "RecordCurrentHpRatio", "BlockDamage", "AssignGridPositionToBlackboard", "AssignMapPositionToBlackboard", "AssignTraceTargetPosToBBBySelector", "AssignHpRatioToBB", "HpRatioTrigger", "MarkCurrentHpRatio", "AssignBuffBlackboardFromAbility", "EnsureBlackboardDefaultValue", "ModifyAbilityBlackboard", "AddBuffBlackboard", "DamageScale", "AssignRootTileToBB", "AssignPlayTimeToBB", "AssignBuffBlackboard", "Act31SideAssignAreaPolluteValueToBB", "AssignBuffCountIntoBlackboard", "AttributeModifierWithCertainBuffCount", "AssignAttributeToBB", "AssignAttributeRawDataIntoBlackboard", "BlackboardAdd", "ModifyBlackboard", "AssignValueToBB", "CalculateBlackboardValueViaParams", "AssignBuffBlackboardFromOthers", "AssignCurrentBlockVolumnToBB"];

fn nonempty(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| !s.is_empty())
}

/// C21: keys the node list / template tree under `v` writes (writer nodes;
/// CreateBuff children's templates, a `loadFromDB` buff's row template).
fn rt_scan(v: &Value, out: &mut Vec<String>, seen: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            if m.contains_key("$type") {
                let c = class_of(v);
                let mut push = |k: Option<&str>| {
                    if let Some(k) = k {
                        if !out.iter().any(|x| x.eq_ignore_ascii_case(k)) {
                            out.push(k.to_string());
                        }
                    }
                };
                match c {
                    "CheckHasEnemyInRange" if v["_assignToBB"]==true=>push(nonempty(&v["_assignBBKey"])),
                    "AssignEnemyLastMoveDirectionToBB"|"AssignDirectionToBB"=>push(nonempty(&v["_blackboardKey"])),
                    "ApplyCacheAtkDamageFromBuff"=>push(Some("__payload_cached_atk")),
                    "AssignAmmoSkillRemainingCountToBB"|"Act44SideAssignRushTimeProgressToBlackboard"|"Act46SideAssignAvalancheAreaIndexToBB"=>push(nonempty(&v["_blackboardKey"])),
                    "AssignBackwardTileToBB"=>{push(Some("row"));push(Some("col"));},
                    "AssignLocationPosToBlackboard"=>{push(Some("location_x"));push(Some("location_y"));},
                    "AssignGlobalBlackboardToBlackboard"=>push(nonempty(&v["_blackboardKey"])),
                    "AssignUidToBlackBoard"=>push(nonempty(&v["_blackBoardKey"])),
                    "AssignHpRatioToBB"=>push(nonempty(&v["_blackboardKey"])),
                    "RecordCurrentHpRatio"=>push(nonempty(&v["_recordKey"])),
                    "MarkCurrentHpRatio" if v["_markInBlackboard"]==true => push(Some("max_hp_ratio")),
                    "HpRatioTrigger"=>{push(Some("hp_ratio_trigger_count"));push(Some("max_hp_ratio"));},
                    "AssignNearestReachableTileToBB"=>{push(Some("row"));push(Some("col"));},
                    "AssignBuffBlackboardFromAbility"=>push(nonempty(&v["_assignedBlackboardKey"])),
                    "EnsureBlackboardDefaultValue"=>{for entry in v["_defaultSettings"].as_array().into_iter().flatten(){push(nonempty(&entry["key"]));}},
                    "ModifyAbilityBlackboard"=>push(nonempty(&v["_blackboardKeys"])),
                    "AddBuffBlackboard"=>push(nonempty(&v["_blackboardKey"])),
                    "AssignRootTileToBB"=>{push(nonempty(&v["_colKey"]));push(nonempty(&v["_rowKey"]));},
                    "AssignGiantBossColRangeToBB"=>{push(nonempty(&v["_minColKey"]));push(nonempty(&v["_maxColKey"]));},
                    "AssignGridPositionToBlackboard"=>{push(nonempty(&v["_gridRowKey"]));push(nonempty(&v["_gridColKey"]));},
                    "AssignMapPositionToBlackboard"=>{push(nonempty(&v["_XKey"]));push(nonempty(&v["_YKey"]));},
                    "AssignTraceTargetPosToBBBySelector"=>{push(nonempty(&v["_traceTargetRowKey"]));push(nonempty(&v["_traceTargetColKey"]));},
                    "BlockDamage" | "AssignAttributeAsDynamicVarToBB" | "SaveHpToDynamicVar"=>push(Some("dynamic")),
                    "AssignCardRemainingCntToBlackboard"=>push(nonempty(&v["_blackboardKey"])),
                    "AssignBuffExistingTimeIntoBlackboard"=>push(nonempty(&v["_extraDurationKey"])),
                    "LegionModeOnlyAssignCardCntToBB"=>push(nonempty(&v["_cardKey"])),
                    "DamageScale"=>push(nonempty(&v["_cachedDeltaValueToBBKey"])),
                    "Act35SideAssignGemsCountToBlackboard" | "AssignGoldToBlackboard" | "AssignPlayTimeToBB" | "AssignBuffBlackboard" => push(nonempty(&v["_blackboardKey"])),
                    "Act31SideAssignAreaPolluteValueToBB" => push(nonempty(&v["_polluteVKey"])),
                    "AssignBuffCountIntoBlackboard" => push(nonempty(&v["_stackCountKey"])),
                    "BlackboardAdd" => push(nonempty(&v["_outputKey"]).or(nonempty(&v["_blackboardKey"]))),
                    "ModifyBlackboard" => push(nonempty(&v["_blackboardKeys"])),
                    "AssignModifierValueIntoBlackboard" | "AssignValueToBB" => push(nonempty(&v["_blackboardKey"])),
                    "AssignAttributeToBB" => push(nonempty(&v["_blackboardKey"])),
                    // A6 g9c: Execute 109a960 Blackboard.Assign(`_blackboardKey`).
                    "AssignCurrentBlockVolumnToBB" => push(nonempty(&v["_blackboardKey"])),
                    "AssignAttributeRawDataIntoBlackboard" => push(nonempty(&v["_blackBoardKey"])),
                    "AttributeModifierWithCertainBuffCount" if v["_writeModifyValueToBB"]==true => push(nonempty(&v["_writeToBBKey"])),
                    "CalculateBlackboardValueViaParams" => push(nonempty(&v["_outputKey"])),
                    "CreateBuffUseAbilitySelector" if v["_assignTargetCntToBB"]==true => push(Some("cnt")),
                    // C26 (`2`).
                    "AssignBuffBlackboardFromOthers" => push(nonempty(&v["_blackboardKey"])),
                    // C28: fan-only writers (the door decides, `fan_only::rt_write`).
                    c if crate::fan_only::rt_write(c, v).is_some() => push(crate::fan_only::rt_write(c, v)),
                    _ => {}
                }
            }
            if let Some(t) = nonempty(&v["templateKey"]) {
                rt_scan_template(t, out, seen);
            }
            if v["loadFromDB"] == true {
                if let Some(row) = nonempty(&v["buffKey"]).and_then(|k| crate::prefab::get().db_buffs.get(k)) {
                    rt_scan_template(&row.template, out, seen);
                }
            }
            for x in m.values() {
                rt_scan(x, out, seen);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| rt_scan(x, out, seen)),
        _ => {}
    }
}

fn rt_scan_template(t: &str, out: &mut Vec<String>, seen: &mut Vec<String>) {
    if t.is_empty() || seen.iter().any(|x| x == t) {
        return;
    }
    seen.push(t.to_string());
    if let Some(body) = crate::prefab::template_body(t) {
        rt_scan(&body["eventToActions"], out, seen);
    }
}

/// [STUB Blackboard] Filters may read values supplied at attach or by
/// another event. Allocate their slots without labelling every read a write.
fn rt_read_scan(v:&Value,out:&mut Vec<String>,seen:&mut Vec<String>) {
    match v {
        Value::Object(m)=>{
            let mut push=|key:Option<&str>|{if let Some(key)=key {if !out.iter().any(|k|k.eq_ignore_ascii_case(key)){out.push(key.into());}}};
            match class_of(v) {
                "Act46SideAddAreaSP"=>push(nonempty(&v["_valueKey"])),
                "Act46SideOnEnemyInteractWithAvalancheArea"=>push(nonempty(&v["_areaIndexKey"])),
                "Dice"=>push(nonempty(&v["_probKey"])),
                "AtkScaleUp"=>push(nonempty(&v["_atkScaleKey"])),
                "CheckHasEnemyInRange"=>{push(nonempty(&v["_countKey"]));if v["_checkRadius"]==true{push(Some("range_radius"));}},
                "IsBlackboardEqualWithFloat"=>push(nonempty(&v["_var"])),
                "FilterByBlackboardValue" if v["_anotherBuff"]!=true=>{push(nonempty(&v["_blackboardKey"]));push(nonempty(&v["_anotherKeyToCompare"]));},
                // [STUB CalculateBlackboardValueViaParams] Operands may be
                // assigned by a sibling Buff (e.g. shield divide_value). They
                // need live slots even when this template never writes them.
                "CalculateBlackboardValueViaParams"=>for field in ["_inputKey","_multiplyParamKey","_dividedParamKey","_addParamKey","_minusParamKey","_minValueKey","_maxValueKey"] {push(nonempty(&v[field]));},
                "SetBuffLifeTimeAndRemainingTime" if crate::fan_only::kind_hosted("SetBuffLifeTimeAndRemainingTime") => push(nonempty(&v["_lifeTimeKey"])),
                "FilterByBuffStackCount"=>push(nonempty(&v["_stackCountKey"])),
                "SwitchMode" if v["_loadModeFromBlackboard"]==true=>push(Some("mode")),
                _=>{},
            }
            if let Some(template)=nonempty(&v["templateKey"]) {rt_read_scan_template(template,out,seen);}
            if v["loadFromDB"]==true {
                if let Some(row)=nonempty(&v["buffKey"]).and_then(|k|crate::prefab::get().db_buffs.get(k)){rt_read_scan_template(&row.template,out,seen);}
            }
            for child in m.values(){rt_read_scan(child,out,seen);}
        },
        Value::Array(a)=>for child in a{rt_read_scan(child,out,seen);},
        _=>{},
    }
}
fn rt_read_scan_template(template:&str,out:&mut Vec<String>,seen:&mut Vec<String>) {
    if template.is_empty()||seen.iter().any(|key|key==template){return;}
    seen.push(template.into());
    if let Some(body)=crate::prefab::template_body(template){rt_read_scan(&body["eventToActions"],out,seen);}
}

/// C26: the AssignBuffBlackboardFromOthers `_valueKey`s and the created buff
/// keys of the node tree under `v` (same walk as `rt_scan`).
fn peek_scan(v: &Value, peek: &mut Vec<String>, created: &mut Vec<String>, seen: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            if m.contains_key("$type") {
                if class_of(v) == "AssignBuffBlackboardFromOthers" {
                    if let Some(k) = nonempty(&v["_valueKey"]) {
                        if !peek.iter().any(|x| x.eq_ignore_ascii_case(k)) {
                            peek.push(k.to_string());
                        }
                    }
                }
                if class_of(v)=="AssignValueToBB" && v["_assignString"]==true {
                    if let Some(key)=nonempty(&v["_copyFromKey"]) {peek.push(key.to_string());}
                }
                if class_of(v)=="AddGlobalBlackboard" && v["_addString"]==true {
                    if let Some(key)=nonempty(&v["_valueBlackboardKey"]) {peek.push(key.to_string());}
                }
                if class_of(v) == "CreateBuffById" {
                    if let Some(k) = nonempty(&v["_buffKey"]) {
                        created.push(k.to_string());
                    }
                }
            } else if let Some(k) = nonempty(&v["buffKey"]) {
                created.push(k.to_string());
            }
            if let Some(t) = nonempty(&v["templateKey"]) {
                peek_scan_template(t, peek, created, seen);
            }
            if v["loadFromDB"] == true {
                if let Some(row) = nonempty(&v["buffKey"]).and_then(|k| crate::prefab::get().db_buffs.get(k)) {
                    peek_scan_template(&row.template, peek, created, seen);
                }
            }
            for x in m.values() {
                peek_scan(x, peek, created, seen);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| peek_scan(x, peek, created, seen)),
        _ => {}
    }
}

fn peek_scan_template(t: &str, peek: &mut Vec<String>, created: &mut Vec<String>, seen: &mut Vec<String>) {
    if t.is_empty() || seen.iter().any(|x| x == t) {
        return;
    }
    seen.push(t.to_string());
    if let Some(body) = crate::prefab::template_body(t) {
        peek_scan(&body["eventToActions"], peek, created, seen);
    }
}

/// C26: the bound values of the family's peek keys for a buff being bound
/// (`CBuff::peek`; empty outside a family).
pub fn peek_values(bb: &dyn Fn(&str) -> Option<f64>) -> Vec<(String, Option<f32>)> {
    let keys: Vec<String> = RT.with(|r| r.borrow().as_ref().map(|f| f.peek.clone()).unwrap_or_default());
    keys.into_iter().map(|k| {
        let v = bb(&k).map(|x| x as f32);
        (k, v)
    }).collect()
}

/// C21: run `f` (the bind of `b`) inside the run-time blackboard family of
/// the outermost bound buff; nested binds (CreateBuff children, database
/// rows) stay in it. Without `1`, or when the tree writes no
/// key, there is no family (every read binds at compile, as before).
pub fn with_rt_family<T>(b: &crate::prefab::PrefabBuff, f: impl FnOnce() -> T) -> T {
    if RT.with(|r| r.borrow().is_some()) {
        return f();
    }
    let mut keys = Vec::new();
    let mut seen = Vec::new();
    let t = if b.load_from_db { crate::prefab::get().db_buffs.get(&b.key).map(|r| r.template.clone()).unwrap_or_default() } else { b.template.clone() };
    rt_scan_template(&t, &mut keys, &mut seen);
    let writes=keys.clone();
    rt_read_scan_template(&t,&mut keys,&mut Vec::new());
    if keys.is_empty() || keys.len() > 250 {
        return f();
    }
    // C26: the peek keys / created buff keys of the same template tree.
    let (mut peek, mut created, mut seen2) = (Vec::new(), Vec::new(), Vec::new());
    peek_scan_template(&t, &mut peek, &mut created, &mut seen2);
    RT.with(|r| *r.borrow_mut() = Some(RtFamily { keys, writes, peek, created, ..Default::default() }));
    let out = f();
    RT.with(|r| *r.borrow_mut() = None);
    out
}

/// C21: the slot of a key actually written by this family. Existing cache
/// and deferred-bind decisions ask this API whether a value mutates.
pub fn rt_index(k: &str) -> Option<u8> {
    RT.with(|r|r.borrow().as_ref().filter(|f|f.writes.iter().any(|key|key.eq_ignore_ascii_case(k))).and_then(|f|f.keys.iter().position(|key|key.eq_ignore_ascii_case(k))).map(|i|i as u8))
}

/// E02: live read storage also includes optional/externally supplied keys.
pub fn rt_read_index(k: &str) -> Option<u8> {
    RT.with(|r| r.borrow().as_ref().and_then(|f| f.keys.iter().position(|x| x.eq_ignore_ascii_case(k)).map(|i| i as u8)))
}

pub(crate) fn rt_live_index(k:&str)->Option<u8> {
    if OWNER_ENEMY.with(|owner|owner.get())==Some(true){rt_read_index(k)}else{rt_index(k)}
}

pub(crate) fn bound_string_values(strings:&dyn Fn(&str)->Option<String>)->Vec<(String,String)>{
    let mut keys=RT.with(|r|r.borrow().as_ref().map(|f|f.peek.iter().chain(f.keys.iter()).cloned().collect::<Vec<_>>()).unwrap_or_default());
    keys.sort();keys.dedup();keys.into_iter().filter_map(|k|strings(&k).map(|v|(k.to_ascii_lowercase(),v))).collect()
}

pub fn rt_keys() -> Vec<String> {
    RT.with(|r| r.borrow().as_ref().map(|f| f.keys.clone()).unwrap_or_default())
}

/// C21: a compile-time read of `k` (the bind's blackboard closure).
pub fn rt_note_read(k: &str) {
    if crate::enemy_passive_blackboard::initial_read(k){return;}
    RT.with(|r| {
        if let Some(f) = r.borrow_mut().as_mut() {
            if f.allow == 0 && f.violation.is_none() && f.writes.iter().any(|x| x.eq_ignore_ascii_case(k)) {
                f.violation = Some(k.to_string());
            }
        }
    })
}

/// C21: run `f` with its blackboard reads taken as run-time reads.
pub fn rt_allow<T>(f: impl FnOnce() -> T) -> T {
    RT.with(|r| {
        if let Some(x) = r.borrow_mut().as_mut() {
            x.allow += 1;
        }
    });
    let out = f();
    RT.with(|r| {
        if let Some(x) = r.borrow_mut().as_mut() {
            x.allow -= 1;
        }
    });
    out
}

/// C21: swap the pending violation (per bind scope).
pub fn rt_swap_violation(v: Option<String>) -> Option<String> {
    RT.with(|r| match r.borrow_mut().as_mut() {
        Some(f) => std::mem::replace(&mut f.violation, v),
        None => None,
    })
}

/// C21: the run-time blackboard start values of a buff of the family.
pub fn rt_inits(bb: &dyn Fn(&str) -> Option<f64>, own: &dyn Fn(&str) -> bool) -> Vec<RtInit> {
    let keys: Vec<String> = RT.with(|r| r.borrow().as_ref().map(|f| f.keys.clone()).unwrap_or_default());
    keys.iter().map(|k| RtInit { init: bb(k).map(|v| v as f32), own: own(k) }).collect()
}

/// C21: an operand: the family slot of `k`, else its bound value.
pub(crate) fn bbref(k: &str, bb: &dyn Fn(&str) -> Option<f64>) -> BbRef {
    match rt_index(k) {
        Some(i) => BbRef::Rt(i),
        None => BbRef::Lit(bb(k).map(|v| v as f32)),
    }
}

pub(crate) fn bbref_live(k:&str,bb:&dyn Fn(&str)->Option<f64>)->BbRef {
    rt_read_index(k).map(BbRef::Rt).unwrap_or_else(||BbRef::Lit(bb(k).map(|v|v as f32)))
}

/// C21: an optional-key operand (null / empty key -> None: the default).
fn bbref_opt(v: &Value, bb: &dyn Fn(&str) -> Option<f64>) -> Option<BbRef> {
    nonempty(v).map(|k| bbref(k, bb))
}

/// C21: the written slot of `k` (it must be a family key).
fn rt_slot(k: &str, what: &str) -> Result<u8, String> {
    rt_index(k).ok_or_else(|| format!("{what} {k}: not a run-time blackboard key"))
}

/// C9 bit of an event in `Battle.graph_ev_mask`.
pub const fn ev_bit(ev: Ev) -> u64 {
    1 << (ev as u32)
}

impl Graph {
    /// Activate the live cancellation lane only for graphs containing the
    /// new Op (including their statically bound CreateBuff child closure).
    pub(crate) fn uses_cancel_modifier(&self) -> bool {
        fn walk(op: &Op) -> bool {
            match op {
                Op::CancelModifier { .. } => true,
                Op::BuffLifecycle(p) if matches!(**p,crate::enemy_buff_lifecycle_hosts::Plan::Evade{..}) => true,
                Op::IfElse { cond, then, els } => walk(cond) || then.iter().chain(els.iter()).any(walk),
                Op::CreateBuff { buff, .. } | Op::CreateBuffStacked { buff, .. }
                    | Op::BuffViaSelector { buff: Some(buff), .. } => buff.0.graph.as_ref().is_some_and(|g| g.uses_cancel_modifier()),
                Op::CreateBuffSide { buffs, .. } | Op::CreateBuffLayer { buffs, .. } => buffs.iter().filter_map(|b| b.as_ref().ok())
                    .any(|buff| buff.0.graph.as_ref().is_some_and(|g| g.uses_cancel_modifier())),
                _ => false,
            }
        }
        self.events.iter().any(|(_, ops)| ops.iter().any(walk)) || self.before_target_modifier.iter().any(walk)
    }

    /// C9: events this graph (and its CreateBuff children) runs.
    pub fn ev_mask(&self) -> u64 {
        let mut m = 0;
        for (e, ops) in &self.events {
            m |= ev_bit(*e);
            for op in ops {
                m |= op_ev_mask(op);
            }
        }
        m
    }

    /// C16: ability names the graph's TriggerAbility nodes cast (nested
    /// CreateBuff graphs included).
    pub fn trigger_names(&self, out: &mut Vec<String>) { self.trigger_names_for(out, false); }
    pub fn source_trigger_names(&self, out: &mut Vec<String>) { self.trigger_names_for(out, true); }
    fn trigger_names_for(&self, out: &mut Vec<String>, source_only: bool) {
        fn walk(op: &Op, out: &mut Vec<String>, source_only: bool) {
            match op {
                // Selected recipients resolve their own ability names. Only
                // BUFF_SOURCE names belong to the selecting owner.
                Op::BuffViaSelector {buff:Some(buff),..}=>if let Some(g)=buff.0.graph.as_ref(){g.trigger_names_for(out, true);},
                // [STUB SummonEnemiesFollowMyRouteWithBuff] Birth Buffs execute
                // on the child; resolve its named abilities on that child.
                Op::CastingCleanup(p) if matches!(&**p,crate::enemy_casting_cleanup::Plan::Summon{..}) => {},
                Op::TriggerAbility { owner, name, .. } | Op::TriggerAbilityTargeted { owner, name, .. } => { if !source_only || *owner == Role::BuffSource { out.push(name.clone()); } },
                Op::IfElse { cond, then, els } => {
                    walk(cond, out, source_only);
                    then.iter().chain(els.iter()).for_each(|o| walk(o, out, source_only));
                }
                Op::EmitProjectile { .. } | Op::AoeDamage { .. } | Op::CreateBuff { .. } | Op::CreateBuffStacked { .. } | Op::CreateBuffSide { .. } | Op::CreateBuffLayer { .. } | Op::CastingCleanup(_) | Op::CastingCard(_) | Op::BuffLifecycle(_) | Op::TileDeployment(_) | Op::EnvironmentTile(_) | Op::TileSpatialNode(_) => {
                    for buff in op.child_buffs() { if let Some(g) = buff.0.graph.as_ref() {
                        g.trigger_names_for(out, source_only);
                    } }
                }
                _ => {}
            }
        }
        for ops in self.events.iter().map(|(_,ops)|ops).chain([&self.before_fall,&self.before_exit_unbalanced]) {
            ops.iter().for_each(|o| walk(o, out, source_only));
        }
    }

    /// C22: skill names the graph's TriggerEnemySkill nodes cast (nested
    /// CreateBuff graphs included).
    pub fn enemy_skill_names(&self, out: &mut Vec<String>) { self.enemy_skill_names_for(out, false); }
    pub fn source_enemy_skill_names(&self, out: &mut Vec<String>) { self.enemy_skill_names_for(out, true); }
    fn enemy_skill_names_for(&self, out: &mut Vec<String>, source_only: bool) {
        fn walk(op: &Op, out: &mut Vec<String>, source_only: bool) {
            match op {
                // Selected recipients resolve their own ability names. Only
                // BUFF_SOURCE names belong to the selecting owner.
                Op::BuffViaSelector {buff:Some(buff),..}=>if let Some(g)=buff.0.graph.as_ref(){g.enemy_skill_names_for(out, true);},
                // [STUB SummonEnemiesFollowMyRouteWithBuff] Birth Buffs execute
                // on the child; resolve its named abilities on that child.
                Op::CastingCleanup(p) if matches!(&**p,crate::enemy_casting_cleanup::Plan::Summon{..}) => {},
                Op::TriggerEnemySkill { owner, name, .. } => { if !source_only || *owner == Role::BuffSource { out.push(name.clone()); } },
                Op::RouteMovement(p) => if let crate::enemy_route_movement_lifecycle_hosts::Plan::TriggerAlias{owner,name,..}=&**p {if !source_only || *owner==Role::BuffSource {out.push(name.clone());}},
                Op::CastingTrace(p) => if let crate::enemy_casting_trace::Plan::TriggerSkill{owner,name,..}=&**p {if !source_only || *owner==Role::BuffSource {out.push(name.clone());}},
                Op::IfElse { cond, then, els } => {
                    walk(cond, out, source_only);
                    then.iter().chain(els.iter()).for_each(|o| walk(o, out, source_only));
                }
                Op::EmitProjectile { .. } | Op::AoeDamage { .. } | Op::CreateBuff { .. } | Op::CreateBuffStacked { .. } | Op::CreateBuffSide { .. } | Op::CreateBuffLayer { .. } | Op::CastingCleanup(_) | Op::CastingCard(_) | Op::BuffLifecycle(_) | Op::TileDeployment(_) | Op::EnvironmentTile(_) | Op::TileSpatialNode(_) => {
                    for buff in op.child_buffs() { if let Some(g) = buff.0.graph.as_ref() {
                        g.enemy_skill_names_for(out, source_only);
                    } }
                }
                _ => {}
            }
        }
        for ops in self.events.iter().map(|(_,ops)|ops).chain([&self.before_fall,&self.before_exit_unbalanced]) {
            ops.iter().for_each(|o| walk(o, out, source_only));
        }
    }

    /// C26: ability names the graph's TriggerAbilityUseSelector nodes cast
    /// (nested CreateBuff graphs included).
    pub fn host_link_names(&self, out: &mut Vec<String>) {
        fn walk(op: &Op, out: &mut Vec<String>) {
            match op {
                Op::BuffViaSelector { .. } => {},
                // [STUB SummonEnemiesFollowMyRouteWithBuff] Birth Buffs execute
                // on the child; resolve its named abilities on that child.
                Op::CastingCleanup(p) if matches!(&**p,crate::enemy_casting_cleanup::Plan::Summon{..}) => {},
                Op::TriggerUseSelector { name, .. } => out.push(name.clone()),
                Op::IfElse { cond, then, els } => {
                    walk(cond, out);
                    then.iter().chain(els.iter()).for_each(|o| walk(o, out));
                }
                Op::EmitProjectile { .. } | Op::AoeDamage { .. } | Op::CreateBuff { .. } | Op::CreateBuffStacked { .. } | Op::CreateBuffSide { .. } | Op::CreateBuffLayer { .. } | Op::CastingCleanup(_) | Op::CastingCard(_) | Op::BuffLifecycle(_) | Op::TileDeployment(_) | Op::EnvironmentTile(_) | Op::TileSpatialNode(_) => {
                    for buff in op.child_buffs() { if let Some(g) = buff.0.graph.as_ref() {
                        g.host_link_names(out);
                    } }
                }
                _ => {}
            }
        }
        for ops in self.events.iter().map(|(_,ops)|ops).chain([&self.before_fall,&self.before_exit_unbalanced]) {
            ops.iter().for_each(|o| walk(o, out));
        }
    }

    /// C9: SwitchMode target modes (component.rs compiles those modes).
    pub fn switch_modes(&self, out: &mut Vec<u8>) {
        fn walk(op: &Op, out: &mut Vec<u8>) {
            match op {
                Op::SwitchMode { mode, .. } => out.push(*mode),
                // [STUB SwitchMode] Runtime operands keep the original
                // node's mode dependency; execution still reads its live slot.
                Op::PassiveBlackboard(p) => if let crate::enemy_passive_blackboard::Plan::Switch{node,..}=&**p {walk(node,out);},
                Op::IfElse { cond, then, els } => {
                    walk(cond, out);
                    then.iter().chain(els.iter()).for_each(|o| walk(o, out));
                }
                Op::EmitProjectile { .. } | Op::AoeDamage { .. } | Op::CreateBuff { .. } | Op::CreateBuffStacked { .. } | Op::CreateBuffSide { .. } | Op::CreateBuffLayer { .. } | Op::BuffViaSelector { buff:Some(_), .. } | Op::CastingCleanup(_) | Op::CastingCard(_) | Op::BuffLifecycle(_) | Op::TileDeployment(_) | Op::EnvironmentTile(_) | Op::TileSpatialNode(_) => {
                    for buff in op.child_buffs() { if let Some(g) = buff.0.graph.as_ref() {
                        g.switch_modes(out);
                    } }
                }
                _ => {}
            }
        }
        for ops in self.events.iter().map(|(_,ops)|ops).chain([&self.before_fall,&self.before_exit_unbalanced]) {
            ops.iter().for_each(|o| walk(o, out));
        }
    }

    /// [STUB AuraAbility] Recipient mode changes belong to the recipient's
    /// own template. Only direct BUFF_SOURCE changes target the aura owner.
    pub fn switch_source_modes(&self,out:&mut Vec<u8>){
        fn walk(op:&Op,out:&mut Vec<u8>){match op{
            Op::SwitchMode{at:Role::BuffSource,mode,..}=>out.push(*mode),
            Op::IfElse{cond,then,els}=>{walk(cond,out);for op in then.iter().chain(els){walk(op,out);}},
            _=>{},
        }}
        for ops in self.events.iter().map(|(_,ops)|ops).chain([&self.before_fall,&self.before_exit_unbalanced]){for op in ops{walk(op,out);}}
    }

    /// L1 (`4` / `8`): the graph, or a buff it creates, runs one
    /// of the state-predicate nodes.
    pub fn uses_l1_checks(&self) -> bool {
        fn walk(op: &Op) -> bool {
            match op {
                // [STUB CreateBuffUseAbilitySelector] A selected recipient
                // reads its own Buff state, independent of caster BuffToOwner.
                Op::BuffViaSelector { .. } => false,
                Op::CheckAlive { .. } | Op::CheckDisappeared { .. } | Op::CheckUnbalanced { .. } => true,
                Op::CheckImmune { .. } | Op::CheckNativeImmune { .. } | Op::CheckDerived { .. } | Op::FilterBbValue { .. } | Op::FilterBbRt { .. } => true,
                Op::IfElse { cond, then, els } => walk(cond) || then.iter().chain(els.iter()).any(walk),
                Op::EmitProjectile { .. } | Op::AoeDamage { .. } | Op::CreateBuff { .. } | Op::CreateBuffStacked { .. } | Op::CreateBuffSide { .. } | Op::CreateBuffLayer { .. }  | Op::CastingCleanup(_) | Op::CastingCard(_) | Op::BuffLifecycle(_) | Op::TileDeployment(_) | Op::EnvironmentTile(_) | Op::TileSpatialNode(_) => op.child_buffs().iter().any(|b|b.0.graph.as_ref().is_some_and(|g|g.uses_l1_checks())),
                _ => false,
            }
        }
        self.events.iter().any(|(_, ops)| ops.iter().any(walk))
    }

    pub fn ops(&self, ev: Ev) -> Option<&[Op]> {
        self.events.iter().find(|(e, _)| *e == ev).map(|(_, o)| o.as_slice())
    }

    /// Range ids the graph reads (resolved against range_table at battle
    /// construction).
    pub fn range_ids(&self) -> Vec<String> {
        let mut v = Vec::new();
        for ops in self.events.iter().map(|(_,ops)|ops).chain([&self.before_fall,&self.before_exit_unbalanced]) {
            for op in ops {
                match op {
                    Op::EnvironmentTile(plan) if matches!(&**plan,crate::enemy_environment_tile_condition_hosts::Plan::TileGlobal{..})=>{if let crate::enemy_environment_tile_condition_hosts::Plan::TileGlobal{range,..}=&**plan{v.push(range.clone());}},
                    Op::AoeDamage { area: Area::Range(r), .. } | Op::TriggerTiles {range:r,..} => v.push(r.clone()),
                    Op::ElementBlock(p) => v.extend(p.range_ids()),
                    Op::GameMode(p) => v.extend(p.range_ids()),
                    Op::CastingCleanup(plan)=>{
                        if let crate::enemy_casting_cleanup::Plan::HasEnemy{area:crate::enemy_casting_cleanup::EnemyRange::Box(id),..}=&**plan {v.push(id.clone());}
                        for buff in op.child_buffs(){v.extend(buff.0.graph.as_ref().map(|g|g.range_ids()).unwrap_or_default());}
                    },
                    Op::EmitProjectile { .. } | Op::AoeDamage { .. } | Op::CreateBuff { .. } | Op::CreateBuffStacked { .. } | Op::CreateBuffSide { .. } | Op::CreateBuffLayer { .. } | Op::BuffViaSelector { buff:Some(_), .. } | Op::CastingCard(_) | Op::BuffLifecycle(_) | Op::TileDeployment(_) | Op::EnvironmentTile(_) | Op::TileSpatialNode(_) => {if let Op::BuffLifecycle(p)=op {if let crate::enemy_buff_lifecycle_hosts::Plan::ChessSpawn{range,..}=&**p{v.push(range.clone());}} for buff in op.child_buffs() {v.extend(buff.0.graph.as_ref().map(|g|g.range_ids()).unwrap_or_default());}},
                    Op::RuntimeSummon(s) => {
                        for buff in &s.buffs {
                            v.extend(buff.0.graph.as_ref().map(|g| g.range_ids()).unwrap_or_default());
                        }
                    }
                    Op::IfElse { cond, then, els } => {
                        let g = Graph { disable_on_status:Vec::new(),before_fall:Vec::new(),before_exit_unbalanced:Vec::new(),before_dead:Vec::new(), ability_finish:Vec::new(), ability_spell:Vec::new(), before_disappear:Vec::new(), before_appear:Vec::new(), abnormal_dirty:Vec::new(), literal_anti:0, literal_durable:false, before_target_modifier:Vec::new(), bound_strings:Vec::new(), ability_events_hosted:false, events: vec![(Ev::BuffStart, std::iter::once((**cond).clone()).chain(then.iter().cloned()).chain(els.iter().cloned()).collect())], trigger: None, trigger_count: None, rt: Vec::new(), rt_keys: Vec::new() };
                        v.extend(g.range_ids());
                    }
                    _ => {}
                }
            }
        }
        v
    }
}

fn op_ev_mask(op: &Op) -> u64 {
    match op {
        Op::EmitProjectile { .. } | Op::AoeDamage { .. } | Op::CreateBuff { .. } | Op::CreateBuffStacked { .. } | Op::CreateBuffSide { .. } | Op::CreateBuffLayer { .. } | Op::BuffViaSelector { buff:Some(_), .. } | Op::CastingCleanup(_) | Op::CastingCard(_) | Op::BuffLifecycle(_) | Op::TileDeployment(_) | Op::EnvironmentTile(_) | Op::TileSpatialNode(_) => op.child_buffs().iter().filter_map(|b|b.0.graph.as_ref()).fold(0,|mask,g|mask|g.ev_mask()),
        Op::CastingComplex(p) => p.buffs().iter().filter_map(|b|b.0.graph.as_ref()).fold(0,|m,g|m|g.ev_mask()),
        Op::RuntimeSummon(s) => s.buffs.iter().filter_map(|b| b.0.graph.as_ref()).map(|g| g.ev_mask()).fold(0, |a, b| a | b),
        Op::IfElse { cond, then, els } => op_ev_mask(cond) | then.iter().chain(els.iter()).map(op_ev_mask).fold(0, |a, b| a | b),
        _ => 0,
    }
}

fn class_of(a: &Value) -> &str {
    let ty = a["$type"].as_str().unwrap_or("");
    ty.split(',').next().unwrap_or("").rsplit('+').next().unwrap_or("")
}

/// C20: the node kinds each `c20` bit adds to the interpreter.
pub const C20_KINDS: &[&str] = &["ModifyCost"];

/// C19: the node kinds each `c19` bit adds to the interpreter.
pub const C19_KINDS: &[&str] = &[
    "IsDamage",
    "IsHeal",
    "HealViaMaxHpRatio",
    "InstantKill",
    "FilterDeathReason",
    "CheckUnitCurrentMode",
];

/// C21: the node kinds each `c21` bit adds to the interpreter.
pub const C21_KINDS: &[&str] = &[
    "BlackboardAdd",
    "ModifyBlackboard",
    "AssignValueToBB",
    "CalculateBlackboardValueViaParams",
    "FixedValueDamage",
    "DamageViaMaxHpRatio",
    "HealViaDamage",
    "ApplyElementDamage",
    "ConsumeTrySetHpZeroModifier",
    "IsConsumerOfTrySetHpZeroModifier",
    "CheckHasSp",
    "FilterByTargetSpRatio",
    "CheckUnitInAttackState",
];

/// C22: the node kinds each `c22` bit adds to the interpreter.
pub const C22_KINDS: &[&str] = &[
    "TriggerEnemySkill",
    // C23: the shared summon node and the token checks.
    "SummonEnemiesFollowMyRoute",
    "EnemyHasValidToken",
    "EnemyKillToken",
];

/// C26: the node kinds each `c26` bit adds to the interpreter.
pub const C26_KINDS: &[&str] = &[
    "TriggerAbilityUseSelector",
    "IsSummonerAlive",
    "Dice",
    "CreateBuffById",
    "CreateBuffToCertainSideUnits",
    "AssignBuffBlackboardFromOthers",
];

/// T07a: the node kinds each `ds2` bit adds to the interpreter.
pub const DS2_KINDS: &[&str] = &[
    "RewriteTileOptions",
    "IsIgnoreForSp",
    "CreateBuffToUnitInCurrentMapLayer",
    "CheckAbnormalComboImmune",
    "CheckAbnormalFlags",
    "Withdraw",
];

pub const G3D_KINDS: &[&str] = &[ "CheckHeightTypeOfCharacterRootTile", "CheckEnemyId"];

pub const G1_SIMPLE_KINDS: &[&str] = &["CheckCharacterInBornState","CreateBuffUseTargetAsSource","CheckTargetProfession","FilterCharacterKey","FilterCharacterEvolvePhase","IfTarget","IsCharacter","IsBlackboardZero","UpdateAttributeRawData"];

pub const G1_SAMI_KINDS: &[&str] = &["AssignAttributeToBB", "FilterByExecuteBlackboardValue", "FinishDerivedBuffById", "AttributeModifierWithCertainBuffCount"];

/// The template's node kinds are all interpreter kinds (or inert).
pub fn covers(kinds: &[String]) -> bool {
    // T06a: a list made only of the C3 subset keeps the C3 program
    // (`template.rs` CheckSharedFlag); FilterDamageModifer only needs the
    // graph when the list mixes it with interpreter kinds. Fan rows take the
    // graph (P1: acc068's stacked DamageScale is outside the C3 program).
    if !fan_row() && kinds.iter().any(|k| k == "FilterDamageModifer")
        && kinds.iter().all(|k| matches!(k.as_str(), "CheckBlocked" | "IfNot" | "FilterDamageModifer" | "DamageScale" | "Evade" | "ModifySp" | "SwitchMode")) {
        return false;
    }
    // C16 (`1` off): TriggerAbility is not an interpreter kind.
    {}
    // L1 (`4` / `8` off): those kinds are not interpreter kinds.
    {}
    // C19 (its bits off): those kinds are not interpreter kinds.
    {}
    // C21 (its bits off): likewise.
    {}
    // C20 likewise.
    {}
    // C22 likewise.
    {}
    // C26 likewise.
    {}
    // T07a (`ds2` bits off): likewise.
    {}

    {}
    if kinds.iter().any(|k| k == "IfTargetSide" && false) { return false; }
    if kinds.iter().any(|k| ((crate::trap_runtime::NODE_KINDS.contains(&k.as_str()) || crate::branch_runtime::NODE_KINDS.contains(&k.as_str())) && false)) { return false; }
    {}
    // C21 (`8`): ModifySp (a C3 template kind, so not in

    // interpreter kind too.
    {}
    {}
    {}
    {}
    {}
    {}
    {}
    {}
    {}
    // A6 G4 staged contract: IsElementDamage / ModifierScaleUp enter the
    // interpreter only as an EP-guarded list (IsElementDamage present, no
    // other interpreter kind); every other list keeps its previous route.
    if crate::ep_modifier_events::covers(kinds) { return true; }
    let known = |k: &str| {
        if crate::talent_selector_cast::covers(k) {return true;}
        if crate::act46_environment::NODE_KINDS.contains(&k){return true;}
        if crate::act44_environment_battle::NODE_KINDS.contains(&k){return true;}
        if crate::global_unit_status::KINDS.contains(&k) {return true;}
        if crate::tile_blackboard_nodes::KINDS.contains(&k){return true;}
        if k=="CheckEnemyTalentContainsKey" {return true;}
        if k=="RemainingRatioToAttributeModifier" {return true;}
        if crate::g6_passive_hosts::NODE_KINDS.contains(&k) {return true;}
        if matches!(k,"SummonEnemiesOnTargetTile"|"AdjustEnemyHeightToRootTile") {return true;}
        if crate::enemy_tile_spatial_nodes::NODE_KINDS.contains(&k){return true;}
        if crate::enemy_passive_attachment_appearance_hosts::NODE_KINDS.contains(&k) {return true;}
        if crate::enemy_modifier_damage_event_hosts::NODE_KINDS.contains(&k) {return true;}
        if k=="ApplyForceOnRogue4DLC2BounceEnemy" {return true;}
        if crate::enemy_element_block_nodes::NODE_KINDS.contains(&k) {return true;}
        if crate::enemy_environment_tile_condition_hosts::NODE_KINDS.contains(&k) {return true;}
        if crate::enemy_route_movement_lifecycle_hosts::NODE_KINDS.contains(&k){return true;}
        if crate::enemy_casting_owner_action_hosts::NODE_KINDS.contains(&k) {return true;}
        if crate::enemy_template_summon_action_hosts::NODE_KINDS.contains(&k) || crate::enemy_tile_cast_deployment_hosts::NODE_KINDS.contains(&k) {return true;}
        if k=="ApplyCacheAtkDamageFromBuff" {return true;}
        if crate::enemy_attack_payload_hosts::NODE_KINDS.contains(&k) {return true;}
        if crate::enemy_buff_lifecycle_hosts::NODE_KINDS.contains(&k) || crate::enemy_damage_event_hosts::NODE_KINDS.contains(&k) {return true;}
        if crate::fan_only::kind_hosted(k) {return true;}
        if crate::enemy_toggle_checkers::NODE_KINDS.contains(&k) {return true;}
        if matches!(k,"ClearCharacterSp"|"CheckUnitInRebornState"|"SwitchToRebornState") || crate::enemy_passive_event_hosts::NODE_KINDS.contains(&k) {return true;}
        matches!(k,"IfConditions"|"UpdateBuffAttributeModifier"|"CheckTargetInRange") || crate::enemy_global_aura_runtime::NODE_KINDS.contains(&k) || crate::enemy_aura_runtime::NODE_KINDS.contains(&k) || crate::enemy_empty_animated::NODE_KINDS.contains(&k) || crate::enemy_casting_rope::NODE_KINDS.contains(&k) || crate::enemy_casting_cleanup::NODE_KINDS.contains(&k) || crate::enemy_casting_card::NODE_KINDS.contains(&k) || crate::roguelike_game_mode::NODE_KINDS.contains(&k) || crate::enemy_casting_side::NODE_KINDS.contains(&k) || crate::enemy_casting_bridge::NODE_KINDS.contains(&k) || crate::enemy_casting_adjacent::NODE_KINDS.contains(&k) || crate::enemy_casting_end::NODE_KINDS.contains(&k) || crate::enemy_casting_complex::NODE_KINDS.contains(&k) || crate::enemy_casting_trace::NODE_KINDS.contains(&k) || crate::enemy_casting_sui::NODE_KINDS.contains(&k) || crate::enemy_casting_seal::NODE_KINDS.contains(&k) || crate::enemy_casting_nodes::NODE_KINDS.contains(&k) || crate::enemy_casting_transport::NODE_KINDS.contains(&k) || KINDS.contains(&k) || T10B_KINDS.contains(&k) || R4_KINDS.contains(&k) || matches!(k,"CreateBuffUseAbilitySelector"|"LogExtraBattleInfoForTotalEnemyCnt"|"LogExtraBattleInfo") || crate::branch_runtime::NODE_KINDS.contains(&k) || crate::trap_runtime::NODE_KINDS.contains(&k) || G1_SAMI_KINDS.contains(&k) || G1_SIMPLE_KINDS.contains(&k)
            || matches!(k,"InterruptEnemyCombat"|"CheckTriggerable"|"CheckCharSkillAffecting")
            || G2A_FACING_KINDS.contains(&k) || G2A_MOTION_KINDS.contains(&k)
            || G6B_DIRECTION_KINDS.contains(&k)
            || (G3D_KINDS.contains(&k))
            || G2A_RUNTIME_ROUTE_KINDS.contains(&k) || G2A_DETECTION_KINDS.contains(&k) || G2A_ENV_KINDS.contains(&k) || G2A_MODIFIER_KINDS.contains(&k)
            || C19_KINDS.contains(&k)
            || C20_KINDS.contains(&k)
            || C21_KINDS.contains(&k)
            || C22_KINDS.contains(&k)
            || C26_KINDS.contains(&k)
            || (k == "ModifySp")
            || (k == "DamageScale")
    };
    kinds.iter().any(|k| known(k)) && kinds.iter().all(|k| known(k) || crate::component::is_inert_node(k.as_str()))
}

thread_local! {
    /// C9 compile context of the list being compiled (`compile_in`).
    static CX: std::cell::Cell<Cx> = const { std::cell::Cell::new(Cx::BUFF) };
    /// C11: side of the outermost buff being bound (`component::bind_buff`;
    /// None outside it): Some(true) = an enemy owns it.
    static OWNER_ENEMY: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// C11: run `f` with the owner side of the outermost bound buff (nested
/// CreateBuff children keep the outer side).
thread_local! {
    static FAN_ROW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Fan rows (`fan_buff.rs` fan_row_spec) bind inside this: node kinds hosted
/// for fan rows only (`fan_only.rs`, the one door) compile only
/// then, so a native template naming them keeps its earlier route.
pub fn with_fan_row<T>(f: impl FnOnce() -> T) -> T {
    let old = FAN_ROW.with(|c| c.replace(true));
    let out = f();
    FAN_ROW.with(|c| c.set(old));
    out
}

pub fn fan_row() -> bool {
    FAN_ROW.with(|c| c.get())
}

pub fn with_owner_side<T>(enemy: bool, f: impl FnOnce() -> T) -> T {
    let old = OWNER_ENEMY.with(|c| c.get());
    if old.is_none() {
        OWNER_ENEMY.with(|c| c.set(Some(enemy)));
    }
    let out = f();
    OWNER_ENEMY.with(|c| c.set(old));
    out
}

pub(crate) fn with_bound_owner_side<T>(enemy:bool,f:impl FnOnce()->T)->T {
    let old=OWNER_ENEMY.with(|c|c.replace(Some(enemy)));
    let result=f();OWNER_ENEMY.with(|c|c.set(old));result
}

/// Unlike same-owner CreateBuff adapters, a side-wide or layer-wide action
/// may target another CLR type. Bind that child's actual context without
/// inheriting the creator's OWNER_ENEMY guard; restore the outer scope on
/// every Result.
fn bind_side_child(what:&str, pb:&crate::prefab::PrefabBuff, bb:&dyn Fn(&str)->Option<f64>, enemy:bool, explicit:bool)->Result<ChildBuff,String> {
    let previous=explicit.then(||OWNER_ENEMY.with(|c|c.replace(Some(enemy))));
    let result=(|| {
        let cb=crate::component::bind_buff(pb,bb,enemy,true)
            .map_err(|e|format!("{what} {e}"))?
            .ok_or_else(||format!("{what} {}: IMMEDIATELY without actions",pb.key))?;
        if let Some(g)=cb.graph.as_ref() {
            let (mut sw,mut tn,mut es,mut hl)=(Vec::new(),Vec::new(),Vec::new(),Vec::new());
            g.switch_modes(&mut sw);g.trigger_names(&mut tn);g.enemy_skill_names(&mut es);g.host_link_names(&mut hl);
            if !enemy && (!sw.is_empty()||!tn.is_empty()||!es.is_empty()||!hl.is_empty()||!g.range_ids().is_empty()) {
                return Err(format!("{what} {}: child graph with mode / ability / range reads",pb.key));
            }
        }
        Ok(ChildBuff(std::sync::Arc::new(cb)))
    })();
    if let Some(previous)=previous {OWNER_ENEMY.with(|c|c.set(previous));}
    result
}

#[cfg(all(test, feature = "repo-tests"))]
mod side_child_context_tests {
    use super::*;
    #[test]
    fn side_child_uses_its_target_context_and_restores_the_creator_scope() {
        let pb=crate::prefab::PrefabBuff {key:"side_cost_child".into(),template:"charge_cost".into(),
            life_type:2,max_stack:1,max_valid_stack:-1,override_on_event_priority:Some(true),
            on_event_priority:Some(serde_json::json!(0)),..Default::default()};
        let bb=|key:&str| (key=="cost").then_some(1.0);
        with_owner_side(true,|| {
            assert!(bind_side_child("side",&pb,&bb,false,true).is_ok(),"real charge_cost ModifyCost accepts a non-Enemy owner despite an Enemy creator");
            assert!(bind_side_child("side",&pb,&bb,true,true).unwrap_err().contains("operator-owned"));
            // Explicit child scope must not leak into the next ordinary
            // same-owner binding in this Enemy creator's context.
            assert!(bind_side_child("side",&pb,&bb,true,false).unwrap_err().contains("operator-owned"));
        });
    }
}

/// C21: a `_condType` comparator (the names as the C9 / L1 nodes read them).
fn cond_type(v: &Value, what: &str) -> Result<Cmp, String> {
    match v.as_str() {
        Some("LT") => Ok(Cmp::Lt),
        Some("LE") => Ok(Cmp::Le),
        Some("GT") => Ok(Cmp::Gt),
        Some("GE") => Ok(Cmp::Ge),
        Some("EQUALS") => Ok(Cmp::Eq),
        other => Err(format!("{what} _condType {other:?}")),
    }
}

pub(crate) fn role(v: &Value, what: &str) -> Result<Role, String> {
    let cx = CX.with(|c| c.get());
    let r = match v.as_str() {
        Some("BUFF_OWNER") if cx.buff => Role::BuffOwner,
        Some("BUFF_SOURCE") if cx.buff => Role::BuffSource,
        Some("$MODULE_BUFF_SOURCE_HOST") if cx.buff => Role::ModuleBuffSourceHost,
        Some("TARGET") => Role::Target,
        Some("SOURCE") => Role::Source,
        Some("MODIFIER_TARGET") if cx.modifier => Role::ModifierTarget,
        // [STUB GetActionTarget] Optional modifier source is absent outside
        // a packet callback; its consumer returns false at runtime.
        Some("MODIFIER_SOURCE") => Role::ModifierSource,
        Some("PROJECTILE_SOURCE") if cx.projectile => Role::ProjectileSource,
        Some("PROJECTILE_TRACETARGET") if cx.projectile => Role::ProjectileTraceTarget,
        //  case6; 's producer is required independently.
        Some("MAIN_TARGET") if cx.projectile || cx.main_target => Role::MainTarget,
        Some("MAINBUFF_SOURCE") if fan_row() => Role::MainBuffSource,
        other => return Err(format!("{what} {other:?} (context {cx:?})")),
    };
    Ok(r)
}

/// Compile `f` with the snapshot context `cx`.
pub(crate) fn current_cx() -> Cx { CX.with(|c|c.get()) }

pub(crate) fn with_cx<T>(cx: Cx, f: impl FnOnce() -> T) -> T {
    let old = CX.with(|c| c.replace(cx));
    let out = f();
    CX.with(|c| c.set(old));
    out
}

pub(crate) fn dtype(v: &Value) -> Result<DamageType, String> {
    match v.as_str() {
        Some("PHYSICAL") => Ok(DamageType::Physical),
        Some("MAGICAL") => Ok(DamageType::Magical),
        Some("PURE") => Ok(DamageType::True),
        other => Err(format!("_damageType {other:?}")),
    }
}

/// `_targetOptions` (enum names) -> TargetFilter; advanced options other
/// than `purposeMask` refuse.
pub(crate) fn target_options(o: &Value) -> Result<TargetFilter, String> {
    let (side,side_any) = match o["targetSide"].as_str() {
        Some("ALLY") => (true,false),
        Some("ENEMY") => (false,false),
        Some("ALL" | "BOTH_ALLY_AND_ENEMY") => (false,true),
        other => return Err(format!("targetSide {other:?}")),
    };
    let motion = match o["targetMotion"].as_str() {
        Some("WALK_ONLY") => 1,
        Some("FLY_ONLY") => 2,
        Some("ALL") => 3,
        other => return Err(format!("targetMotion {other:?}")),
    };
    let category = match o["targetCategory"].as_str() {
        Some("DEFAULT") => 1,
        other => return Err(format!("targetCategory {other:?}")),
    };
    // C10: ignoreTargetFree / ignoreAllyTargetFree /
    // onlyIgnoreSomeOfTargetFreeCase: TargetFilter::target_free_checks.
    for k in ["ignoreHealFree", "ignoreMotionMode", "ignoreTargetSide", "excludeSomeAbnormalFlags", "containSomeAbnormalFlags", "checkUnitType"] {
        if o[k] == true {
            return Err(format!("_targetOptions {k}"));
        }
    }
    if o["enableAdvancedOptions"] == true && o["professionMask"].as_str().is_some_and(|p| p != "NONE") {
        return Err(format!("_targetOptions professionMask {}", o["professionMask"]));
    }
    let b = |k: &str| i64::from(o[k] == true);
    let (tf, atf) = TargetFilter::target_free_checks(&b)?;
    Ok(TargetFilter { same_side: side, side_any, motion, category, tf, atf , selective: None })
}

/// [STUB AdvancedApplyDamage::_SetAtkScale ] A-9808: the
/// damage node's source-level scale is cached before a child buff strips
/// its per-key trigger parameters. Never reinterpret dot_scale as trig_cnt.
fn cache_payload_scales(b: &mut crate::prefab::PrefabBuff, bb: &dyn Fn(&str)->Option<f64>) {
    if !b.strip_bb {return;}
    fn visit(v:&Value, keys:&mut Vec<String>) {
        if let Some(m)=v.as_object() {
            if class_of(v)=="AdvancedApplyDamage" {
                if let Some(k)=v["_atkScaleVar"].as_str().filter(|k|!k.is_empty()) {keys.push(k.into());}
            }
            for x in m.values(){visit(x,keys);}
        } else if let Some(xs)=v.as_array(){for x in xs {visit(x,keys);}}
    }
    let mut keys=Vec::new();
    if let Some(body)=crate::prefab::template_body(&b.template) {visit(body,&mut keys);}
    for key in keys {
        if rt_index(&key).is_some() {continue;} // dynamic values keep the existing run-time BB path
        if !b.bb.iter().any(|x|x.0.eq_ignore_ascii_case(&key)) {
            if let Some(value)=bb(&key) {b.bb.push((key,value,None));}
        }
    }
}

pub(crate) fn compile_op(a: &Value, bb: &dyn Fn(&str) -> Option<f64>, bb_str: &dyn Fn(&str) -> Option<String>) -> Result<Op, String> {
    // A6 g9j: scoped to predefined units owning a talent selector cast.
    if let Some(result)=crate::talent_selector_cast::compile(class_of(a),a,bb,bb_str){return result;}
    if let Some(result)=crate::act46_environment::Action::from_node(a){
        let mut action=result?;rt_allow(||action.bind_inputs(bb));
        return Ok(Op::Act46(std::sync::Arc::new(action)));
    }
    if crate::tile_blackboard_nodes::KINDS.contains(&class_of(a)){return crate::tile_blackboard_nodes::compile(class_of(a),a,bb).map(|p|Op::TileBlackboard(Box::new(p)));}
    if let Some(r)=crate::fan_only::compile(class_of(a),a,bb){return r;}
    if class_of(a)=="SummonEnemiesOnTargetTile" {return crate::enemy_casting_animation_sequence_hosts::summon_node(a,bb,bb_str);}
    if crate::enemy_passive_attachment_appearance_hosts::NODE_KINDS.contains(&class_of(a)){return crate::enemy_passive_attachment_appearance_hosts::node(a,bb).map(|p|Op::PassiveAppearance(Box::new(p)));}
    if class_of(a)=="NoSourceDamage" {
        if let Some(key)=a["_modifierKey"].as_str().filter(|s|!s.is_empty()) {
            let mut plain=a.clone();plain["_modifierKey"]=Value::String(String::new());
            return Ok(Op::NamedDamage {key:key.into(),damage:Box::new(compile_op(&plain,bb,bb_str)?)});
        }
    }
    if let Some(result)=crate::enemy_route_movement_lifecycle_hosts::compile(class_of(a),a,bb,bb_str){return result;}
    if crate::enemy_tile_cast_deployment_hosts::NODE_KINDS.contains(&class_of(a)) {return crate::enemy_tile_cast_deployment_hosts::node(class_of(a),a,bb).map(|p|Op::TileDeployment(Box::new(p)));}
    if crate::enemy_modifier_damage_event_hosts::NODE_KINDS.contains(&class_of(a)) {return crate::enemy_modifier_damage_event_hosts::compile(class_of(a),a,bb).map(|p|Op::ModifierDamageHost(Box::new(p)));}
    if let Some(result)=crate::enemy_buff_lifecycle_hosts::compile(class_of(a),a,bb){return result;}
    if crate::enemy_damage_event_hosts::NODE_KINDS.contains(&class_of(a)) {return crate::enemy_damage_event_hosts::compile(class_of(a),a).map(|p|Op::DamageEventHost(Box::new(p)));}
    if crate::ep_modifier_events::NODE_KINDS.contains(&class_of(a)) {return crate::ep_modifier_events::compile(class_of(a),a,bb).map(|p|Op::EpModifier(Box::new(p)));}
    if let Some(result)=crate::enemy_passive_event_hosts::compile(class_of(a),a){return result;}
    if let Some(result)=crate::enemy_passive_blackboard::compile(class_of(a),a,bb,bb_str){return result;}
    if let Some(result)=crate::g6_passive_hosts::compile(class_of(a),a){return result;}
    if let Some(result)=crate::enemy_element_block_nodes::compile(class_of(a),a,bb,bb_str){return result;}
    compile_static_op(a,bb,bb_str)
}

pub(crate) fn compile_static_op(a: &Value, bb: &dyn Fn(&str) -> Option<f64>, bb_str: &dyn Fn(&str) -> Option<String>) -> Result<Op, String> {
    let class = class_of(a);
    if current_cx().character_skill_callback {
        // Both native readers use the actual Ability, never an owner/family
        // proxy or a previous Enemy cast's global context. This dependency
        // check does not restrict ordinary Buff Ability event compilation.
        match class {
            "FilterAbilityFamily" => return Err("FilterAbilityFamily: Character skill callback BasicSkill.ability serialized family snapshot Host not installed (11ba1d0)".into()),
            "FilterByAbilityFinishReason" => return Err("FilterByAbilityFinishReason: Character skill callback actual Ability finish-reason snapshot Host not installed (11ba7e0); readable Host pending".into()),
            _ => {},
        }
    }
    if !CX.with(|c| c.get()).buff && (matches!(class, "CreateBuff" | "CreateBuffStacked" | "CreateBuffs" | "FinishBuff" | "FinishDerivedBuff")) {
        return Err(format!("{class} outside a buff context"));
    }
    {}
    {}
    {}
    {}
    {}
    if G1_SIMPLE_KINDS.contains(&class) {
        {}
        if matches!(class,"IsBlackboardZero"|"UpdateAttributeRawData") && !CX.with(|c|c.get()).buff {return Err(format!("{class} outside a buff blackboard context"));}
        let allowed:&[&str]=match class {
            "CheckTargetProfession"=>&["$type","_targetType","_profession","_readProfessionFromBlackboard","_checkSubProfession","_subProfessions"],
            "FilterCharacterKey"=>&["$type","_sourceType","_key"],
            "FilterCharacterEvolvePhase"=>&["$type","_sourceType","_phaseLevel"],
            "IsCharacter"=>&["$type","_targetType"],
            "CheckCharacterInBornState"=>&["$type","_ownerType"],
            "CreateBuffUseTargetAsSource"=>&["$type","_buff","_buffOwner","_target","_isDerivedBuff","_finishDerivedBuffIfParentFinish"],
            "IfTarget"=>&["$type","_targetType","_motionMask","_checkTargetAlive","_checkApplyWay","_checkTargetUnitType","_unitType","_applyWay","_checkTargetFree","_checkMotionTargetFree"],
            "IsBlackboardZero"=>&["$type","_var","_noVarShowWarning"],
            _=>&["$type","_targetType","_attributeType","_valueKey"],
        };
        if let Some(k)=a.as_object().and_then(|o|o.keys().find(|k|!allowed.contains(&k.as_str()))) {return Err(format!("{class} unknown option {k}"));}
    }
    if G1_SAMI_KINDS.contains(&class) {
        {}
        if !CX.with(|c| c.get()).buff { return Err(format!("{class} outside a buff context")); }
        let allowed: &[&str] = match class {
            "AssignAttributeToBB" => &["$type","_targetType","_attributeType","_scaleVar","_blackboardKey"],
            "FilterByExecuteBlackboardValue" => &["$type","_blackboardKey","_valueToCompare","_anotherKeyToCompare","_condType"],
            "AttributeModifierWithCertainBuffCount" => &["$type","_targetType","_attributeType","_formulaType","_maxCnt","_buffKey","_useOneAsMinCnt","_writeModifyValueToBB","_writeToBBKey"],
            _ => &["$type","_buffKey","_decCntIfStack","_updateOverrideMap"],
        };
        if let Some(k)=a.as_object().and_then(|o|o.keys().find(|k|!allowed.contains(&k.as_str()))) { return Err(format!("{class} unknown option {k}")); }
    }
    match class {
        class if crate::enemy_tile_spatial_nodes::NODE_KINDS.contains(&class)=>crate::enemy_tile_spatial_nodes::compile(class,a,bb).map(|p|Op::TileSpatialNode(Box::new(p))),
        class if crate::enemy_casting_owner_action_hosts::NODE_KINDS.contains(&class) => crate::enemy_casting_owner_action_hosts::compile(class,a,bb).map(|n|Op::OwnerAction(Box::new(n))),
        class if crate::enemy_template_summon_action_hosts::NODE_KINDS.contains(&class) => crate::enemy_template_summon_action_hosts::compile(class,a,bb,bb_str),
        "CreateTileBindingGlobalBuff" if crate::enemy_template_summon_action_hosts::removable_tile_prefab(a)=>crate::enemy_template_summon_action_hosts::compile("CreateTileBindingGlobalBuff",a,bb,bb_str),
        "ApplyElementDamage" if a["_noSource"]==true&&a["_isFixedEpDamage"]==true&&a["_isEnvElementDamage"]!=true=>crate::enemy_template_summon_action_hosts::compile("ApplyElementDamage",a,bb,bb_str),
        "LogExtraBattleInfo" => {
            {}
            let kind=a["_logType"].as_str().unwrap_or("NONE");
            if matches!(kind,"CHARACTER_SKILL"|"HIDDEN_WAVE_START"|"HIDDEN_WAVE_END") {return Err(format!("LogExtraBattleInfo {kind}: skill trigger count / enemy spawn-group host pending"));}
            let mut key=a["_key"].as_str().unwrap_or("").to_string();
            // Execute:75-78; ELF0xcbb97a0 is the literal "key".
            // 假设： Detailed/attribute formatting remains open.
            if a["_loadKeyFromBlackBoard"]==true {key=bb_str("key").unwrap_or(key);}
            Ok(Op::LogExtra{at:role(&a["_target"],"LogExtraBattleInfo _target")?,key,
                value:bbref_opt(&a["_additionValueKey"],bb),default:a["_additionValue"].as_i64().unwrap_or(1),
                host:a["_countInHostIfToken"]==true,kind:kind.to_string(),attribute:a["_attributeType"].as_str().unwrap_or("NONE").to_string()})
        }
        "LogExtraBattleInfoForTotalEnemyCnt" => {
            {}
            Ok(Op::LogEnemyTotal { at: role(&a["_target"], "LogExtraBattleInfoForTotalEnemyCnt _target")?, key: a["_key"].as_str().unwrap_or("").to_string() })
        }
        class if crate::enemy_empty_animated::NODE_KINDS.contains(&class)
            || (class=="FinishCurrentWave" && a["_trackAllManagedEnemiesAtNextWave"]==true)
            || (class=="AssignValueToBB" && a["_assignString"]==true)
            || (class=="MoveNextLevelBranch" && rt_index("branch_id").is_some()) =>
                crate::enemy_empty_animated::compile(class,a,bb,bb_str).map(|p|Op::EmptyAnimated(Box::new(p))),
        class if crate::enemy_attack_payload_hosts::NODE_KINDS.contains(&class) => crate::enemy_attack_payload_hosts::compile_node(class,a,bb).map(|p| Op::AttackPayload(Box::new(p))),
        "RechargeTokenByKey" => crate::card_respawn_timer::compile_recharge(a,bb,bb_str).map(|p|Op::NativeCardRecharge(Box::new(p))),
        class if crate::act44_environment_battle::NODE_KINDS.contains(&class) => crate::act44_environment_battle::compile(class,a,bb).map(|p|Op::Act44(Box::new(p))),
        class if crate::enemy_toggle_checkers::NODE_KINDS.contains(&class) => crate::enemy_toggle_checkers::compile_node(class,a,bb,bb_str).map(|p| Op::EnemyToggle(Box::new(p))),
        class if crate::enemy_casting_side::NODE_KINDS.contains(&class) => crate::enemy_casting_side::compile(class,a,bb,bb_str).map(|p| Op::CastingSide(Box::new(p))),
        class if crate::enemy_casting_sui::NODE_KINDS.contains(&class) => crate::enemy_casting_sui::compile(class,a,bb,bb_str).map(|p|Op::CastingSui(Box::new(p))),
        class if crate::enemy_casting_cleanup::NODE_KINDS.contains(&class)=>crate::enemy_casting_cleanup::compile(class,a,bb,bb_str).map(|p|Op::CastingCleanup(Box::new(p))),
        class if crate::enemy_casting_rope::NODE_KINDS.contains(&class)=>crate::enemy_casting_rope::compile(class,a,bb,bb_str).map(|p|Op::CastingRope(std::sync::Arc::new(p))),
        class if crate::enemy_global_aura_runtime::NODE_KINDS.contains(&class) => crate::enemy_global_aura_runtime::compile(class,a,bb).map(|p|Op::GlobalAuraNode(Box::new(p))),
        class if crate::enemy_aura_runtime::NODE_KINDS.contains(&class)=>crate::enemy_aura_runtime::compile_push(class,a).map(|p|Op::AuraPush(Box::new(p))),
        class if crate::enemy_casting_card::NODE_KINDS.contains(&class) => crate::enemy_casting_card::compile(class,a,bb,bb_str).map(|p| Op::CastingCard(Box::new(p))),
        class if crate::roguelike_game_mode::NODE_KINDS.contains(&class) => crate::roguelike_game_mode::compile(class,a,bb,bb_str).map(|p| Op::GameMode(Box::new(p))),
        "ApplyForceOnRogue4DLC2BounceEnemy" => crate::enemy_bounce_physics_hosts::compile_force(a,bb).map(Op::BounceForce),
        class if crate::enemy_environment_tile_condition_hosts::NODE_KINDS.contains(&class) => crate::enemy_environment_tile_condition_hosts::compile(class,a,bb,bb_str).map(|p|Op::EnvironmentTile(Box::new(p))),
        class if crate::enemy_casting_nodes::NODE_KINDS.contains(&class) => crate::enemy_casting_nodes::compile(class,a,bb,bb_str).map(|p| Op::CastingNative(Box::new(p))),
        class if crate::enemy_casting_seal::NODE_KINDS.contains(&class)=>crate::enemy_casting_seal::compile(class,a,bb).map(|p|Op::CastingSeal(Box::new(p))),
        class if crate::enemy_casting_trace::NODE_KINDS.contains(&class) || (class == "TriggerEnemySkill" && ["_checkSkillActive","_checkSkillReady","_forceFindTargetBySkillSelector","_assignCombatAbility"].iter().any(|k|a[*k]==true)) => crate::enemy_casting_trace::compile(class,a,bb,bb_str).map(|p|Op::CastingTrace(Box::new(p))),
        class if crate::enemy_casting_complex::NODE_KINDS.contains(&class) => crate::enemy_casting_complex::compile(class,a,bb,bb_str).map(|p| Op::CastingComplex(Box::new(p))),
        class if crate::enemy_casting_adjacent::NODE_KINDS.contains(&class) => crate::enemy_casting_adjacent::compile(class,a,bb,bb_str).map(|p|Op::CastingAdjacent(Box::new(p))),
        class if crate::enemy_casting_end::NODE_KINDS.contains(&class) => crate::enemy_casting_end::compile(class,a,bb).map(|p|Op::CastingEnd(Box::new(p))),
        class if crate::enemy_casting_bridge::handles(class,a) => crate::enemy_casting_bridge::compile(class,a,bb).map(|p| Op::CastingBridge(Box::new(p))),
        "DurBusAbilityReleasePassenger" => crate::enemy_casting_transport::compile_release(a).map(Op::Transport),
        "DurBusAbilityCheckPassengers" => crate::enemy_casting_transport::compile_check(a).map(Op::TransportCheck),
        "PickRandomBranchPhase" => crate::branch_runtime::compile_random(a,bb_str).map(Op::RandomBranch),
        class if crate::branch_runtime::NODE_KINDS.contains(&class) => {
            {}
            crate::branch_runtime::compile(a,bb_str).map(Op::Branch)
        }
        class if crate::trap_runtime::NODE_KINDS.contains(&class) => {
            {}
            crate::trap_runtime::compile_node(class, a, bb).map(Op::Trap)
        }
        "CreateBuffUseAbilitySelector" => {
            {}
            if !CX.with(|c| c.get()).buff { return Err("CreateBuffUseAbilitySelector without buff context".into()); }
            // Execute:129-130,200-204; ELF0xcbae540="ability_name",
            // ELF0xcbb2048="cnt". Assign changes only the cloned child BB.
            let target_count=if a["_assignTargetCntToBB"]==true {Some(rt_slot("cnt","CreateBuffUseAbilitySelector")?)} else {None};
            let name = bb_str("ability_name").unwrap_or_else(||a["_abilityName"].as_str().unwrap_or("").to_string());
            let pb = prefab_buff_of_template_json(&a["_buff"])?;
            // [STUB CreateBuffUseAbilitySelector] Attack payload operands can
            // live under the creator's authored attack@ scope. Preserve direct
            // live operands first and use that explicit scope for missing keys.
            let payload_bb=|key:&str|bb(key).or_else(||bb(&format!("attack@{key}")));
            let buff = crate::component::bind_buff(&pb,&payload_bb,true,true)?.map(|b|ChildBuff(std::sync::Arc::new(b)));
            Ok(Op::BuffViaSelector {
                source: role(&a["_sourceType"], "CreateBuffUseAbilitySelector _sourceType")?,
                centre: role(&a["_targetType"], "CreateBuffUseAbilitySelector _targetType")?,
                ability_from: if a["_useAbilityFromTarget"] == true {Some(role(&a["_abilityFromTargetType"],"CreateBuffUseAbilitySelector _abilityFromTargetType")?)} else {None},
                name, override_source: a["_overrideBuffSourceType"] == true,
                buff_source: role(&a["_buffSourceType"],"CreateBuffUseAbilitySelector _buffSourceType")?,
                exclude: if a["_excludeTarget"] == true {Some(role(&a["_excludeTargetType"],"CreateBuffUseAbilitySelector _excludeTargetType")?)} else {None},
                buff, derived:a["_isDerivedBuff"] == true,
                finish_if_parent_done:a["_finishDerivedBuffIfParentFinish"] == true,
                fail_if_empty:a["_actionFailedIfNoTarget"] == true,target_count,
            })
        }
        "CheckTargetProfession" => {
            if a["_readProfessionFromBlackboard"]==true||a["_checkSubProfession"]==true {return Err("CheckTargetProfession runtime enum/sub-profession Host not installed".into());}
            let values=a["_profession"].as_array().ok_or("CheckTargetProfession null profession array")?;
            let mut mask=0;
            for value in values {for name in value.as_str().ok_or("CheckTargetProfession profession enum")?.split(',') {mask|=source_profession_bit(name.trim()).ok_or_else(||format!("CheckTargetProfession unsupported enum {name}"))?;}}
            Ok(Op::CheckProfession {at:role(&a["_targetType"],"CheckTargetProfession target")?,mask})
        }
        "FilterCharacterKey" => Ok(Op::FilterCharacterKey {at:role(&a["_sourceType"],"FilterCharacterKey source")?,key:a["_key"].as_str().map(str::to_string)}),
        "FilterCharacterEvolvePhase" => Ok(Op::FilterEvolvePhase {at:role(&a["_sourceType"],"FilterCharacterEvolvePhase source")?,phase:a["_phaseLevel"].as_i64().ok_or("FilterCharacterEvolvePhase _phaseLevel")?}),
        "CheckCharacterInBornState" => Ok(Op::CharacterInBornState{at:role(&a["_ownerType"],"CheckCharacterInBornState owner")?}),
        "IsCharacter" => Ok(Op::IsCharacter {at:role(&a["_targetType"],"IsCharacter target")?}),
        "IsMimicEnemy" => {
            {}
            if let Some(k)=a.as_object().into_iter().flat_map(|m|m.keys()).find(|k|!matches!(k.as_str(),"$type"|"_targetType")) {
                return Err(format!("IsMimicEnemy unknown option {k}"));
            }
            Ok(Op::IsMimicEnemy {at:role(&a["_targetType"],"IsMimicEnemy target")?})
        }
        "IfTarget" => {
            for k in ["_checkApplyWay","_checkMotionTargetFree"] {if a[k]==true {return Err(format!("IfTarget {k} actual getter Host not installed"));}}
            let motion=match a["_motionMask"].as_str(){Some("NONE")=>0,Some("WALK_ONLY")=>1,Some("FLY_ONLY")=>2,Some("ALL")=>3,other=>return Err(format!("IfTarget motion {other:?}"))};
            let unit_type=if a["_checkTargetUnitType"]==true {Some(match a["_unitType"].as_str(){Some("CHARACTER")=>1,Some("ENEMY")=>2,other=>return Err(format!("IfTarget unit type {other:?}"))})}else{None};
            // A7: _checkTargetFree fails a target with Entity.get_isTargetFree
            //  (not located / disappeared, or isTargetFreeWithImmuneFlag).
            Ok(Op::IfTarget {at:role(&a["_targetType"],"IfTarget target")?,motion,alive:a["_checkTargetAlive"]==true,unit_type,target_free:a["_checkTargetFree"]==true})
        }
        "IsBlackboardZero" => Ok(Op::BlackboardZero {value:bbref(a["_var"].as_str().unwrap_or(""),bb)}),
        "UpdateAttributeRawData" => {
            let name=a["_attributeType"].as_str().ok_or("UpdateAttributeRawData attribute")?.to_ascii_lowercase();
            let attr=crate::attributes::Attr::from_bb_key(&name).ok_or_else(||format!("UpdateAttributeRawData unsupported attribute {name}"))?;
            Ok(Op::OverwriteRawAttribute {at:role(&a["_targetType"],"UpdateAttributeRawData target")?,attr,value:bbref(a["_valueKey"].as_str().unwrap_or(""),bb)})
        }
        "RemainingRatioToAttributeModifier" => {
            const FIELDS: &[&str] = &["$type", "_attributeType", "_formulaType", "_isInversed", "_endTime"];
            if !current_cx().buff || a.as_object().is_none_or(|m| m.keys().any(|k| !FIELDS.contains(&k.as_str()))) {
                return Err("RemainingRatioToAttributeModifier unsupported context or field".into());
            }
            let attr = a["_attributeType"].as_str()
                .and_then(|s| crate::attributes::Attr::from_bb_key(&s.to_ascii_lowercase()))
                .ok_or("RemainingRatioToAttributeModifier attribute")?;
            let formula = match a["_formulaType"].as_str() {
                Some("ADDITION") => 0,
                Some("MULTIPLIER") => 1,
                Some("FINAL_ADDITION") => 2,
                Some("FINAL_SCALER") => 3,
                _ => return Err("RemainingRatioToAttributeModifier formula".into()),
            };
            let end_time = a["_endTime"].as_f64().filter(|v| v.is_finite())
                .ok_or("RemainingRatioToAttributeModifier end time")?;
            let inversed = a["_isInversed"].as_bool().ok_or("RemainingRatioToAttributeModifier direction")?;
            Ok(Op::RemainingRatioAttribute {
                attr, formula, inversed, end_time: Fp::from_data(end_time), value: bbref(attr.bb_key(), bb),
            })
        }
        "AttributeModifierWithCertainBuffCount" => {
            {}
            if rt_index("max_stack_cnt").is_some() {return Err("AttributeModifierWithCertainBuffCount mutable max_stack_cnt (native node-field cache not installed)".into());}
            let _default=a["_maxCnt"].as_i64().ok_or("AttributeModifierWithCertainBuffCount _maxCnt")?;
            // [STUB AttributeModifierWithCertainBuffCount] The serialized field
            // is the authored limit when this Buff supplies no board override.
            let max=bb("max_stack_cnt").unwrap_or(_default as f64);
            if !max.is_finite() || max.fract()!=0.0 || max<i32::MIN as f64 || max>i32::MAX as f64 {return Err("AttributeModifierWithCertainBuffCount non-integral/out-of-range max_stack_cnt".into());}
            let name=a["_attributeType"].as_str().ok_or("AttributeModifierWithCertainBuffCount attribute")?.to_ascii_lowercase();
            let attr=crate::attributes::Attr::from_bb_key(&name).ok_or_else(||format!("AttributeModifierWithCertainBuffCount unsupported attribute {name}"))?;
            let formula=match a["_formulaType"].as_str() {Some("ADDITION")=>0,Some("MULTIPLIER")=>1,Some("FINAL_ADDITION")=>2,Some("FINAL_SCALER")=>3,other=>return Err(format!("AttributeModifierWithCertainBuffCount formula {other:?}"))};
            let key=nonempty(&a["_buffKey"]).ok_or("AttributeModifierWithCertainBuffCount empty buff key")?.to_string();
            let out=if a["_writeModifyValueToBB"]==true {nonempty(&a["_writeToBBKey"]).map(|k|rt_slot(k,"AttributeModifierWithCertainBuffCount")).transpose()?} else {None};
            Ok(Op::AttributeByBuffCount {at:role(&a["_targetType"],"AttributeModifierWithCertainBuffCount _targetType")?,attr,formula,max:max as i32,key,value:bbref(attr.bb_key(),bb),one_min:a["_useOneAsMinCnt"]==true,out})
        }
        "AssignAttributeRawDataIntoBlackboard" => {
            if let Some(k)=a.as_object().into_iter().flat_map(|m|m.keys()).find(|k|!matches!(k.as_str(),"$type"|"_blackBoardKey"|"_targetType"|"_attributeType")) {
                return Err(format!("AssignAttributeRawDataIntoBlackboard unsupported option {k}"));
            }
            {}
            let key=nonempty(&a["_blackBoardKey"]).ok_or("AssignAttributeRawDataIntoBlackboard empty output key")?;
            let name=a["_attributeType"].as_str().ok_or("AssignAttributeRawDataIntoBlackboard attribute")?.to_ascii_lowercase();
            let attr=crate::attributes::Attr::from_bb_key(&name).ok_or_else(||format!("AssignAttributeRawDataIntoBlackboard unsupported attribute {name}"))?;
            Ok(Op::BbAssignRawAttribute { at:role(&a["_targetType"],"AssignAttributeRawDataIntoBlackboard _targetType")?,attr,out:rt_slot(key,"AssignAttributeRawDataIntoBlackboard")? })
        }
        "AssignAttributeToBB" => {
            {}
            let key=nonempty(&a["_blackboardKey"]).ok_or("AssignAttributeToBB empty output key")?;
            let name=a["_attributeType"].as_str().ok_or("AssignAttributeToBB attribute")?.to_ascii_lowercase();
            let attr=crate::attributes::Attr::from_bb_key(&name).ok_or_else(||format!("AssignAttributeToBB unsupported attribute {name}"))?;
            Ok(Op::BbAssignAttribute { at:role(&a["_targetType"],"AssignAttributeToBB _targetType")?,attr,scale:bbref_opt(&a["_scaleVar"],bb),out:rt_slot(key,"AssignAttributeToBB")? })
        }
        "FilterByExecuteBlackboardValue" => {
            let key=a["_blackboardKey"].as_str().unwrap_or("");
            let value=a["_valueToCompare"].as_i64().ok_or("FilterByExecuteBlackboardValue _valueToCompare")?;
            let cmp=match a["_condType"].as_str() {
                Some("LT")=>Cmp::Lt,Some("LE")=>Cmp::Le,Some("GT")=>Cmp::Gt,Some("GE")=>Cmp::Ge,Some("EQUALS")=>Cmp::Eq,
                other=>return Err(format!("FilterByExecuteBlackboardValue _condType {other:?}")),
            };
            Ok(Op::FilterExecuteBb { left:bbref(key,bb),right:bbref_opt(&a["_anotherKeyToCompare"],bb),value:Fp::from_int(value),cmp })
        }
        "FinishDerivedBuffById" => {
            if a["_updateOverrideMap"]!=true {return Err("FinishDerivedBuffById _updateOverrideMap false".into());}
            Ok(Op::FinishDerivedById {key:a["_buffKey"].as_str().map(str::to_string),decrement:a["_decCntIfStack"]==true})
        }
        "AOEDamage" => {
            // [STUB AOEDamage] The authored effect is presentation; damage
            // still uses this node's original scale, area and target filter.
            // `_useDamageFromBB` (A6 g9c, rule-spec _GetModifier 10f3990)
            // takes the packet attack from bb `_damageKey` (default 0) instead
            // of the source's atk; `_damageScale` still multiplies it. Keep refusing
            // selector, sourceless and alive-check branches whose Host is
            // still absent.
            for k in ["_useAbilitySelector", "_isNoSourceDamage", "_checkTargetAlive"] {
                if a[k] == true {
                    return Err(format!("AOEDamage {k}"));
                }
            }
            if a["_useAbilitySourceSide"] != true {
                return Err("AOEDamage _useAbilitySourceSide false".into());
            }
            // [STUB ] Each selected unit receives the authored
            // BuffData before its damage packet, including loadFromDB status.
            if !a["_buffs"].is_null() && !a["_buffs"].is_array() {return Err("AOEDamage Buff list malformed".into());}
            let buffs=a["_buffs"].as_array().into_iter().flatten().map(|raw| {
                let pb=prefab_buff_of_template_json(raw)?;
                match crate::component::bind_buff(&pb,bb,true,true)? {
                    Some(cb)=>Ok(Some(ChildBuff(std::sync::Arc::new(cb)))),
                    None if pb.template=="empty" && pb.override_key.is_empty() && !pb.load_from_db=>Ok(None),
                    None=>Err(format!("AOEDamage Buff {} did not bind",pb.key)),
                }
            }).collect::<Result<Vec<_>,String>>()?.into_iter().flatten().collect::<Vec<_>>();
            if !buffs.is_empty() && !CX.with(|cx|cx.get()).buff {return Err("AOEDamage child Buffs require containing Buff context".into());}
            for k in ["_modifierKey", "_maxTargetCountKey"] {
                if a[k].as_str().is_some_and(|s| !s.is_empty()) {
                    return Err(format!("AOEDamage {k}"));
                }
            }
            if a["_filterType"].as_str() != Some("ALL") {
                return Err(format!("AOEDamage _filterType {}", a["_filterType"]));
            }
            let mut radius_bb = None;
            let area = if a["_useRadius"] == true {
                // _TryGetEntities: bb.GetFloatOrDefault(<key literal
                // >, _radius); C9: the literal is "range_radius"
                // (scripts/runtime/resolve_81_literal.py --layout direct-tag).
                // A6 g9c: rule-spec _TryGetEntities 10f3cb0 L132-135 reads it
                // at Execute time; a run-time family key stays its live slot.
                match rt_index("range_radius") {
                    Some(i) => {
                        radius_bb = Some(BbRef::Rt(i));
                        Area::Circle(Fp::from_data(a["_radius"].as_f64().ok_or("AOEDamage _radius")?))
                    }
                    None => Area::Circle(Fp::from_data(bb("range_radius").or_else(|| a["_radius"].as_f64()).ok_or("AOEDamage _radius")?)),
                }
            } else {
                // bb.GetStringOrDefault(<key literal >, _rangeId)
                // -> box; the key is `range_id` (bsthmr_range: `_rangeId`
                // null, buff blackboard range_id "x-5").
                let id = bb_str("range_id").or_else(|| a["_rangeId"].as_str().filter(|s| !s.is_empty()).map(str::to_string)).ok_or("AOEDamage without range id")?;
                Area::Range(id)
            };
            // Execute: bb.GetFpOrDefault(_damageScale, FP 1.0).
            let scale = a["_damageScale"].as_str().filter(|s| !s.is_empty()).and_then(|k| bb(k)).unwrap_or(1.0);
            // A6 g9c: rule-spec _GetModifier 10f3990 (PC field +0xd9 =
            // `_useDamageFromBB`, +0xe0 `_damageKey`, +0xe8
            // `_isNoSourceDamage`; rule-spec layout +0xd1 / +0xd8 / +0xe0 shifted
            // by 8): with a source and `_useDamageFromBB` the packet is
            // CalculateDamageByAtkWithSourceNoOnCalDmg(bb.GetFpOrDefault(
            // `_damageKey`, 0), source, target, `_damageType`, applyWay,
            // damageScale, `_attackType`) instead of CalculateDamageBySource.
            let bb_damage = if a["_useDamageFromBB"] == true {
                Some(nonempty(&a["_damageKey"]).map(|k| bbref(k, bb)).unwrap_or(BbRef::Lit(None)))
            } else {
                None
            };
            Ok(Op::AoeDamage {
                radius_bb, bb_damage,
                src: role(&a["_sourceType"], "AOEDamage _sourceType")?,
                at: role(&a["_targetType"], "AOEDamage _targetType")?,
                dtype: dtype(&a["_damageType"])?,
                scale: Fp::from_data(scale),
                area,
                filter: target_options(&a["_targetOptions"])?,
                exclude_at: a["_excludeTarget"] == true,
                buffs, attack:a.get("_attackType").map(crate::damage_context::SourceAttackType::parse).transpose()?,
            })
        }
        "CreateBuffStacked" => {
            const FIELDS: &[&str] = &["$type", "_buff", "_buffOwner", "_isDerivedBuff",
                "_finishDerivedBuffIfParentFinish", "_stackCntKey", "_stackCnt", "_isDisableOverrideBuff"];
            if let Some(key) = a.as_object().into_iter().flatten().map(|(k,_)| k)
                .find(|k| !FIELDS.contains(&k.as_str())) {
                return Err(format!("CreateBuffStacked unknown field {key}"));
            }
            let owner = role(&a["_buffOwner"], "CreateBuffStacked _buffOwner")?;
            let pb = prefab_buff_of_template_json(&a["_buff"])?;
            let repeated = pb.override_type == 1 || (a["_isDisableOverrideBuff"] == true && pb.disable_override);
            let default_count: i32 = a["_stackCnt"].as_i64().ok_or("CreateBuffStacked missing _stackCnt")?
                .try_into().map_err(|_| "CreateBuffStacked _stackCnt out of range")?;
            let cb = crate::component::bind_buff(&pb, bb, true, true)
                .map_err(|e| format!("CreateBuffStacked {e}"))?
                .ok_or("CreateBuffStacked empty immediate buff Host")?;
            Ok(Op::CreateBuffStacked { buff: ChildBuff(std::sync::Arc::new(cb)), owner,
                derived: a["_isDerivedBuff"] == true,
                finish_if_parent_done: a["_finishDerivedBuffIfParentFinish"] == true,
                count: bbref_opt(&a["_stackCntKey"], bb), default_count, repeated })
        }
        "CreateBuffUseTargetAsSource"=>{
            // [STUB CreateBuffUseTargetAsSource] Ordinary CreateBuff with
            // the explicitly selected target as its real source.
            let mut node=a.clone();node["$type"]="Torappu.Battle.Action.Nodes+CreateBuff, Assembly-CSharp".into();
            node["_useSpecialBuffSource"]=true.into();node["_specialBuffSource"]=node["_target"].clone();
            compile_op(&node,bb,bb_str)
        },
        "AdjustEnemyHeightToRootTile" => Ok(Op::AdjustEnemyRootHeight {
            at: role(&a["_target"], "AdjustEnemyHeightToRootTile target")?,
            instant: a["_instant"].as_bool().ok_or("AdjustEnemyHeightToRootTile instant missing")?,
        }),
        "CreateBuff" => {
            for k in ["_inherateSourceProjectileFromParentBuff"] {
                if a[k] == true {
                    return Err(format!("CreateBuff {k}"));
                }
            }
            let owner = role(&a["_buffOwner"], "CreateBuff _buffOwner")?;
            let source = if a["_useSpecialBuffSource"] == true { Some(role(&a["_specialBuffSource"], "CreateBuff _specialBuffSource")?) } else { None };
            let mut pb = prefab_buff_of_template_json(&a["_buff"])?;
            cache_payload_scales(&mut pb,bb);
            if (owner != Role::BuffOwner && CX.with(|c|c.get()).buff) || template_is_compiling(&crate::enemy_casting_lazy::template(&pb)) || crate::enemy_casting_lazy::needs_runtime_binding(&pb) {
                return Ok(Op::DeferredCreateBuff(Box::new(crate::enemy_casting_lazy::capture(pb,bb,bb_str,
                    OWNER_ENEMY.with(|c|c.get()).unwrap_or(true),owner,source,
                    a["_isDerivedBuff"]==true,a["_finishDerivedBuffIfParentFinish"]==true,1))));
            }
            let cb = crate::component::bind_buff(&pb, bb, true, true).map_err(|e| format!("CreateBuff {e}"))?;
            let Some(cb) = cb else {
                if pb.override_key.is_empty() && !pb.load_from_db {
                    return Ok(Op::CreateInstantBuff { owner });
                }
                return Err(format!("CreateBuff {}: IMMEDIATELY without actions", pb.key));
            };
            Ok(Op::CreateBuff {
                buff: ChildBuff(std::sync::Arc::new(cb)),
                owner,
                source,
                derived: a["_isDerivedBuff"] == true,
                finish_if_parent_done: a["_finishDerivedBuffIfParentFinish"] == true,
                count: 1,
            })
        }
        "CreateBuffs" => {
            // C11 Nodes.CreateBuffs.Execute (rule-spec spec):
            // owner = GetActionTarget(`_buffOwner`), none -> false; the
            // BuffPair (+0x10 buff, +0x18 useBlackboard, +0x1c count, +0x20
            // peeling) gives n = (useBlackboard ? (int)bb.GetFpOrDefault(
            // "times", FP(count)): count) + peeling copies of `buff` (key
            // literal: resolve_81_literal.py --layout direct-tag ->
            // usage 5 index 34504 "times"); each Entity.AddBuff(owner, buff,
            // context buff source, context ability, copy of the blackboard);
            // `_isDerivedBuff` -> parent.AddDerivedBuffSafe(child,
            // `_finishDerivedBuffIfParentFinish`); returns true (n = 0 too).
            let owner = role(&a["_buffOwner"], "CreateBuffs _buffOwner")?;
            let pair = &a["_buffPair"];
            let count = pair["count"].as_i64().unwrap_or(0);
            let base = if pair["useBlackboard"] == true { bb("times").map(|x| (x as f32).trunc() as i64).unwrap_or(count) } else { count };
            let n = (base + pair["peeling"].as_i64().unwrap_or(0)).max(0);
            let pb = prefab_buff_of_template_json(&pair["buff"])?;
            if (owner != Role::BuffOwner && CX.with(|c|c.get()).buff) || template_is_compiling(&crate::enemy_casting_lazy::template(&pb)) || crate::enemy_casting_lazy::needs_runtime_binding(&pb) {
                let mut plan=crate::enemy_casting_lazy::capture(pb,bb,bb_str,
                    OWNER_ENEMY.with(|c|c.get()).unwrap_or(true),owner,None,
                    a["_isDerivedBuff"]==true,a["_finishDerivedBuffIfParentFinish"]==true,n as u32);
                if pair["useBlackboard"]==true {plan.count_from=Some(bbref("times",bb));plan.count_default=count;plan.peeling=pair["peeling"].as_i64().unwrap_or(0);}
                return Ok(Op::DeferredCreateBuff(Box::new(plan)));
            }
            let cb = crate::component::bind_buff(&pb, bb, true, true).map_err(|e| format!("CreateBuffs {e}"))?;
            if n == 0 {
                return Ok(Op::CreateInstantBuff { owner });
            }
            let Some(cb) = cb else {
                if pb.override_key.is_empty() && !pb.load_from_db {
                    return Ok(Op::CreateInstantBuff { owner });
                }
                return Err(format!("CreateBuffs {}: IMMEDIATELY without actions", pb.key));
            };
            Ok(Op::CreateBuff {
                buff: ChildBuff(std::sync::Arc::new(cb)),
                owner,
                source: None,
                derived: a["_isDerivedBuff"] == true,
                finish_if_parent_done: a["_finishDerivedBuffIfParentFinish"] == true,
                count: n as u32,
            })
        }
        "AttachAsDerivedBuffById" => {
            if a["_loadFromBlackboard"]==true||a["_attachToSourceHost"]==true||a["_finishDerivedBuffIfParentFinish"]!=true{return Err("AttachAsDerivedBuffById unsupported key/host/lifetime option".into());}
            Ok(Op::AttachDerivedById{source:role(&a["_sourceType"],"derived source")?,key:nonempty(&a["_buffKey"]).ok_or("derived parent key missing")?.to_string(),finish_without_parent:a["_finishDerivedBuffIfNoParent"]==true})
        }
        "TriggerBuff" => {
            let flag = |k: &str| a[k].as_bool().ok_or_else(|| format!("TriggerBuff {k} missing"));
            Ok(Op::TriggerBuff { force: flag("_force")?, derived: flag("_triggerDerivedBuffs")? })
        }
        "FinishDerivedBuff" => {
            if a["_updateOverrideMap"] != true {
                return Err("FinishDerivedBuff _updateOverrideMap false".into());
            }
            Ok(Op::FinishDerivedBuff)
        }
        "AtkScaleUp" => {
            if !CX.with(|c| c.get()).calc {
                return Err("AtkScaleUp outside ON_CALCULATE_DAMAGE".into());
            }
            for k in ["_filterApplyWay", "_filterNoneApplyWay", "_cancelIfAtkScaleZero", "_overwriteAtkScale"] {
                if a[k] == true {
                    return Err(format!("AtkScaleUp {k}"));
                }
            }
            if a["_filterProjectileKey"].as_str().is_some_and(|s| !s.is_empty()) {
                return Err("AtkScaleUp _filterProjectileKey".into());
            }
            let k = a["_atkScaleKey"].as_str().filter(|s| !s.is_empty()).ok_or("AtkScaleUp without _atkScaleKey")?;
            let default=Fp::from_data(a["_defaultValue"].as_f64().ok_or("AtkScaleUp serialized default missing")?);
            Ok(Op::AtkScaleUp { scale: bbref_live(k,bb), default })
        }
        "IfNot" => Ok(Op::IfNot),
        "AlwaysNext" => Ok(Op::AlwaysNext),
        "CheckTriggerable" => {
            if !CX.with(|c|c.get()).buff {return Err("CheckTriggerable outside a buff context".into());}
            if a.as_object().is_some_and(|m|m.keys().any(|k|k!="$type")) {return Err("CheckTriggerable unknown field".into());}
            Ok(Op::CheckTriggerable)
        }
        "CheckCharSkillAffecting"=>{
            if a["_checkTargetHost"]!=false||a["_checkSpShowedBuff"]!=false{return Err("CheckCharSkillAffecting host/UI binding not supported".into());}
            if a.as_object().is_none_or(|m|m.keys().any(|k|!matches!(k.as_str(),"$type"|"_targetType"|"_checkTargetHost"|"_checkSpShowedBuff"))){return Err("CheckCharSkillAffecting unknown field".into());}
            Ok(Op::CheckSkillAffecting{at:role(&a["_targetType"],"CheckCharSkillAffecting target")?})
        }
        "ModifyCost" if false => Err(format!("{class} not an interpreter kind")),
        "ModifyCost" => {
            // [STUB ModifyCost] "攻击会扣除一定费用": an enemy effect changes
            // the same deployment pool; the source role is attribution only.
            let k = nonempty(&a["_blackboardKey"]).ok_or("ModifyCost key missing")?;
            let delta = bb(k).filter(|v|v.is_finite()).ok_or("ModifyCost value missing")?;
            let delta = (delta as f32).floor() as i64;
            // [STUB ModifyCost] For an after-damage effect MAIN_TARGET is
            // the actual packet victim; it attributes the displayed cost.
            let src=if a["_sourceType"]=="MAIN_TARGET" && CX.with(|c|c.get()).modifier {Role::ModifierTarget}
                else {role(&a["_sourceType"], "ModifyCost _sourceType")?};
            Ok(Op::ModifyCost { src, delta })
        }
        "ModifyLifePoint" => {
            let k = nonempty(&a["_blackboardKey"]).ok_or("ModifyLifePoint blackboard key missing")?;
            let v = bb(k).filter(|v|v.is_finite()).ok_or("ModifyLifePoint explicit blackboard value missing")?;
            let v = (v as f32).floor() as i64;
            let delta = if a["_isSub"] == true { -v } else { v };
            if delta > 0 {
                return Err(format!("ModifyLifePoint gain {delta}"));
            }
            let src=role(&a["_sourceType"],"ModifyLifePoint _sourceType")?;
            Ok(if a["_isReachExit"]==true{Op::ReachExitLifePoint{src,delta}}else{Op::ModifyLifePoint{src,delta}})
        }
        "DamageViaAttr" => {
            for k in ["_multiplierByKey", "_isUndeadable", "_skipModifierEvent"] {
                if a[k] == true {
                    return Err(format!("DamageViaAttr {k}"));
                }
            }
            // Only the source-read form (`_getAttrFromTarget`) ships; the
            // target-read form with no source is a NoSource packet.
            if a["_getAttrFromTarget"] != true {
                return Err("DamageViaAttr without _getAttrFromTarget".into());
            }
            // A7: _applyWay NONE as MELEE / RANGED -- the packet carries no
            // apply way here, so the three read alike (假设：no apply-way
            // filter sees these packets).
            if a["_attackType"].as_str().is_some_and(|s| s != "NORMAL") || a["_applyWay"].as_str().is_some_and(|s| s != "MELEE" && s != "RANGED" && s != "NONE") {
                return Err(format!("DamageViaAttr _attackType {} / _applyWay {}", a["_attackType"], a["_applyWay"]));
            }
            let native = match a["_attributeType"].as_str() {
                Some("MAX_HP") => 0,
                Some("ATK") => 1,
                Some("DEF") => 2,
                Some("MAGIC_RESISTANCE") => 3,
                Some("MOVE_SPEED") => 6,
                other => return Err(format!("DamageViaAttr _attributeType {other:?}")),
            };
            let attr = crate::attributes::Attr::from_native(native).ok_or("DamageViaAttr attribute")?;
            let key = a["_blackboardKey"].as_str().unwrap_or("");
            let scale = if key.is_empty() { Some(0.0) } else { bb(key) }.ok_or_else(|| format!("DamageViaAttr blackboard {key} missing"))?;
            Ok(Op::DamageViaAttr { src: role(&a["_sourceType"], "DamageViaAttr _sourceType")?, at: role(&a["_targetType"], "DamageViaAttr _targetType")?, attr, dtype: dtype(&a["_damageType"])?, scale: Fp::from_data(scale), ignore_for_sp: a["_ignoreForSp"] == true })
        }
        "CheckIfDamageHasSharedFlags"=>{
            let mask=if let Some(i)=a["_sharedFlags"].as_i64(){if !(0..32).contains(&i){return Err("shared flag index out of bounds".into());}1u32<<(i as u32)}else{
                match a["_sharedFlags"].as_str(){Some("INSTANT_KILL_LIKE_DAMAGE")=>1<<13,Some("ENVIRONMENT_DAMAGE")=>1<<5,Some("ELEMENT_ENVIRONMENT_DAMAGE")=>1<<14,Some(name)=>crate::trap_runtime::shared_flag(name).ok_or_else(||format!("unknown shared flag {name}"))?,None=>return Err("shared flag index missing".into())}
            };
            Ok(Op::CheckDamageShared{mask,unset:a["_isUnset"].as_bool().ok_or("shared flag unset missing")?})
        }
        "AdvancedApplyDamage" => {
            for k in ["_baseOnHostAtk", "_forceUseProjectileCachedAtk", "_assignRealDamageToBB", "_assignFinalDamageToBB", "_skipModifierEvent", "_noSource", "_onlyUseSourceOnCalculateDamage", "_getCachedAtkFromBlackboard", "_useSourceWhenUseCachedAtk", "_setSharedFlag"] {
                if a[k] == true {
                    return Err(format!("AdvancedApplyDamage {k}"));
                }
            }
            if a["_modifierKey"].as_str().is_some_and(|s| !s.is_empty()) {
                // [STUB AdvancedApplyDamage] A-9807: AddCustomKey
                // annotates the packet. Keep the source key on the operation;
                // no key-dependent filter is represented as successful here.
                let mut plain=a.clone(); plain["_modifierKey"]=Value::String(String::new());
                return Ok(Op::NamedDamage {key:a["_modifierKey"].as_str().unwrap().into(),damage:Box::new(compile_op(&plain,bb,bb_str)?)});
            }
            for k in ["_ignoreMissFlag", "_ignoreCancelReasonMask"] {
                if a[k].as_str().is_some_and(|s| s != "NONE") {
                    return Err(format!("AdvancedApplyDamage {k} {}", a[k]));
                }
            }
            let attack=if a.get("_attackType").is_some_and(|v|!v.is_null()){native_attack_type(&a["_attackType"])?}else{None};
            if attack.is_some_and(|t|t!=crate::damage_context::SourceAttackType::NORMAL) || a["_ignoreForSp"]==true{
                let damage_type = if a["_damageType"] == "ELEMENT" {
                    DamageType::Elemental
                } else {
                    dtype(&a["_damageType"])?
                };
                let attack=attack.unwrap_or(crate::damage_context::SourceAttackType::NORMAL);
                let var=a["_atkScaleVar"].as_str().unwrap_or("");
                return Ok(Op::AdvancedDamageTyped{src:role(&a["_sourceType"],"AdvancedApplyDamage source")?,at:role(&a["_targetType"],"AdvancedApplyDamage target")?,dtype:damage_type,scale:bbref(var,bb),default:Fp::from_data(a["_defaultAtkScale"].as_f64().ok_or("typed attack default scale missing")?),attack,ignore_for_sp:a["_ignoreForSp"]==true});
            }
            let var = a["_atkScaleVar"].as_str().unwrap_or("");
            if !var.is_empty() && rt_index(var).is_some() {
                if !CX.with(|c|c.get()).buff {return Err("AdvancedApplyDamage dynamic scale requires a buff blackboard context".into());}
                return Ok(Op::AdvancedApplyDamageRt {src:role(&a["_sourceType"],"AdvancedApplyDamage _sourceType")?,at:role(&a["_targetType"],"AdvancedApplyDamage _targetType")?,dtype:dtype(&a["_damageType"])?,scale:bbref(var,bb),default:Fp::from_data(a["_defaultAtkScale"].as_f64().unwrap_or(1.0))});
            }
            let scale = if var.is_empty() { None } else { bb(var) }.or_else(|| a["_defaultAtkScale"].as_f64()).ok_or("AdvancedApplyDamage atk scale")?;
            Ok(Op::AdvancedApplyDamage { src: role(&a["_sourceType"], "AdvancedApplyDamage _sourceType")?, at: role(&a["_targetType"], "AdvancedApplyDamage _targetType")?, dtype: dtype(&a["_damageType"])?, scale: Fp::from_data(scale) })
        }
        "TriggerEnemySkill" => {
            if OWNER_ENEMY.with(|c| c.get()) != Some(true) {
                return Err("TriggerEnemySkill outside an enemy-owned buff".into());
            }
            for k in ["_checkSkillActive", "_checkSkillReady", "_assignCombatAbility", "_forceFindTargetBySkillSelector"] {
                if a[k] == true {
                    return Err(format!("TriggerEnemySkill {k}"));
                }
            }
            // [STUB TriggerEnemySkill] The authored skill_name string overrides
            // the serialized fallback, as it does for numeric Buff boards.
            let name = bb_str("skill_name").or_else(||bb_str("skill"))
                .or_else(||a["_skillName"].as_str().map(str::to_string))
                .filter(|s|!s.is_empty()).ok_or("TriggerEnemySkill _skillName")?;
            let interrupt = if a["_interruptCurAbility"] == true { 1 } else if a["_interruptCurAbilityUnlessItIsExpectedAbility"] == true { 2 } else { 0 };
            Ok(Op::TriggerEnemySkill { owner: role(&a["_ownerType"], "TriggerEnemySkill _ownerType")?, target: role(&a["_targetType"], "TriggerEnemySkill _targetType")?, name: name.to_string(), interrupt, try_direct: a["_tryCastDirectlyWhenNoTarget"] == true })
        }
        "SummonEnemiesFollowMyRoute" if a["_addBuffToEnemy"]==true => {
            // [STUB SummonEnemiesFollowMyRoute] The summon and its authored
            // birth Buff use the same ordinary route/birth host.
            let mut node=a.clone();node["_additionalBuff"]=serde_json::json!([a["_buffToEnemy"].clone()]);
            crate::enemy_casting_cleanup::compile("SummonEnemiesFollowMyRouteWithBuff",&node,bb,bb_str)
                .map(|p|Op::CastingCleanup(Box::new(p)))
        },
        "SummonEnemiesFollowMyRoute" => compile_summon(a, bb, bb_str),
        class if crate::global_unit_status::KINDS.contains(&class) => crate::global_unit_status::compile(class,a,bb),
        "CheckEnemyTalentContainsKey" => {
            if a.as_object().is_none_or(|m|m.keys().any(|k|!matches!(k.as_str(),"$type"|"_source"|"_key"))) {
                return Err("CheckEnemyTalentContainsKey unknown field".into());
            }
            Ok(Op::EnemyTalentKey {at:role(&a["_source"],"CheckEnemyTalentContainsKey source")?,
                key:a["_key"].as_str().ok_or("CheckEnemyTalentContainsKey key missing")?.into()})
        },
        "CheckHeightTypeOfCharacterRootTile" | "CheckEnemyId" => {
            let fields: &[&str] = match class {
                "CheckHeightTypeOfCharacterRootTile" => &["$type", "_targetType", "_heightType", "_isUnset"],
                _ => &["$type", "_targetType", "_filterIds", "_isUnset", "_loadIdFromBb"],
            };
            if let Some(k) = a.as_object().into_iter().flat_map(|m| m.keys()).find(|k| !fields.contains(&k.as_str())) {
                return Err(format!("{class} unsupported field {k}"));
            }
            let at = role(&a["_targetType"], class)?;
            match class {
                "CheckHeightTypeOfCharacterRootTile" => {
                    let height = a["_heightType"].as_str().and_then(crate::g3d_predicate::height_from_name).ok_or("CheckHeightTypeOfCharacterRootTile unknown heightType")?;
                    Ok(Op::CharacterRootHeight { at, height, unset: a["_isUnset"].as_bool().ok_or("root height isUnset missing")? })
                }
                _ => {
                    if a["_loadIdFromBb"] == true { return Err("CheckEnemyId dynamic loadIdFromBb source literal unresolved".into()); }
                    let ids = match &a["_filterIds"] {
                        Value::Null => Vec::new(),
                        Value::Array(ids) => ids.iter().map(|v| v.as_str().map(str::to_string).ok_or_else(|| "CheckEnemyId filterIds non-string member".to_string())).collect::<Result<Vec<_>,_>>()?,
                        _ => return Err("CheckEnemyId filterIds is not an array".into()),
                    };
                    Ok(Op::EnemyId { at, ids, unset: a["_isUnset"].as_bool().ok_or("CheckEnemyId isUnset missing")? })
                }
            }
        }
        "SummonEnemyWithRuntimeRoute" => compile_runtime_summon(a, bb, bb_str),
        "EnemyHasValidToken" | "EnemyKillToken" => {
            if OWNER_ENEMY.with(|c| c.get()) != Some(true) {
                return Err(format!("{class} outside an enemy-owned buff"));
            }
            let at = role(&a["_target"], "token _target")?;
            Ok(if class == "EnemyHasValidToken" { Op::HasToken { at } } else { Op::KillToken { at } })
        }
        "TriggerEnvSystem" => {
            if a.as_object().is_none_or(|o|o.keys().any(|k|!matches!(k.as_str(),
                "$type"|"_envKey"|"_target"|"_triggerWithEvent"|"_eventName"|"_triggerWithBlackboard"|"_readResultFromBlackboard"|"_tryRuntimeLoad"))) {
                return Err("TriggerEnvSystem unknown source option".into());
            }
            for flag in ["_readResultFromBlackboard","_triggerWithBlackboard","_triggerWithEvent","_tryRuntimeLoad"] {
                if a[flag].as_bool()!=Some(false) {return Err(format!("TriggerEnvSystem {flag}: ordinary branch only"));}
            }
            let key=a["_envKey"].as_str().ok_or("TriggerEnvSystem _envKey missing")?;
            Ok(Op::TriggerEnvironment {key:key.to_owned(),at:role(&a["_target"],"TriggerEnvSystem _target")?})
        }
        "CheckTargetRootTileInfoMask" => {
            if a.as_object().is_none_or(|o| o.keys().any(|k| !matches!(k.as_str(), "$type"|"_infoMask"|"_targetType"))) {
                return Err("CheckTargetRootTileInfoMask unknown source option".into());
            }
            let mask = if let Some(n) = a["_infoMask"].as_i64() {
                i32::try_from(n).map_err(|_| "TileInfoMask outside native Int32")? as u32
            } else {
                let value = a["_infoMask"].as_str().ok_or("TileInfoMask source missing")?;
                let mut mask = 0;
                for part in value.split([',','|']) {
                    mask |= match part.trim() {
                        "DEFAULT"=>1, "PROJECTILE_TRAP_VALID"=>2,
                        "FIRST_REVEALED"=>4, "KEEP_REVEALED"=>8,
                        _=>return Err(format!("TileInfoMask {value}: unknown enum value")),
                    };
                }
                mask
            };
            Ok(Op::RootTileInfoMask { at:role(&a["_targetType"],"CheckTargetRootTileInfoMask _targetType")?, mask })
        }
        "TriggerAbility" => {
            // [STUB TriggerAbility] A non-direct named cast uses the
            // ordinary enabled/cooldown/target gate at its real owner.
            if a["_checkCanUseAblityFlag"]==true && a["_castDirectly"]==true {
                return Err("TriggerAbility direct can-use branch unavailable".into());
            }
            for k in ["_useFirstActiveAbility", "_useCastResult", "_triggerHostAbility", "_notInterruptAbilityIfCasting"] {
                if a[k] == true {
                    return Err(format!("TriggerAbility {k}"));
                }
            }
            // bb.GetStringOrDefault(<key literal, not read>, _abilityName).
            let name=bb_str("ability_name").or_else(||a["_abilityName"].as_str().filter(|s|!s.is_empty()).map(str::to_string)).ok_or("TriggerAbility _abilityName")?;
            let owner=role(&a["_ownerType"], "TriggerAbility _ownerType")?;
            let target=role(&a["_targetType"], "TriggerAbility _targetType")?;
            if a["_castDirectly"]==true {Ok(Op::TriggerAbility{owner,target,name:name.into()})}
            else {Ok(Op::TriggerAbilityTargeted{owner,target,name:name.into(),checked:a["_checkCanUseAblityFlag"]==true})}
        }
        "InterruptAbility" => {
            {}
            if OWNER_ENEMY.with(|c| c.get()) != Some(true) {
                return Err("InterruptAbility outside an enemy-owned buff".into());
            }
            for k in ["_useCurrentAbility", "_emitAttackFinishOnly", "_useBlackboardCardUidAsOwner"] {
                if a[k] == true { return Err(format!("InterruptAbility {k}")); }
            }
            {}
            if bb_str("ability_name").is_some() {
                return Err("InterruptAbility ability name from the blackboard".into());
            }
            let name = a["_abilityName"].as_str().filter(|s| !s.is_empty()).ok_or("InterruptAbility _abilityName")?;
            if a["_stopAffect"] == true {
                return Ok(Op::StopAffectAbility { owner: role(&a["_ownerType"], "InterruptAbility _ownerType")?, name: name.to_string() });
            }
            Ok(Op::InterruptAbility { owner: role(&a["_ownerType"], "InterruptAbility _ownerType")?, name: name.to_string() })
        }
        "Knockback" => {
            if a["_useSourceDirection"] != false {
                return Err("Knockback source-facing branch unavailable".into());
            }
            let force = bb("force")
                .filter(|value| value.is_finite() && value.fract() == 0.0)
                .ok_or("Knockback integer force missing")?;
            Ok(Op::KnockbackRelative {
                source: role(&a["_source"], "Knockback source")?,
                target: role(&a["_target"], "Knockback target")?,
                force: Fp::from_data(force),
            })
        }
        "SwitchMode" => {
            let mut mode = a["_modeIndex"].as_i64().ok_or("SwitchMode _modeIndex")?;
            if a["_loadModeFromBlackboard"] == true {
                if let Some(v) = bb("mode") {
                    mode = v as i64;
                }
            }
            if a["_restoreDefault"] == true {
                mode = 0;
            }
            if !(0..8).contains(&mode) {
                return Err(format!("SwitchMode mode {mode}"));
            }
            Ok(Op::SwitchMode { at: role(&a["_targetType"], "SwitchMode _targetType")?, mode: mode as u8, restart: a["_restartFSM"] == true })
        }
        "CheckBlockMode" => {
            let mode=match a["_blockMode"].as_str(){Some("WALK")=>0,Some("FLY")=>1,_=>return Err("CheckBlockMode unknown/missing mode".into())};
            Ok(Op::CheckBlockMode{at:role(&a["_targetType"],"CheckBlockMode target")?,mode})
        },
        "EmitProjectile" => {
            if let Some(plan)=crate::enemy_attack_payload_hosts::aura_projectile(a,bb){return plan;}
            let payload_key=bb_str("projectile").or_else(||a["_projectileKey"].as_str().filter(|s|!s.is_empty()).map(str::to_string));
            if let Some(key)=payload_key {
                if let Some(plan)=crate::enemy_projectile_payload_hosts::compile(&key,bb,bb_str)? {
                    for k in ["_emitOnRootTile","_targetPosFromBB","_useProjectileAsTarget","_useTileAsTarget","_useAbilityTileSelector","_cacheAtkToActions"] {
                        if a[k]==true{return Err(format!("EmitProjectile payload {k} unsupported"));}
                    }
                    if a["_ev"]!="ON_HIT_OBJECT" || (a["_overwriteActions"]!=true && !a["_actions"].is_null()){return Err("payload projectile registration branch unsupported".into());}
                    // [STUB EmitProjectile._extraBlackboard] The literal payload
                    // carries the emitting Buff's already-bound numeric/string
                    // operands. No empty/default blackboard replaces it.
                    let mut actions=if a["_actions"].is_null(){vec![]}else{with_cx(Cx{buff:false,modifier:false,active_modifier:false,projectile:true,calc:false,hpzero:false,applied:false,main_target:true,character_skill_callback:current_cx().character_skill_callback},||compile_list(&a["_actions"],bb,bb_str))?};
                    if a["_buffDataList"].as_array().is_some_and(|v|!v.is_empty()) {
                        if a["_extraBlackboard"]==true {
                            // [STUB EmitProjectile] Carried BuffData binds on
                            // real contact using the emitter's captured board.
                            for raw in a["_buffDataList"].as_array().unwrap().iter().rev(){
                                let node=serde_json::json!({"$type":"Torappu.Battle.Action.Nodes+CreateBuff","_buff":raw,"_buffOwner":"TARGET","_useSpecialBuffSource":true,"_specialBuffSource":"SOURCE","_isDerivedBuff":false,"_finishDerivedBuffIfParentFinish":false});
                                actions.insert(0,compile_op(&node,bb,bb_str)?);
                            }
                        } else {actions.insert(0,Op::CastingAdjacent(Box::new(crate::enemy_casting_adjacent::projectile_buffs(&a["_buffDataList"],bb)?)));}
                    }
                    return Ok(Op::EnemyProjectilePayload{src:role(&a["_sourceType"],"payload source")?,at:role(&a["_targetType"],"payload target")?,plan,actions,inherit_bb:a["_extraBlackboard"]==true});
                }
            }
            for k in ["_emitOnRootTile", "_targetPosFromBB", "_useSourceAsProjectileSource", "_useProjectileAsTarget", "_useTargetAsStartPoint", "_useSourceProjectileAsStartPoint", "_extraBlackboard", "_useTileAsTarget", "_cacheAtkToActions", "_useSnapshotAbilityWhenFromBuff", "_useTargetRootTile", "_useAbilityTileSelector", "_useAbilityFromOther"] {
                if a[k] == true {
                    return Err(format!("EmitProjectile {k}"));
                }
            }
            // C9 RegisterActions stores (ev -> actions) on the
            // projectile's ActionController; the reach event is
            // ActionController.OnProjectileReached, which runs
            // the list registered for ON_REACHED_TARGET once, before the
            // behaviours and _DealHitTraceTarget (Projectile.DealProjectileReached
            //  L40-60).
            let reach = match a["_ev"].as_str() {
                Some("ON_HIT_OBJECT") => false,
                Some("ON_REACHED_TARGET") => true,
                other => return Err(format!("EmitProjectile _ev {other:?}")),
            };
            let hit_buffs=if a["_buffDataList"].as_array().is_some_and(|b|!b.is_empty()) {
                Some(crate::enemy_casting_adjacent::projectile_buffs(&a["_buffDataList"],bb)?)
            }else{None};
            let key = bb_str("projectile").or_else(|| a["_projectileKey"].as_str().filter(|s| !s.is_empty()).map(str::to_string)).ok_or("EmitProjectile without projectile key")?;
            let presentation_only=hit_buffs.is_none() && a["_actions"].as_array().is_none_or(|v|v.is_empty())
                && crate::enemy_skill_projectile::presentation_attachment(&key);
            if reach {
                // The event execution stage is now readable.
                // Non-empty raw registrations still require actual Buff.ability
                // and the registration producer. Do not
                // substitute an empty/null ability just to admit the list.
                if a["_actions"].as_array().is_some_and(|v| !v.is_empty()) {
                    let why = {
                        "event execution Host available (0x0601171f), but Buff.ability producer (0x06017ef6) and RegisterActions (0x06011714) are not closed"
                    };
                    return Err(format!("EmitProjectile ON_REACHED_TARGET _actions ({why})"));
                }
            } else if !presentation_only && (a["_overwriteActions"] != true
                || hit_buffs.is_none() && a["_actions"].as_array().is_none_or(|v|v.is_empty())) {
                // RegisterActions appends to the ability's
                // GetProjectileActions: not readable in a buff graph.
                return Err("EmitProjectile actions from the ability (GetProjectileActions)".into());
            }
            // [STUB EmitProjectile/AttachToTarget] An attachment with no
            // gameplay actions or Buffs is a visual marker. Keep its node
            // successful so the following literal relocation still runs.
            if presentation_only {
                return Ok(Op::AlwaysNext);
            }
            let pr = crate::prefab::get().projectiles.get(&key).ok_or_else(|| format!("EmitProjectile projectile {key} unknown"))?;
            let speed = pr.speed.filter(|v| *v > 0.0).ok_or_else(|| format!("EmitProjectile projectile {key} without speed"))?;
            let area = match &pr.hit {
                None => None,
                Some(h) => {
                    if h.other.iter().any(|o|!o.starts_with("_rangeToLoad=")) || h.classes.iter().any(|c| !crate::component::projectile_hit_class_ok(c)&&!matches!(c.as_str(),"CircleRange"|"AdvancedMovement")) || (h.side != 1 && h.side != 2) || h.category != 1 {
                        return Err(format!("EmitProjectile projectile {key} hit options"));
                    }
                    // [STUB HitBehaviour] A stationary area burst contacts
                    // the actual units in its authored radius at emission.
                    // Moving projectile contacts retain the existing flight.
                    if !h.on_reach && a["_sourceType"]!=a["_targetType"] {
                        return Err(format!("EmitProjectile projectile {key}: moving contact host unavailable"));
                    }
                    let r = pr.radius.ok_or_else(|| format!("EmitProjectile projectile {key} without collider radius"))?;
                    Some((Fp::from_data(r), TargetFilter { same_side: h.side == 1, side_any: false, motion: h.motion, category: h.category, tf: h.advanced, atf: h.advanced , selective: None }))
                }
            };
            let mut actions = if reach { Vec::new() } else { with_cx(Cx { buff: false, modifier: false, active_modifier: false, projectile: true, calc: false, hpzero: false, applied: false, main_target: true, character_skill_callback: current_cx().character_skill_callback }, || compile_list(&a["_actions"], bb, bb_str))? };
            if actions.iter().any(|o| !matches!(o, Op::AdvancedApplyDamage { .. })) {
                return Err("EmitProjectile actions other than AdvancedApplyDamage".into());
            }
            if let Some(buffs)=hit_buffs{actions.insert(0,Op::CastingAdjacent(Box::new(buffs)));}
            let stop=crate::projectile_stop_buffs::compile(&key,bb,!OWNER_ENEMY.with(|s|s.get()).unwrap_or(false))?;
            Ok(Op::EmitProjectile {
                src: role(&a["_sourceType"], "EmitProjectile _sourceType")?,
                at: role(&a["_targetType"], "EmitProjectile _targetType")?,
                stop,
                proj: std::sync::Arc::new(ProjSpec { key, speed: Fp::from_data(speed), area, actions, reached_actions: Vec::new(), hits: None }),
            })
        }
        "FilterByBuffStackCount" => {
            // [STUB FilterByBuffStackCount] Independent Buff count and the
            // first instance stack are distinct authored queries.
            for k in ["_checkSnapshotBuff", "_checkBuffSource", "_checkTargetHost"] {
                if a[k] == true {
                    return Err(format!("FilterByBuffStackCount {k}"));
                }
            }
            let key = a["_buffKey"].as_str().filter(|s| !s.is_empty()).ok_or("FilterByBuffStackCount _buffKey")?;
            let base = match a["_stackCountKey"].as_str().filter(|s| !s.is_empty()) {
                Some(k) => bb(k).ok_or_else(|| format!("FilterByBuffStackCount blackboard {k} missing"))? as i64,
                None => a["_stackCount"].as_i64().unwrap_or(0),
            };
            let cmp = match a["_condType"].as_str() {
                Some("LT") => Cmp::Lt,
                Some("LE") => Cmp::Le,
                Some("GT") => Cmp::Gt,
                Some("GE") => Cmp::Ge,
                Some("EQUALS") => Cmp::Eq,
                other => return Err(format!("FilterByBuffStackCount _condType {other:?}")),
            };
            Ok(Op::FilterStackCount { instances:a["_checkFromUnoverridableBuffCount"]==true, at: role(&a["_targetType"], "FilterByBuffStackCount _targetType")?, key: key.to_string(), threshold: base + a["_stackCountPeeling"].as_i64().unwrap_or(0), cmp })
        }
        "CheckBlocked" => {
            if a["_checkBlockedBySourceToken"] == true {
                return Err("CheckBlocked _checkBlockedBySourceToken".into());
            }
            let by = if a["_checkBlockedBySource"] == true { Some(role(&a["_sourceType"], "CheckBlocked _sourceType")?) } else { None };
            let count = (a["_checkBlockedCount"] == true).then(|| (bb("min_cnt").map(|v| v as i64).unwrap_or(1), bb("max_cnt").map(|v| v as i64).unwrap_or(-1)));
            Ok(Op::CheckBlocked { at: role(&a["_targetType"], "CheckBlocked _targetType")?, by, count })
        }
        "CheckUnitAlive" | "CheckEntityDisappeared" | "CheckEnemyUnbalanced" if false => Err(format!("{} not an interpreter kind", class_of(a))),
        "IfTargetSide" => {
            {}
            // Serialized field is named _sideMask, but native Execute compares
            // the complete enum value; combined flags are never a membership test.
            let side = match a["_sideMask"].as_str() {
                Some("NONE") => 0, Some("ALL") => 7,
                Some(s) => {
                    let mut value = 0;
                    for flag in s.split(',').map(str::trim) {
                        value |= match flag { "ALLY" => 1, "ENEMY" => 2, "NEUTRAL" => 4,
                            _ => return Err(format!("IfTargetSide unknown side {flag}")) };
                    }
                    value
                }
                None => a["_sideMask"].as_i64().filter(|v| (0..=7).contains(v))
                    .ok_or("IfTargetSide _sideMask missing or invalid")?,
            };
            Ok(Op::IfTargetSide { at: role(&a["_targetType"], "IfTargetSide _targetType")?, side })
        }
        "CheckUnitInRebornState" => Ok(Op::CheckReborn { at:role(&a["_ownerType"],"CheckUnitInRebornState owner")? }),
        "SwitchToRebornState" => Ok(Op::ManualReborn { at:role(&a["_targetType"],"SwitchToRebornState target")?,force:a["_isForce"] == true }),
        "CheckUnitAlive" => Ok(Op::CheckAlive { at: role(&a["_ownerType"], "CheckUnitAlive _ownerType")? }),
        "CheckEntityDisappeared" => Ok(Op::CheckDisappeared { at: role(&a["_targetType"], "CheckEntityDisappeared _targetType")? }),
        "CheckEnemyUnbalanced" => Ok(Op::CheckUnbalanced { at: role(&a["_targetType"], "CheckEnemyUnbalanced _targetType")? }),
        "FilterByBlackboardValue" | "CheckContainsDerviedBuff" | "CheckAbnormalImmune" if false => Err(format!("{} not an interpreter kind", class_of(a))),
        "FilterDamageModifer" if a["_checkHasScource"] == true => {
            // A6 g6b: FilterDamageModifer.Execute L202-211 (token
            // ; fields rule-spec fields.jsonl +0x38 `_checkHasScource`,
            // +0x39 `_isNoSource`). The has-source test is the LAST query of
            // the node (after isDamage / cancelled / attack / applyWay / damage
            // mask / shared flag / modifier source), so the remaining fields
            // compile exactly as a node without it and run first.
            let mut rest = a.clone();
            rest["_checkHasScource"] = Value::Bool(false);
            let filter = compile_op(&rest, bb, bb_str)?;
            if !matches!(filter, Op::FilterDamageContext { .. } | Op::FilterSharedFlag { .. }) {
                return Err("FilterDamageModifer _checkHasScource: unexpected inner filter shape".into());
            }
            let no_source = match &a["_isNoSource"] {
                Value::Bool(b) => *b,
                other => return Err(format!("FilterDamageModifer _isNoSource {other}")),
            };
            Ok(Op::FilterModifierHasSource { filter: Box::new(filter), no_source })
        }
        "FilterDamageModifer" => {
            {}
            //  L62-78: get_isDamage precedes the attack mask.
            // No source-identity/applyWay/etc default is inferred here.
            let exclude_cancelled=a["_filterModifierCancelled"]==true;
            if (a["_filterAttackType"] == true || a["_filterDamageType"] == true
                || exclude_cancelled) {
                {}
                for k in ["_filterModifierSource", "_filterBySourceId",
                          "_checkHasScource", "_filterApplyWay"] {
                    if a[k] == true { return Err(format!("FilterDamageModifer {k}")); }
                }
                let attack = if a["_filterAttackType"] == true { Some(crate::damage_context::SourceAttackType::parse(&a["_attackTypeFilter"])?) } else { None };
                //  L94-102 -> Misc.IndexBelongToBinaryMask.
                let damage = if a["_filterDamageType"] == true { Some(crate::damage_context::DamageMask::parse(&a["_damageMask"])?) } else { None };
                let shared = if a["_filterSharedMask"] == true {
                    Some(crate::trap_runtime::shared_flag(a["_sharedFlag"].as_str().unwrap_or(""))
                        .ok_or_else(|| format!("FilterDamageModifer _sharedFlag {}", a["_sharedFlag"]))?)
                } else { None };
                return Ok(Op::FilterDamageContext { exclude_cancelled, attack, damage, shared });
            }

            for k in ["_filterAttackType", "_filterDamageType", "_filterModifierSource", "_filterBySourceId",
                      "_checkHasScource", "_filterModifierCancelled", "_filterApplyWay"] {
                if a[k] == true {
                    return Err(format!("FilterDamageModifer {k}"));
                }
            }
            if a["_filterSharedMask"] != true {
                return Ok(Op::FilterDamageContext {exclude_cancelled:false,attack:None,damage:None,shared:None});
            }
            let mask = crate::trap_runtime::shared_flag(a["_sharedFlag"].as_str().unwrap_or(""))
                .ok_or_else(|| format!("FilterDamageModifer _sharedFlag {}", a["_sharedFlag"]))?;
            Ok(Op::FilterSharedFlag { mask })
        }
        "CheckContainsDerviedBuff" => Ok(Op::CheckDerived { key: a["_derviedBuffKey"].as_str().filter(|s| !s.is_empty()).map(str::to_string) }),
        "CheckTileCntInAttackRange" => {
            let cmp = cond_type(&a["_condType"], "CheckTileCntInAttackRange")?;
            let key = a["_blackboardKey"].as_str().filter(|s| !s.is_empty()).unwrap_or("cnt");
            let value = crate::nodes::bbref(key, bb);
            Ok(Op::CheckTileCntInAttackRange { cmp, value, ignore_contains: a["_ignoreContainsCharacter"] == true })
        }
        "CheckAbnormalCombo" => crate::enemy_owner_buff_hosts::combo(role(&a["_targetType"],"CheckAbnormalCombo target")?,&a["_abnormalCombo"],a["_isUnset"]==true),
        "SaveHpToDynamicVar" => {
            // [STUB SaveHpToDynamicVar] Split offspring inherit the source's
            // already lost HP through the authored dynamic stack count.
            if a["_saveType"]!="LOST_HP" || nonempty(&a["_buffNameOfBlackboard"]).is_some() {return Err("SaveHpToDynamicVar save type/foreign board not hosted".into());}
            Ok(Op::OwnerSaveLostHp {source:role(&a["_targetType"],"SaveHpToDynamicVar target")?,out:rt_slot("dynamic","SaveHpToDynamicVar output")?,always:a["_alwaysAssign"]==true})
        }
        "Act46SideAvalancheForCharacterFromOutside" => {
            // [STUB Act46SideAvalancheForCharacterFromOutside] "尝试推动阻挡
            // 自身的单位". Assumption: prose without a force uses ordinary
            // tier 1; an authored force value takes precedence.
            Ok(Op::OwnerBuffPush {source:role(&a["_sourceType"],"avalanche source")?,target:role(&a["_targetType"],"avalanche target")?,force:Fp::from_data(bb("force").unwrap_or(1.))})
        }
        "CheckAbnormalComboImmune" => {
            {}
            // : +0x10 `_abnormalCombo` (AbnormalCombo), +0x14
            // `_targetType`, +0x18 `_isUnset`.
            Ok(Op::CheckComboImmune {
                at: role(&a["_targetType"], "CheckAbnormalComboImmune _targetType")?,
                combo: crate::combo_immune::value(&a["_abnormalCombo"])?,
                unset: a["_isUnset"] == true,
            })
        }
        "CheckAbnormalImmune" => {
            // Only the flags whose immunes the sim keeps (buff::abn_immune_from_native).
            let bit = match a["_abnormalFlag"].as_str() {
                Some("DISARMED_COMBAT") => crate::buff::ABN_DISARMED_COMBAT,
                // [STUB CheckAbnormalFlag] Rush stops/restarts on real levitate state.
                Some("LEVITATE") => crate::buff::ABN_LEVITATE,
                Some("STUNNED") => crate::buff::ABN_STUNNED,
                Some("HIDDEN") => crate::buff::ABN_HIDDEN,
                Some("INVINCIBLE") => crate::buff::ABN_INVINCIBLE,
                Some("UNDEADABLE") => crate::buff::ABN_UNDEADABLE,
                Some("UNMOVABLE") => crate::buff::ABN_UNMOVABLE,
                Some("SKILL_NOT_ACTIVATABLE") => crate::buff::ABN_SKILL_NOT_ACTIVATABLE,
                Some("INVISIBLE") => crate::buff::ABN_INVISIBLE,
                // FROZEN [16]: GetAbnormalImmune(16) is an immunity counter
                // independent of the unexecuted state 假设：.
                Some("FROZEN") => crate::buff::ABN_FROZEN,
                other => return Err(format!("CheckAbnormalImmune _abnormalFlag {other:?}")),
            };
            let at = role(&a["_targetType"], "CheckAbnormalImmune _targetType")?;
            let unset = a["_isUnset"] == true;
            {
                // Retain the prior admission boundary above. Raw native values
                // do not depend on the state projection (16 and 25 differ).
                let flag = crate::prefab::abnormal_flag_value(a["_abnormalFlag"].as_str().ok_or("CheckAbnormalImmune flag name")?)
                    .ok_or("CheckAbnormalImmune original enum missing")? as i32;
                Ok(Op::CheckNativeImmune { at, flag, unset })
            }
        }
        "FilterByBlackboardValue" => {
            // rule-spec Nodes.FilterByBlackboardValue.Execute: fields +0x10
            // `_targetType`, +0x14 `_anotherBuff`, +0x18 `_buffKey`, +0x20 `_blackboardKey`,
            // +0x28 `_blackboardKeyFromBb`, +0x30 `_valueToCompare`, +0x38
            // `_anotherKeyToCompare`, +0x40 `_condType`. The blackboard is static in this
            // interpreter (no kind of KINDS writes it), so the comparison is decided at
            // compile time; a key the blackboard does not carry could be written at run
            // time by code outside the nodes, so it refuses instead of reading 0.
            if a["_anotherBuff"] == true {
                let key=a["_buffKey"].as_str().filter(|s|!s.is_empty()).ok_or("other Buff key missing")?;
                let left=nonempty(&a["_blackboardKeyFromBb"]).and_then(bb_str).or_else(||nonempty(&a["_blackboardKey"]).map(str::to_owned)).ok_or("other Buff board key missing")?;
                return Ok(Op::ModifierDamageHost(Box::new(crate::enemy_modifier_damage_event_hosts::Plan::OtherBuff {at:role(&a["_targetType"],"other Buff target")?,key:key.into(),left,right:nonempty(&a["_anotherKeyToCompare"]).map(str::to_owned),value:Fp::from_int(a["_valueToCompare"].as_i64().ok_or("other Buff threshold missing")?),cmp:crate::enemy_modifier_damage_event_hosts::cmp(&a["_condType"])?})));
            }
            let rt_on = true;
            {}
            // C21: `_GetBlackboardKeys` = bb.GetStringOrDefault(
            // `_blackboardKeyFromBb`, `_blackboardKey`) -- a string
            // blackboard value, bound at compile (no interpreter kind writes
            // strings).
            let from_bb = nonempty(&a["_blackboardKeyFromBb"]).and_then(|f| bb_str(f));
            let key = match from_bb.as_deref() {
                Some(k) => k,
                None => a["_blackboardKey"].as_str().filter(|s| !s.is_empty()).ok_or("FilterByBlackboardValue _blackboardKey")?,
            };
            let another = nonempty(&a["_anotherKeyToCompare"]);
            if (rt_live_index(key).is_some() || another.is_some_and(|k| rt_live_index(k).is_some())) {
                // C21: a family key on either side reads at run time
                // (GetFpOrDefault); a side bound at compile keeps L1's
                // missing-key refusal.
                let left = bbref_live(key, bb);
                let right = another.map(|k| bbref_live(k, bb));
                if left == BbRef::Lit(None) {
                    return Err("FilterByBlackboardValue blackboard key missing".into());
                }
                let value = a["_valueToCompare"].as_i64().ok_or("FilterByBlackboardValue _valueToCompare")?;
                let cmp = match a["_condType"].as_str() {
                    Some("LT") => Cmp::Lt,
                    Some("LE") => Cmp::Le,
                    Some("GT") => Cmp::Gt,
                    Some("GE") => Cmp::Ge,
                    Some("EQUALS") => Cmp::Eq,
                    other => return Err(format!("FilterByBlackboardValue _condType {other:?}")),
                };
                return Ok(Op::FilterBbRt { at: role(&a["_targetType"], "FilterByBlackboardValue _targetType")?, left, right, value: Fp::from_int(value), cmp });
            }
            let left = bb(key).ok_or_else(|| format!("FilterByBlackboardValue blackboard {key} missing"))?;
            let right = match a["_anotherKeyToCompare"].as_str().filter(|s| !s.is_empty()) {
                // [STUB ] GetFpOrDefault uses the node's actual
                // serialized _valueToCompare when the comparison key is absent.
                Some(k) => bb(k).or_else(||a["_valueToCompare"].as_i64().map(|v|v as f64))
                    .ok_or_else(|| format!("FilterByBlackboardValue blackboard {k} and serialized threshold missing"))?,
                None => a["_valueToCompare"].as_i64().ok_or("FilterByBlackboardValue _valueToCompare")? as f64,
            };
            let cmp = match a["_condType"].as_str() {
                Some("LT") => Cmp::Lt,
                Some("LE") => Cmp::Le,
                Some("GT") => Cmp::Gt,
                Some("GE") => Cmp::Ge,
                Some("EQUALS") => Cmp::Eq,
                other => return Err(format!("FilterByBlackboardValue _condType {other:?}")),
            };
            Ok(Op::FilterBbValue { at: role(&a["_targetType"], "FilterByBlackboardValue _targetType")?, pass: cmp.test_source(Fp::from_data(left), Fp::from_data(right),true) })
        }
        "FilterByTargetHpRatio" => {
            if a["_useSourceHpRatio"] == true {
                return Err("FilterByTargetHpRatio _useSourceHpRatio".into());
            }
            let cmp = match a["_condType"].as_str() {
                Some("LT") => Cmp::Lt,
                Some("LE") => Cmp::Le,
                Some("GT") => Cmp::Gt,
                Some("GE") => Cmp::Ge,
                Some("EQUALS") => Cmp::Eq,
                other => return Err(format!("FilterByTargetHpRatio _condType {other:?}")),
            };
            // [STUB FilterByTargetHpRatio] A prefixed lookup retains the
            // authored threshold when that key is absent (e.g. "xxx").
            let prefix=a["_blackboardPrefix"].as_str().unwrap_or("");
            let key=format!("{prefix}hp_ratio");
            if rt_index(&key).is_some() {return Ok(Op::ModifierDamageHost(Box::new(crate::enemy_modifier_damage_event_hosts::Plan::HpRatio {at:role(&a["_targetType"],"HP ratio target")?,value:bbref(&key,bb),fallback:Fp::from_data(a["_value"].as_f64().ok_or("HP ratio default missing")?),cmp})));}
            let v = bb(&format!("{prefix}hp_ratio")).or_else(|| a["_value"].as_f64()).ok_or("FilterByTargetHpRatio _value")?;
            Ok(Op::FilterHpRatio { at: role(&a["_targetType"], "FilterByTargetHpRatio _targetType")?, cmp, value: Fp::from_data(v) })
        }
        "FilterTargetWithPlayerSide" => {
            //  reads GetActionTarget(`_source` +0x14) at L83 even
            // when `filterSourcePlayerSide` is false, so a role the snapshot
            // cannot supply is only compiled when the flag reads it.
            let source_side = a["filterSourcePlayerSide"] == true;
            Ok(Op::FilterPlayerSide {
                at: role(&a["_target"], "FilterTargetWithPlayerSide _target")?,
                src: if source_side { Some(role(&a["_source"], "FilterTargetWithPlayerSide _source")?) } else { None },
                map_layer: a["filterMapLayer"] == true,
                target_side: a["filterTargetPlayerSide"] == true,
                source_side,
            })
        }
        "FilterEPBreakRecoveryType" => {
            let fields = a.as_object().ok_or("FilterEPBreakRecoveryType must be an object")?;
            let allowed = ["$type", "_target", "_recoveryType", "_readTypeFromBb",
                "_skipInEPBreakRecoveryCheck", "_bbKey"];
            if let Some(key) = fields.keys().find(|key| !allowed.contains(&key.as_str())) {
                return Err(format!("FilterEPBreakRecoveryType unknown field {key}"));
            }
            if !matches!(a["$type"].as_str(),
                Some("Torappu.Battle.Action.Nodes+FilterEPBreakRecoveryType"
                    | "Torappu.Battle.Action.Nodes+FilterEPBreakRecoveryType, Assembly-CSharp"))
            {
                return Err("FilterEPBreakRecoveryType native node type required".into());
            }
            if a.get("_readTypeFromBb").and_then(Value::as_bool) != Some(false)
                || a.get("_skipInEPBreakRecoveryCheck").and_then(Value::as_bool) != Some(false)
                || a.get("_bbKey") != Some(&Value::Null)
            {
                return Err("FilterEPBreakRecoveryType unsupported recovery lookup options".into());
            }
            // Fan rows (D1): any target role and any of the five recovery
            // types; native rows keep the authored TARGET / DARK shape.
            if crate::nodes::fan_row() {
                let element = crate::fan_only::element_index(&a["_recoveryType"])
                    .ok_or_else(|| format!("FilterEPBreakRecoveryType _recoveryType {}", a["_recoveryType"]))?;
                return Ok(Op::FilterEpBreakRecovery { at: role(&a["_target"], "FilterEPBreakRecoveryType _target")?, element: element as usize });
            }
            if a["_target"].as_str() != Some("TARGET") || a["_recoveryType"].as_str() != Some("DARK") {
                return Err("FilterEPBreakRecoveryType supports authored TARGET/DARK only".into());
            }
            Ok(Op::FilterEpBreakRecovery { at: Role::Target, element: 4 })
        }
        "IfElse" => {
            let c = a.get("_conditionNode").filter(|c| !c.is_null()).ok_or("IfElse without _conditionNode")?;
            Ok(Op::IfElse {
                cond: Box::new(compile_op(c, bb, bb_str)?),
                then: compile_list(&a["_succeedNodes"], bb, bb_str)?,
                els: compile_list(&a["_failNodes"], bb, bb_str)?,
            })
        }
        "FinishBuff" => {
            if a["_decCntIfStack"] == true {
                return Ok(Op::DecStackOrFinish);
            }
            Ok(Op::FinishBuff)
        }
        // C26 (`2`): `_checkBuffSource`.
        "FinishBuffsById" if a["_checkBuffSource"] == true => {
            for k in ["_loadFromBlackboard", "_finishHostBuff", "_alsoClearNullSource", "_decCntIfStack"] {
                if a[k] == true {
                    return Err(format!("FinishBuffsById {k}"));
                }
            }
            let key = a["_buffKey"].as_str().filter(|s| !s.is_empty()).ok_or("FinishBuffsById _buffKey")?;
            Ok(Op::FinishBuffsBySource { at: role(&a["_targetType"], "FinishBuffsById _targetType")?, key: key.to_string(), by: role(&a["_sourceType"], "FinishBuffsById _sourceType")? })
        }
        "TriggerAbilityUseSelector" | "IsSummonerAlive" if false => Err(format!("{class} not an interpreter kind")),
        "Dice" | "CreateBuffById" | "CreateBuffToCertainSideUnits" | "AssignBuffBlackboardFromOthers" if false => Err(format!("{class} not an interpreter kind")),
        "TriggerAbilityUseSelector" => {
            if OWNER_ENEMY.with(|c| c.get()) != Some(true) {
                return Err("TriggerAbilityUseSelector outside an enemy-owned buff".into());
            }
            for k in ["_checkCanUseAbilityFlag", "_excludeTarget"] {
                if a[k] == true {
                    return Err(format!("TriggerAbilityUseSelector {k}"));
                }
            }
            // bb.GetStringOrDefault(<key literal, not read>, _abilityName).
            if bb_str("ability_name").is_some() {
                return Err("TriggerAbilityUseSelector ability name from the blackboard".into());
            }
            let name = nonempty(&a["_abilityName"]).ok_or("TriggerAbilityUseSelector _abilityName")?;
            Ok(Op::TriggerUseSelector { owner: role(&a["_sourceType"], "TriggerAbilityUseSelector _sourceType")?, target: role(&a["_targetType"], "TriggerAbilityUseSelector _targetType")?, name: name.to_string(), ret_false: a["_returnFalseIfNoTarget"] == true })
        }
        "IsSummonerAlive" => {
            if OWNER_ENEMY.with(|c| c.get()) != Some(true) {
                return Err("IsSummonerAlive outside an enemy-owned buff".into());
            }
            Ok(Op::IsSummonerAlive { at: role(&a["_token"], "IsSummonerAlive _token")? })
        }
        "Dice" => {
            let p = nonempty(&a["_probKey"]).map(|k| bbref_live(k, bb)).unwrap_or(BbRef::Lit(None));
            Ok(Op::DiceValue { p })
        }
        "InterruptEnemyCombat" => Ok(Op::InterruptEnemyCombat {
            at: role(&a["_ownerType"], "InterruptEnemyCombat _ownerType")?,
        }),
        "CreateBuffById" => {
            // Nodes.CreateBuffById.Execute: owner =
            // GetActionTarget(`_buffOwner`) (none -> false); Entity.
            // AddBuffById(`_buffKey`, context source, ability, copy of the
            // context blackboard) = the buff database row (BuffDBUtil.
            // TryGetBuff(key, out config, bb): the row, the passed keys win;
            // no row -> GameDataException -> refuse); derived as CreateBuff.
            if !CX.with(|c| c.get()).buff {
                return Err("CreateBuffById outside a buff context".into());
            }
            if a["_loadFromBlackboard"] == true {
                return Err("CreateBuffById _loadFromBlackboard".into());
            }
            let key = nonempty(&a["_buffKey"]).ok_or("CreateBuffById _buffKey")?;
            let owner = role(&a["_buffOwner"], "CreateBuffById _buffOwner")?;
            let pb = crate::prefab::PrefabBuff { key: key.to_string(), load_from_db: true, ..Default::default() };
            let cb = crate::component::bind_buff(&pb, bb, true, true).map_err(|e| format!("CreateBuffById {e}"))?;
            let cb = cb.ok_or_else(|| format!("CreateBuffById {key}: IMMEDIATELY without actions"))?;
            Ok(Op::CreateBuff { buff: ChildBuff(std::sync::Arc::new(cb)), owner, source: None, derived: a["_isDerivedBuff"] == true, finish_if_parent_done: a["_finishDerivedBuffIfParentFinish"] == true, count: 1 })
        }
        "CreateBuffToCertainSideUnits" => {
            if !CX.with(|c| c.get()).buff {
                return Err("CreateBuffToCertainSideUnits outside a buff context".into());
            }
            let enemy = match a["_sideMask"].as_str() {
                Some("ENEMY") => true,
                Some("ALLY") => false,
                other => return Err(format!("CreateBuffToCertainSideUnits _sideMask {other:?}")),
            };
            let pb = prefab_buff_of_template_json(&a["_buff"])?;
            let native=true;
            let buffs={
                let buffs=[bind_side_child("CreateBuffToCertainSideUnits",&pb,bb,false,true),bind_side_child("CreateBuffToCertainSideUnits",&pb,bb,true,true)];
                if let [Err(_),Err(reason)]=&buffs {return Err(reason.clone());}
                buffs
            };
            Ok(Op::CreateBuffSide { buffs, enemy, no_source: a["_noSource"] == true, derived: a["_isDerivedBuff"] == true, finish_if_parent_done: a["_finishDerivedBuffIfParentFinish"] == true })
        }
        "CreateBuffToUnitInCurrentMapLayer" => {
            {}
            if !CX.with(|c| c.get()).buff {
                return Err("CreateBuffToUnitInCurrentMapLayer outside a buff context".into());
            }
            let source = role(&a["_source"], "CreateBuffToUnitInCurrentMapLayer _source")?;
            let filter = target_options(&a["_targetOptions"])?;
            let pb = prefab_buff_of_template_json(&a["_buff"])?;
            let buffs = [bind_side_child("CreateBuffToUnitInCurrentMapLayer", &pb, bb, false, true),
                         bind_side_child("CreateBuffToUnitInCurrentMapLayer", &pb, bb, true, true)];
            if let [Err(_), Err(reason)] = &buffs { return Err(reason.clone()); }
            Ok(Op::CreateBuffLayer { source, buffs, filter })
        }
        "AssignBuffBlackboardFromOthers" => {
            if !CX.with(|c| c.get()).buff {
                return Err("AssignBuffBlackboardFromOthers outside a buff context".into());
            }
            let dynamic = true;
            {}
            let key = nonempty(&a["_blackboardKey"]).ok_or("AssignBuffBlackboardFromOthers _blackboardKey")?;
            let value_key = nonempty(&a["_valueKey"]).ok_or("AssignBuffBlackboardFromOthers _valueKey")?;
            let buff_key = nonempty(&a["_buffKey"]).ok_or("AssignBuffBlackboardFromOthers _buffKey")?;
            let slot = rt_slot(key, "AssignBuffBlackboardFromOthers")?;
            {}
            // The other buff's value is read off its bound blackboard: only
            // a buff the same family creates carries it (`CBuff::peek`).
            let created = RT.with(|r| r.borrow().as_ref().is_some_and(|f| f.created.iter().any(|x| x == buff_key)));
            {}
            let filter_source = if a["_filterBuffSource"] == true { Some(role(&a["_sourceType"], "AssignBuffBlackboardFromOthers source")?) } else { None };
            Ok(Op::AssignBbOthers { at: role(&a["_targetType"], "AssignBuffBlackboardFromOthers _targetType")?, slot, key: buff_key.to_string(), value_key: value_key.to_string(), dynamic, filter_source })
        }
        "FinishBuffsById" => {
            for k in ["_checkBuffSource", "_finishHostBuff"] {
                if a[k] == true {
                    return Err(format!("FinishBuffsById {k}"));
                }
            }
            // [STUB FinishBuffsById] Same buff_key board as CheckContainsBuff.
            let key = if a["_loadFromBlackboard"]==true {bb_str("buff_key").filter(|s|!s.is_empty())}
                else {nonempty(&a["_buffKey"]).map(str::to_string)}.ok_or("FinishBuffsById buff_key missing")?;
            let dec = if a["_decCntIfStack"] == true {
                let n = a["_decCntKey"].as_str().filter(|s| !s.is_empty()).and_then(|k| bb(k)).map(|v| v as i64).or_else(|| a["_decCnt"].as_i64()).unwrap_or(1);
                Some(n)
            } else {
                None
            };
            Ok(Op::FinishBuffsById { at: role(&a["_targetType"], "FinishBuffsById _targetType")?, key: key.to_string(), dec })
        }
        "CancelModifier" => {
            {}
            if !CX.with(|c| c.get()).active_modifier {
                return Err("CancelModifier requires the mutable native ordinary damage Modifier Host; this event/context is not installed".into());
            }
            if let Some(k) = a.as_object().and_then(|o| o.keys().find(|k| !["$type", "_reason"].contains(&k.as_str()))) {
                return Err(format!("CancelModifier unknown option {k}"));
            }
            let reason = a["_reason"].as_str().and_then(crate::systems::nodes::CancelReason::parse)
                .ok_or("CancelModifier missing/unknown native CancelReason")?;
            Ok(Op::CancelModifier { reason })
        }
        "DamageScale" => {
            {}
            if !CX.with(|c|c.get()).modifier {return Err("DamageScale requires a real modifier context".into());}
            for k in ["_filterApplyWay","_filterModifierKey"] {
                if a[k]==true {return Err(format!("DamageScale general graph unsupported {k}"));}
            }
            if let Some(key)=nonempty(&a["_cachedDeltaValueToBBKey"]){
                let out=rt_slot(key,"DamageScale cached delta")?;
                let mut plain=a.clone();plain["_cachedDeltaValueToBBKey"]=Value::String(String::new());
                return Ok(Op::PacketDamageScaleCached{scale:Box::new(compile_op(&plain,bb,bb_str)?),out});
            }
            let one_minus=a["_isOneMinus"]==true;
            let key=nonempty(&a["_customKey"]).unwrap_or(if one_minus {"damage_resistance"}else{"damage_scale"});
            let mask=if a["_filterDamageType"]==true {Some(crate::template::DamageMask::parse(true,a["_damageMask"].as_str().unwrap_or("")).ok_or("DamageScale unsupported damage mask")?)}else{None};
            if a["_isStackable"]==true {
                return Ok(Op::PacketDamageScaleStack {mask,value:bbref(key,bb),one_minus,valid:a["_isValidStackCnt"]==true});
            }
            Ok(Op::PacketDamageScale {mask,value:bbref(key,bb),one_minus})
        }
        "CheckDirection" => Ok(Op::CheckDirection {
            source:role(&a["_source"],"direction source")?,target:role(&a["_target"],"direction target")?,
            // : JudgeType 0 OPPOSITE (dot<0), 1 EQUAL (dot>0),
            // 2 VERTICAL (dot==0), 3 FACE_TARGET (A6 g6b); any other -> false.
            judge:match a["_judgeType"].as_str(){Some("EQUAL")=>0,Some("OPPOSITE")=>1,Some("VERTICAL")=>2,Some("FACE_TARGET")=>3,_=>return Err("unknown direction judge".into())},
        }),
        "CheckCharacterDefaultDirection" => {
            // A6 g6b: fields rule-spec fields.jsonl typedef 14780: +0x10 `_target`,
            // +0x14 `_direction` (SharedConsts.Direction), +0x18 `_useBB`,
            // +0x20 `_bbKey` (.ctor default literal; the data always
            // serializes it). Execute.
            if let Some(k) = a.as_object().and_then(|o| o.keys().find(|k| !["$type", "_target", "_direction", "_useBB", "_bbKey"].contains(&k.as_str()))) {
                return Err(format!("CheckCharacterDefaultDirection unknown field {k}"));
            }
            let direction = match a["_direction"].as_str() {
                Some("UP") => 0, Some("RIGHT") => 1, Some("DOWN") => 2, Some("LEFT") => 3,
                other => return Err(format!("CheckCharacterDefaultDirection _direction {other:?}")),
            };
            let bb = match &a["_useBB"] {
                Value::Bool(false) => None,
                // : Blackboard.GetIntOrDefault(_bbKey, _direction).
                Value::Bool(true) => {
                    let key = a["_bbKey"].as_str().filter(|k| !k.is_empty()).ok_or("CheckCharacterDefaultDirection _useBB without _bbKey")?;
                    Some(bbref(key, bb))
                }
                other => return Err(format!("CheckCharacterDefaultDirection _useBB {other}")),
            };
            Ok(Op::CheckDefaultDirection { at: role(&a["_target"], "CheckCharacterDefaultDirection _target")?, direction, bb })
        }
        "CheckIfSourceGridPosFaceTargetGridPos" => {
            use crate::facing::FaceType;
            let face=|v:&Value| match v.as_str() {Some("NONE")=>Ok(FaceType::None),Some("FRONT")=>Ok(FaceType::Front),Some("BACK")=>Ok(FaceType::Back),_=>Err(format!("invalid face type {v}"))};
            let offset=a["_targetColOffset"].as_f64().unwrap_or(0.0) as f32;
            if !offset.is_finite() {return Err("nonfinite grid facing offset".into());}
            Ok(Op::GridFace { source:role(&a["_source"],"grid face source")?, target:role(&a["_target"],"grid face target")?, offset,want:face(&a["_faceType"])?,same:face(&a["_faceIfSameCol"])? })
        }
        "CheckEnemyFaceAndMoveDir" => Ok(Op::EnemyFaceMove {at:role(&a["_target"],"enemy face target")?,opposite:match a["_checkType"].as_str(){Some("SAME")=>false,Some("OPPOSITE")=>true,_=>return Err("unknown face/move check type".into())}}),
        "DisableEnemySwitchFaceByMove" => Ok(Op::DisableMoveFace {at:role(&a["_targetType"],"disable move face target")?,disabled:a["_disabled"]==true}),
        "FaceToLOrRViaMoreTargets" => {
            let mut o=a["_targetOptions"].clone();
            let mut mask=0u32;
            if o["enableAdvancedOptions"]==true {
                if let Some(v)=o["professionMask"].as_str() {
                    for p in v.split(',').map(str::trim).filter(|p|*p!="NONE") {
                        mask |= source_profession_bit(p).ok_or_else(||format!("unsupported facing profession {p}"))?;
                    }
                }
            }
            o["professionMask"]=Value::String("NONE".into());
            Ok(Op::MoreTargetsFace {at:role(&a["_ownerType"],"more targets owner")?,filter:target_options(&o)?,profession_mask:mask})
        }
        "SetBodyDirection" => {
            let direction=match a["_direction"].as_str(){Some("UP")=>0,Some("RIGHT")=>1,Some("DOWN")=>2,Some("LEFT")=>3,Some("E_NUM")=>4,_=>return Err("invalid body direction".into())};
            let value=if a["_useDirectionFromBlackboard"]==true {Some(bbref(a["_directionKey"].as_str().unwrap_or("direction"),bb))}else{None};
            let source=if a["_useSourceDirection"]==true {Some(role(&a["_directionSourceType"],"body direction source")?)}else{None};
            if value.is_none() && source.is_none() && direction>=4 {return Err("SetBodyDirection invalid shared array index".into());}
            Ok(Op::SetBodyDirection {at:role(&a["_targetType"],"body direction target")?,direction,value,source,include_face:a["_includeFace"]==true,only_face:a["_onlyChangeFace"]==true,force:a["_force"]==true})
        }
        "ChangeMotionMode" => {
            let mode=match a["_motionMode"].as_str(){Some("WALK")=>0,Some("FLY")=>1,Some("NONE")=>2,_=>return Err(format!("unknown motion mode {}",a["_motionMode"]))};
            Ok(Op::ChangeMotionMode {at:role(&a["_target"],"motion target")?,mode,value:Some(bbref("motion",bb)),reset:a["_resetToDefault"]==true})
        }
        "IfEnemyIsMovingBySelf" => Ok(Op::EnemyMovingBySelf {at:role(&a["_targetType"],"moving by self target")?}),
        "ReleaseFromBlocker" => Ok(Op::ReleaseFromBlocker {at:role(&a["_target"],"release blocker target")?}),
        "UpdateEnemyCurrentTile" => Ok(Op::UpdateEnemyCurrentTile {at:role(&a["_ownerType"],"update tile target")?,force:a["_force"]==true}),
        "CheckFilterTag" => {
            {}
            let tag = a["_bbKey"].as_str().and_then(bb_str).or_else(|| a["_filterTag"].as_str().map(str::to_string)).unwrap_or_default();
            Ok(Op::CheckFilterTag { at: role(&a["_targetType"], "CheckFilterTag _targetType")?, tag })
        }
        "TriggerBuffsByKeys" => {
            //  rule engine L49-103. Null/empty arrays both
            // return false; malformed entries are unknown input, not dropped.
            let keys = match &a["_buffKeys"] {
                Value::Null => Vec::new(),
                Value::Array(keys) => keys.iter().map(|k| k.as_str().map(str::to_string)
                    .ok_or_else(|| "TriggerBuffsByKeys non-string key".to_string())).collect::<Result<Vec<_>,_>>()?,
                _ => return Err("TriggerBuffsByKeys invalid key array".into()),
            };
            for field in ["_excludeThisBuff", "_excludeInTriggerAll", "_forceTrigger", "_triggerAllBuffs"] {
                if !a[field].is_boolean() { return Err(format!("TriggerBuffsByKeys missing boolean {field}")); }
            }
            Ok(Op::TriggerBuffsByKeys {at: role(&a["_targetType"], "TriggerBuffsByKeys _targetType")?, keys,
                exclude: a["_excludeThisBuff"] == true, exclude_all: a["_excludeInTriggerAll"] == true,
                force: a["_forceTrigger"] == true, all: a["_triggerAllBuffs"] == true})
        }
        "CheckContainsBuff" => {
            if a["_checkSourceHost"] == true {
                return Err("CheckContainsBuff _checkSourceHost".into());
            }
            // [STUB CheckContainsBuff] The authored board uses buff_key.
            let keys: Vec<String> = if a["_loadFromBlackboard"] == true {
                vec![bb_str("buff_key").filter(|k|!k.is_empty()).ok_or("CheckContainsBuff buff_key missing")?]
            } else {a["_buffKeys"].as_array().into_iter().flatten().filter_map(|k| k.as_str().map(str::to_string)).collect()};
            let source = (a["_checkBuffSource"] == true)
                .then(|| role(&a["_buffSourceType"], "CheckContainsBuff _buffSourceType"))
                .transpose()?;
            Ok(Op::CheckContainsBuff { at: role(&a["_targetType"], "CheckContainsBuff _targetType")?, keys, all: a["isAND"] == true, source })
        }
        "CheckAbnormalFlag" => {
            if a["_abnormalFlagKey"].as_str().is_some_and(|s| !s.is_empty()) {
                return Err("CheckAbnormalFlag _abnormalFlagKey".into());
            }
            // Only flags M1 executes (buff::abn_from_native); a flag M1
            // never models refuses (its truth is unknown, not false).
            let bit = match a["_abnormalFlag"].as_str() {
                Some("SKILL_NOT_ACTIVATABLE") => crate::buff::ABN_SKILL_NOT_ACTIVATABLE,
                Some("INVISIBLE") => crate::buff::ABN_INVISIBLE,
                Some("STUNNED") => crate::buff::ABN_STUNNED,
                Some("HIDDEN") => crate::buff::ABN_HIDDEN,
                Some("INVINCIBLE") => crate::buff::ABN_INVINCIBLE,
                Some("UNDEADABLE") => crate::buff::ABN_UNDEADABLE,
                // C10: flag 13 alone (UNMOVABLE_PRIVATE has its own bit).
                Some("UNMOVABLE") => crate::buff::ABN_UNMOVABLE,
                // C11: the C4 FROZEN bit (cond.rs TargetAbnormal); every
                // buff carrying FROZEN refuses, so it is unset in a run.
                Some("FROZEN") => crate::buff::ABN_FROZEN,
                Some("PALSY") => crate::buff::ABN_PALSY,
                // T08b A-7202: COLD [23], carried by `e2c_cold`.
                Some("COLD") => crate::buff::ABN_COLD,
                // C23 (`2`): SILENCED 12 has no M1 source (a buff
                // carrying flag 12 refuses, component.rs bind_buff; skill
                // silence keys refuse, skill.rs CC_KEYS), so it is unset in
                // a run, as FROZEN (redace_tal_trigger).
                Some("SILENCED") => 0,
                Some("DISARMED_COMBAT") => crate::buff::ABN_DISARMED_COMBAT,
                // [STUB CheckAbnormalFlag] Rush stops/restarts on real levitate state.
                Some("LEVITATE") => crate::buff::ABN_LEVITATE,
                other => return Err(format!("CheckAbnormalFlag _abnormalFlag {other:?}")),
            };
            let at = role(&a["_targetType"], "CheckAbnormalFlag _targetType")?;
            let unset = a["_isUnset"] == true;
            {
                let flag = crate::prefab::abnormal_flag_value(a["_abnormalFlag"].as_str().ok_or("CheckAbnormalFlag flag name")?)
                    .ok_or("CheckAbnormalFlag original enum missing")? as i32;
                Ok(Op::CheckNativeAbnormal { at, flag, unset })
            }
        }
        "CheckAbnormalFlags" => {
            //  L51-84: any-of over `_abnormalFlags`.
            {}
            //  L56-59 -> Common<T=AbnormalFlag>,
            // static ELF639bd48..639be18: explicit null returns true for
            // IsNullOrEmpty, so this node returns false without Attributes.
            let list: &[Value] = match a.get("_abnormalFlags") {
                Some(Value::Array(values)) => values,
                Some(Value::Null) => &[],
                _ => return Err("CheckAbnormalFlags _abnormalFlags array or explicit null".into()),
            };
            let mut mask = 0u32;
            let mut flags = Vec::new();
            for v in list {
                let name = v.as_str().ok_or("CheckAbnormalFlags _abnormalFlags entry")?;
                let native = crate::prefab::abnormal_flag_value(name)
                    .ok_or_else(|| format!("CheckAbnormalFlags _abnormalFlags {name:?}"))?;
                flags.push(native as i32);
                // C23: 18 / 20 bind only with `2`, the same
                // or_else component.rs bind_buff uses for the state bits.
                mask |= crate::buff::abn_from_native(native)
                    .or_else(|| crate::buff::abn_from_native_c23(native))
                    .unwrap_or(0);
            }
            let at = role(&a["_targetType"], "CheckAbnormalFlags _targetType")?;
            {
                Ok(Op::CheckNativeAnyAbnormal { at, flags})
            }
        }
        "Withdraw" => {
            //  L51-84: no `_targetType`; `_withdrawSource` picks the
            // snapshot's source instead of its target.
            {}
            let at = if a["_withdrawSource"] == true { Role::Source } else { Role::Target };
            Ok(Op::Withdraw {
                at,
                switch_to_dead: a["_switchToDeadState"] == true,
                force: a["_force"] == true,
                need_log: a["_needLog"] == true,
            })
        }
        "AssignBuffCountIntoBlackboard" => {
            if !CX.with(|c|c.get()).buff {return Err("AssignBuffCountIntoBlackboard requires enabled buff RT Host (g3c256)".into());}

            let key=nonempty(&a["_buffKey"]).ok_or("AssignBuffCountIntoBlackboard empty buff key")?.to_string();
            let out=rt_index(nonempty(&a["_stackCountKey"]).ok_or("AssignBuffCountIntoBlackboard empty output key")?).ok_or("AssignBuffCountIntoBlackboard output RT slot not installed")?;
            let peeling=i32::try_from(a["_stackCountPeeling"].as_i64().ok_or("AssignBuffCountIntoBlackboard peeling int32")?).map_err(|_|"AssignBuffCountIntoBlackboard peeling overflow")?;
            if a["_getStackCountFromFirstBuff"]!=true||a["_checkBuffSource"]==true||a["_useValidStackCount"]==true{
                return Ok(Op::AssignBuffStackValid{at:role(&a["_targetType"],"AssignBuffCountIntoBlackboard target")?,key,out,peeling,first:a["_getStackCountFromFirstBuff"]==true,valid:a["_useValidStackCount"]==true,source_only:a["_checkBuffSource"]==true});
            }
            Ok(Op::AssignBuffStack{at:role(&a["_targetType"],"AssignBuffCountIntoBlackboard target")?,key,out,peeling})
        }
        "TriggerTileInRange" => {
            {}
            let range=bb_str("range_id").or_else(||a["_rangeId"].as_str().filter(|s|!s.is_empty()).map(str::to_string)).ok_or("TriggerTileInRange empty range id")?;
            let keys=if a["_isTriggerSpecificTiles"]==true {Some(a["_tileKeys"].as_array().ok_or("TriggerTileInRange _tileKeys array")?.iter().map(|v|v.as_str().map(str::to_string).ok_or("TriggerTileInRange tile key string")).collect::<Result<Vec<_>,_>>()?)}else{None};
            Ok(Op::TriggerTiles {at:role(&a["_sourceType"],"TriggerTileInRange source")?,range,keys})
        }
        "RewriteTileOptions" => crate::tile_build_options::compile(a, CX.with(|c|c.get()).buff).map(Op::RewriteTileBuildOptions),
        "SwitchDynamicBuffTileMode" => {
            {}
            let owner_root=a["_useOwnerRootTile"]==true;
            if owner_root&&!CX.with(|c|c.get()).buff {return Err("SwitchDynamicBuffTileMode owner root requires Buff context".into());}
            let operation=match a["_operation"].as_str() {Some("SWITCH"|"FLIP_BOOL")=>0,Some("INDEX")=>1,Some("DEC_INDEX")=>2,_=>return Err(format!("SwitchDynamicBuffTileMode operation {}",a["_operation"]))};
            let reed_only=a["_specifyTileType"]==true;
            if reed_only&&a["_tileType"].as_str()!=Some("REED_TILE") {return Err("SwitchDynamicBuffTileMode unsupported tileType".into());}
            let index=a["_modeIndex"].as_i64().ok_or("SwitchDynamicBuffTileMode _modeIndex")?;
            let index=i32::try_from(index).map_err(|_|"SwitchDynamicBuffTileMode modeIndex overflow")?;
            let decrement=if operation==2 {
                let value=a["_decBbKey"].as_str().filter(|k|!k.is_empty()).and_then(bb).unwrap_or(1.0);
                if !value.is_finite()||value.fract()!=0.0||value<i32::MIN as f64||value>i32::MAX as f64 {return Err("SwitchDynamicBuffTileMode nonintegral/overflow decrement requires native GetInt Host".into());}
                value as i32
            }else{1};
            Ok(Op::SwitchTileMode {operation,index,decrement,owner_root,use_result:a["_useSwitchResult"]==true,reed_only})
        }
        "NoSourceDamage" => {
            let configured = true;
            let native_flags = true;
            //  L91-109, L218-238: mutable native packet
            // Host is required; the historical pipeline must not drop flags.
            {}
            {}
            {}
            for k in ["_isEnvDamage", "_isUndeadable", "_instantKillLikeDamage", "_isNotChangeableValue", "_multiplierByKey"] {
                if a[k] == true && !((matches!(k,"_isEnvDamage"|"_multiplierByKey") || k == "_isUndeadable")) {
                    return Err(format!("NoSourceDamage {k}"));
                }
            }
            if let Some(key)=a["_modifierKey"].as_str().filter(|s|!s.is_empty()) {
                let mut plain=a.clone();plain["_modifierKey"]=Value::String(String::new());
                return Ok(Op::NamedDamage {key:key.into(),damage:Box::new(compile_op(&plain,bb,bb_str)?)});
            }
            if a["_ignoreCancelReasonMask"].as_str().is_some_and(|s| s != "NONE") {
                return Err("NoSourceDamage _modifierKey / _ignoreCancelReasonMask".into());
            }
            let k = a["_damageKey"].as_str().filter(|s| !s.is_empty()).ok_or("NoSourceDamage _damageKey")?;
            let v = { bb(k).unwrap_or(0.0) };
            {
                // 81 literal VAs (spec globals are rebased +):
                //  = atk_scale; = environment_dmage_flag.
                let mut value=Fp::from_data(v);
                if a["_multiplierByKey"]==true {
                    let key=a["_multiplierKey"].as_str().filter(|k|!k.is_empty()).ok_or("NoSourceDamage _multiplierKey")?;
                    value=value.mul(Fp::from_int(bb(key).unwrap_or(1.0).floor() as i64));
                }
                value=value.mul(Fp::from_data(bb("atk_scale").unwrap_or(1.0)));
                let environment=bb("environment_dmage_flag").map_or(a["_isEnvDamage"]==true,|v|v!=0.0);
                Ok(Op::NoSourceDamageConfigured { value, dtype:dtype(&a["_damageType"])?, attack_type: native_attack_type(&a["_attackType"])? , ignore_for_sp:a["_ignoreForSp"]==true,
                    //  L91-109 sets flags4/3, not SKIP flag7.
                    skip:!native_flags && a["_damageWithoutModify"]==true, environment,
                    undeadable:a["_isUndeadable"]==true,
                    without_modify:a["_damageWithoutModify"]==true })
            }
        }
        "IsDamage" | "IsHeal" | "HealViaMaxHpRatio" if false => Err(format!("{class} not an interpreter kind")),
        "InstantKill" | "FilterDeathReason" if false => Err(format!("{class} not an interpreter kind")),
        "CheckUnitCurrentMode" if false => Err(format!("{class} not an interpreter kind")),
        "CheckUnitCurrentMode" => {
            let idx = a["_checkCurModeIndex"].as_i64().ok_or("CheckUnitCurrentMode _checkCurModeIndex")?;
            let mode = match a["_loadCurModeBbKey"].as_str().filter(|s| !s.is_empty()) {
                Some(k) => bb(k).map(|v| v as i64).unwrap_or(idx),
                None => idx,
            };
            Ok(Op::CheckCurMode { at: role(&a["_targetType"], "CheckUnitCurrentMode _targetType")?, mode })
        }
        "IsDamage" | "IsHeal" => {
            if !CX.with(|c| c.get()).modifier {
                return Err(format!("{class} outside a modifier context"));
            }
            Ok(if class == "IsDamage" { Op::IsDamage } else { Op::IsHeal })
        }
        "IsIgnoreForSp" => {
            {}
            Ok(Op::IsIgnoreForSp)
        }
        "ApplyCacheAtkDamageFromBuff" => {
            if a["_useDynamicAttackType"]==true || a["_modifierKey"].as_str().is_some_and(|s|!s.is_empty()) {
                return Err("cached Buff damage dynamic type/named modifier unsupported".into());
            }
            let key=a["_damageScaleKey"].as_str().ok_or("cached Buff damage scale key missing")?;
            Ok(Op::CachedBuffDamage {cache:rt_slot("__payload_cached_atk","cached Buff attack")?,scale:bbref_live(key,bb),dtype:dtype(&a["_damageType"])?})
        }
        "HealViaMaxHpRatio" => {
            if a["_getMaxHpFromTarget"] == true {
                return Err("HealViaMaxHpRatio _getMaxHpFromTarget".into());
            }
            // GetFpOrDefault("hp_ratio", 0).
            let ratio = Fp::from_data(bb("hp_ratio").unwrap_or(0.0));
            Ok(Op::HealViaMaxHpRatio { at: role(&a["_healTarget"], "HealViaMaxHpRatio _healTarget")?, ratio, force: a["_ignoreHealFree"] == true, skip_events: a["_skipModifierEvent"] == true })
        }
        "AssignBuffExistingTimeIntoBlackboard"=>Ok(Op::BuffExistingTime{slot:rt_slot(a["_extraDurationKey"].as_str().ok_or("Buff existing-time key missing")?,"Buff existing time")?}),
        "InstantKill" => {
            for k in ["_withdrawIfRallyPoint"] {
                if a[k] == true {
                    return Err(format!("InstantKill {k}"));
                }
            }
            // [STUB Nodes.InstantKill ] _switchState (+0x1b) is
            // consumed only by the _markReachExit (+0x1a) virtual call.
            // The ordinary Suicide branch (including prey) ignores it.
            let at = if a["_killSource"] == true { Role::Source } else { role(&a["_targetType"], "InstantKill _targetType")? };
            if a["_markReachExit"]==true {return Ok(if a["_switchState"]==true {Op::InstantExitSwitchState {at}}else{Op::InstantExit {at}});}
            if a["_noReason"]==true {Ok(Op::InstantKillNoReason {at,skip_reborn:a["_skipReborn"]==true})}
            else {Ok(Op::InstantKill { at, no_source: a["_noSource"] == true, skip_reborn: a["_skipReborn"] == true })}
        }
        "FinishCurrentWave" => {
            let allowed = ["$type", "_finishAndSkip", "_trackSourceAtNextWave", "_trackSourceAtWaveDelta", "_trackAllManagedEnemiesAtNextWave", "_sourceType"];
            if let Some(k) = a.as_object().and_then(|o| o.keys().find(|k| !allowed.contains(&k.as_str()))) {
                return Err(format!("FinishCurrentWave unknown option {k}"));
            }
            for k in ["_finishAndSkip", "_trackAllManagedEnemiesAtNextWave"] {
                if a[k] == true {
                    return Err(format!("FinishCurrentWave {k} (Scheduler wave tracking / skip not modelled)"));
                }
            }
            if a["_trackSourceAtNextWave"]==true {
                let stride=a["_trackSourceAtWaveDelta"].as_u64().and_then(|n|usize::try_from(n).ok())
                    .and_then(|n|n.checked_add(1)).ok_or("FinishCurrentWave tracking delta invalid")?;
                return Ok(Op::CastingCleanup(Box::new(crate::enemy_casting_cleanup::Plan::FinishWaveTrack{
                    source:role(&a["_sourceType"],"FinishCurrentWave source")?,stride,
                })));
            }
            Ok(Op::FinishCurrentWave)
        }
        "ModifyEnemySkillMaxTarget" => {
            let allowed = ["$type", "_targetType", "_maxTarget", "_skillKey", "_checkSkillActive"];
            if let Some(k) = a.as_object().and_then(|o| o.keys().find(|k| !allowed.contains(&k.as_str()))) {
                return Err(format!("ModifyEnemySkillMaxTarget unknown option {k}"));
            }
            if OWNER_ENEMY.with(|c| c.get()) != Some(true) {
                return Err("[STUB 0x0601887e] ModifyEnemySkillMaxTarget outside an enemy-owned buff".into());
            }
            let skill = a["_skillKey"].as_str().filter(|s| !s.is_empty()).ok_or("ModifyEnemySkillMaxTarget _skillKey")?;
            Ok(Op::ModifyEnemySkillMaxTarget { at: role(&a["_targetType"], "ModifyEnemySkillMaxTarget _targetType")?, skill: skill.to_string(), count: crate::enemy_attack_multitarget_mode_payload_hosts::literal_count(bb("max_target").or_else(||a["_maxTarget"].as_f64()))?, check_active: a["_checkSkillActive"].as_bool().or_else(||a["_checkSkillActive"].as_i64().map(|v|v!=0)).ok_or("ModifyEnemySkillMaxTarget checkActive missing")? })
        }
        "ModifyAttackMaxTileNum" => {
            let allowed = ["$type", "_targetType", "_maxTileNum", "_modeIndex"];
            if let Some(k) = a.as_object().and_then(|o| o.keys().find(|k| !allowed.contains(&k.as_str()))) {
                return Err(format!("ModifyAttackMaxTileNum unknown option {k}"));
            }
            if OWNER_ENEMY.with(|c| c.get()) != Some(true) {
                return Err("[STUB 0x060185bc] ModifyAttackMaxTileNum outside an enemy-owned buff".into());
            }
            Ok(Op::ModifyAttackMaxTileNum { at: role(&a["_targetType"], "ModifyAttackMaxTileNum _targetType")?, count: crate::enemy_attack_multitarget_mode_payload_hosts::literal_count(bb("max_cnt").or_else(||a["_maxTileNum"].as_f64()))?, mode: a["_modeIndex"].as_i64().ok_or("ModifyAttackMaxTileNum mode missing")? })
        }
        "FilterCharacterLastDeathReason" => {
            if let Some(k) = a.as_object().and_then(|o| o.keys().find(|k| !["$type","_characterType","_finishReason"].contains(&k.as_str()))) {
                return Err(format!("FilterCharacterLastDeathReason unsupported option {k}"));
            }
            let name = a["_finishReason"].as_str().ok_or("FilterCharacterLastDeathReason reason missing")?;
            let reason = crate::world::finish::NAMES.iter().position(|n| *n == name)
                .ok_or_else(|| format!("FilterCharacterLastDeathReason unsupported reason {name}"))? as u8;
            Ok(Op::FilterCharacterLastDeathReason { at: role(&a["_characterType"], "FilterCharacterLastDeathReason character")?, reason })
        }
        "FilterDeathReason" => {
            let name = a["_finishReason"].as_str().unwrap_or("");
            let reason = crate::world::finish::NAMES.iter().position(|n| *n == name).ok_or_else(|| format!("FilterDeathReason _finishReason {name:?}"))? as u8;
            Ok(Op::FilterDeathReason { at: role(&a["_source"], "FilterDeathReason _source")?, reason })
        }
        "BlackboardAdd" | "ModifyBlackboard" | "AssignValueToBB" | "CalculateBlackboardValueViaParams" if false => Err(format!("{class} not an interpreter kind")),
        "BlackboardAdd" | "ModifyBlackboard" | "AssignValueToBB" | "CalculateBlackboardValueViaParams" if !CX.with(|c| c.get()).buff => Err(format!("{class} outside a buff context")),
        "BlackboardAdd" => {
            let key = nonempty(&a["_blackboardKey"]).unwrap_or("");
            // `_GetBlackboardKeys` (same shape as ):
            // bb.GetStringOrDefault(fromBb, key).
            let key = match nonempty(&a["_blackboardKeyFromBb"]) {
                Some(f) => bb_str(f).unwrap_or_else(|| key.to_string()),
                None => key.to_string(),
            };
            if key.is_empty() {
                return Err("BlackboardAdd without key".into());
            }
            let out = nonempty(&a["_outputKey"]).map(str::to_string).unwrap_or_else(|| key.clone());
            Ok(Op::BbAdd {
                key: bbref(&key, bb),
                add: bbref_opt(&a["_additionKey"], bb),
                addition: a["_addition"].as_i64().unwrap_or(0) as i32,
                max: bbref_opt(&a["_maxKey"], bb),
                out: rt_slot(&out, "BlackboardAdd")?,
                float: a["_isFloat"] == true,
            })
        }
        "ModifyBlackboard" => {
            let key = nonempty(&a["_blackboardKeys"]).ok_or("ModifyBlackboard without key")?;
            let check_from = a["_checkFromBlackboardValue"] == true;
            let from = bbref_opt(&a["_fromBlackboardKeys"], bb);
            if check_from && from.is_none() {
                return Err("ModifyBlackboard _checkFromBlackboardValue without a key".into());
            }
            Ok(Op::BbModify { key: rt_slot(key, "ModifyBlackboard")?, from, value: a["_value"].as_f64().unwrap_or(0.0) as f32, add_based: a["_addBasedOriginValue"] == true, check_from })
        }
        "AssignValueToBB" => {
            if a["_assignString"] == true {
                return Err("AssignValueToBB _assignString".into());
            }
            let key = nonempty(&a["_blackboardKey"]).ok_or("AssignValueToBB without key")?;
            Ok(Op::BbAssign { key: rt_slot(key, "AssignValueToBB")?, copy: bbref_opt(&a["_copyFromKey"], bb), value: a["_value"].as_f64().unwrap_or(0.0) as f32 })
        }
        "CalculateBlackboardValueViaParams" => {
            if a["_useAbilityBlackboard"] == true {
                return Err("CalculateBlackboardValueViaParams _useAbilityBlackboard".into());
            }
            let out = nonempty(&a["_outputKey"]).ok_or("CalculateBlackboardValueViaParams without _outputKey")?;
            // [STUB CalculateBlackboardValueViaParams] Read externally
            // assigned operands from the same live slots as local writes.
            let live=|v:&Value|nonempty(v).map(|k|bbref_live(k,bb));
            Ok(Op::BbCalc {
                input: bbref_live(nonempty(&a["_inputKey"]).unwrap_or(""), bb),
                out: rt_slot(out, "CalculateBlackboardValueViaParams")?,
                mul: live(&a["_multiplyParamKey"]),
                div: live(&a["_dividedParamKey"]),
                add: live(&a["_addParamKey"]),
                minus: live(&a["_minusParamKey"]),
                min: live(&a["_minValueKey"]),
                max: live(&a["_maxValueKey"]),
                rem: a["_useRemainder"] == true,
                abs: a["_finalAbs"] == true,
                ceil: a["_finalCeil"] == true,
                floor: a["_finalFloor"] == true,
                round: a["_finalRound"] == true,
            })
        }
        "CheckUnitInAttackState" if false => Err(format!("{class} not an interpreter kind")),
        "CheckUnitInAttackState" => Ok(Op::CheckInAttackState { at: role(&a["_ownerType"], "CheckUnitInAttackState _ownerType")?, unset: a["_isUnset"] == true }),
        "CheckHasSp" | "FilterByTargetSpRatio" | "ModifySp" if false => Err(format!("{class} not an interpreter kind")),
        "CheckHasSp" => {
            if !CX.with(|c| c.get()).buff {
                return Err("CheckHasSp without a context buff".into());
            }
            let key = a["_checkKey"].as_str().unwrap_or("");
            let lit = a["_checkHasSp"].as_i64().ok_or("CheckHasSp _checkHasSp")?;
            let v = if key.is_empty() { lit } else { bb(key).map(|v| v as i64).unwrap_or(lit) };
            Ok(Op::CheckHasSp { at: role(&a["_ownerType"], "CheckHasSp _ownerType")?, cmp: cond_type(&a["_condType"], "CheckHasSp")?, value: Fp::from_int(v) })
        }
        "FilterByTargetSpRatio" => {
            let lit = a["_spRatio"].as_f64().ok_or("FilterByTargetSpRatio _spRatio")?;
            let v = bb("sp_ratio").unwrap_or(lit);
            Ok(Op::FilterSpRatio { at: role(&a["_targetType"], "FilterByTargetSpRatio _targetType")?, cmp: cond_type(&a["_condType"], "FilterByTargetSpRatio")?, value: Fp::from_data(v) })
        }
        "ClearCharacterSp" => Ok(Op::ClearCharacterSp {
            at: role(&a["_charFrom"], "ClearCharacterSp _charFrom")?,
            force: a["_forceFlag"].as_bool().ok_or("ClearCharacterSp force flag missing")?,
        }),
        "ModifySp" => {
            if nonempty(&a["_customModifierKey"]).is_some() {
                return Err(format!("ModifySp _customModifierKey {}", a["_customModifierKey"]));
            }
            let mask = if a["_dontCheckSpType"] == true {
                None
            } else {
                Some(match a["_spMask"].as_str() {
                    Some("NONE") => 0,
                    Some("INCREASE_WITH_TIME") => 1,
                    Some("INCREASE_WHEN_ATTACK") => 2,
                    Some("INCREASE_WHEN_TAKEN_DAMAGE") => 4,
                    Some("ATTACK_OR_DAMAGE") => 6,
                    // 假设： ALL = the three bits (SpType names
                    // only NONE.. ALL; the constant values are not read).
                    Some("ALL") => 7,
                    other => return Err(format!("ModifySp _spMask {other:?}")),
                })
            };
            let key = a["_spString"].as_str().unwrap_or("");
            let fpk = |d: f64| if key.is_empty() { d } else { bb(key).unwrap_or(d) };
            let val = if a["_modifyByRatio"] == true {
                SpVal::MaxRatio(Fp::from_data(fpk(a["_modifyRatio"].as_f64().unwrap_or(0.0))))
            } else if a["_modifyByRatioBasedOnCurSP"] == true {
                SpVal::CurRatio(Fp::from_data(fpk(0.0)))
            } else if a["_modifyBySpCost"] == true {
                SpVal::Cost
            } else {
                SpVal::Int(fpk(a["_modifyValue"].as_i64().unwrap_or(0) as f64) as i64)
            };
            let force = match bb("force_flag") {
                Some(v) => v != 0.0,
                None => a["_forceFlag"] == true,
            };
            Ok(Op::ModifySp { at: role(&a["_targetType"], "ModifySp _targetType")?, mask, val, minus: a["_isMinis"] == true, force, dont_show_ui: a["_dontShowSpUI"] == true })
        }
        "ConsumeTrySetHpZeroModifier" | "IsConsumerOfTrySetHpZeroModifier" if false => Err(format!("{class} not an interpreter kind")),
        "ConsumeTrySetHpZeroModifier" => {
            if !CX.with(|c| c.get()).hpzero {
                return Err("ConsumeTrySetHpZeroModifier outside ON_BEFORE_TRY_SET_HP_ZERO".into());
            }
            Ok(Op::ConsumeHpZero { block: a["_blockThisHpSet"] == true, dont_when_undeadable: a["_dontConsumeWhenUndeadable"] == true })
        }
        "IsConsumerOfTrySetHpZeroModifier" => Ok(Op::IsConsumerHpZero),
        "FixedValueDamage" | "DamageViaMaxHpRatio" | "HealViaDamage" | "ApplyElementDamage" if false => Err(format!("{class} not an interpreter kind")),
        "FixedValueDamage" => {
            // `_forceDisplayDamageNum` (shared flag FORCE_TO_DISPLAY_NUMBER)
            // is display only.
            for k in ["_assignRealDamageToBB", "_assignFinalDamageToBB", "_undeadable", "_devideDamageFromAbilityCnt"] {
                if a[k] == true {
                    return Err(format!("FixedValueDamage {k}"));
                }
            }
            if nonempty(&a["_modifierKey"]).is_some() || a["_ignoreCancelReasonMask"].as_str().is_some_and(|m| m != "NONE") {
                return Err("FixedValueDamage _modifierKey / _ignoreCancelReasonMask".into());
            }
            let skip = a["_skipModifierEvent"] == true;
            attack_type_ok("FixedValueDamage", &a["_attackType"], skip)?;
            let src = if a["_noSourceDamage"] == true { None } else { Some(role(&a["_damageSourceType"], "FixedValueDamage _damageSourceType")?) };
            //  L174-191: all three calculation paths pass +0x2c.
            let result=Op::FixedDamage {
                attack_type: native_attack_type(&a["_attackType"])? ,
                at: role(&a["_targetType"], "FixedValueDamage _targetType")?,
                dst: role(&a["_damageTargetType"], "FixedValueDamage _damageTargetType")?,
                src,
                value: bbref(nonempty(&a["_damageKey"]).unwrap_or(""), bb),
                mult: (a["_multiplierByKey"] == true).then(|| bbref(nonempty(&a["_multiplierKey"]).unwrap_or(""), bb)),
                scale: bbref(nonempty(&a["_atkScaleKey"]).unwrap_or(""), bb),
                dtype: dtype(&a["_damageType"])?,
                calc: a["_triggerOnCalculateDamage"] == true,
                skip,
                // SKIP_MODIFIER_CONSIDER_UNHURTABLE is set only with
                // SKIP_MODIFIER_EVENT (Entity.OnApplyingSkippedModifer
                //  checks IsUnhurtableWithModifier only then).
                unhurtable: !skip || a["_considerUnhurtable"] == true,
                ignore_for_sp: a["_ignoreForSp"] == true,
            };
            Ok(if a["_isEnvDamage"]==true {
                let Op::FixedDamage{attack_type,at,dst,src,value,mult,scale,dtype,calc,skip,unhurtable,ignore_for_sp}=result else{unreachable!()};
                Op::EnvironmentFixedDamage{attack_type,at,dst,src,value,mult,scale,dtype,calc,skip,unhurtable,ignore_for_sp}
            }else{result})
        }
        "DamageViaMaxHpRatio" | "DamageViaCurHpRatio" => {
            if class == "DamageViaCurHpRatio" {
                let fields=["$type","_targetType","_applyWay","_atkScaleKey","_attackType",
                    "_ceilingDamageToInt","_damageNoLessThanValueBasedOnSourceAtk","_damageType",
                    "_ignoreForSp","_isUndeadable","_modifierKey","_skipModifierEvent","_triggerOnCalculateDamage"];
                if let Some(key)=a.as_object().and_then(|m|m.keys().find(|k|!fields.contains(&k.as_str()))) {
                    return Err(format!("DamageViaCurHpRatio unknown option {key}"));
                }
                // [STUB DamageViaCurHpRatio] Literal current-HP loss. Extra
                // attack-derived/rounding/calculation branches keep a refusal.
                for key in ["_ceilingDamageToInt","_damageNoLessThanValueBasedOnSourceAtk","_triggerOnCalculateDamage"] {
                    if a[key] == true { return Err(format!("DamageViaCurHpRatio unsupported {key}")); }
                }
                for key in ["_atkScaleKey","_modifierKey"] {
                    if nonempty(&a[key]).is_some() { return Err(format!("DamageViaCurHpRatio unsupported {key}")); }
                }
                if a["_applyWay"] != "NONE" { return Err("DamageViaCurHpRatio unsupported applyWay".into()); }
                if matches!(bbref("hp_ratio", bb), BbRef::Lit(None)) { return Err("DamageViaCurHpRatio hp_ratio missing".into()); }
            }
            let skip = a["_skipModifierEvent"] == true;
            // Legacy admission retains the historical source-free BUFF case.
            // The new bit carries the authored type; applyWay consumers
            // still refuse because that independent field is not hosted.
            if !(a["_noSourceDamage"]==true&&a["_attackType"]=="BUFF"&&a["_applyWay"]=="NONE") {
                attack_type_ok("DamageViaMaxHpRatio", &a["_attackType"], skip)?;
            }
            //  L111-128: both source forms pass +0x24.
            let damage = Op::MaxHpDamage {
                undeadable:a["_isUndeadable"]==true,
                attack_type: native_attack_type(&a["_attackType"])? ,
                at: role(&a["_targetType"], "DamageViaMaxHpRatio _targetType")?,
                hp_from_source: a["_getMaxHpFromTarget"] == true,
                ratio: bbref("hp_ratio", bb),
                mult: (a["_multiplyByKey"] == true).then(|| bbref(nonempty(&a["_multiplierKey"]).unwrap_or(""), bb)),
                no_source: a["_noSourceDamage"] == true,
                dtype: dtype(&a["_damageType"])?,
                skip,
                ignore_for_sp: a["_ignoreForSp"] == true,
            };
            if class == "DamageViaCurHpRatio" {
                let Op::MaxHpDamage { attack_type,undeadable,at,hp_from_source,ratio,mult,no_source,dtype,skip,ignore_for_sp } = damage else { unreachable!() };
                Ok(Op::CurHpDamage { attack_type,undeadable,at,hp_from_source,ratio,mult,no_source,dtype,skip,ignore_for_sp })
            } else { Ok(damage) }
        }
        "HealViaDamage" => {
            if !CX.with(|c| c.get()).modifier {
                return Err("HealViaDamage outside a modifier context".into());
            }
            let scale = match a["_healType"].as_str() {
                Some("DAMAGE_SCALE") => Some(bbref("heal_scale", bb)),
                Some("FIXED") => None,
                other => return Err(format!("HealViaDamage _healType {other:?}")),
            };
            Ok(Op::HealViaDamage { scale, value: bbref("value", bb), filter_cancelled: a["_filterModifierCancelled"] == true })
        }
        "ApplyElementDamage" => {
            let environment_fixed=a["_noSource"]==true && a["_isEnvElementDamage"]==true && a["_isFixedEpDamage"]==true;
            for k in ["_baseOnHostAtk", "_noSource", "_forceUseProjectileCachedAtk", "_isEnvElementDamage", "_loadElementTypeFromBb"] {
                if a[k] == true && !(environment_fixed && matches!(k,"_noSource"|"_isEnvElementDamage")) {
                    return Err(format!("ApplyElementDamage {k}"));
                }
            }
            // ElementType (rule-symbols): SANITY 1 WATER 2 FIRE 3 DARK 4;
            // ANGER (rampage) stays refused as in C4.
            let element = match a["_elementDamageType"].as_str() {
                Some("SANITY") => 1,
                Some("WATER") => 2,
                Some("FIRE") => 3,
                Some("DARK") => 4,
                other => return Err(format!("ApplyElementDamage _elementDamageType {other:?}")),
            };
            let fixed = if a["_isFixedEpDamage"] == true {
                let base = Fp::from_data(a["_fixedEpDamage"].as_f64().unwrap_or(0.0));
                Some((bbref(nonempty(&a["_fixedEpDamageKey"]).unwrap_or(""), bb), base, bbref_opt(&a["_fixedEpDamageScale"], bb)))
            } else {
                None
            };
            let stack = if fixed.is_none() && a["_multiplyWithBuffValidStackCnt"] == true {
                nonempty(&a["_buffKey"]).map(|k| Ok::<_, String>((role(&a["_buffSourceType"], "ApplyElementDamage _buffSourceType")?, k.to_string()))).transpose()?
            } else {
                None
            };
            if environment_fixed {
                if a["_baseOnEnemyHostAtk"]==true {return Err("environment element damage cannot use host ATK".into());}
                return Ok(Op::EnvironmentElementDamage {at:role(&a["_targetType"],"environment element target")?,element,fixed:fixed.unwrap()});
            }
            let op=Op::ElementDamage {
                src: role(&a["_sourceType"], "ApplyElementDamage _sourceType")?,
                at: role(&a["_targetType"], "ApplyElementDamage _targetType")?,
                element,
                fixed,
                ratio: bbref(nonempty(&a["_epDamageScale"]).unwrap_or(""), bb),
                stack,
            };
            if a["_baseOnEnemyHostAtk"]==true {
                let Op::ElementDamage{src,at,element,fixed,ratio,stack}=op else{unreachable!()};
                Ok(Op::EnemyHostElementDamage{src,at,element,fixed,ratio,stack})
            }else{Ok(op)}
        }
        other => Err(format!("node {other}")),
    }
}

/// /70/75 pass the authored field through BattleUtil to
/// Modifier/set_attackType. The legacy bit drops metadata
/// and retains the historical admission rules solely for comparison.
fn native_attack_type(v: &Value) -> Result<Option<crate::damage_context::SourceAttackType>, String> {
    {
        crate::damage_context::SourceAttackType::parse(v).map(Some)
    }
}

fn attack_type_ok(class: &str, v: &Value, skip: bool) -> Result<(), String> {
    { return native_attack_type(v).map(|_| ()); }

}

/// A `buff_template_data.json` embedded BuffData (enum names) as the
/// prefab extractor's `PrefabBuff` (native values); fields outside the
/// executed subset refuse.
pub(crate) fn prefab_buff_of_template_json(b: &Value) -> Result<crate::prefab::PrefabBuff, String> {
    let explicit_bool = |v: Option<&Value>| match v {
        Some(Value::Bool(b)) => Some(*b),
        Some(Value::Number(n)) if n.as_i64() == Some(0) => Some(false),
        Some(Value::Number(n)) if n.as_i64() == Some(1) => Some(true),
        _ => None,
    };
    let key = b["buffKey"].as_str().unwrap_or("").to_string();
    // C11: `loadFromDB` -- the inline fields are ignored; `bind_buff` binds
    // the buff database row of the key (BuffDBUtil.TryGetBuff ),
    // and refuses when the inline blackboard (the external blackboard) is
    // not empty.
    if b["loadFromDB"] == true {
        return Ok(crate::prefab::PrefabBuff {
            key,
            load_from_db: true,
            override_on_event_priority: explicit_bool(b.get("overrideOnEventPriority")),
            on_event_priority: b.get("onEventPriority").cloned(),
            bb: b["blackboard"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| Some((e["key"].as_str()?.to_string(), e["value"].as_f64().unwrap_or(0.0), e["valueStr"].as_str().filter(|s| !s.is_empty()).map(str::to_string))))
                .collect(),
            ..Default::default()
        });
    }
    let en = |field: &str, names: &[&str]| -> Result<i64, String> {
        let v = b[field].as_str().unwrap_or(names[0]);
        names.iter().position(|n| *n == v).map(|i| i as i64).ok_or_else(|| format!("buff {key}: {field} {v}"))
    };
    let attr = |n: &str| -> Option<i64> {
        Some(match n {
            "MAX_HP" => 0,
            "ATK" => 1,
            "DEF" => 2,
            "MAGIC_RESISTANCE" => 3,
            "BLOCK_CNT" => 5,
            "MOVE_SPEED" => 6,
            "ATTACK_SPEED" => 7,
            "BASE_ATTACK_TIME" => 8,
            "HP_RECOVERY_PER_SEC_BY_MAX_HP_RATIO" => crate::attributes::Attr::HpRecoveryPerSecByMaxHpRatio.native(),
            "HP_RECOVERY_PER_SEC" => crate::attributes::Attr::HpRecoveryPerSec.native(),
            "SP_RECOVERY_PER_SEC" => 14,
            "SP_RECOVER_RATIO" => 30,
            "DEF_PENETRATE" => 17,
            "ABILITY_RANGE_FORWARD_EXTEND" => 15,
            "TAUNT_LEVEL" => 20,
            "ONE_MINUS_STATUS_RESISTANCE" => 26,
            _ => return None,
        })
    };
    let at = &b["attributes"];
    let mut mods = Vec::new();
    for m in at["attributeModifiers"].as_array().into_iter().flatten() {
        let t = m["attributeType"].as_str().unwrap_or("");
        let a = attr(t).ok_or_else(|| format!("buff {key}: attributeType {t}"))?;
        let fi = match m["formulaItem"].as_str().unwrap_or("ADDITION") {
            "ADDITION" => 0,
            "MULTIPLIER" => 1,
            "FINAL_ADDITION" => 2,
            "FINAL_SCALER" => 3,
            o => return Err(format!("buff {key}: formulaItem {o}")),
        };
        mods.push((a, fi, m["value"].as_f64().unwrap_or(0.0), m["loadFromBlackboard"] == true));
    }
    let mut flags = Vec::new();
    for f in at["abnormalFlags"].as_array().into_iter().flatten() {
        match f.as_str() {
            Some("STUNNED") => flags.push("0".to_string()),
            Some("HIDDEN") => flags.push("4".to_string()),
            Some("INVINCIBLE") => flags.push("5".to_string()),
            Some("UNDEADABLE") => flags.push("6".to_string()),
            // C23 (`2`, buff::abn_from_native_c23): redace[taunt].
            Some("FORCE_DISARMED") => flags.push("18".to_string()),
            Some("DISABLE_COMBAT") => flags.push("20".to_string()),
            // Buff._CalcAbnormalMask: each native enum value keeps
            // its own bit; named template flags use the same decoder as DB
            // BuffData. Only flags with an executed Host are admitted.
            Some(name) => {
                let value = crate::prefab::abnormal_flag_value(name)
                    .filter(|&v| v == 27 || crate::buff::abn_from_native(v)
                        .or_else(|| crate::buff::abn_from_native_c23(v)).is_some())
                    .ok_or_else(|| format!("buff {key}: abnormal flag {name:?}"))?;
                flags.push(value.to_string());
            }
            o => return Err(format!("buff {key}: abnormal flag {o:?}")),
        }
    }
    let n = |k: &str| at[k].as_array().map(|x| x.len()).unwrap_or(0);
    // [STUB BuffData.abnormalImmunes] Nested CreateBuff uses the same native
    // immunity counters as directly authored BuffData, preserving every flag.
    let immunes=at["abnormalImmunes"].as_array().into_iter().flatten().map(|f| {
        f.as_i64().or_else(||f.as_str().and_then(crate::prefab::abnormal_flag_value))
            .map(|v|v.to_string()).ok_or_else(||format!("buff {key}: unknown abnormal immune {f}"))
    }).collect::<Result<Vec<_>,_>>()?;
    let trig = en("triggerLifeType", &["IMMEDIATELY", "LIMITED", "INFINITY"])?;
    let dk = b["durationKey"].as_str().unwrap_or("");
    Ok(crate::prefab::PrefabBuff {
        status_resistable: crate::prefab::explicit_status_resistable(b),
        durable: b["isDurableBuff"]==true,
        key: key.clone(),
        template: b["templateKey"].as_str().unwrap_or("").to_string(),
        override_on_event_priority: explicit_bool(b.get("overrideOnEventPriority")),
        on_event_priority: b.get("onEventPriority").cloned(),
        life_type: en("lifeTimeType", &["IMMEDIATELY", "LIMITED", "INFINITY"])?,
        life: b["lifeTime"].as_f64().unwrap_or(0.0),
        override_type: en("overrideType", &["DEFAULT", "STACK", "UNIQUE", "EXTEND", "EXTEND_TIME"])?,
        override_key: b["overrideKey"].as_str().unwrap_or("").to_string(),
        disable_override: b["disableOverride"] == true,
        max_stack: b["maxStackCnt"].as_i64().unwrap_or(1),
        max_valid_stack: b["maxValidStackCnt"].as_i64().unwrap_or(-1),
        mods,
        abnormal_flags: flags,
        silenceable: b["isSilenceable"] == true,
        disable_on_status: crate::prefab::buff_disable_status(b),
        // "none" is the data's spelling of "no key" here
        duration_key: if dk == "none" { String::new() } else { dk.to_string() },
        refresh_when_max: b["refreshRemainingTimeWhenStackMax"] == true,
        clear_all_when_time_up: b["clearAllStackCntWhenTimeUp"] == true,
        independent_source: b["independentCharacterSource"] == true,
        abnormal_other: n("abnormalAntis") + n("abnormalCombos"),
        abnormal_antis: crate::prefab::original_abnormal_list(at, "abnormalAntis"),
        abnormal_combos: crate::prefab::original_abnormal_list(at, "abnormalCombos"),
        abnormal_immunes: immunes,
        abnormal_combo_immunes: n("abnormalComboImmunes"),
        abnormal_combo_immune_values: at["abnormalComboImmunes"].as_array().map(|v| v.iter().map(|x| x.to_string()).collect()),
        bb: b["blackboard"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| Some((e["key"].as_str()?.to_string(), e["value"].as_f64().unwrap_or(0.0), e["valueStr"].as_str().filter(|s| !s.is_empty()).map(str::to_string))))
            .collect(),
        trigger: (trig != 0).then(|| (trig, b["triggerCnt"].as_i64().unwrap_or(0), b["triggerInterval"].as_f64().unwrap_or(0.0), b["waitFirstTriggerInterval"] == true, b["firstTriggerInterval"].as_f64().unwrap_or(-1.0))),
        strip_bb: b["stripBlackboardParamsWithBuffKey"] == true,
        load_from_db: b["loadFromDB"] == true,
        priority: crate::prefab::native_fixed_priority(b),
        priority_bb_keys: crate::prefab::native_priority_keys(b),
    })
}

/// A nested node list (IfElse branches); inert kinds skipped, null = empty.
/// C23 (`2`) one compiled `SummonEnemiesFollowMyRoute` node.
///
/// Execute (rule-spec loaded-c; field offsets per C20 §3.2): host =
/// GetActionTarget(+0x10 `_source`) as an Enemy (null -> false); key =
/// bb.GetStringOrDefault("enemy_key", `_enemyKey`), count =
/// bb.GetIntOrDefault("cnt", `_summonCount`), offset bound =
/// bb.GetFpOrDefault("offset_bound", `_randomOffsetBound`), delay =
/// bb.GetFpOrDefault("delay", `_delayTime`) (literals /
///  / / ). `_onlySummonOneInTheSamePlace`
/// (+0x34): one d__129 at the host's map position with the base delay and
/// no offset roll (its flag +0x58 = 1). Otherwise
/// LitePhysicsUtil.FindNearestPassableTile (host world
/// position, `_passableMask` +0x30, `_trySummonOutsideWhenInObstacle`
/// +0x2a) unless `_useMapPosition` +0x52 keeps the host's map position; then
/// per unit (count times) a delay -- `_useRandomDelay` +0x5d:
/// BattleController.randomImp.Range(0, `_randomDelayRange` +0x60), all
/// drawn in Execute -- and one d__129 each (flag +0x58 = 0: the offset
/// rolls at the spawn). Returns true.
#[derive(Clone, Debug, PartialEq)]
pub struct SummonSpec {
    pub skip_checkpoint: bool,
    pub host: Role,
    pub key: String,
    pub count: i32,
    pub delay: Fp,
    pub random_delay: Option<Fp>,
    pub bound: Fp,
    pub managed: bool,
    pub dont_block: bool,
    pub only_one: bool,
    pub map_pos: bool,
    /// `MotionMask` (NONE 0, WALK_ONLY 1, FLY_ONLY 2, ALL 3).
    pub mask: i64,
    pub outside: bool,
    pub stop_if_host_dead: bool,
}

/// rule-spec Nodes.SummonEnemyWithRuntimeRoute.Execute. Grid and
/// offset operands stay live when the containing buff family writes them.
/// The snapshot-tile, random-enemy and forced-scheduler branches
/// remain explicit compile refusals; the ordinary route uses native hosts.
#[derive(Clone, Debug, PartialEq)]
pub struct RuntimeSummonSpec {
    /// [STUB SummonEnemyWithRuntimeRoute] Use the action snapshot tile,
    /// or the source position captured by an ordinary Buff callback.
    pub snapshot_tile: bool,
    pub source: Role,
    pub target: Role,
    pub host: Option<Role>,
    pub key: String,
    pub motion: i64,
    pub unharmful: bool,
    pub always_count_as_killed: bool,
    pub wait: Fp,
    pub bound: BbRef,
    pub bound_default: f32,
    pub source_grid: Option<(BbRef, BbRef)>,
    pub target_grid: Option<(BbRef, BbRef)>,
    pub source_end: bool,
    /// : choose GridPosition.ZERO before sourceEnd/targetBB overrides.
    pub no_end: bool,
    pub certain_offset: (i32, i32),
    pub avoid_highland: bool,
    pub buffs: Vec<ChildBuff>,
    pub buffs_source: Role,
}

pub(crate) fn compile_runtime_summon(a: &Value, bb: &dyn Fn(&str) -> Option<f64>, bb_str: &dyn Fn(&str) -> Option<String>) -> Result<Op, String> {
    const CLASS: &str = "SummonEnemyWithRuntimeRoute";
    const FIELDS: &[&str] = &[
        "$type", "_source", "_target", "_useSpecialHost", "_host", "_useRandomEnemy", "_enemyKey",
        "_motionMode", "_unharmful", "_alwaysCountAsKilled", "_waitTime", "_spawnOffset",
        "_selectTileInSnapshot", "_sourceTileViaBb", "_sourceRowKey", "_sourceColKey", "_buffs",
        "_useSourceEndPosition", "_targetTileViaBb", "_targetRowKey", "_targetColKey", "_avoidHighland",
        "_noEndPosition", "_force", "_addBuffsSource", "_changeSpawnCertainPos", "_spawnCertainOffsetX", "_spawnCertainOffsetY",
    ];
    if let Some(k) = a.as_object().into_iter().flat_map(|m| m.keys()).find(|k| !FIELDS.contains(&k.as_str())) {
        return Err(format!("{CLASS} unsupported field {k}"));
    }
    for k in ["_useSpecialHost", "_useRandomEnemy", "_unharmful", "_alwaysCountAsKilled", "_selectTileInSnapshot", "_sourceTileViaBb", "_useSourceEndPosition", "_targetTileViaBb", "_avoidHighland", "_noEndPosition", "_force", "_changeSpawnCertainPos"] {
        if !a[k].is_null() && !a[k].is_boolean() { return Err(format!("{CLASS} {k}: expected boolean")); }
    }
    for k in ["_useRandomEnemy", "_force", "_alwaysCountAsKilled"] {
        if a[k] == true { return Err(format!("{CLASS} {k}: Host branch not installed")); }
    }
    let number = |k: &str| -> Result<f32, String> {
        let n = if a[k].is_null() { 0.0 } else { a[k].as_f64().ok_or_else(|| format!("{CLASS} {k}: expected float"))? as f32 };
        if n.is_finite() { Ok(n) } else { Err(format!("{CLASS} {k}: nonfinite float")) }
    };
    let source = role(&a["_source"], &format!("{CLASS} _source"))?;
    let target = role(&a["_target"], &format!("{CLASS} _target"))?;
    let host = (a["_useSpecialHost"] == true).then(|| role(&a["_host"], &format!("{CLASS} _host"))).transpose()?;
    let grid = |flag: &str, row: &str, col: &str| -> Result<Option<(BbRef, BbRef)>, String> {
        for k in [row, col] {
            if !a[k].is_null() && !a[k].is_string() { return Err(format!("{CLASS} {k}: expected key string")); }
        }
        // The original tests both key strings before GetIntOrDefault;
        // an empty key leaves the VisualObject's grid position untouched.
        Ok(if a[flag] == true {
            match (nonempty(&a[row]), nonempty(&a[col])) {
                (Some(r), Some(c)) => Some((bbref(r, bb), bbref(c, bb))),
                _ => None,
            }
        } else { None })
    };
    let source_grid = grid("_sourceTileViaBb", "_sourceRowKey", "_sourceColKey")?;
    let target_grid = grid("_targetTileViaBb", "_targetRowKey", "_targetColKey")?;
    let key = bb_str("enemy_key").or_else(|| nonempty(&a["_enemyKey"]).map(str::to_string)).filter(|s| !s.is_empty()).ok_or_else(|| format!("{CLASS} enemy key"))?;
    let motion = match a["_motionMode"].as_str() {
        Some("WALK") => 0,
        Some("FLY") => 1,
        other => return Err(format!("{CLASS} _motionMode {other:?}")),
    };
    let mut buffs = Vec::new();
    if !a["_buffs"].is_null() && !a["_buffs"].is_array() { return Err(format!("{CLASS} _buffs: expected array")); }
    for raw in a["_buffs"].as_array().into_iter().flatten() {
        let pb = prefab_buff_of_template_json(raw)?;
        // This creates a new Enemy even from an allied device's buff.
        // CreateBuff's inherited owner side would bind the wrong Host here.
        let outer_side = OWNER_ENEMY.with(|c| c.replace(Some(true)));
        let child = crate::component::bind_buff(&pb, bb, true, true);
        OWNER_ENEMY.with(|c| c.set(outer_side));
        match child? {
            Some(cb) => buffs.push(ChildBuff(std::sync::Arc::new(cb))),
            // The same presentation-only immediate buff contract as CreateBuff.
            None if pb.override_key.is_empty() && !pb.load_from_db => {},
            None => return Err(format!("{CLASS} {}: IMMEDIATELY without actions", pb.key)),
        }
    }
    if !buffs.is_empty() && !CX.with(|c| c.get()).buff { return Err(format!("{CLASS} buffs require a containing buff Host")); }
    let certain_offset = if a["_changeSpawnCertainPos"] == true {
        let offset = |k: &str| -> Result<i32, String> {
            if a[k].is_null() { return Ok(0); }
            a[k].as_i64().and_then(|n| i32::try_from(n).ok()).ok_or_else(|| format!("{CLASS} {k}: expected Int32"))
        };
        (offset("_spawnCertainOffsetX")?, offset("_spawnCertainOffsetY")?)
    } else { (0, 0) };
    let bound = bbref("offset_bound", bb);
    let bound_default = number("_spawnOffset")?;
    if matches!(bound, BbRef::Lit(Some(v)) if !v.is_finite()) { return Err(format!("{CLASS} offset_bound: nonfinite float")); }
    let wait = Fp::from_f32(number("_waitTime")?);
    let buffs_source = role(&a["_addBuffsSource"], &format!("{CLASS} _addBuffsSource"))?;
    SUMMON_KEYS.with(|k| k.borrow_mut().push(key.clone()));
    Ok(Op::RuntimeSummon(std::sync::Arc::new(RuntimeSummonSpec {
        snapshot_tile: a["_selectTileInSnapshot"] == true,
        source, target, host, key, motion,
        unharmful: a["_unharmful"] == true,
        always_count_as_killed: a["_alwaysCountAsKilled"] == true,
        wait, bound, bound_default, source_grid, target_grid,
        source_end: a["_useSourceEndPosition"] == true,
        no_end: a["_noEndPosition"] == true,
        certain_offset, avoid_highland: a["_avoidHighland"] == true, buffs, buffs_source,
    })))
}

thread_local! {
    /// C23: enemy keys the summon nodes compiled in this thread name
    /// (`data.rs` loads them like the C4 DeadSpawn keys).
    static SUMMON_KEYS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// C23: take the summon keys collected since the last call.
pub(crate) fn record_summon_key(key:String){SUMMON_KEYS.with(|keys|keys.borrow_mut().push(key));}
pub fn take_summon_keys() -> Vec<String> {
    SUMMON_KEYS.with(|k| std::mem::take(&mut *k.borrow_mut()))
}

fn compile_summon(a: &Value, bb: &dyn Fn(&str) -> Option<f64>, bb_str: &dyn Fn(&str) -> Option<String>) -> Result<Op, String> {
    // [STUB SummonEnemiesFollowMyRoute] A global graph is also attached to
    // Characters; its preceding enemy/talent condition can exclude them.
    // Resolve the actual Enemy at execution, as summon_follow_route already
    // does, rather than rejecting the unreachable branch while binding.
    // The main tier only (C22 field census: host / map or nearest-tile
    // position + random offset + delay + scheduler count).
    for k in ["_useOffsetInBB", "_spawnOnHostRootTile", "_useTargetPosition", "_spawnOnMyRouteWithDistance", "_useOffsetForEach"] {
        if a[k] == true {
            return Err(format!("SummonEnemiesFollowMyRoute {k}"));
        }
    }
    // `_useLocalUnharmfulFlag` false: the host's options unharmful bit is
    // passed on (M1 enemies: false); true would set the spawn option.
    if a["_useLocalUnharmfulFlag"] == true {
        // [STUB SummonEnemiesFollowMyRoute] The ordinary buff-summon Host
        // preserves local damage/exit flags and host route ownership too.
        // only-one is an unconditional single spawn even when cnt is zero.
        let mut raw=a.clone();
        if a["_onlySummonOneInTheSamePlace"]==true {raw["_useMapPosition"]=true.into();}
        let one=a["_onlySummonOneInTheSamePlace"]==true;
        return crate::enemy_casting_cleanup::compile("SummonEnemiesFollowMyRouteWithBuff",&raw,&|k|if one&&k=="cnt"{Some(1.)}else{bb(k)},bb_str)
            .map(|p|Op::CastingCleanup(Box::new(p)));
    }
    let off = |k: &str| a["_offset"][k].as_f64().unwrap_or(0.0);
    if off("x") != 0.0 || off("y") != 0.0 {
        return Err("SummonEnemiesFollowMyRoute _offset".into());
    }
    if a["_addBuffToEnemy"] == true && !a["_buffToEnemy"].is_null() {
        return Err("SummonEnemiesFollowMyRoute _addBuffToEnemy".into());
    }
    if a["_checkMotionMode"].as_str().unwrap_or("ALL") != "ALL" {
        return Err("SummonEnemiesFollowMyRoute _checkMotionMode".into());
    }
    let mask = match a["_passableMask"].as_str().unwrap_or("NONE") {
        "NONE" => 0,
        "WALK_ONLY" => 1,
        "FLY_ONLY" => 2,
        "ALL" => 3,
        other => return Err(format!("SummonEnemiesFollowMyRoute _passableMask {other}")),
    };
    let key = bb_str("enemy_key").or_else(|| nonempty(&a["_enemyKey"]).map(str::to_string)).filter(|s| !s.is_empty()).ok_or("SummonEnemiesFollowMyRoute enemy key")?;
    let count = bb("cnt").map(|v| v as i32).unwrap_or_else(|| a["_summonCount"].as_i64().unwrap_or(0) as i32);
    let bound = bb("offset_bound").or_else(|| a["_randomOffsetBound"].as_f64()).unwrap_or(0.0);
    if !bound.is_finite() {return Err("SummonEnemiesFollowMyRoute nonfinite offset bound".into());}
    // [STUB BattleRandomWrapper.Range] Literal scatter uses the magnitude
    // of the authored bound; a reversed range is symmetric, not a missing Host.
    let bound=bound.abs();
    let delay = bb("delay").or_else(|| a["_delayTime"].as_f64()).unwrap_or(0.0);
    let random_delay = (a["_useRandomDelay"] == true).then(|| Fp::from_data(a["_randomDelayRange"].as_f64().unwrap_or(0.0)));
    SUMMON_KEYS.with(|k| k.borrow_mut().push(key.clone()));
    Ok(Op::Summon(std::sync::Arc::new(SummonSpec {
        skip_checkpoint:a["_skipCheckPoint"]==true,
        host: role(&a["_source"], "SummonEnemiesFollowMyRoute _source")?,
        key,
        count,
        delay: Fp::from_data(delay),
        random_delay,
        bound: Fp::from_data(bound),
        managed: a["_managedByScheduler"] == true,
        dont_block: a["_dontBlockWave"] == true,
        only_one: a["_onlySummonOneInTheSamePlace"] == true,
        map_pos: a["_useMapPosition"] == true,
        mask,
        outside: a["_trySummonOutsideWhenInObstacle"] == true,
        stop_if_host_dead: a["_stopSummonIfHostDead"] == true,
    })))
}

/// [STUB ProjectileActionBehaviour] Ordinary serialized projectile callbacks
/// resolve PROJECTILE_SOURCE/TARGET through the actual projectile context.
pub(crate) fn compile_projectile_actions(v:&Value,bb:&dyn Fn(&str)->Option<f64>,strings:&dyn Fn(&str)->Option<String>)->Result<Vec<Op>,String>{
    with_cx(Cx{projectile:true,main_target:true,..Cx::default()},||compile_list(v,bb,strings))
}

/// The tile itself is the source context, without a Buff owner.
pub(crate) fn compile_tile_actions(v:&Value, bb:&dyn Fn(&str)->Option<f64>, strings:&dyn Fn(&str)->Option<String>)->Result<Vec<Op>,String> {
    if !v.is_array() {return Err("tile actions array required".into());}
    with_cx(Cx::default(),||compile_list(v,bb,strings))
}

pub(crate) fn compile_list(v: &Value, bb: &dyn Fn(&str) -> Option<f64>, bb_str: &dyn Fn(&str) -> Option<String>) -> Result<Vec<Op>, String> {
    let mut out = Vec::new();
    for a in v.as_array().into_iter().flatten() {
        if crate::component::is_inert_node(class_of(a)) && !crate::enemy_environment_tile_condition_hosts::gameplay_toast(a) {
            continue;
        }
        out.push(compile_op(a, bb, bb_str)?);
    }
    Ok(out)
}

thread_local! {
    static TEMPLATE_PARSE_STACK:std::cell::RefCell<Vec<String>>=const{std::cell::RefCell::new(Vec::new())};
}
fn template_is_compiling(key:&str)->bool{TEMPLATE_PARSE_STACK.with(|s|s.borrow().iter().any(|parent|parent==key))}
struct TemplateParseGuard;
impl Drop for TemplateParseGuard {
    fn drop(&mut self){TEMPLATE_PARSE_STACK.with(|s|{s.borrow_mut().pop();});}
}

/// Compile a template body (`{"eventToActions":...}`).
pub fn compile(key: &str, body: &Value, bb: &dyn Fn(&str) -> Option<f64>, bb_str: &dyn Fn(&str) -> Option<String>) -> Result<Graph, String> {
    let entered=TEMPLATE_PARSE_STACK.with(|s|{
        let mut stack=s.borrow_mut();
        if stack.iter().any(|parent|parent==key){false}else{stack.push(key.to_string());true}
    });
    if !entered{return Err(format!("template {key}: recursive CreateBuff needs a lazy instance Host"));}
    let _parse_guard=TemplateParseGuard;
    let mut g = Graph::default();
    if body["eventToActions"].as_object().is_some_and(|events|events.contains_key("ON_ABILITY_START") || events.contains_key("ON_ABILITY_SPELL_ON") || events.contains_key("ON_ABILITY_CAST_ON_TARGET") || events.contains_key("ON_ABILITY_INTERRUPTED") || events.contains_key("ON_OUTPUT_ATK_OR_HEAL")){
        let mut other=body.clone();other["eventToActions"].as_object_mut().unwrap().remove("ON_ABILITY_START");other["eventToActions"].as_object_mut().unwrap().remove("ON_ABILITY_CAST_ON_TARGET");other["eventToActions"].as_object_mut().unwrap().remove("ON_ABILITY_SPELL_ON");
        other["eventToActions"].as_object_mut().unwrap().remove("ON_ABILITY_INTERRUPTED");
        other["eventToActions"].as_object_mut().unwrap().remove("ON_OUTPUT_ATK_OR_HEAL");
        g.ability_events_hosted=crate::common_ability::original_has_no_ability_events(&other);
    }
    for (ev, acts) in body["eventToActions"].as_object().into_iter().flatten() {
        let list: Vec<&Value> = acts.as_array().into_iter().flatten().filter(|a| !crate::component::is_inert_node(class_of(a)) || crate::enemy_environment_tile_condition_hosts::gameplay_toast(a)).collect();
        if list.is_empty() {
            continue;
        }
        if ev=="ON_ABILITY_SPELL_ON" {g.ability_spell=with_cx(Cx{main_target:true,..Cx::BUFF},||compile_list(acts,bb,bb_str))?;continue;}
        if ev=="ON_ABILITY_FINISH" && OWNER_ENEMY.with(|c|c.get())==Some(true) {g.ability_finish=compile_list(acts,bb,bb_str)?;continue;}
        if ev=="ON_OWNER_BEFORE_DEAD" {g.before_dead=compile_list(acts,bb,bb_str)?;continue;}
        if ev=="ON_BEFORE_DISAPPEAR" {g.before_disappear=compile_list(acts,bb,bb_str)?;continue;}
        if ev=="ON_BEFORE_FALLDOWN" {g.before_fall=with_cx(Cx::BUFF,||compile_list(acts,bb,bb_str))?;continue;}
        if ev=="ON_BEFORE_EXIT_UNBALANCED_STATE" {g.before_exit_unbalanced=with_cx(Cx::BUFF,||compile_list(acts,bb,bb_str))?;continue;}
        if ev=="ON_BEFORE_APPEAR" {g.before_appear=compile_list(acts,bb,bb_str)?;continue;}
        if ev=="ON_ABNORMAL_FLAG_DIRTY" {g.abnormal_dirty=with_cx(Cx::BUFF,||compile_list(acts,bb,bb_str))?;continue;}
        if ev=="ON_BEFORE_TARGET_APPLY_MODIFIER" {g.before_target_modifier=with_cx(Cx{modifier:true,active_modifier:true,..Cx::BUFF},||compile_list(acts,bb,bb_str))?;continue;}
        // [STUB ] M1 uses Battle::roll, seeded from the battle
        // snapshot. Random talents are executable; original stream state /
        // consumption equivalence is unverified (A-9801).
        let e = match ev.as_str() {
            "ON_OUTPUT_ATK_OR_HEAL" => Ev::OutputAtkOrHeal,
            "ON_BUFF_START" => Ev::BuffStart,
            "ON_BUFF_FINISH" => Ev::BuffFinish,
            "ON_BUFF_TRIGGER" => Ev::BuffTrigger,
            // Character -> BuffContainer -> Buff._RunActions: ordinary Buff
            // context/setMeAsTarget. Capability checks belong to each node.
            "ON_SKILL_START" | "ON_SKILL_FINISH" if OWNER_ENEMY.with(|c|c.get())==Some(false) => {
                    if ev=="ON_SKILL_START" {Ev::SkillStart} else {Ev::SkillFinish}
                },
            "ON_BUFF_ENABLE" => Ev::BuffEnable,
            "ON_BUFF_LATE_ENABLE" => Ev::BuffLateEnable,
            "ON_BUFF_DISABLE" => Ev::BuffDisable,
            "ON_OWNER_KILLED" => Ev::OwnerKilled,
            "ON_OWNER_DYING" => Ev::OwnerDying,
            "ON_TARGET_KILLED" => Ev::TargetKilled,
            "ON_AFTER_OUTPUT_DAMAGE" => Ev::AfterOutputDamage,
            "ON_EVADE_DAMAGE" => Ev::EvadeDamage,
            "ON_OWNER_BLOCKEE_CHANGED" => Ev::OwnerBlockeeChanged,
            "ON_CALCULATE_DAMAGE" if OWNER_ENEMY.with(|c| c.get()) == Some(true) || (OWNER_ENEMY.with(|c|c.get()) == Some(false)) => Ev::CalculateDamage,
            //  L121-124 /: actual Character Buff callback.
            "ON_BEFORE_ATTACK" if OWNER_ENEMY.with(|c| c.get()) == Some(true) || (OWNER_ENEMY.with(|c|c.get())==Some(false)) => Ev::BeforeAttack,
            //  L94-98 / L45-49. Ability-dependent nodes
            // still require their own context; unsupported nodes reject.
            "ON_AFTER_ATTACK" => Ev::AfterAttack,
            // C19 events (each behind its `c19` bit).
            "ON_BEFORE_APPLYING_MODIFIER" => Ev::BeforeApplyingModifier,
            "ON_APPLIED_MODIFIER" => Ev::AppliedModifier,
            "ON_APPLYING_MODIFIER" => Ev::ApplyingModifier,
            "ON_APPLYING_SKIPPED_MODIFIER" => Ev::ApplyingSkippedModifier,
            "ON_OWNER_FINISH" => Ev::OwnerFinish,
            "ON_OWNER_BORN" => Ev::OwnerBorn,
            "ON_ENTER_MAGICCIRCUIT" => Ev::EnterMagicCircuit,
            "ON_LEAVE_MAGICCIRCUIT" => Ev::LeaveMagicCircuit,
            "ON_BEFORE_DIRECTION_CHANGE" => Ev::BeforeDirectionChange,
            "ON_DIRECTION_CHANGED" => Ev::DirectionChanged,
            // [STUB Buff.OnOwnerPostBorn ] Unit birth phase dispatch.
            "ON_OWNER_POST_BORN" => Ev::OwnerPostBorn,
            "ON_OWNER_REACH_EXIT" => Ev::OwnerReachExit,
            "ON_OWNER_ROOT_TILE_CHANGED" => Ev::OwnerRootTileChanged,
            "ON_MOTION_MODE_CHANGED" => Ev::OwnerMotionModeChanged,
            "ON_BEFORE_TRY_SET_HP_ZERO" => Ev::BeforeTrySetHpZero,
            "ON_POST_TRY_SET_HP_ZERO" => Ev::PostTrySetHpZero,
            // A6 G4: ep_modifier_events::ep_before_try_set_zero (element.rs burst).
            "ON_BEFORE_TRY_SET_EP_ZERO" => Ev::BeforeTrySetEpZero,
            // C23 (`2`): enemy-owned buffs.
            "ON_TAKE_DAMAGE" => Ev::TakeDamage,
            "ON_ABILITY_START" if OWNER_ENEMY.with(|c|c.get())==Some(true) => Ev::AbilityStart,
            "ON_ABILITY_CAST_ON_TARGET" => Ev::AbilityCastOnTarget,
            "ON_ABILITY_INTERRUPTED" if OWNER_ENEMY.with(|c|c.get())==Some(true) => Ev::AbilityInterrupted,
            // C26 (`2`): operator-owned buffs.
            "ON_OUTPUT_DAMAGE" => Ev::OutputDamage,
            "ON_OUTPUT_MODIFIER" => Ev::OutputModifier,
            "ON_OWNER_KILLED_BY_MAIN_TARGET" => Ev::OwnerKilledByMainTarget,
            "ON_GAME_OVER" => Ev::GameOver,
            "ON_OWNER_OVERLAPPED" => Ev::OwnerOverlapped,
            "ON_BEING_CALCULATE_DAMAGE" if crate::fan_only::event_hosted("ON_BEING_CALCULATE_DAMAGE") => Ev::BeingCalculateDamage,
            "ON_TAKE_EP_DAMAGE" if crate::fan_only::event_hosted("ON_TAKE_EP_DAMAGE") => Ev::TakeEpDamage,
            "ON_EP_BREAK_START" if crate::fan_only::event_hosted("ON_EP_BREAK_START") => Ev::EpBreakStart,
            "ON_EP_BREAK_FINISH" if crate::fan_only::event_hosted("ON_EP_BREAK_FINISH") => Ev::EpBreakFinish,
            "ON_OTHER_BUFF_START" if crate::fan_only::event_hosted("ON_OTHER_BUFF_START") => Ev::OtherBuffStart,
            "ON_OTHER_RESISTABLE_BUFF_START" if crate::fan_only::event_hosted("ON_OTHER_RESISTABLE_BUFF_START") => Ev::OtherResistableBuffStart,
            other => return Err(format!("template {key}: event {other}")),
        };
        // A6 g6b: Buff.OnApplyingModifier (, token )
        // runs event 6 and copies the snapshot Modifier back, and
        // Entity._OnApplyingModifier  passes that Modifier on to
        // OnTakeDamage; ApplyModifier rereads its cancellation. The mutable
        // ordinary damage lane (systems/damage.rs) exists only for damage
        // packets, so CancelModifier compiles here only under a leading
        // IsDamage (the IF_SUCCEED successor is checked below).
        let applying_damage_lane = e == Ev::ApplyingModifier && list.first().is_some_and(|a| class_of(a) == "IsDamage");
        let cx = Cx { character_skill_callback: matches!(e, Ev::SkillStart | Ev::SkillFinish) || (current_cx().character_skill_callback && !ev.starts_with("ON_ABILITY_")), applied: e == Ev::AppliedModifier, main_target: matches!(e,Ev::TargetKilled|Ev::OwnerKilledByMainTarget|Ev::OutputModifier), active_modifier: applying_damage_lane || matches!(e, Ev::OutputModifier | Ev::BeforeApplyingModifier | Ev::OutputDamage | Ev::TakeDamage | Ev::EvadeDamage | Ev::ApplyingSkippedModifier), modifier: matches!(e, Ev::OutputModifier | Ev::ApplyingModifier | Ev::TakeEpDamage | Ev::ApplyingSkippedModifier | Ev::AfterOutputDamage | Ev::BeforeApplyingModifier | Ev::AppliedModifier | Ev::BeforeTrySetHpZero | Ev::TakeDamage | Ev::OutputDamage | Ev::EvadeDamage), calc: e == Ev::CalculateDamage, hpzero: e == Ev::BeforeTrySetHpZero, ..Cx::BUFF };
        let mut ops = Vec::new();
        for a in list {
            ops.push(with_cx(cx, || compile_op(a, bb, bb_str)).map_err(|m| format!("template {key}: {m}"))?);
        }
        //  L50-88 also dispatches SP/EP, whose generic callback
        // Host is not installed. Admit only lists that short-circuit without
        // effects on those types. The immediate successor must require true:
        // [IsHeal, IfNot,...] would otherwise escape the HP guard.
        // CancelModifier is admitted for this event only under a leading
        // IsDamage (A6 g6b, `applying_damage_lane` above).
        if e == Ev::ApplyingModifier && !applying_hp_guarded(&ops) {
            return Err(format!("template {key}: ON_APPLYING_MODIFIER requires an HP guard; generic SP/EP modifier Host not installed (06010471)"));
        }
        // A6 group 6: the skipped-modifier dispatch is installed only on the
        // damage packet path (systems/damage.rs). A list that is not gated by
        // a leading IsDamage (IF_SUCCEED successor) would also run for skipped
        // heal / SP / EP modifiers, which are not dispatched -> refuse.
        if e == Ev::ApplyingSkippedModifier && !(matches!(ops.first(), Some(Op::IsDamage)) && ops.get(1).is_none_or(|op| op.exec_condition() == 1)) {
            return Err(format!("template {key}: ON_APPLYING_SKIPPED_MODIFIER requires a leading IsDamage; skipped heal/SP/EP modifier Host not installed (0x06010855)"));
        }
        let ops=crate::enemy_passive_templates::gate_hp_actions(ops);
        g.events.push((e, ops));
    }
    crate::enemy_route_movement_lifecycle_hosts::decorate_graph(&mut g);
    Ok(g)
}

/// A represented HP predicate followed by ordinary IF_SUCCEED flow makes
/// omission of this list on non-HP modifiers unobservable. This is a strict
/// staged contract, not a claim that generic modifier events are complete.
fn applying_hp_guarded(ops: &[Op]) -> bool {
    // [STUB DamageScale] A damage-type mask is itself a hard damage-only
    // gate. Its ordinary runtime branch rejects non-HP modifiers first.
    (matches!(ops.first(), Some(Op::PacketDamageScale {mask:Some(_),..} | Op::PacketDamageScaleStack {mask:Some(_),..})) || matches!(ops.first(), Some(Op::IsDamage | Op::IsHeal)))
        && ops.get(1).is_none_or(|op| op.exec_condition() == 1)
}

/// C21 tests: compile `f` inside a run-time blackboard family of `keys`.
#[cfg(all(test, feature = "repo-tests"))]
pub(crate) fn with_rt_keys<T>(keys: &[&str], f: impl FnOnce() -> T) -> T {
    RT.with(|r| *r.borrow_mut() = Some(RtFamily { keys: keys.iter().map(|k| k.to_string()).collect(), writes:keys.iter().map(|k|k.to_string()).collect(), ..Default::default() }));
    let out = f();
    RT.with(|r| *r.borrow_mut() = None);
    out
}

#[cfg(all(test, feature = "repo-tests"))]
mod p001_tests {
    use super::*;
    #[test]
    fn direction_compiler_keeps_judges_and_rejects_unknown_values() {
        let mut raw=serde_json::json!({"$type":"Torappu.Battle.Action.Nodes+CheckDirection, Assembly-CSharp","_source":"BUFF_SOURCE","_target":"BUFF_OWNER","_judgeType":"EQUAL"});
        for (name,index) in [("EQUAL",0),("OPPOSITE",1),("VERTICAL",2),("FACE_TARGET",3)] {
            raw["_judgeType"]=serde_json::json!(name);
            assert!(matches!(compile_static_op(&raw,&|_|None,&|_|None).unwrap(),Op::CheckDirection{judge,..} if judge==index));
        }
        raw["_judgeType"]=serde_json::json!("UNKNOWN");
        assert!(compile_static_op(&raw,&|_|None,&|_|None).is_err());
    }
}
