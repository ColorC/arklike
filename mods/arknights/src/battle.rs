//! The battle: content + world + explicit phase table + event bus.
//!
//! Phase table (backend `PhaseOrder`): the call order of
//! `Battle.BattleController.OnTick` (rule-spec token,
//! `rule spec`):
//!
//! | OnTick call | ak_game phase |
//! |-----------------------------------------------|----------------------|
//! | frame count ++, fixedPlayTime += dt | `FrameAdvance` |
//! | BattleCostManager.UpdateCost (per side) | `Cost` |
//! | _UpdateGameInfo, Deck.OnFixedUpdate | `Deck` (no-op in C1) |
//! | ObjectManager.OnFixedUpdate (units) | `Units` |
//! | Map.OnFixedUpdate | `Map` (no-op in C1) |
//! | _UpdatePlayerOrReplayInput | `PlayerInput` |
//! | coroutine simulate tick (Scheduler waves) | `Scheduler` |
//! | ObjectManager.OnLateFixedUpdate | `LateUpdate` |

use crate::backend::Mech;
use crate::buff::{BuffStore, SpecId, TickOutcome};
use crate::snapshot::SkillOrder;
use crate::systems::talent::TalentSpecs;
use crate::data::{GameData, Level, OperatorTemplate};
use crate::event::{Event, Kind, Payload, Side, Sink, UnitRef};
use crate::fp::Fp;
use crate::rng::LegacyRandom;
use crate::route::{self, RoutePlan};
use crate::snapshot::{DeployOrder, Snapshot};
use crate::systems::scheduler::Scheduler;
use crate::world::{Uid, World};
use std::collections::{BTreeSet, VecDeque};

pub const TICKS_PER_SECOND: i64 = 30;
/// GlobalConsts.FIXED_DELTA_TIME_FP (PC.cctor 6942580 L85-90), copied by
/// BattleController.ResetAll 65e070 L101-102 and passed to every OnTick.
/// The client's Unity fixed delta is float32 0.0333333, not exact 1/30.
pub const FIXED_DELTA_TIME: Fp = crate::slots::FIXED_DELTA_TIME;
pub use td_core::event::{EventLevel, Outcome};
pub use td_core::slots::{Phase, DEFAULT_PHASES as PHASES};

/// Headless UIUnitHUD SP floating-text request, consumed after modifier application.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpUiRequest {
    pub target: Uid,
    pub amount: i64,
}

pub struct Battle<S: Sink> {
    pub(crate) session_input: crate::session::Input,
    /// Settlement statistics (`battle_stats.rs`); never read by rules.
    pub(crate) battle_stats: crate::battle_stats::BattleStats,
    pub(crate) extra_skills: crate::extra_skill::ExtraSkills,
    pub(crate) devices: crate::device_work::Devices,
    /// C3 per-unit `side_any` flag; empty unless a flag spec exists.
    pub(crate) side_any_flags: Vec<bool>,
    pub(crate) unit_rules: crate::unit_rules::UnitRules,
    pub(crate) finish_rules: crate::finish_rules::FinishRules,
    pub(crate) operator_buffs: crate::operator_buffs::OperatorBuffRt,
    pub game_tag:String,
    pub(crate) relic_remaining: crate::systems::relic_global_remaining_hosts::Runtime,
    pub(crate) relic_rest: crate::systems::relic_remaining::Runtime,
    pub(crate) relic_dynamic: crate::systems::relic_dynamic_abilities::Runtime,
    pub(crate) relic_spatial: crate::systems::relic_global_remaining_spatial::Runtime,
    pub(crate) relic_lifecycle: crate::systems::relic_buff_lifecycle::Runtime,
    pub(crate) relic_buff_event_runtime: crate::systems::relic_buff_events::Runtime,
    pub(crate) relic_card_event_runtime: crate::systems::relic_buff_events_cards::Runtime,
    pub(crate) trait_combat_runtime: crate::systems::trait_combat::Runtime,
    pub sp_ui_requests: Vec<SpUiRequest>,
    pub(crate) finishing_units: std::collections::BTreeSet<Uid>,
    pub(crate) replacement_remaining_runtime: crate::systems::replacement_remaining::Runtime,
    pub(crate) next_attack_extra_pending: std::collections::BTreeMap<Uid,(Uid,bool)>,
    /// T07a: buffs an `ActiveBuffAbility` cast put on its owner, with the
    /// ability's end time (`ActiveBuffAbility.StopAffect ` removes
    /// exactly that tracked list). One entry per active cast.
    pub(crate) active_buff_casts: Vec<(Uid, Fp, Vec<crate::buff::BuffUid>)>,
    pub(crate) active_buff_spell_states: std::collections::BTreeMap<(Uid, usize), crate::active_buff::State>,
    pub(crate) active_buff_spelling: std::collections::BTreeSet<(Uid, usize)>,
    pub(crate) active_buff_waits: std::collections::BTreeMap<(Uid, usize), crate::active_buff_wait::Pending>,
    pub(crate) active_buff_starts: std::collections::BTreeMap<(Uid, usize), crate::ability_start::State>,
    /// Shared native Context arena; Controller field/scope starts unknown.
    pub(crate) ability_context: crate::ability_context::Store,
    pub(crate) buff_bindings: crate::buff_binding::Store,
    pub(crate) buff_reset_inputs: crate::buff_reset_header::Inputs,
    pub(crate) buff_blackboards: crate::buff_reset_blackboard::Arena,
    pub(crate) buff_timing: crate::buff_reset_timing::Arena,
    pub(crate) buff_reset_tail: crate::buff_reset_tail::Arena,
    pub(crate) buff_modifier: crate::buff_modifier::Arena,
    pub(crate) buff_container_arena: crate::buff_container::Arena,
    pub(crate) collection_ctor_arena: crate::collection_ctor::Arena,
    pub(crate) controller_globals: crate::controller_globals::Store,
    pub(crate) controller_life: crate::controller_life::Runtime,
    pub(crate) active_buff_text_runtime: crate::systems::prefab_active_extra::Runtime,
    pub(crate) active_lp_support_runtime: crate::systems::prefab_active_lp_support::Runtime,
    pub(crate) active_lp_attack_runtime: crate::systems::prefab_active_lp_attack::Runtime,
    pub(crate) active_wz_runtime: crate::systems::prefab_active_wz::Runtime,
    pub(crate) active_lp_special_runtime: crate::systems::prefab_active_lp_special::Runtime,
    pub(crate) tv_core_runtime: crate::systems::prefab_active_tv_core::Runtime,
    pub(crate) active_tv_attack_runtime: crate::systems::prefab_active_tv_attack::Runtime,
    pub(crate) other_lz_runtime: crate::systems::prefab_other_lz::Runtime,
    pub(crate) other_ak_modes_runtime: crate::systems::prefab_other_ak_modes::Runtime,
    pub(crate) other_ak_social_runtime: crate::systems::prefab_other_ak_social::Runtime,
    pub(crate) other_ak_tokens_runtime: crate::systems::prefab_other_ak_tokens::Runtime,
    pub(crate) other_ak_moves_runtime: crate::systems::prefab_other_ak_moves::Runtime,
    pub(crate) other_lz_tokens_runtime: crate::systems::prefab_other_lz_tokens::Runtime,
    pub(crate) other_lz_attacks_runtime: crate::systems::prefab_other_lz_attacks::Runtime,
    pub(crate) other_ak_attack_runtime: crate::systems::prefab_other_ak_attack::Runtime,
    pub(crate) other_ak_support_runtime: crate::systems::prefab_other_ak_support::Runtime,
    pub(crate) mode_remaining_runtime: crate::systems::skill_other_modes::Runtime,
    pub(crate) dependency_runtime: crate::systems::skill_other_dependencies::Runtime,
    pub(crate) remaining_runtime: crate::systems::skill_other_remaining::Runtime,
    pub(crate) other_ak_runtime: crate::systems::prefab_other_ak::Runtime,
    pub(crate) around_target_runtime: crate::systems::prefab_around_target::Runtime,
    pub(crate) target_text_runtime: crate::systems::prefab_target_cast::Runtime,
    pub(crate) enemy_special_ranged_runtime: crate::systems::enemy_special_ranged_hosts::Runtime,
    pub(crate) ranged_extra_runtime: crate::systems::prefab_ranged_extra::Runtime,
    pub(crate) target_element_runtime: crate::systems::prefab_target_cast_element::Runtime,
    pub(crate) target_tokens_runtime: crate::systems::prefab_target_cast_tokens::Runtime,
    pub(crate) tv_support_runtime: crate::systems::prefab_active_tv_support::Runtime,
    pub(crate) tv_tokens_runtime: crate::systems::prefab_active_tv_tokens::Runtime,
    pub(crate) active_lp_core_runtime: crate::systems::prefab_active_lp_core::Runtime,
    pub(crate) active_clause_runtime: crate::systems::prefab_active_clauses::Runtime,
    pub(crate) active_attack_runtime: crate::systems::prefab_active_attack::Runtime,
    pub(crate) active_support_runtime: crate::systems::prefab_active_support::Runtime,
    pub(crate) active_talent_runtime: crate::systems::prefab_active_talent::Runtime,
    pub(crate) active_terrain_runtime: crate::systems::prefab_active_terrain::Runtime,
    pub(crate) active_hunter_runtime: crate::systems::prefab_active_hunter::Runtime,
    pub(crate) active_brand_runtime: crate::systems::prefab_active_brand::Runtime,
    pub(crate) active_recovery_runtime: crate::systems::prefab_active_recovery::Runtime,
    pub(crate) active_cooperation_runtime: crate::systems::prefab_active_cooperation::Runtime,
    pub(crate) active_duration_runtime: crate::systems::prefab_active_duration::Runtime,
    pub(crate) active_field_runtime: crate::systems::prefab_active_field::Runtime,
    pub(crate) support_runtime: crate::systems::trait_support::Runtime,
    pub(crate) healing_runtime: crate::systems::healing_skill::Runtime,
    pub(crate) ammo_runtime: crate::systems::ammo::Runtime,
    pub(crate) ammo_token_runtime: crate::systems::ammo_tokens::Runtime,
    pub(crate) instant_remaining_runtime: crate::systems::instant_damage_remaining::Runtime,
    pub(crate) instant_damage_runtime: crate::systems::instant_damage_extra::Runtime,
    pub(crate) instant_special_runtime: crate::systems::instant_damage_special::Runtime,
    pub(crate) multi_target_full_charges: std::collections::BTreeMap<Uid, u32>,
    pub(crate) multi_target_talent_marks: std::collections::BTreeMap<(Uid, Uid), (crate::fp::Fp, crate::fp::Fp)>,
    pub(crate) multi_target_pedro_marks: std::collections::BTreeMap<Uid, (Uid, crate::fp::Fp)>,
    pub(crate) area_runtime: crate::systems::area_lifetime::Runtime,
    pub(crate) area_mode_currents: std::collections::BTreeMap<Uid, Vec<crate::systems::area_mode::Current>>,
    pub(crate) trait_summon_runtime: crate::systems::trait_summon::Runtime,
    pub(crate) cammou_funnel_rt: crate::systems::cammou_funnel::Runtime,
    pub(crate) area_funnel_runtime: crate::systems::area_funnel::Runtime,
    pub(crate) crowd_runtime: crate::systems::crowd_control::Runtime,
    pub(crate) crowd_charged: std::collections::BTreeSet<Uid>,
    pub(crate) displacement_runtime: crate::systems::crowd_displacement::Runtime,
    pub(crate) summons_runtime: crate::systems::crowd_summons::Runtime,
    pub(crate) special_cc_runtime: crate::systems::crowd_special::Runtime,
    pub(crate) passive_runtime: crate::systems::passive::Runtime,
    pub(crate) passive_token_runtime: crate::systems::talent_passive_tokens::Runtime,
    pub(crate) equipment_trait_runtime: crate::systems::equipment_runtime::Runtime,
    pub(crate) equipment_talent_hosts_runtime:crate::systems::equipment_talent_hosts::Runtime,
    pub(crate) equipment_token_host_runtime:crate::systems::equipment_token_hosts::Runtime,
    pub(crate) equipment_attack_host_runtime:crate::systems::equipment_attack_hosts::Runtime,
    pub(crate) equipment_mode_runtime:crate::systems::equipment_mode_hosts::Runtime,
    pub(crate) equipment_trait_host_runtime:crate::systems::equipment_trait_hosts::Runtime,
    pub(crate) equipment_family_host_runtime:crate::systems::equipment_family_hosts::Runtime,
    pub(crate) equipment_charge_runtime:crate::systems::equipment_charge_hosts::Runtime,
    pub small_a_runtime: crate::systems::talent_small_a::Runtime,
    pub misc_resources:crate::talent_misc::Resources,
    pub(crate) small_c_runtime:crate::systems::talent_small_c::Runtime,
    pub(crate) small_b_runtime: crate::systems::talent_small_b::Runtime,
    pub(crate) misc_talent_runtime: crate::systems::talent_misc::Runtime,
    pub(crate) global_talent_runtime: crate::systems::talent_global_aura::Runtime,
    pub(crate) passive_talent_runtime: crate::systems::talent_passive_buff::Runtime,
    pub(crate) aura_talent_runtime: crate::systems::talent_aura::Runtime,
    pub(crate) talent_probability_cost_runtime: crate::systems::talent_probability_cost::Runtime,
    pub(crate) active_buff_options: std::collections::BTreeMap<(Uid, usize), crate::ability_options::State>,
    /// T10a: an enemy skill cast waiting its `_preDelay`
    /// (`AbilityStandard._DoCast`, EnemySkill.CastToTarget ):
    /// (owner, skill index, cast time, trigger target).
    pub(crate) pending_enemy_casts: Vec<(Uid, u8, Fp, Option<Uid>)>,
    pub frame: u32,
    /// Entity.OnTick stage order (StateMachine.Tick, then
    /// BuffContainer.Tick and recovery, then the ability loop; Enemy.OnTick
    ///  moves after it). On by default (P3: a sluggish Buff
    /// expiring at 548 still slows that frame's move, c5 20261117-114931);
    /// false keeps the legacy Buff-first order for the boundary tests.
    pub(crate) entity_tick_hooks_ready: bool,
    entity_after_fsm_frame: Vec<Option<u32>>,
    /// P3 D23: the frame an enemy's DirectionCursor.OnTick reach test ran.
    pub(crate) enemy_cursor_frame: Vec<Option<u32>>,
    pub(crate) op_cooldown_frame: Vec<Option<u32>>,
    /// P3 D11: the frame an operator's normal attack cast started; the
    /// ability loop skips the casting ability that frame (its cooldown is
    /// not counted down), whoever reaches `op_cooldown_tick` later on.
    pub(crate) op_attack_start_frame: Vec<Option<u32>>,
    /// One native HP-checker dispatch per owner per frame: the checker is an
    /// ability OnTick of the cached ability loop (Entity.OnTick ->
    /// `_UpdateCachedAbilities` ), not a stage of its own.
    native_hp_frame: Vec<Option<u32>>,
    pub play_time: Fp,
    pub dt: Fp,
    pub level: Level,
    /// T10b: the snapshot's `roguelikeInput.meta.topicId`, the key of
    /// `RoguelikeGameMode`'s shared state. Empty when the battle is not a
    /// RoguelikeGameMode (`get_gameModeType` != 1); nodes that read the
    /// mode's own tables use it (Nodes.IsMimicEnemy).
    pub topic_id: String,
    pub enemy_environment_tiles: crate::enemy_environment_tile_condition_hosts::State,
    pub enemy_bounce_physics: crate::enemy_bounce_physics_hosts::State,
    pub environments: crate::env_systems::EnvironmentState,
    pub ops: Vec<OperatorTemplate>,
    /// C14: `ops[..n_squad]` is the squad; the templates after it are the
    /// executed predefined tokens (`predefined.rs`).
    pub n_squad: usize,
    pub predefined_spawns: Vec<crate::predefined::Spawn>,
    /// Native BattleLogger extra values, keyed by (Entity.id, node key).
    pub extra_battle_info: std::collections::BTreeMap<(String, String), i64>,
    pub plans: Vec<Option<RoutePlan>>,
    /// Class names: enemy templates first, then operator templates.
    pub classes: Vec<String>,
    pub world: World,
    pub sink: S,
    pub rng: LegacyRandom,
    pub map_rng: Option<LegacyRandom>,
    pub map_rng_rolls: u64,
    /// Actual ordered tile listeners and explicit conveyor Host fields.
    pub(crate) controller: crate::controller_tick::ControllerState,
    /// Host refusal generation: a missing node dependency must not become false.
    pub(crate) node_refusal_epoch: u64,
    /// Controller event26: actual Rust registered subscribers.
    pub(crate) character_attack_observers: Vec<Option<crate::character_attack_flow::AttackObserver<S>>>,
    pub(crate) node_tile: Option<crate::data::Cell>,
    pub sched: Scheduler,
    pub(crate) opera: crate::opera_gameplay::State,
    pub branch_runtime: crate::branch_runtime::BranchRuntime,
    // deploy / cost
    pub cost: i64,
    /// BattleOptions.MAX_COST_CEIL, isolated per simulated battle.
    pub max_cost_ceil: i64,
    pub cost_timer: Fp,
    pub deploy_queue: VecDeque<DeployOrder>,
    pub deployed: i64,
    pub deploy_seq: u32,
    /// K3 (`16`): one deck card per squad member.
    pub cards: Vec<crate::systems::deploy::Card>,
    pub op_at_cell: Vec<Option<Uid>>,
    pub block_counter: u32,
    // live sets (ascending uid)
    pub live_enemies: Vec<Uid>,
    pub live_ops: Vec<Uid>,
    /// C7 RebornTalent: enemies in RebornState (out of `live_enemies`).
    pub reborning_units: Vec<Uid>,
    /// K3 (`32`): enemies in BornState and their remaining
    /// time (`BornState` +0x18).
    pub enemy_born: Vec<(Uid, Fp)>,
    // bookkeeping
    pub life: i64,
    pub killed: u32,
    pub escaped: u32,
    /// C13: enemies that fell into a HoleTile.
    pub fell: u32,
    pub spawned: u32,
    pub refused: BTreeSet<(Mech, String)>,
    /// Refusals raised by `&self` queries (A6 g4 #3 `passes`), recorded
    /// through `refuse` at the end of the tick.
    pub(crate) deferred_refusals: std::cell::RefCell<Vec<(Mech, String)>>,
    pub strict: bool,
    pub strict_error: Option<String>,
    pub outcome: Option<Outcome>,
    pub max_ticks: u32,
    pub enemy_refusals_done: Vec<bool>,
    pub plan_refusals_done: Vec<bool>,
    // C2: buffs, skills, talents, randomness
    pub buffs: BuffStore,
    pub tick_scratch: Vec<TickOutcome>,
    /// Skill buff spec per operator template.
    pub skill_specs: Vec<Option<SpecId>>,
    /// C12-O: the skill prefab's ActiveBuffAbility buff specs per operator
    /// template (opskill.rs).
    pub skill_buff_specs: Vec<Vec<SpecId>>,
    /// C12-O: the skill prefab's BuffAfterAffecting buff specs.
    pub skill_after_specs: Vec<Vec<SpecId>>,
    /// R4: CastSkillWithSuspendable `_buffsWhenDiscard` specs (UseSkill
    ///  adds them to the owner on a discard).
    pub skill_discard_specs: Vec<Vec<SpecId>>,
    /// R4: the frame each operator's current skill buff was added
    /// (skill_spell); a discard order must come due after it.
    pub(crate) basic_skill_registered: std::collections::BTreeSet<Uid>,
    /// RebornState is its own Attributes modifier, independent of Buffs.
    pub(crate) reborn_state_modifiers: std::collections::BTreeSet<Uid>,
    pub(crate) basic_skill_buffs: std::collections::BTreeMap<Uid, Vec<u32>>,
    pub(crate) basic_skill_chants: std::collections::BTreeMap<Uid, &'static str>,
    pub(crate) basic_skill_casts: std::collections::BTreeMap<Uid, crate::systems::skill_clock::Pending>,
    /// P3 D15: a clip-less instant skill cast held to its end frame (coroutine id, end frame).
    pub(crate) skill_cast_holds: std::collections::BTreeMap<Uid, (u64, u32)>,
    pub(crate) operator_attack_casts: std::collections::BTreeMap<Uid, crate::systems::operator_attack_cast::Pending>,
    pub(crate) operator_attack_cast_specs: Vec<crate::systems::operator_attack_cast::BuffSpecs>,
    pub skill_active_since: std::collections::BTreeMap<Uid, u32>,
    pub(crate) skill_trigger_counts: std::collections::BTreeMap<(usize, Option<Uid>), u32>,
    pub(crate) ability_group_runtime: crate::systems::prefab_ability_group::Runtime,
    pub(crate) group_skill_casts: std::collections::BTreeMap<Uid, crate::systems::group_skill::State>,
    pub(crate) first_entry_seen: std::collections::BTreeSet<(Uid,usize,Uid)>,
    /// T11b: `BuffToOwnerDuringAbility` buff specs of a predefined token's
    /// wrapped skill: [template][behaviour][spec].
    pub skill_during_specs: Vec<Vec<Vec<SpecId>>>,
    /// T11b: the buff instances each running `BuffToOwnerDuringAbility`
    /// behaviour added (its `m_buffUid` list, `_ClearBuffs`):
    /// [owner uid] -> (behaviour index, buff uid).
    pub(crate) enemy_casting_extras:crate::enemy_casting_extra::State,
    pub(crate) enemy_toggle_state:crate::enemy_toggle_checkers::State,
    pub enemy_casting_held: crate::enemy_casting_buff::Held,
    pub(crate) enemy_slot_clock_runtime: crate::systems::enemy_slot_clock::Runtime,
    pub(crate) enemy_hold_bodies: crate::enemy_hold_body_hosts::State,
    /// [STUB FilterAbilityFamily] Identity of the current cast packet emitter.
    pub(crate) owner_action_family:Option<(crate::world::Uid,u32)>,
    /// UnitMode.OnInit SetData familyGroup for each actual serialized Ability path.
    /// A single Ability can be referenced by both combat and attack slots; the
    /// later attack write therefore overwrites the same map entry, as native does.
    pub(crate) native_ability_families:std::collections::BTreeMap<(crate::world::Uid,String),u32>,
    pub(crate) attack_payloads: crate::enemy_attack_payload_hosts::State,
    pub(crate) enemy_casting_cards: crate::enemy_casting_card::State,
    pub(crate) enemy_casting_cleanup: crate::enemy_casting_cleanup::State,
    pub(crate) enemy_casting_ropes: crate::enemy_casting_rope::State,
    pub(crate) enemy_casting_steals: crate::enemy_casting_steal::State,
    pub(crate) enemy_casting_sui: crate::enemy_casting_sui::State,
    pub(crate) game_mode: crate::roguelike_game_mode::State,
    pub(crate) predefined_tile_receipts: std::collections::BTreeMap<Uid,crate::predefined::TileReceipt>,
    pub(crate) enemy_global_aura: crate::systems::enemy_global_aura_runtime::Runtime,
    pub(crate) predefined_ranged_extra: crate::systems::predefined_ranged_extra::Runtime,
    pub(crate) enemy_route_movement: crate::enemy_route_movement_lifecycle_hosts::State,
    pub(crate) enemy_casting_traces: crate::enemy_casting_trace::State,
    pub(crate) enemy_casting_complex: crate::enemy_casting_complex::State,
    pub(crate) enemy_template_summons: crate::enemy_template_summon_action_hosts::State,
    pub(crate) enemy_casting_lines: crate::enemy_casting_line::State,
    pub(crate) enemy_casting_moves: crate::enemy_casting_move::State,
    pub(crate) enemy_passive_templates: crate::enemy_passive_templates::State,
    pub(crate) enemy_damage_events: crate::enemy_damage_event_hosts::State,
    pub(crate) enemy_passive_events: crate::enemy_passive_event_hosts::State,
    pub(crate) enemy_casting_bridge: crate::enemy_casting_bridge::State,
    pub(crate) enemy_energy: crate::enemy_energy_buff_hosts::State,
    pub(crate) enemy_casting_tiles: crate::enemy_casting_tile::State,
    pub(crate) enemy_casting_seals: crate::enemy_casting_seal::State,
    pub(crate) enemy_casting_transports: crate::enemy_casting_transport::State,

    pub during_held: std::collections::BTreeMap<Uid, Vec<(usize, u32)>>,
    /// BuffToOwnerDuringAbility.m_buffAdded (+0x40), independent of whether
    /// AddBuffsToIdList obtained any UIDs ( L40-60).
    pub during_added: std::collections::BTreeSet<(Uid, usize)>,
    pub skill_orders: Vec<SkillOrder>,
    /// K1 retreat orders (refused when reached: no retreat yet).
    pub retreat_orders: VecDeque<crate::snapshot::RetreatOrder>,
    pub talent_specs: Vec<TalentSpecs>,
    /// C5 component buff specs: [enemy template][ability] (`systems/components.rs`).
    pub comp_specs: Vec<Vec<crate::systems::components::CSpecs>>,
    pub buff_table_stun: serde_json::Value,
    pub stun_specs: Vec<(Fp, SpecId)>,
    /// Runtime random draws consumed (backend `RngConsumption`).
    pub rng_rolls: u64,
    /// Review round 1 (F1): per operator group attack slot ("<mode>/<slot>")
    /// the AbilityRandomGroup pick state -- (last picked child, the
    /// sequential index +0x170).
    pub attack_group_pick: std::collections::HashMap<(crate::world::Uid, String), (Option<usize>, i32)>,
    // C3: relic / outer / extra rows and talents
    /// Buff specs added on deploy, per operator template.
    pub relic_op_specs: Vec<Vec<SpecId>>,
    /// [STUB GlobalBuff.TryAddBuff] Birth-time allegiance filter, separate
    /// from the Character/Enemy template selector.
    pub(crate) relic_global_sides: std::collections::BTreeMap<SpecId, crate::event::Side>,
    /// Buff specs added on spawn, per enemy template.
    pub relic_enemy_specs: Vec<Vec<SpecId>>,
    /// Bound buff-template programs (`Effect::Template` index).
    pub programs: Vec<crate::template::Program>,
    pub has_programs: bool,
    pub level_global_specs: Vec<crate::level_globals::LevelGlobalSpec>,
    pub global_unit_status: crate::global_unit_status::State,
    // C4
    /// Element burst debuff specs (erosion, burning).
    pub element_specs: [SpecId; 2],
    pub(crate) enemy_element_specs: [SpecId; 2],
    /// Summoned units waiting for their random delay.
    pub pending_summons: Vec<crate::systems::scheduler::PendingSummon>,
    /// Conditional talent specs per operator template (parallel to cond_parts).
    pub cond_specs: Vec<Vec<Option<SpecId>>>,
    /// Last emitted velocity per uid (`move` events; sink-enabled only).
    pub move_vel: Vec<(f64, f64)>,
    /// C6: `Map.GetPassableMap(GROUND)` (`row * width + col`).
    pub pass_ground: Vec<bool>,
    /// Map+68 actual WALK/FLY arrays (/).
    pub(crate) native_passability: Option<crate::map_passability::Maps>,

    /// C7 event level (`move` events only; rules never read it).
    pub events: EventLevel,
    /// C8 CreateBuff: child buff (Arc address) -> registered spec, and
    /// parent buff -> derived children finishing with it.
    pub node_child_specs: std::collections::HashMap<usize, crate::buff::SpecId>,
    /// C26 (`2`): the `CBuff::peek` values per registered
    /// spec (AssignBuffBlackboardFromOthers reads another buff's value).
    pub spec_peek: std::collections::HashMap<crate::buff::SpecId, Vec<(String, Option<f32>)>>,
    pub derived_buffs: std::collections::BTreeMap<crate::buff::BuffUid, Vec<crate::buff::BuffUid>>,
    /// C21 (`1`): run-time blackboards of the buff instances
    /// whose graph has family slots (`nodes::Graph::rt`).
    pub rt_bb: std::collections::HashMap<crate::buff::BuffUid, Box<[Option<f32>]>>,
    /// Evidence tracker (`evidence.rs`); None unless `BattleOpts.evidence`.
    pub(crate) evidence: Option<Box<crate::evidence::Tracker>>,
    pub(crate) rt_strings: std::collections::HashMap<crate::buff::BuffUid, std::collections::BTreeMap<String,String>>,
    pub(crate) rt_numbers: std::collections::HashMap<crate::buff::BuffUid, std::collections::BTreeMap<String,f32>>,
    /// Independent bleed-node creation/reset anchor; not native Buff.existingTime.
    pub(crate) buff_started_at:std::collections::HashMap<crate::buff::BuffUid,Fp>,
    /// C21: the context buff's run-time blackboard a CreateBuff hands to the
    /// next new instance (consumed in `add_buff`).
    pub rt_parent: Option<Box<[Option<f32>]>>,
    /// A6 g9j: the string pairs of that same context blackboard.
    pub(crate) rt_parent_strings: Option<std::collections::BTreeMap<String,String>>,
    /// A6 g9j: talent selector-cast ability state (talent_selector_cast.rs).
    pub(crate) talent_selector_casts: crate::systems::talent_selector_cast::Runtime,
    /// C21 (`4`): the TrySetHpZero modifier while
    /// ON_BEFORE_TRY_SET_HP_ZERO runs (`systems::nodes::HpZero`).
    pub hpz: Option<crate::systems::nodes::HpZero>,
    /// C21: the consumer buff while ON_POST_TRY_SET_HP_ZERO runs.
    pub hpz_consumer: Option<crate::buff::BuffUid>,
    /// C8 ON_BUFF_TRIGGER timers: buff instance -> time to the next fire.
    pub buff_triggers: std::collections::BTreeMap<crate::buff::BuffUid, Fp>,
    /// C10: remaining trigger count of instances with a finite count.
    pub buff_trigger_counts: std::collections::BTreeMap<crate::buff::BuffUid, u32>,
    /// C8 enemy-skill buff specs: [enemy template][skill][buff].
    pub enemy_skill_specs: Vec<Vec<Vec<SpecId>>>,
    /// T11b: `BuffAfterAffecting._buffs` of an enemy skill's cast ability:
    /// [template][skill][spec] (`enemy_skill.rs` CooldownCast `after`).
    pub enemy_skill_after_specs: Vec<Vec<Vec<SpecId>>>,
    /// T11b: `AbilityRandomGroup` children's `_activeBuffs`:
    /// [template][skill][child][spec].
    pub enemy_skill_child_specs: Vec<Vec<Vec<Vec<SpecId>>>>,
    /// C8: range_table grids the node graphs read (`nodes::Area::Range`).
    pub range_grids: std::collections::BTreeMap<String, Vec<(i32, i32)>>,
    pub(crate) delay_update_tile_for_enemy: bool,
    pub(crate) enemy_locate_tiles: std::collections::BTreeMap<Uid, Result<Vec<crate::data::Cell>, String>>,
    /// [STUB ReplacementSkill] Extra range damage armed for a running attack.
    pub next_attack_range_pending: std::collections::BTreeSet<Uid>,
    /// C9 projectiles in flight (creation order) and the id counter.
    pub projectiles: Vec<crate::systems::projectile::Projectile>,
    /// T09a: straight-line projectiles (RangedAttack no-target cast).
    pub line_projectiles: Vec<crate::systems::projectile::LineProjectile>,
    pub proj_seq: u32,
    /// C9: `nodes::ev_bit` of every event some registered graph runs (the
    /// damage / death / block hooks skip the buff scan when unset).
    pub graph_ev_mask: u64,
    pub(crate) buff_late_enable: std::collections::BTreeSet<crate::buff::BuffUid>,
    /// C11: the AttackInfo atkScale of the ON_CALCULATE_DAMAGE run in
    /// progress (`systems/nodes.rs` calc_damage_atk).
    pub calc_scale: crate::fp::Fp,
    /// The ON_BEING_CALCULATE_DAMAGE run in progress: packet damage type and
    /// AttackInfo.atkAddition (`systems/fan_only.rs`).
    pub(crate) fan_atk_addition: Option<(crate::data::DamageType, crate::fp::Fp)>,
    /// A DamageSplit packet is being applied (`systems/fan_only.rs`).
    pub(crate) fan_in_split: bool,
    /// The element of the EP packet whose ON_TAKE_EP_DAMAGE runs
    /// (`systems/fan_only.rs` fan_take_ep_damage; EpDamageScale's filter).
    pub(crate) fan_ep_element: Option<u8>,
    /// A fan row with a native template was bound (heal output lane).
    pub(crate) fan_rows_present: bool,
    /// Owner events run only fan-row buffs (heal output lane).
    pub(crate) fan_rows_only: bool,
    /// transient ON_TAKE_DAMAGE Modifier scale, scoped per packet.
    pub packet_scale: crate::fp::Fp,
    /// Damage the BlockDamage nodes took off the packet in flight (ON_TAKE_DAMAGE).
    pub(crate) node_blocked: crate::fp::Fp,
    /// actual mutable Modifier value, scoped/restored per damage event.
    pub packet_value: Option<crate::fp::Fp>,
    /// Current native ordinary damage Modifier; nested packets save/restore it.
    pub(crate) live_modifier: Option<crate::systems::nodes::LiveModifier>,
    /// C9 normal-attack projectile spec per projectile key (None: no speed).
    pub proj_specs: std::collections::HashMap<String, Option<std::sync::Arc<crate::nodes::ProjSpec>>>,
    /// P3 D5/D12: the clip (attack_timing `anim_key`) of each operator's
    /// current attack cast, and of each enemy's state-machine attack cast;
    /// the BoneFollower muzzle is posed by it.
    pub(crate) op_cast_anim: std::collections::HashMap<Uid, &'static str>,
    /// The current cast's clip clock: (clip time at the strike = pre-delay
    /// wait / animScale, the strike frame, clip time per frame = dt /
    /// animScale). A projectile leaves the BoneFollower muzzle posed at the
    /// clip time of its own frame (a MultiRangedAttack's later spells too).
    pub(crate) op_cast_clip_time: std::collections::HashMap<Uid, (f32, u32, f32)>,
    /// BattleController.m_battleTweenMgr (BattleTweenMgr ): the
    /// block tweens in creation order (Enemy._MoveToBlockPosition ).
    pub(crate) block_tweens: Vec<crate::systems::movement::BlockTween>,
    /// Enemy.m_blockTween (the handle id) and Enemy.m_blockPosition.
    pub(crate) block_tween_ref: std::collections::HashMap<Uid, u64>,
    pub(crate) block_position: std::collections::HashMap<Uid, crate::steering::V2>,
    pub(crate) block_tween_next: u64,
    /// P3 D19b: the running normal cast's MeleeModifierSplitter count k.
    pub(crate) op_split_damage: std::collections::HashMap<Uid, i64>,
    /// P3 D19b: the split count of the packet being dealt (taken at entry).
    pub(crate) packet_split: Option<i64>,
    /// P3 D2/D7: next ready frame of each operator attack trigger's
    /// find-target ticker, keyed by (owner, trigger path)
    /// (SelectorTrigger.m_findTargetTicker; see `op_trigger_search_ready`).
    pub(crate) op_search_next: std::collections::HashMap<(Uid, &'static str), u32>,
    /// The same ticker of each enemy mode's `_attackTrigger`, keyed by
    /// (enemy, mode index) (see `sm_try_attack`).
    pub(crate) enemy_search_next: std::collections::HashMap<(Uid, usize), u32>,
    /// Review round 3: projectiles past their reach whose stop hits are
    /// still due (`systems/projectile.rs` PendingStop).
    pub projectile_stops: Vec<crate::systems::projectile::PendingStop>,
    pub(crate) projectile_extra: std::collections::BTreeMap<u32,crate::projectile_stop_buffs::State>,
    /// Review round 3: `battlePlayerData.tokens` after the relic inits
    /// (relic MInsertTokenCard, systems/relics.rs Prep::token_cards).
    pub token_cards: Vec<crate::relic::TokenCard>,
    pub(crate) casting_tokens: crate::systems::enemy_casting_tokens::Runtime,

    pub native_coroutines: Vec<(u64, crate::common_ability::NativeCoroutineTarget)>,
    pub common_casts: Vec<crate::common_ability::Cast>,
    #[cfg(all(test, feature = "repo-tests"))]
    pub common_finish_observer: Option<fn(&mut Battle<S>, Uid, usize, u8) -> Result<(), String>>,
    pub native_next_coroutine: u64,
    /// K3: the random spawn group draws (`random_k3::preprocess` notes).
    pub tile_plans: Vec<Option<crate::tiles::TilePlan>>,
    pub tile_membership: Vec<Option<usize>>,
    pub(crate) tile_root_cells: Vec<Option<usize>>,
    pub tile_buff_ids: std::collections::BTreeMap<(usize, Uid), Vec<u32>>,
    pub(crate) tile_cast_left: Vec<Option<Fp>>,
    pub tile_dynamic_buff_ids: std::collections::BTreeMap<(usize, Uid), Vec<u32>>,
    pub random_picks: Vec<String>,
    /// C12-E per enemy template: its UnitMode attack slots (`enemy_sm.rs`).
    pub sm_modes: Vec<Vec<crate::enemy_sm::ModeSpec>>,
    /// C10-O skill hit crowd control (systems/opcc.rs): buff_table
    /// `sluggish`, its specs per life, operator projectiles' hit buffs.
    pub buff_table_sluggish: serde_json::Value,
    /// P3 D17: literal crowd-control keys that are buff_table rows of the
    /// same buffKey; those buffs carry the native identity (device: Orchid's
    /// slow is `sluggish`, not a simulator-only name).
    pub literal_cc_db_keys: Vec<&'static str>,
    pub sluggish_specs: Vec<(Fp, SpecId)>,
    pub proj_hit_cc: Vec<(u32, Vec<SpecId>)>,
    /// C11-O component abilities of operator templates (owner table
    /// `level.enemies.len + ti`, `systems/components.rs` comp_tpl).
    pub comp_abs: Vec<std::sync::Arc<Vec<crate::component::CAbility>>>,
    /// Optional declarative profiles for original/custom datasets.
    pub(crate) custom_profiles: std::sync::Arc<crate::custom_profiles::CustomProfiles>,
}

/// C7 event level (`m1run --events core|render`). Both levels use one
/// schema and differ only in how many `move` events are emitted; every
/// other event, and every rule result, is the same (test
/// `c7_core_and_render_differ_only_in_move_events`).
///
/// * `Core` (batch default): a `move` only when the enemy starts moving
///   (`start`), stops (`stop`), gets blocked (`blocked`) or passes to the
///   next route node (`waypoint`); `pre.vx/vy` is the last velocity emitted
///   at this level.
/// * `Render` (vfx line): the C4 rule -- a `move` on every velocity change
///   above 0.01 tiles/s (`start` / `stop` / `turn` / `speed`).


/// Construction options; gameplay features use their ordinary implementation.
#[derive(Clone, Copy, Debug, Default)]
pub struct BattleOpts {
    /// None retains the original InternalConfig ctor default true; Some supplies a loaded config override.
    pub delay_update_tile_for_enemy: Option<bool>,
    pub game_tag:Option<&'static str>,
    pub events: EventLevel,
    /// `--evidence`: attach producer evidence to events (`evidence.rs`).
    pub evidence: bool,
}

impl<S: Sink> Battle<S> {
    pub fn new(data: &GameData, snap: &Snapshot, sink: S, strict: bool) -> Result<Self, String> {
        Self::new_with(data, snap, sink, strict, BattleOpts::default())
    }

    pub fn new_with(data: &GameData, snap: &Snapshot, sink: S, strict: bool, opts: BattleOpts) -> Result<Self, String> {
        // C19: every compile of this construction (level, relics, operator

        // C22: likewise (1).

        // C20: likewise (2).

        // C18: likewise (4).

        let level = {let _profile=crate::startup_profile::span("Level::load"); Level::load(data, snap)};

        let mut level = level?;
        let normalized_snapshot=crate::level_token_cards::normalize_snapshot(snap,&level)?;
        let snap=&normalized_snapshot;
        // C13 (`8`): `tile_hole` is a HoleTile -- its moveCost
        // weights the route search and a ground enemy entering it falls --
        // instead of a SpecialTiles refusal.
        {
            let mut any = false;
            for t in level.tiles.iter_mut().filter(|t| t.key == "tile_hole") {
                t.kind = crate::data::TileKind::Hole;
                any = true;
            }
            if any {
                level.load_refusals.retain(|(m, k)| !(*m == Mech::SpecialTiles && k == "tile_hole"));
            }
        }

        // C14 (`1`): `tile_telin` / `tile_telout` are plain
        // `Tile` components in the rule-spec tile prefabs (no subclass, no
        // effect): the teleport is the route's DISAPPEAR / APPEAR_AT_POS
        // checkpoints alone.
        {
            let mut any = false;
            for t in level.tiles.iter_mut().filter(|t| t.key == "tile_telin" || t.key == "tile_telout") {
                t.kind = crate::data::TileKind::Plain;
                any = true;
            }
            if any {
                level.load_refusals.retain(|(m, k)| !(*m == Mech::SpecialTiles && (k == "tile_telin" || k == "tile_telout")));
            }
        }
        let tile_plans = crate::tiles::prepare(&mut level);
        // Tile.Init L106-110 snapshots origin after virtual preprocessing.
        for tile in &mut level.tiles {
            {crate::tile_options::initialize(tile);}
        }
        // K4 (`4`): `LEnemyKeyReplace.PreprocessLevelData`
        //  rewrites `action.key` of every SPAWN (0) / type-5 action
        // equal to the rune's `key` to its `value` (String.Equals), before the
        // scheduler is built (draws are by weight, not key). A value the
        // level does not list keeps the refusal.
        crate::scheduler_enemy_data::replace_enemy_keys(&mut level);
        let copts = route::CompileOpts { teleport: true, hole_route: true, native_route: true, native_flying: true, native_no_grid: true, native_checkpoint: true, native_appear_turns: true, native_final_distance: true, native_tile_cost: true, native_tile_obstacle: true };
        {}
        let mut ops = Vec::new();

        // clause of 2, optalent.rs).

        // C24: likewise (1, data.rs).

        let game_tag=opts.game_tag.unwrap_or("roguelike").to_string();
        let compiled: Result<Vec<_>, String> = {let _profile=crate::startup_profile::span("squad compile"); snap.squad.iter().map(|sc| {data.operator_with_equipment_context(sc,&level.character_runes,level.rune_map_data.as_ref(),Some(&game_tag))}).collect()};

        ops.extend(compiled?);
        crate::level_token_cards::prepare(data,&level,&mut ops)?;
        crate::talent_small_a::apply_deck(&mut ops,&data.character_table);
        crate::talent_misc::apply_deck(&mut ops,&data.character_table);
        crate::talent_small_b::apply_templates(&mut ops);
        {
            let runes = crate::character_runes::RunePlan::compile_in_map(&level.character_runes,level.rune_map_data.as_ref());
            level.load_refusals.retain(|(m,k)| !(*m == Mech::RuneOther && runes.supported_keys.contains(k)));
            for e in &runes.refused { level.load_refusals.push((Mech::RuneOther,e.clone())); }
            for t in &mut ops {
                // source_template already preprocesses converted Token data.
                // Unavailable hand metadata still needs this one ordinary pass.
                if t.level_token_card.as_ref().is_some_and(|p|p.refusal.is_none()) {continue;}
                let result = crate::character_runes::CharacterMeta::from_table(&t.char_id,&data.character_table[&t.char_id])
                    .and_then(|meta| runes.apply_attributes(&meta,t));
                if let Err(e) = result { level.load_refusals.push((Mech::RuneOther,e)); }
            }
        }
        //  -> C L54-124: actual clone/list/typed relic
        // production is required before applying any options callbacks.
        {}
        // Level/squad pre-battle effects precede predefined construction.
        let level_prep={crate::level_runes::prepare(&mut level,&snap.hidden_groups)};
        let mut rng=LegacyRandom::new(snap.roguelike_input.meta.seed);
        crate::level_runes::place_random_tokens(&mut level,&mut rng);
        let mut prep = crate::systems::relics::prepare_with_ceiling(&mut level, &mut ops, &snap.roguelike_input, &level_prep.hidden_groups, level_prep.max_cost_ceil);
        {}
        let n_squad = ops.len();
        prep.token_cards.extend(crate::relic_remaining_assets::prepare(&mut level,snap,&mut rng)?);
        crate::device_work::inject(&mut level, &snap.devices);
        let predef = { crate::predefined::plan(data, &mut level, &mut ops) };
        //  -> also preprocesses predefined Character data.
        // Concrete RelicTargetSelector (default profession mask0x2ff)
        // chooses Token/Trap eligibility, not the template compilation order.
        {
            let (squad,predefined)=ops.split_at_mut(n_squad); crate::systems::relics::prepare_predefined_cards(data, &mut prep, predefined, squad);
        }
        let mut classes: Vec<String> = level.enemies.iter().map(|e| e.key.clone()).collect();
        classes.extend(ops.iter().map(|o| o.char_id.clone()));
        //  L65-112 publishes both Tile.IsPassable planes before
        // constructing routes. Use current prepared Tile value fields; the
        // broader predefined/birth/route lifecycle remains separately audited.
        let native_passability={Some(crate::map_passability::from_level(&level)?)};
        let mut plans = vec![None; level.routes.len()];
        for w in &level.waves {
            for f in &w.fragments {
                for a in &f.actions {
                    if a.ty == 0 && a.enemy.is_some() && plans[a.route].is_none() {
                        let r = level.routes[a.route].as_ref().ok_or_else(|| format!("route {} is null", a.route))?;
                        plans[a.route] = Some(route::compile_with(&level, r, copts)?);
                    }
                }
            }
        }
        // Device release routes (device_work.rs; empty for vanilla input).
        for d in &snap.devices {
            if let Some(r) = d.release.as_ref().filter(|r| plans.get(r.route).is_some_and(Option::is_none)) {
                if let Some(route) = level.routes[r.route].as_ref() {
                    plans[r.route] = Some(route::compile_with(&level, route, copts)?);
                }
            }
        }

        let (sched, random_picks) = {
            // `rogue_1` runs `RoguelikeSchedulerPreprocessor` (no pack pass).
            let packs = snap.roguelike_input.meta.topic_id != "rogue_1";
            // K4 (`8`): the retained boxes, `meta.boxInfo` {type: count}
            let retain = snap.roguelike_input.meta.retained_boxes()?;
            // C18 (`1`): the retain counters, meta.chestCnt /
            // goldTrapCnt (RoguelikeInput+0x48 / +0x4c).
            let meta = &snap.roguelike_input.meta.rest;
            let cnt = |k: &str| meta.get(k).and_then(|v| v.as_i64()).unwrap_or(0);
            let native = { Some((snap.roguelike_input.meta.topic_id.as_str(), cnt("chestCnt"), cnt("goldTrapCnt"))) };
            // Scheduler.Init copies enabled groups and then removes the
            // native disabled list. Keep the two lists separate through
            // rune preprocessing, then apply the same ordered consumer to
            // the K3 action set before branch construction.
            let mut enabled = prep.hidden_groups.clone();
            enabled.retain(|g| !level_prep.disabled_hidden_groups.iter().any(|d| d == g));
            // DefaultGameMode (modeType 0): DefaultSchedulerPreprocessor, nothing drawn.
            if snap.game_mode_type == Some(0) { (Scheduler::new_unprocessed(&level, &enabled), Vec::new()) }
            else { Scheduler::new_k3(&level, &enabled, &snap.random_group_picks, snap.roguelike_input.meta.seed, packs, true, true, retain.as_deref(), native) }
        };
        let mut branch_hidden = prep.hidden_groups.clone();
        branch_hidden.retain(|g| !level_prep.disabled_hidden_groups.iter().any(|d| d == g));
        let branch_runtime = crate::branch_runtime::BranchRuntime::new(&level.branches,&level.extra_routes,&branch_hidden)?;
        let dt = FIXED_DELTA_TIME;
        let cells = (level.width * level.height) as usize;
        let mut deploy_queue: Vec<DeployOrder> = snap.deploy_script.clone();
        deploy_queue.sort_by_key(|d| d.tick);
        let redeploy = true;
        {}
        {
            for t in &ops[..n_squad] {if t.level_token_card.is_none() && data.custom_profiles.operator(&t.char_id).is_none() && crate::tiles::build_mask(&t.char_id).is_none(){level.load_refusals.push((Mech::SpecialTiles,format!("{}: original advanced build mask missing",t.char_id)));}}
        }
        validate_deploy_script(&level, &ops[..n_squad], &deploy_queue, redeploy, &prep)?;
        // Map.Init / Default.OnMapRandomReset: the map has
        // its own LevelData.randomSeed, independent of controller RNG.
        // 假设： Other map initialization consumers remain under audit.
        let map_rng = {
            level.map_random_seed.filter(|&s| s >= 0).map(LegacyRandom::new)
        };
        let n_enemy = level.enemies.len();
        let n_routes = level.routes.len();
        let initial_cards = ops[..n_squad].iter().map(crate::card_respawn_timer::construct_card).collect::<Result<Vec<_>,String>>()?;
        let mut b = Battle {
            session_input: crate::session::Input::from_snapshot(snap),
            battle_stats: Default::default(),
            extra_skills: Default::default(),
            devices: Default::default(),
            side_any_flags: Vec::new(),
            unit_rules: Default::default(),
            finish_rules: Default::default(),
            operator_buffs: Default::default(),
            game_tag,
            relic_remaining: Default::default(),
            relic_spatial: Default::default(),
            relic_rest: Default::default(),
            relic_dynamic: Default::default(),
            relic_lifecycle: Default::default(),
            relic_buff_event_runtime: Default::default(),
            relic_card_event_runtime: Default::default(),
            frame: 0,
            entity_tick_hooks_ready: true,
            entity_after_fsm_frame: Vec::new(),
            enemy_cursor_frame: Vec::new(),
            op_cooldown_frame: Vec::new(),
            op_attack_start_frame: Vec::new(),
            native_hp_frame: Vec::new(),
            play_time: Fp::ZERO,
            dt,
            cost: level.options.initial_cost,
            max_cost_ceil: prep.max_cost_ceil.unwrap_or(level.options.max_cost),
            cost_timer: Fp::ZERO,
            ops,
            n_squad,
            predefined_spawns: predef.clone(),
            extra_battle_info: Default::default(),
            plans,
            classes,
            world: World::default(),
            sp_ui_requests: Vec::new(),
            finishing_units: Default::default(),
            active_buff_casts: Vec::new(),
            active_buff_spell_states: Default::default(),
            active_buff_spelling: Default::default(),
            active_buff_waits: Default::default(),
            active_buff_starts: Default::default(),
            ability_context: Default::default(),
            buff_bindings: Default::default(),
            buff_reset_inputs: Default::default(),
            buff_blackboards: Default::default(),
            buff_timing: Default::default(),
            buff_reset_tail: Default::default(),
            buff_modifier: Default::default(),
            buff_container_arena: Default::default(),
            collection_ctor_arena: Default::default(),
            controller_globals: Default::default(),
            controller_life: Default::default(),
            active_buff_text_runtime: Default::default(),
            active_lp_support_runtime: Default::default(),
            active_lp_attack_runtime: Default::default(),
            active_wz_runtime: Default::default(),
            active_lp_special_runtime: Default::default(),
            active_lp_core_runtime: Default::default(),
            tv_core_runtime: Default::default(),
            active_tv_attack_runtime: Default::default(),
            target_text_runtime: Default::default(),
            enemy_special_ranged_runtime: Default::default(),
            ranged_extra_runtime: Default::default(),
            replacement_remaining_runtime: Default::default(),
            next_attack_extra_pending: Default::default(),
            other_lz_runtime: Default::default(),
            other_lz_tokens_runtime: Default::default(),
            other_lz_attacks_runtime: Default::default(),
            around_target_runtime: Default::default(),
            mode_remaining_runtime: Default::default(),
            dependency_runtime: Default::default(),
            remaining_runtime: Default::default(),
            other_ak_runtime: Default::default(),
            other_ak_support_runtime: Default::default(),
            other_ak_attack_runtime: Default::default(),
            other_ak_moves_runtime: Default::default(),
            other_ak_tokens_runtime: Default::default(),
            other_ak_social_runtime: Default::default(),
            other_ak_modes_runtime: Default::default(),
            target_element_runtime: Default::default(),
            target_tokens_runtime: Default::default(),
            tv_support_runtime: Default::default(),
            tv_tokens_runtime: Default::default(),

            active_clause_runtime: Default::default(),
            active_attack_runtime: Default::default(),
            active_support_runtime: Default::default(),
            active_talent_runtime: Default::default(),
            active_field_runtime: Default::default(),
            active_duration_runtime: Default::default(),
            active_cooperation_runtime: Default::default(),
            active_recovery_runtime: Default::default(),
            active_brand_runtime: Default::default(),
            active_hunter_runtime: Default::default(),
            active_terrain_runtime: Default::default(),
            support_runtime: Default::default(),
            healing_runtime: Default::default(),
            ammo_runtime: Default::default(),
            ammo_token_runtime: Default::default(),
            instant_remaining_runtime: Default::default(),
            instant_damage_runtime: Default::default(),
            instant_special_runtime: Default::default(),
            multi_target_full_charges: Default::default(),
            multi_target_talent_marks: Default::default(),
            multi_target_pedro_marks: Default::default(),
            area_runtime: Default::default(),
            area_mode_currents: Default::default(),
            area_funnel_runtime: Default::default(),
            trait_summon_runtime: Default::default(),
            cammou_funnel_rt: Default::default(),
            crowd_runtime: Default::default(),
            crowd_charged: Default::default(),
            displacement_runtime: Default::default(),
            summons_runtime: Default::default(),
            special_cc_runtime: Default::default(),
            passive_runtime: Default::default(),
            talent_probability_cost_runtime: Default::default(),
            trait_combat_runtime:Default::default(),
            small_a_runtime:Default::default(),
            misc_resources:Default::default(),
            small_b_runtime: Default::default(),
            misc_talent_runtime: Default::default(),
            small_c_runtime: Default::default(),
            passive_talent_runtime: Default::default(),
            aura_talent_runtime: Default::default(),
            global_talent_runtime: Default::default(),
            passive_token_runtime: Default::default(),
            equipment_trait_runtime: Default::default(),
            equipment_talent_hosts_runtime:Default::default(),
            equipment_token_host_runtime:Default::default(),
            equipment_attack_host_runtime:Default::default(),
            equipment_mode_runtime:Default::default(),
            equipment_trait_host_runtime:Default::default(),
            equipment_family_host_runtime:Default::default(),
            equipment_charge_runtime:Default::default(),
            active_buff_options: Default::default(),
            pending_enemy_casts: Vec::new(),
            opera: Default::default(),
            sink,
            rng,
            map_rng,
            map_rng_rolls: 0,
            controller: crate::controller_tick::ControllerState::initialized_tiles(level.tiles.len()),
            node_refusal_epoch: 0,
            character_attack_observers: Vec::new(),
            node_tile: None,
            sched,
            branch_runtime,
            deploy_queue: deploy_queue.into(),
            cards: initial_cards,
            deployed: 0,
            deploy_seq: 0,
            op_at_cell: vec![None; cells],
            block_counter: 0,
            live_enemies: Vec::new(),
            live_ops: Vec::new(),
            reborning_units: Vec::new(),
            enemy_born: Vec::new(),
            // Existing input path is unchanged; new shield/SP/relic current-life
            // branches were rejected above until is available.
            life: snap.roguelike_input.hp + prep.life_add,
            killed: 0,
            escaped: 0,
            fell: 0,
            spawned: 0,
            refused: BTreeSet::new(),
            deferred_refusals: Default::default(),
            strict,
            strict_error: None,
            outcome: None,
            max_ticks: snap.max_ticks,
            enemy_refusals_done: vec![false; n_enemy],
            plan_refusals_done: vec![false; n_routes],
            level,
            topic_id: snap.roguelike_input.meta.topic_id.clone(),
            buffs: BuffStore::default(),
            tick_scratch: Vec::new(),
            skill_specs: Vec::new(),
            skill_buff_specs: Vec::new(),
            skill_after_specs: Vec::new(),
            skill_discard_specs: Vec::new(),
            basic_skill_registered: Default::default(),
            reborn_state_modifiers: Default::default(),
            basic_skill_buffs: Default::default(),
            basic_skill_chants: Default::default(),
            basic_skill_casts: Default::default(),
            skill_cast_holds: Default::default(),
            operator_attack_casts: Default::default(),
            operator_attack_cast_specs: Vec::new(),
            skill_active_since: std::collections::BTreeMap::new(),
            skill_trigger_counts: std::collections::BTreeMap::new(),
            ability_group_runtime: Default::default(),
            group_skill_casts: std::collections::BTreeMap::new(),
            first_entry_seen: std::collections::BTreeSet::new(),
            skill_during_specs: Vec::new(),
            owner_action_family:None,
            native_ability_families:std::collections::BTreeMap::new(),
            enemy_casting_extras:Default::default(),
            enemy_toggle_state:Default::default(),
            enemy_casting_held: Default::default(),
            enemy_slot_clock_runtime: Default::default(),
            enemy_hold_bodies: Default::default(),
            attack_payloads: Default::default(),
            enemy_casting_sui: Default::default(),
            game_mode: Default::default(),
            predefined_tile_receipts: Default::default(),
            enemy_global_aura: Default::default(),
            predefined_ranged_extra: Default::default(),
            enemy_route_movement: Default::default(),
            enemy_casting_traces: Default::default(),
            enemy_casting_complex: Default::default(),
            enemy_template_summons: Default::default(),
            enemy_casting_lines: Default::default(),
            enemy_casting_cards: crate::enemy_casting_card::State::from_snapshot(snap)?,
            enemy_casting_cleanup: Default::default(),
            enemy_casting_ropes: Default::default(),
            enemy_casting_steals: Default::default(),
            enemy_casting_moves: Default::default(),
            enemy_casting_tiles: Default::default(),
            enemy_casting_seals: Default::default(),
            enemy_passive_templates: Default::default(),
            enemy_damage_events: Default::default(),
            enemy_passive_events: Default::default(),
            enemy_casting_bridge: Default::default(),
            enemy_energy: Default::default(),
            enemy_casting_transports: Default::default(),

            during_held: std::collections::BTreeMap::new(),
            during_added: std::collections::BTreeSet::new(),
            skill_orders: {
                let mut v = snap.skill_script.clone();
                v.sort_by_key(|o| o.tick);
                v
            },
            retreat_orders: {
                let mut v = snap.retreat_script.clone();
                v.sort_by_key(|o| o.tick);
                v.into()
            },
            talent_specs: Vec::new(),
            comp_specs: Vec::new(),
            buff_table_stun: data.buff_table["stun"].clone(),
            stun_specs: Vec::new(),
            rng_rolls: 0,
            attack_group_pick: std::collections::HashMap::new(),
            relic_op_specs: Vec::new(),
            relic_global_sides: Default::default(),
            relic_enemy_specs: Vec::new(),
            programs: Vec::new(),
            has_programs: false,
            level_global_specs: Vec::new(),
            global_unit_status: Default::default(),
            element_specs: [0, 0],
            enemy_element_specs: [0, 0],
            pending_summons: Vec::new(),
            cond_specs: Vec::new(),
            move_vel: Vec::new(),
            pass_ground: Vec::new(),
            native_passability,

            events: opts.events,
            range_grids: Default::default(),
            delay_update_tile_for_enemy: opts.delay_update_tile_for_enemy.unwrap_or(true), // PC InternalConfig ctor3e57360 +0x15
            enemy_locate_tiles: Default::default(),
            next_attack_range_pending: Default::default(),
            enemy_environment_tiles: crate::enemy_environment_tile_condition_hosts::State::from_snapshot(snap)?,
            enemy_bounce_physics: Default::default(),
            environments: Default::default(),
            enemy_skill_specs: Vec::new(),
            enemy_skill_after_specs: Vec::new(),
            enemy_skill_child_specs: Vec::new(),
            buff_triggers: std::collections::BTreeMap::new(),
            buff_trigger_counts: std::collections::BTreeMap::new(),
            node_child_specs: Default::default(),
            spec_peek: Default::default(),
            derived_buffs: Default::default(),
            rt_bb: Default::default(),
            evidence: (opts.evidence && S::ENABLED).then(Box::default),
            rt_strings: Default::default(),
            rt_numbers: Default::default(),
            buff_started_at:Default::default(),
            rt_parent: None,
            rt_parent_strings: None,
            talent_selector_casts: Default::default(),
            hpz: None,
            hpz_consumer: None,
            projectiles: Vec::new(),
            line_projectiles: Vec::new(),
            proj_seq: 0,
            graph_ev_mask: 0,
            buff_late_enable: Default::default(),
            calc_scale: crate::fp::Fp::ONE,
            fan_atk_addition: None,
            fan_in_split: false,
            fan_ep_element: None,
            fan_rows_present: false,
            fan_rows_only: false,
            packet_scale: crate::fp::Fp::ONE,
            node_blocked: crate::fp::Fp::ZERO,
            packet_value: None,
            live_modifier: None,
            proj_specs: Default::default(),
            op_cast_anim: Default::default(),
            op_cast_clip_time: Default::default(),
            block_tweens: Vec::new(),
            block_tween_ref: Default::default(),
            block_position: Default::default(),
            block_tween_next: 0,
            op_split_damage: Default::default(),
            packet_split: None,
            op_search_next: Default::default(),
            enemy_search_next: Default::default(),
            projectile_stops: Vec::new(),
            projectile_extra: Default::default(),
            token_cards: prep.token_cards.clone(),
            casting_tokens: Default::default(),

            // C15: the C12 operator update (2 back) has no
            // BORN and no COMBAT rule of its own.

            tile_plans,
            tile_membership: Vec::new(),
            tile_root_cells: Vec::new(),
            tile_buff_ids: Default::default(),

            native_coroutines: Vec::new(),
            common_casts: Vec::new(),
            #[cfg(all(test, feature = "repo-tests"))]
            common_finish_observer: None,
            native_next_coroutine: 0,
            tile_dynamic_buff_ids: Default::default(),
            tile_cast_left: Vec::new(),
            random_picks,
            sm_modes: Vec::new(),
            buff_table_sluggish: data.buff_table["sluggish"].clone(),
            literal_cc_db_keys: crate::systems::crowd_control::LITERAL_CC_KEYS.iter().copied()
                .filter(|k| data.buff_table[*k]["buffKey"].as_str() == Some(*k)).collect(),
            sluggish_specs: Vec::new(),
            proj_hit_cc: Vec::new(),
            comp_abs: Vec::new(),
            custom_profiles: data.custom_profiles.clone(),
        };
        b.buffs.native_event_iteration = true;
        //  ARM259c8ec..259c920: +68 list precedes +88 Context.
        // Only this field subchain; the scene Factory remains unbound.
        {}
        //  ASM L296-307 / ARM259c9b8..259c9e4: Context field
        // initializer. It does not execute global effects or claim full
        // Controller initialization/shared ambient-writer support.
        {
            b.initialize_controller_context_field()?;
        }
        // C13: the MoveController's wall reflection treats an obstacle-like
        // tile (HoleTile.get_isObstacleLike ) as unpassable.
        b.pass_ground = b.level.tiles.iter().map(|t| t.walkable() && t.kind != crate::data::TileKind::Hole).collect();
        // ... except a hole a route's only grid path crosses (refused in
        // route::compile), so that walker does not stall in front of it.
        let w = b.level.width;
        for c in b.plans.iter().flatten().flat_map(|p| p.hole_cells.iter()) {
            b.pass_ground[(c.row * w + c.col) as usize] = true;
        }
        b.game_mode = crate::roguelike_game_mode::State::new(crate::roguelike_game_mode::mode_of(data, snap), snap, &b.level);
        b.game_mode_init();
        b.init_casting_tokens(data);
        b.init_global_aura_hosts(data);
        b.init_casting_sui(data);
        b.init_small_a(data);
        b.small_c_init_deck();
        b.init_global_talents(data);
        b.init_passive_tokens(data,snap);
        b.init_crowd_summons(data,snap);
        b.init_rosmon54(data,snap);
        b.init_remaining54(data);
        b.equipment_mode_init(data,snap);
        b.init_relic_buff_event_input(data,snap);
        b.init_relic_context(data,snap);
        b.init_relic_card_events(data,snap);
        b.init_remaining_cards();
        b.init_passive(data,snap);
        b.register_skill_specs();
        b.register_talent_specs();
        b.attach_operator_abilities(snap);
        b.register_comp_specs();
        b.register_tile_specs();
        b.register_enemy_skill_specs();
        b.init_extra_skills(data, snap);
        {
            b.sm_modes = b.level.enemies.iter().map(|t| {
                data.custom_profiles.enemy_modes(&t.prefab)
                    .unwrap_or_else(|| crate::enemy_sm::modes_of(&t.prefab))
            }).collect();
        }
        // C8: range ids of node graphs -> range_table grids. A range that
        // is not symmetric under rotation needs the facing the box is laid
        // in (func_0x0276ceec, not read): refused, laid unrotated.
        let mut ids: BTreeSet<String> = b.buffs.specs.iter().filter_map(|s| s.graph.as_ref()).flat_map(|g| g.range_ids()).collect();
        fn casting_ranges(plan:&crate::enemy_casting_buff::Plan,ids:&mut BTreeSet<String>){
            crate::enemy_attack_context_hosts::casting_ranges(plan,ids);
        }
        for enemy in &b.level.enemies{
            for skill in &enemy.skills{if let crate::enemy_skill::EnemySkillImpl::CastingBuff{plan}=skill{casting_ranges(plan,&mut ids);}}
            for ability in &enemy.comp.abilities{if let crate::component::CKind::CastingComponent{plan}=&ability.kind{casting_ranges(plan,&mut ids);}}
        }
        ids.extend(b.tile_plans.iter().flatten().filter_map(|p|p.creep.as_ref()).map(|c|c.range_id.clone()));
        for id in ids {
            match data.range_grids(&id) {
                Some(g) => {
                    let sym = [crate::snapshot::Direction::Up, crate::snapshot::Direction::Left, crate::snapshot::Direction::Down].iter().all(|&d| {
                        let mut r: Vec<(i32, i32)> = g.iter().map(|&(a, c)| crate::systems::deploy::rotate(a, c, d)).collect();
                        let mut o = g.clone();
                        r.sort_unstable();
                        o.sort_unstable();
                        r == o
                    });
                    if !sym {
                        b.level.load_refusals.push((Mech::Component, format!("AOEDamage range {id}: not rotation-symmetric (box facing not read)")));
                    }
                    b.range_grids.insert(id, g);
                }
                None => b.level.load_refusals.push((Mech::Component, format!("AOEDamage range {id}: not in range_table"))),
            }
        }
        b.register_element_specs();
        b.evidence_import_attributes(data,snap,&prep);
        b.install_relics(prep);
        b.install_fan_enemy_relics(&snap.roguelike_input.relic_buffs);
        b.init_environment_systems(data);
        if let Err(why)=b.act27_game_start(){b.refuse(crate::backend::Mech::LevelRunes,why);}
        b.register_level_globals();
        b.graph_ev_mask = b.buffs.specs.iter().filter_map(|s| s.graph.as_ref()).fold(0, |m,g| m | g.ev_mask());
        b.spawn_predefined(predef.into_iter().filter(|s| !s.inst.hidden).collect());
        b.init_devices(data, snap);
        b.init_unit_rules(data, snap);
        b.init_finish_rules(snap);
        b.init_operator_buffs(data, snap);
        b.battle_stats.on = snap.battle_stats;
        b.register_cond_specs();
        b.graph_ev_mask = b.buffs.specs.iter().filter_map(|s| s.graph.as_ref()).fold(0, |m, g| m | g.ev_mask());
        b.init_cast_tiles();
        if let Err(why)=b.act46_battle_event(2){b.refuse(crate::backend::Mech::LevelRunes,why);}
        // Scheduler._DealWave.MoveNext98c240 emits OnWaveWillStart before
        // its wave-handler predelay; the first _DealWave starts at GameStart.
        if !b.level.waves.is_empty(){if let Err(why)=b.act46_battle_event(44){b.refuse(crate::backend::Mech::LevelRunes,why);}}
        // Snapshot-level refusals.
        let ri = &snap.roguelike_input;
        // Input shield now uses the ordinary temporary-life subtraction path.
        for (m, d) in b.level.load_refusals.clone() {
            b.refuse(m, d);
        }
        for (m, d) in b.sched.refusals.clone() {
            b.refuse(m, d);
        }
        Ok(b)
    }

    /// An event for the log only: no observer sees it (battle detail that
    /// must not change play, e.g. a hit a barrier took whole).
    pub(crate) fn emit_log_only(&mut self, kind: Kind, src: Option<UnitRef>, dst: Option<UnitRef>, payload: impl FnOnce() -> Payload) {
        if S::ENABLED {
            let payload = payload();
            let ev = if self.evidence.is_some() { self.evidence_fields(kind, src, &payload) } else { None };
            let ev = Event { frame: self.frame, kind, src, dst, payload, ev };
            self.sink.emit(&ev, &self.classes);
        }
    }

    #[inline]
    pub fn emit(&mut self, kind: Kind, src: Option<UnitRef>, dst: Option<UnitRef>, payload: impl FnOnce() -> Payload) {
        self.stats_event(kind, src, dst);
        self.device_event(kind, src, dst);
        self.unit_rule_event(kind, src, dst);
        self.finish_rule_event(kind, src, dst);
        if S::ENABLED {
            let payload = payload();
            let ev = if self.evidence.is_some() { self.evidence_fields(kind, src, &payload) } else { None };
            let ev = Event { frame: self.frame, kind, src, dst, payload, ev };
            self.sink.emit(&ev, &self.classes);
        }
    }

    /// One probability check (backend `RngConsumption`): consumes exactly
    /// one LegacyRandom Sample whenever reached, whatever `p` is, and
    /// succeeds when Sample < p. Callers reach checks in phase order ->
    /// unit order (ascending uid) -> buff order (ascending buff uid) ->
    /// packet order.
    /// C13: true when the C13 rule group `bit` is on (not switched back).
    #[inline]

    /// C14: true when the C14 rule group `bit` is on (not switched back).
    #[inline]

    /// C15: true when the C15 rule group `bit` is on (not switched back).
    #[inline]

    /// K1: true when the K1 rule group `bit` is on (not switched back).
    #[inline]

    /// K2: true when the K2 rule group `bit` is on (not switched back).
    #[inline]

    /// K3: true when the K3 rule group `bit` is on (not switched back).
    #[inline]

    /// C16: true when the C16 rule group `bit` is on (not switched back).
    #[inline]

    /// K4: true when the K4 rule group `bit` is on (not switched back).
    #[inline]

    /// L1: true when the L1 rule group `bit` is on (not switched back).
    #[inline]

    /// C17: true when the C17 rule group `bit` is on (not switched back).
    #[inline]

    /// C18: true when the C18 rule group `bit` is on (not switched back).
    #[inline]

    /// C19: true when the C19 rule group `bit` is on (not switched back).
    #[inline]

    /// C20: true when the C20 rule group `bit` is on (not switched back).
    #[inline]

    /// C21: true when the C21 rule group `bit` is on (not switched back).
    #[inline]

    /// C22: true when the C22 rule group `bit` is on (not switched back).
    #[inline]

    /// C24: true when the C24 rule group `bit` is on (not switched back).
    #[inline]

    /// C25: true when the C25 rule group `bit` is on (not switched back).
    #[inline]

    /// C26: true when the C26 rule group `bit` is on (not switched back).
    #[inline]

    #[inline]

    #[inline]

    #[inline]

    #[inline]

    #[inline]

    #[inline]

    /// C13: one draw of an index in 0..n (`IRandom` element pick; counted
    /// in `rng_rolls`).
    pub fn roll_index(&mut self, n: usize) -> usize {
        self.rng_rolls += 1;
        let x = self.rng.next_f64();
        ((x * n as f64) as usize).min(n.saturating_sub(1))
    }

    pub fn roll(&mut self, p: Fp) -> bool {
        // [STUB ] Generic battle Dice, seeded by Snapshot.meta.seed
        // during Battle construction. One draw per call, including p=0/1.
        // LegacyRandom algorithm is available; native wrapper state, stream
        // split and boundary consumption are not proven (A-9801).
        self.rng_rolls += 1;
        let x = self.rng.next_f64();
        x < p.to_f64()
    }

    /// Record a refused mechanism once per (mechanism, detail).
    pub fn refuse(&mut self, mech: Mech, detail: String) {
        self.node_refusal_epoch = self.node_refusal_epoch.wrapping_add(1);
        if self.refused.insert((mech, detail.clone())) {
            if self.strict && self.strict_error.is_none() {
                self.strict_error = Some(format!("refused {:?}: {detail}", mech));
            }
            self.emit(Kind::Refuse, None, None, || Payload::Refuse { mech, detail });
        }
    }

    /// Advance one tick via the single unified loop in [`td_core::engine::step_tick`].
    pub fn tick(&mut self) {
        td_core::engine::step_tick(self);
    }

    /// The source stage order stays pending until every entity host has
        pub(crate) fn entity_tick_order_enabled(&self) -> bool {
        self.entity_tick_hooks_ready
    }

    fn entity_after_fsm_done(&self, uid: Uid) -> bool {
        self.entity_after_fsm_frame.get(uid as usize).copied().flatten() == Some(self.frame)
    }

    /// Entity.OnTick L51-70: FSM actions precede BuffContainer;
    /// the alive gate and HP/SP recovery precede the ability loop. Mark
    /// before callbacks so nested/repeated hosts cannot tick twice.
    pub(crate) fn entity_after_fsm(&mut self, uid: Uid) -> bool {
        let u = uid as usize;
        if !self.entity_tick_order_enabled() || self.entity_after_fsm_done(uid) {
            return self.world.alive[u];
        }
        if self.entity_after_fsm_frame.len() <= u {
            self.entity_after_fsm_frame.resize(u + 1, None);
        }
        self.entity_after_fsm_frame[u] = Some(self.frame);
        self.tick_buffs(uid);
        if !self.world.alive[u] {
            return false;
        }
        self.tick_hp_recovery(uid);
        self.tick_sp_recovery(uid);
        self.world.alive[u]
    }

    /// Entity.OnTick: `_UpdateCachedAbilities` snapshots the
    /// owner's ability container, then each entry's OnTick runs unless
    /// `Ability.IsOnFirstCastFrame`. An
    /// `HpRatioToggleChecker` is the `_checker` field of a
    /// ToggleablePassiveBuffAbility, so it ticks with that ability identity
    /// exactly once per frame. The M1 ability tail runs it here for both
        /// post-damage checker instead.
    pub(crate) fn native_hp_tail(&mut self, uid: Uid) {
        //  ability tail -> Standard.OnTick: timer before every
        // original Behaviour slot. No general container-order claim.
        if let Err(why) = self.common_clock_tick(uid) {
            self.refuse(Mech::CastEventPath, why);
        }
        let u = uid as usize;
        {}
        if self.native_hp_frame.len() <= u { self.native_hp_frame.resize(u + 1, None); }
        if self.native_hp_frame[u] == Some(self.frame) { return; }
        self.native_hp_frame[u] = Some(self.frame);
        if !self.world.alive[u] { return; }
        if let Err(e) = self.comp_tick_native_hp_checkers(uid) {
            self.refuse(crate::backend::Mech::Component, e);
        }
    }

    /// CoroutineSimulator.StartCoroutine: the first MoveNext
    /// has already yielded before entering the ordered pending list.
    pub(crate) fn queue_native_coroutine(&mut self, uid: Uid) {
        self.native_next_coroutine = self.native_next_coroutine.wrapping_add(1);
        let id = self.native_next_coroutine;
        self.world.esm[uid as usize].native_coroutine_id = Some(id);
        self.native_coroutines.push((id, crate::common_ability::NativeCoroutineTarget::Enemy(uid)));
    }

    /// StartCoroutine for a pre-delay wait: List.Add to the pending
    /// list, so same-frame strikes resume in cast-start order (P3 D14).
    pub(crate) fn queue_strike_coroutine(&mut self, target: crate::common_ability::NativeCoroutineTarget) -> u64 {
        self.native_next_coroutine = self.native_next_coroutine.wrapping_add(1);
        let id = self.native_next_coroutine;
        self.native_coroutines.push((id, target));
        id
    }

    /// BattleController.OnTick: the deterministic coroutine
    /// phase follows units/map/input and precedes OnLateFixedUpdate.
    /// SimulateTick copies the pending list once; a callback's
    /// newborn coroutine first joins the following global snapshot.
    /// The enemy zero-clip waits are scheduler phases of the fixed delta, so
    /// this phase runs for them by default (`64` keeps the
    /// old explicit-flag-only behaviour); the CommonAbility cast coroutine
    /// keeps its own explicit-clock gate in `common_cast_direct`.
    pub(crate) fn phase_native_coroutines(&mut self) {
        self.enemy_slot_late_events();
        use crate::common_ability::NativeCoroutineTarget;
        let cached = self.native_coroutines.clone();
        for (id, target) in cached {
            match target {
                NativeCoroutineTarget::Opera=>{if let Err(why)=self.opera_coroutine_tick(id){self.refuse(Mech::ActionOther,why);break;}},
                NativeCoroutineTarget::BObjectRecycle(uid)=>{
                    if let Err(why)=self.native_bobject_recycle_tick(uid,id){self.bobject_lifecycle_error(why);break;}
                }
                NativeCoroutineTarget::Enemy(uid) => {
                    let u = uid as usize;
                    if self.world.esm[u].native_coroutine_id != Some(id) { continue; }
                    if !self.world.alive[u] || self.world.esm[u].casting == 0 {
                        self.world.esm[u].native_coroutine_id = None;
                        self.world.esm[u].zero_clip_wait = crate::enemy_sm::ZeroClipWait::None;
                        self.world.esm[u].pending = None;
                        continue;
                    }
                    self.sm_native_coroutine_tick(uid, id);
                }
                NativeCoroutineTarget::Common { owner, ability } => {
                    if !self.common_cast_is_live(id, owner, ability) { continue; }
                    if !self.world.alive[owner as usize] { self.common_owner_killed(owner); continue; }
                    self.common_native_coroutine_tick(id, owner, ability);
                    // Same shared-snapshot failure boundary as the ActiveBuff target.
                    if self.common_cast_failed(id, owner, ability) { break; }
                }
                NativeCoroutineTarget::CastingLeaf { owner, key, cast_id } => {
                    if self.native_zero_leaf_tick(owner, key, cast_id, id).is_err() { break; }
                }
                NativeCoroutineTarget::OperatorSkill(owner) => self.basic_skill_coroutine_tick(id,owner),
                NativeCoroutineTarget::OperatorAttackCast(owner) => self.operator_attack_cast_tick(id, owner),
                NativeCoroutineTarget::SkillCastHold(owner) => self.skill_cast_hold_tick(id,owner),
                NativeCoroutineTarget::AppearSkill(owner) => {
                    if let Err(why)=self.appear_passive_coroutine_tick(owner,id) {self.refuse(Mech::SkillCastOther,why);break;}
                }
                NativeCoroutineTarget::OperatorStrike(owner) => self.operator_strike_tick(id, owner),
                NativeCoroutineTarget::EnemyStrike(owner) => self.enemy_strike_tick(id, owner),
                NativeCoroutineTarget::ActiveBuff {owner,skill} => {
                    //  stops this snapshot on a failed MoveNext dependency.
                    if self.active_buff_wait_tick(id,owner,skill).is_err() { break; }
                }
            }
        }
        let world = &self.world;
        let common = &self.common_casts;
        let active = &self.active_buff_waits;
        let basic = &self.basic_skill_casts;
        let operator_attacks = &self.operator_attack_casts;
        let holds = &self.skill_cast_holds;
        let zero = &self.enemy_casting_held.native_zero_waits;
        let opera = &self.opera.pending;
        self.native_coroutines.retain(|&(id, target)| match target {
            NativeCoroutineTarget::Opera=>opera.contains_key(&id),
            NativeCoroutineTarget::BObjectRecycle(uid)=>world.bobjects.get(uid as usize).is_some_and(|a|a.nonzero_uid&&a.recycle_wait.is_some_and(|w|w.coroutine==id)),
            NativeCoroutineTarget::Enemy(uid) => {
                let u = uid as usize;
                world.alive[u] && world.esm[u].casting != 0
                    && world.esm[u].native_coroutine_id == Some(id)
                    && world.esm[u].zero_clip_wait != crate::enemy_sm::ZeroClipWait::None
            }
            NativeCoroutineTarget::Common { owner, ability } => common.iter().any(|c| c.live && c.failure.is_none() && c.id == id && c.owner == owner && c.ability == ability),
            NativeCoroutineTarget::CastingLeaf { owner, key, cast_id } => zero.get(&(owner,key)).is_some_and(|p| p.0 == id && p.1 == cast_id),
            NativeCoroutineTarget::OperatorSkill(owner) => basic.get(&owner).is_some_and(|p|p.id==id),
            NativeCoroutineTarget::OperatorAttackCast(owner) => operator_attacks.get(&owner).is_some_and(|p| p.id == id),
            NativeCoroutineTarget::SkillCastHold(owner) => holds.get(&owner).is_some_and(|h|h.0==id),
            NativeCoroutineTarget::AppearSkill(owner) => world.alive.get(owner as usize).copied().unwrap_or(false)
                &&world.comp[owner as usize].as_ref().and_then(|s|s.appear_cast.as_ref()).is_some_and(|p|p.id==id),
            NativeCoroutineTarget::ActiveBuff {owner,skill} => active.get(&(owner,skill)).is_some_and(|p|p.id==id && p.waiting()),
            NativeCoroutineTarget::OperatorStrike(owner) => world.alive[owner as usize]
                && world.op_cast[owner as usize].as_ref().is_some_and(|c| c.strike_co == Some(id)),
            NativeCoroutineTarget::EnemyStrike(owner) => world.alive[owner as usize]
                && world.esm[owner as usize].casting != 0 && world.esm[owner as usize].strike_co == Some(id) && world.esm[owner as usize].pending.is_some(),
        });
    }

    fn phase_units(&mut self) {
        self.environments.entities.flush_finished();
        self.refresh_level_global_targets();
        self.attack_payload_carry_tick();
        self.passive_event_tick();
        self.casting_rope_tick();
        self.casting_steal_tick();
        if let Err(why)=self.casting_seal_tick(){self.refuse(crate::backend::Mech::Component,why);}
        self.casting_sui_tick();
        self.casting_cleanup_tick();
        self.passive_ground_areas_tick();
        self.tick_casting_token_food();
        self.sync_environment_tile_globals();
        if let Err(why)=self.act44_environment_tick(){self.refuse(crate::backend::Mech::Component,why);}
        if let Err(why)=self.act27_tick(){self.refuse(crate::backend::Mech::Component,why);}
        if let Err(why)=self.enemy_casting_tile_tick_all(){self.refuse(crate::backend::Mech::Component,why);}
        if let Err(why)=self.act41_environment_tick(){self.act41_fail(why);return;}
        if let Err(why)=self.enemy_transport_tick(){self.refuse(crate::backend::Mech::Component,why);}
        let native_order = self.entity_tick_order_enabled();
        let n = self.world.len() as Uid;
        for uid in 0..n {
            if self.act41_flush_query_errors(){return;}
            if !self.world.alive[uid as usize] {
                continue;
            }
            if !native_order {

                // lifecycle. Native order runs only at entity_after_fsm.
                self.tick_buffs(uid);
                if !self.world.alive[uid as usize] {
                    continue;
                }
                self.tick_hp_recovery(uid);
                self.tick_sp_recovery(uid);
            }
            let side = self.world.side[uid as usize];
            let enemy_host = self.enemy_host(uid);
            let controller_tail = self.world.enemy[uid as usize].is_some();
            let tail_probe = if controller_tail && S::ENABLED { Some((self.world.pos[uid as usize], self.move_probe(uid))) } else { None };
            match side {
                // C7 RebornTalent: RebornState ticks instead of the FSM.
                _ if self.world.unit_meta[uid as usize].predefined && self.world.op[uid as usize].is_some() => {
                    // The literal predefined hosts tick their abilities
                    // without a placed FSM boundary: they keep the Buff-first
                    // order (the boundary before any of their abilities).
                    if native_order && !self.entity_after_fsm(uid) { continue; }
                    self.tick_predefined_character(uid);
                    if self.world.alive[uid as usize] { self.operator_block_tick(uid); }
                },
                // RebornState / BornState are FSM states: Entity.OnTick
                //  still runs BuffContainer.Tick and recovery after
                // StateMachine.Tick.
                _ if enemy_host && self.reborning(uid) => {
                    self.comp_reborn_tick(uid);
                    if native_order && self.world.alive[uid as usize] { self.entity_after_fsm(uid); }
                }
                // K3: BornState.OnTick instead of the FSM.
                _ if enemy_host && !self.enemy_born.is_empty() && self.enemy_born_tick(uid) => {
                    if native_order && self.world.alive[uid as usize] { self.entity_after_fsm(uid); }
                }
                _ if enemy_host => {
                    let p0 = self.world.pos[uid as usize];
                    let s0 = if S::ENABLED { self.move_probe(uid) } else { (0, false) };
                    self.enemy_update(uid);
                    if S::ENABLED && !controller_tail {
                        self.track_move(uid, p0, s0);
                    }
                }
                _ => {
                    // C14: a predefined token without an attack (`TrapMode`
                    // with no `_attack` / `_combat` / abilities) runs nothing
                    // but its block manager.
                    if self.world.attack[uid as usize].is_some() {
                        self.operator_update(uid);
                        // [STUB AbstractAbility.OnTick] Literal FSM paths may
                        // return early; their normal ability still ticks once.
                        self.op_cooldown_tick(uid);
                    } else if native_order && !self.entity_after_fsm(uid) {
                        // No FSM action and no ability: the Entity.OnTick
                        // boundary (Buff, recovery) still runs.
                        continue;
                    }
                    // C13 `Character.OnTick` tail: ClearAllBlockees
                    // / BlockManager.Tick / _SearchBlockee(false).
                    if self.world.alive[uid as usize] {
                        self.operator_block_tick(uid);
                    }
                }
            }
            if self.world.op[uid as usize].is_some() { self.basic_skill_tick(uid); }
            // Enemy.OnTick: DirectionCursor.OnTick after Unit.OnTick
            // (the FSM move), before MoveController.OnTick (P3 D23).
            if controller_tail { self.enemy_cursor_tick(uid); }
            // Enemy.OnTick: this is independent of the FSM movement
            // gates, including BORN/REBORN/STUN branches, before tile refresh.
            if controller_tail {
                self.enemy_controller_tick(uid);
                if let Some((p0, s0)) = tail_probe { self.track_move(uid, p0, s0); }
            }
            // A unit that died in its own FSM step (self-destruct, instant
            // kill) has had its Buffs removed by the death: no boundary left.
            // Entity.FinishMe -> OnFinish (virtual hook)
            // -> BuffContainer.OnOwnerFinish + Clear(true), at once;
            // the BuffContainer.Tick that Entity.OnTick still runs
            // after the FSM step then walks an empty container.
            if native_order && self.world.alive[uid as usize] && !self.entity_after_fsm_done(uid) {
                // Never fake the boundary by ticking after the whole update:
                // that would place Buff after Ability on mixed host paths.
                self.refuse(Mech::BuffLifetime, format!("Entity.OnTick after-FSM hook missing: uid {uid}"));
            }
        }
        self.native_facing_tick(self.dt);
        // C9 projectiles (systems/projectile.rs).
        if !self.projectiles.is_empty() || !self.projectile_stops.is_empty() {
            self.projectiles_tick();
        }
        if !self.line_projectiles.is_empty() {
            self.line_projectiles_tick();
        }
    }

    /// Life-point write of a LIFE_POINT modifier on the scalar life path.
    /// BattleController._DoApplyGlobalModifier (loaded-c) L116-201:
    /// delta = RoundToInt(finalDelta); then
    /// SetLifePoint(GetLifePoint + delta) (L194-196), and finalDelta is
    /// rewritten to GetLifePoint after minus before (L198-201). SetLifePoint
    ///  (controller_life::set, ASM L134-339) stores 0 when the new
    /// value is <= 0 and then calls the game mode's OnLifePointEmpty, so the
    /// life point never goes below zero; a reach-exit that overshoots
    /// records only the life actually lost. Temp life (L153-187, absorbs a
    /// loss first) is the roguelike shield. The literal relic path supplies
    /// input shield and temporary-life gains through its shared runtime.
    /// Returns (pre, post).
    pub(crate) fn apply_life_delta(&mut self, delta: i64) -> (i64, i64) {
        let pre = self.life;
        // [STUB AddTempLifePoint] Temporary life absorbs loss before permanent life.
        let absorbed=if delta<0 {(-delta).min(self.relic_buff_event_runtime.shield.max(0))}else{0};
        self.relic_buff_event_runtime.shield-=absorbed;
        let delta=self.relic_remaining_life_delta(delta+absorbed);
        let delta=self.remaining_life_delta(delta);
        let value = pre + delta;
        //  ASM L134-339: value <= 0 writes wrapped 0.
        self.life = if value <= 0 { 0 } else { value };
        (pre, self.life)
    }

    fn phase_late_update(&mut self) {
        self.flush_buff_late_enable();
        if self.outcome.is_some() {
            return;
        }
        let outcome = if self.life <= 0 {
            Some(Outcome::Lose)
        } else if let Some(o) = self.game_mode_finish() {
            Some(o)
        } else if let Some(o) = self.finish_rule_outcome() {
            Some(o)
        } else if self.enemy_casting_sui.finish_at.is_some_and(|t|self.play_time>=t) {
            Some(Outcome::Win)
        } else if self.sched.done && !self.branch_runtime.has_finish_pending() && !self.enemy_transport_has_pending() && self.live_enemies.iter().all(|&u| !self.enemy_blocks_finish(u)) && self.reborning_units.is_empty() && (self.pending_summons.is_empty() && self.enemy_casting_cleanup.summons.is_empty()) {
            Some(Outcome::Win)
        } else if self.frame >= self.max_ticks {
            Some(Outcome::Timeout)
        } else {
            None
        };
        if let Some(o) = outcome {
            self.remaining_battle_end();
            self.area_lifetime_battle_end();
            self.outcome = Some(o);
            self.global_unit_status_game_over();
            if let Err(why)=self.act46_battle_event(3){self.refuse(crate::backend::Mech::LevelRunes,why);}
            // A6 G4: BattleEvent 3 handlers of attached CreepTileLogAbility.
            self.creep_tile_log_game_over();
            let refused: Vec<(Mech, String)> = self.refused.iter().cloned().collect();
            let (life, killed, escaped, spawned) = (self.life, self.killed, self.escaped, self.spawned);
            self.emit(Kind::BattleEnd, None, None, || Payload::End { result: o.name(), life, killed, escaped, spawned, refused });
        }
    }

    /// Run to a terminal state via [`td_core::engine::run_to_end`].
    pub fn run(&mut self) -> Result<Outcome, String> {
        td_core::engine::run_to_end(self, None)
    }
}

impl<S: Sink> td_core::engine::BattleDriver for Battle<S> {
    type Policies = crate::slots::AkRules;

    fn policies(&self) -> &Self::Policies {
        &crate::slots::AK_RULES
    }

    fn pre_tick(&mut self) {
        if let Some(last) = self.world.len().checked_sub(1) {
            self.buffs.ensure_owner(last as Uid);
        }
    }

    fn before_phase(&mut self, phase_index: u8, _phase: Phase) {
        self.evidence_tick_phase(Some(phase_index));
    }

    fn on_frame_advance(&mut self, _dt: Fp) {
        self.frame += 1;
        self.play_time += self.dt;
        self.tick_block_tweens();
        self.side_any_frame();
    }

    fn on_cost(&mut self) {
        self.phase_cost();
    }

    fn on_deck(&mut self) {
        self.native_card_respawn_tick();
    }

    fn on_units(&mut self) {
        self.phase_units();
    }

    fn on_map(&mut self) {
        self.phase_tiles();
        self.phase_cast_tiles();
    }

    fn on_player_input(&mut self) {
        self.session_begin_input();
        self.ak_move_player_input();
        self.phase_player_input();
        while self.retreat_orders.front().is_some_and(|o| o.tick <= self.frame) {
            let o = self.retreat_orders.pop_front().unwrap();
            self.withdraw_order(&o);
        }
        self.session_end_input();
    }

    fn on_scheduler(&mut self) {
        self.tick_physics_aura_contacts();
        self.tick_mode_aura_tokens();
        self.tick_other_lz_tokens();
        self.tick_lz_attacks();
        self.tick_other_lz();
        self.tick_around_target();
        self.tick_other_modes();
        self.tick_other_social();
        self.ak_tokens_tick();
        self.tick_remaining_modes();
        self.tick_dependencies();
        self.tick_remaining();
        self.tick_other_ak();
        self.tick_other_special_zones();
        self.tick_ability_groups();
        self.tick_ammo();
        self.tick_replacement_remaining();
        self.tick_healing_skill_hots();
        self.tick_support_traits();
        self.tick_instant_damage();
        self.tick_instant_remaining();
        self.tick_instant_special();
        self.tick_literal_areas();
        self.tick_area_support();
        self.tick_area_funnel();
        self.tick_trait_summon();
        self.tick_area_mode();
        self.tick_active_buff_extra();
        self.tick_active_attack();
        self.tick_active_lp_attack();
        self.tick_active_clauses();
        self.tick_active_support();
        self.tick_active_lp_support();
        self.tick_active_lp_special();
        self.tick_active_wz();
        self.tick_active_talent();
        self.tick_active_field();
        self.tick_tv_core();
        self.tick_tv_support();
        self.tick_prefab_target();
        self.target_element_tick();
        self.tick_target_tokens();
        self.tick_tv_tokens();
        self.tick_active_duration();
        self.tick_active_cooperation();
        self.tick_active_recovery();
        self.tick_active_brand();
        self.tick_active_hunter();
        self.tick_active_terrain();
        self.tick_literal_crowd();
        self.tick_crowd_displacement();
        self.tick_crowd_summons();
        self.tick_crowd_special();
        self.tick_talent_probability_cost();
        self.tick_passive();
        self.tick_passive_talents();
        self.tick_trait_combat();
        self.tick_small_a();
        self.tick_misc_talents();
        self.tick_small_c_talents();
        self.tick_small_b_talents();
        self.tick_aura_talents();
        self.tick_global_talents();
        self.tick_equipment_talent_hosts();
        self.equipment_token_host_tick();
        self.equipment_attack_tick();
        self.equipment_trait_tick();
        self.equipment_family_tick();
        self.equipment_mode_tick();
        self.tick_relic_card_events();
        self.tick_relic_spatial();
        self.tick_remaining_misc();
        self.tick_remaining_layers();
        self.tick_relic_remaining_hosts();
        self.refresh_relic_dynamic_abilities();
        self.tick_passive_tokens();
        self.tick_predefined_ranged_extra();
        self.tick_cammou_funnel();
        self.phase_scheduler();
    }

    fn on_late_update(&mut self) {
        self.phase_bounce_physics();
        self.phase_native_coroutines();
        self.phase_late_update();
        self.track_mass_changes();
    }

    fn should_abort_tick(&mut self) -> bool {
        self.act41_flush_query_errors() || self.environments.act41_failed
    }

    fn post_tick(&mut self) {
        let deferred = std::mem::take(&mut *self.deferred_refusals.borrow_mut());
        for (mech, detail) in deferred {
            self.refuse(mech, detail);
        }
        self.extra_skills_frame();
        self.devices_frame();
        self.unit_rules_frame();
        if self.battle_stats.on {
            self.stats_frame();
        }
        self.evidence_tick_phase(None);
    }

    fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    fn fatal_error(&self) -> Option<&str> {
        self.strict_error.as_deref()
    }
}

/// Static checks of the fixed deploy script (backend `DeployScript` /
/// `DeployTile`): every order names a squad member once, on a tile inside
/// the map whose buildableType matches the operator's position, and no two
/// orders share a tile (C1 has no retreat / redeploy). K3 (`16`,
/// `redeploy`): an operator may come again and tiles may be reused -- the
/// deploy waits until the card is back and the tile is free.
fn validate_deploy_script(level: &Level, ops: &[OperatorTemplate], orders: &[DeployOrder], redeploy: bool, prep:&crate::systems::relics::Prep) -> Result<(), String> {
    let mut previous=std::collections::BTreeMap::<String,crate::data::Cell>::new();
    let mut used_chars = BTreeSet::new();
    let mut used_tiles = BTreeSet::new();
    for o in orders {
        if crate::crowd_summons::is_summon_deploy_id(&o.char_id) || crate::enemy_casting_tokens::has_card_source(&o.char_id){continue;}
        if level.predefined.iter().any(|p|p.alias=="remaining_card"&&p.key==o.char_id){continue;}
        let tpl = ops.iter().find(|t| t.char_id == o.char_id).ok_or_else(|| format!("deploy script: {} is not in the squad", o.char_id))?;
        if !used_chars.insert(o.char_id.clone()) && !redeploy {
            return Err(format!("deploy script: {} deployed twice (redeploy not supported in C1)", o.char_id));
        }
        validate_deploy_tile(level,tpl,o,previous.get(&o.char_id).copied(),prep.entries.iter().filter_map(|e|match &e.effect {Some(crate::relic::Effect::Remaining(p))=>Some(p),_=>None}))?;
        previous.insert(o.char_id.clone(),crate::data::Cell{row:o.row,col:o.col});
        // [STUB Character.TryBuild] Initial occupancy is not permanent:
        // destructible/withdrawable predefines may leave before this order.
        // phase_player_input checks the actual op_at_cell on every attempt.
        if !used_tiles.insert((o.row, o.col)) && !redeploy {
            return Err(format!("deploy script: tile ({}, {}) used twice", o.row, o.col));
        }
    }
    Ok(())
}

/// Construction and interactive placement use the same authored tile constraints.
pub(crate) fn validate_deploy_tile<'a>(level:&Level,tpl:&OperatorTemplate,o:&DeployOrder,_previous:Option<crate::data::Cell>,_remaining:impl IntoIterator<Item=&'a crate::relic_remaining::Plan>)->Result<(),String>{
    let cell=crate::data::Cell{row:o.row,col:o.col};
    level.tile(cell).ok_or_else(||format!("deploy script: tile ({}, {}) outside the map",o.row,o.col))?;
    if let Some(why)=tpl.level_token_card.as_ref().and_then(|p|p.refusal.as_ref()){return Err(format!("deploy script: {why}"));}
    // CardBuffs may change BuildCondition before a queued order executes.
    // The shared runtime placement gate consumes the actual live snapshot.
    Ok(())
}
