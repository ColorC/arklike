//! ak_game -- M1 game-shaped Arknights battle core (C1 + C2 buffs / skills / enemy talents).
//!
//! Layout: `fp` (Q32 FP), `rng` (LegacyRandom), `backend` (original / stub /
//! refuse registry), `snapshot` (battle-snapshot.v1), `data` (gamedata ->
//! typed content), `route` (checkpoints -> steps), `world` (integer ids +
//! components), `event` (bus + sinks), `battle` (phase table), `systems`
//! (rule modules).
mod bobject_lifecycle;
mod act41_environment;
mod act41_environment_battle;
pub mod attack_timing;
mod enemy_slot_clock;
pub mod attributes;
pub(crate) mod attributes_data;
pub mod enemy_bounce_physics_hosts;
mod aura_range;
mod g3d_predicate;
#[cfg(all(test, feature = "repo-tests"))]
mod g3d_predicate_tests;
pub mod backend;
pub mod battle;
pub mod slots;
pub mod buff;
pub mod calib;
pub mod component;

pub mod cond;
pub mod custom_profiles;
pub mod data;
pub mod rule_data;
pub mod mini_demo;
mod opera_gameplay;
pub mod level_token_cards;
pub mod startup_profile;
mod operator_passive_carriers;
mod enemy_locate_ranges;
#[cfg(all(test, feature = "repo-tests"))]
mod operator_passive_carriers_tests;
pub mod enemy_skill;
pub mod enemy_runes;
pub mod enemy_empty_animated;
pub mod enemy_active_buff;
pub mod enemy_energy_buff_hosts;
pub mod enemy_aura_runtime;
pub mod enemy_mode_selectors;
pub mod enemy_passive_templates;
pub mod enemy_passive_event_hosts;
pub mod enemy_damage_event_hosts;
pub mod enemy_modifier_damage_event_hosts;
pub mod enemy_buff_lifecycle_hosts;
pub mod enemy_route_movement_lifecycle_hosts;
pub mod enemy_target_range_selector_hosts;
pub mod enemy_owner_buff_hosts;
pub mod enemy_skill_objects;
mod enemy_skill_binding_equipment_hosts;
mod enemy_skill_object_hosts;
pub mod enemy_skill_modes;
pub mod enemy_sm;
mod enemy_owner_action_slot;
mod enemy_instant_owner_action_slot;
pub mod enemy_ranged_heal_slot;
pub mod equipment_data;
pub mod equipment_runtime;
pub mod equipment_census;
pub mod equipment_talent_hosts;
pub mod equipment_next;
pub mod equipment_wave46;
pub mod equipment_wave47;
pub mod equipment_wave48_a;
pub mod equipment_wave48_c;
pub mod equipment_wave48_b;
pub mod equipment_native_rank_sp;
pub mod equipment_native_stats_remaining;
pub mod equipment_native_helpers;
pub mod equipment_native_conditions_remaining;
pub mod equipment_stage_remaining;
pub mod equipment_native_deck_misc;
pub mod equipment_talent_extensions;
pub mod equipment_talent_damage;
pub mod equipment_talent_lifecycle;
pub mod equipment_token_hosts;
pub mod equipment_attack_hosts;
pub mod equipment_native_attack_remaining;
pub mod equipment_projectile_hosts;
pub mod equipment_mode_hosts;
pub mod equipment_mode_remaining;
pub mod equipment_trait_hosts;
pub mod equipment_extra_professions;
pub mod equipment_family_hosts;
pub mod equipment_charge_hosts;
pub mod target_skill;
pub mod prefab_target_cast;
pub mod plan_table;
pub mod group_skill;
pub mod prefab_ability_group;
pub mod prefab_around_target;
pub mod prefab_other_lz;
pub mod prefab_other_lz_tokens;
pub mod prefab_other_lz_attacks;
pub mod prefab_other_ak;
pub mod prefab_other_ak_support;
pub mod prefab_other_ak_attack;
pub mod prefab_other_ak_moves;
pub mod prefab_other_ak_tokens;
pub mod prefab_other_ak_social;
pub mod prefab_other_ak_modes;
pub(crate) mod progression;
pub mod event;
pub mod evidence;
pub mod fp;
pub mod g3f;
pub mod nodes;
pub mod opcombo;
pub mod opcomp;
pub mod opprefab;
pub mod opskill;
mod operator_attack_cast;
mod operator_mode_buff_skill;
pub(crate) mod skill_root_inputs;
pub mod grid_range;
pub(crate) mod enemy_root_geometry;
pub(crate) mod ability_cooldown;
pub(crate) mod burst_attack;
pub mod opskillcc;
pub mod optalent;
pub mod trait_support;
pub mod trait_combat;
pub mod talent_passive_buff;
pub mod talent_small_b;
pub mod talent_aura;
pub mod talent_global_aura;
pub mod talent_passive_tokens;
pub mod prefab;
pub mod predefined;
pub mod projectile_hits;
pub mod projectile_motion;
pub mod projectile_stop_buffs;
pub mod area_melee;
pub mod mystic_charge;
pub mod relic;
pub mod relic_remaining;
pub mod relic_remaining_assets;
pub mod relic_remaining_devices;
pub mod relic_buff_events;
pub mod relic_buff_damage;
pub mod relic_cases;
pub mod rng;
pub mod route;
pub mod skill;
pub mod skill_other_remaining;
pub mod skill_other_dependencies;
pub mod skill_other_modes;
pub mod passive;
pub mod healing_skill;
pub mod ammo;
pub mod instant_damage;
pub mod instant_damage_remaining;
pub mod talent_probability_cost;
pub mod instant_damage_special;
pub mod healing_channel;
pub mod healing_modes;
pub mod healing_special;
pub mod multi_target;
pub mod area_lifetime;
pub mod area_defense;
pub mod area_trap;
pub mod area_support;
pub mod area_mode;
pub mod prefab_active_buff;
pub mod prefab_active_wz;
pub mod prefab_active_tv_core;
pub mod prefab_active_tv_attack;
pub mod prefab_active_tv_support;
pub mod prefab_active_tv_tokens;

pub mod prefab_active_duration;
pub mod prefab_active_lp_core;
pub mod prefab_active_lp_special;
pub mod prefab_active_lp_attack;
pub mod prefab_active_lp_support;
pub mod prefab_active_cooperation;
pub mod prefab_active_recovery;
pub mod prefab_active_brand;
pub mod prefab_active_hunter;
pub(crate) mod hunter_reload;
pub mod prefab_active_terrain;
pub mod prefab_active_extra;
pub mod prefab_active_clauses;
pub mod prefab_active_attack;
pub mod prefab_active_support;
pub mod prefab_active_talent;
pub mod prefab_active_field;
pub mod area_funnel;
pub mod trait_summon;
pub mod cammou_funnel;
mod healing_talents;
pub mod skill_begin;
pub mod snapshot;
pub mod steering;
pub mod block_balancer;
pub mod sweep;
pub mod template;
pub mod tiles;
mod tiles_cast;
mod tiles_creep;
mod tiles_extra;
pub mod tiles_dynamic;
pub mod systems;
pub mod crowd_control;
pub mod crowd_displacement;
pub mod crowd_summons;
pub mod crowd_special;
pub mod ammo_token;
pub mod world;
pub mod physical_range;
pub mod replacement_remaining;
pub mod next_attack_extra;
pub mod next_attack_range;
pub mod range_area;

use std::path::{Path, PathBuf};

/// Default gamedata root relative to the repository root.
pub fn default_gamedata(repo_root: &Path) -> PathBuf {
    let relative = "references/ArknightsGameResource/gamedata";
    let direct = repo_root.join(relative);
    if direct.is_dir() { return direct; }
    // Linked worktrees share the canonical repository's read-only resources.
    // This resolves that same repository, never another runner or dataset.
    if let Ok(root) = repo_root.canonicalize() {
        for parent in root.ancestors().skip(1) {
            let candidate = parent.join(relative);
            if parent.join(".git").is_dir() && candidate.is_dir() { return candidate; }
        }
    }
    direct
}

/// Repository root guessed from this crate's manifest dir (src/rust/ak_game).
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

#[cfg(all(test, feature = "repo-tests"))]
mod c10o_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c11o_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c4_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c5_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c6_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c7_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c8_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c9_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c10e_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c11e_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c12e_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c13_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c14_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c15_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c16_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c17_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c18_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c19_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c20_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c21_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c22_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c23_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c24_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c25_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod c26_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod limbus_boss_rules_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod g1_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod k1_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod k2_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod k3_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod k4_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod l1_tests;

pub mod facing;
pub mod predefined_assets;
pub mod operator_wrapped_skills;
pub mod branch_runtime;
pub mod selector_source;
pub mod selector_runtime;
pub mod trap_runtime;
#[cfg(all(test, feature = "repo-tests"))]
mod g1_sami_tests;
pub mod native_path_source;
#[cfg(all(test, feature = "repo-tests"))]
mod g1_simple_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3d_fsm_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3d_kill_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3d_option_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3d_mode_buff_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3d_refusal_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3b_predefined_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3b_trap_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3b_selector_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g2a_route_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod g2a_facing_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g2a_motion_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod g2a_buff_enable_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod g2a_range_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3c_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3b_branch_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3f_scalar_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3f_existing_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3f_sp_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g2a_cursor_offset_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g2a_runtime_summon_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3f_cost_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod block_balancer_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g2a_controller_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3f_buff_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3f_recovery_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3f_entity_tick_tests;

pub mod controller_tick;
#[cfg(all(test, feature = "repo-tests"))]
mod g3b_hidden_refusal_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3b_selector_buff_tests;

pub mod character_runes;
#[cfg(all(test, feature = "repo-tests"))]
mod g3b_rune_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3b_card_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g2a_detection_tests;
pub mod level_runes;
#[cfg(all(test, feature = "repo-tests"))]
mod g3b_level_rune_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3f_mode_tests;
pub(crate) mod mode_data;
pub(crate) mod replacement;

#[cfg(all(test, feature = "repo-tests"))]
mod g3d_entity_boundary_tests;

pub mod slowdown;
#[cfg(all(test, feature = "repo-tests"))]
mod g2a_slowdown_tests;
mod g3d_hp_checker;
#[cfg(all(test, feature = "repo-tests"))]
mod g3d_hp_checker_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g2a_scheduler_info_tests;

pub mod level_globals;
pub mod global_unit_status;
#[cfg(all(test, feature = "repo-tests"))]
mod g2a_level_global_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3f_attack_tests;

pub mod common_ability;
pub mod combo_immune;
mod enemy_side;
#[cfg(all(test, feature = "repo-tests"))]
mod g2b_neutral_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod g3b_if_target_side_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t06a_filter_player_side_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t06a_nopre_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t06a_tile_height_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t06a_reach_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t06a_audio_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t06a_filter_modifier_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t07a_ignore_for_sp_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t07a_create_buff_layer_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t07a_active_buff_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t08a_combo_immune_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t08a_template_body_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t08a_mode_melee_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t09a_refusal_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t09b_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t09a_cast_skill_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t09a_line_cast_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t10a_abnormal_flags_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t10a_withdraw_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t10a_emp_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t10a_enemy_skill_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t10a_talent_inert_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t11a_enemy_skill_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t11b_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t11a_projectile_atk_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod r3_projectile_hits_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod r3_selector_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod r3_relic_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod r3b_attack_motion_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod r4_wave_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod r4_discard_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod r4_area_melee_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod r4_ranged_buffs_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod r5_life_clamp_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod r5_wrapped_skill_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t11a_mode_scale_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t11a_rune_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod g2a_common_tests;

mod buff_iteration;

#[cfg(all(test, feature = "repo-tests"))]
mod g3f_modifier_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3f_container_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod g3f_priority_transport_tests;

pub mod env_systems;
pub mod act46_environment;
pub mod act46_environment_battle;
pub mod toggle_group;
#[cfg(all(test, feature = "repo-tests"))]
mod g2a_toggle_group_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod g2a_cancel_modifier_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod g2a_env_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t07b_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t08b_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t12b_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t12a_birth_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t12b_during_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t12b_enemy_objects_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t12a_hidden_group_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t12a_applying_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t12a_nosource_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t12b_enemy_limits_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t12a_projectile_context_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t12b_enemy_mode_tests;

mod tile_build_options;
#[cfg(all(test, feature = "repo-tests"))]
mod t12a_tile_build_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t12b_enemy_lookup_tests;

pub mod tile_options;
#[cfg(all(test, feature = "repo-tests"))]
mod t12a_tile_options_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t12b_combo_input_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t12a_route_appear_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t12b_combo_manager_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t12a_tile_context_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t12b_abnormal_input_tests;

pub(crate) mod abnormal;
#[cfg(all(test, feature = "repo-tests"))]
mod t12b_abnormal_counter_tests;

pub mod melee_splash_inputs;
#[cfg(all(test, feature = "repo-tests"))]
mod t12a_melee_splash_input_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t12b_abnormal_flag_tests;

pub mod around_target_inputs;
#[cfg(all(test, feature = "repo-tests"))]
mod t12a_around_target_input_tests;

pub mod extra_projectile_inputs;
pub mod prefab_ranged_extra;
pub(crate) mod predefined_ranged_extra;
#[cfg(all(test, feature = "repo-tests"))]
mod a6_g9g_tidectrl_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t12a_extra_projectile_tests;

pub(crate) mod level_branch_trigger;
#[cfg(all(test, feature = "repo-tests"))]
mod t12b_branch_trigger_tests;

pub(crate) mod after_affecting;
#[cfg(all(test, feature = "repo-tests"))]
mod t13b_after_state_tests;

pub mod operator_attack_slots;
#[cfg(all(test, feature = "repo-tests"))]
mod t13a_operator_attack_slot_tests;

pub mod damage_context;
#[cfg(all(test, feature = "repo-tests"))]
mod t13a_damage_context_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t13b_common_lifecycle_tests;

pub(crate) mod active_buff_lifetime;
#[cfg(all(test, feature = "repo-tests"))]
mod t13b_active_lifetime_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t13a_action_target_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t13a_route_distance_tests;

mod tile_path_cost;
#[cfg(all(test, feature = "repo-tests"))]
mod t13a_tile_move_cost_tests;

pub(crate) mod common_clock;
#[cfg(all(test, feature = "repo-tests"))]
mod t13b_common_clock_tests;

mod tile_path_obstacle;
#[cfg(all(test, feature = "repo-tests"))]
mod t13a_tile_obstacle_tests;

pub(crate) mod active_buff;
#[cfg(all(test, feature = "repo-tests"))]
mod t13b_active_buff_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t13b_active_isolation_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t13a_tile_zero_dirty_tests;

pub(crate) mod active_buff_wait;
#[cfg(all(test, feature = "repo-tests"))]
mod t13b_active_wait_tests;

mod tile_transaction;
#[cfg(all(test, feature = "repo-tests"))]
mod t13a_tile_transaction_tests;

pub(crate) mod standard_cast;
#[cfg(all(test, feature = "repo-tests"))]
mod t13b_standard_cast_tests;

pub(crate) mod ability_start;
#[cfg(all(test, feature = "repo-tests"))]
mod t13b_ability_start_tests;

mod map_passability;
#[cfg(all(test, feature = "repo-tests"))]
mod t13a_map_passability_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t13a_map_obstacle_tests;

pub(crate) mod ability_options;
#[cfg(all(test, feature = "repo-tests"))]
mod t13b_ability_options_tests;

pub(crate) mod ability_audio;
#[cfg(all(test, feature = "repo-tests"))]
mod t13b_ability_audio_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t13a_modifier_cancel_tests;

pub(crate) mod ability_purpose;
#[cfg(all(test, feature = "repo-tests"))]
mod t13b_ability_purpose_tests;

pub(crate) mod standard_event;
#[cfg(all(test, feature = "repo-tests"))]
mod t13b_standard_event_tests;

pub(crate) mod standard_tick;
#[cfg(all(test, feature = "repo-tests"))]
mod t13b_standard_tick_tests;

pub(crate) mod standard_actions;
#[cfg(all(test, feature = "repo-tests"))]
mod t13b_standard_actions_tests;

mod rune_filters;
#[cfg(all(test, feature = "repo-tests"))]
mod t13a_rune_filter_tests;

mod rune_blackboard;
#[cfg(all(test, feature = "repo-tests"))]
mod t13a_level_rune_lookup_tests;

pub(crate) mod ability_context;
#[cfg(all(test, feature = "repo-tests"))]
mod t13b_context_guard_tests;

pub(crate) mod controller_context;
#[cfg(all(test, feature = "repo-tests"))]
mod t13b_controller_context_tests;

pub(crate) mod object_ptr;
#[cfg(all(test, feature = "repo-tests"))]
mod t14b_object_ptr_tests;

mod rune_map_tags;
#[cfg(all(test, feature = "repo-tests"))]
mod t13a_rune_map_tag_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod t14a_rune_compare_tests;

mod global_buff_state;
#[cfg(all(test, feature = "repo-tests"))]
mod t14a_global_buff_state_tests;

pub(crate) mod controller_globals;
#[cfg(all(test, feature = "repo-tests"))]
mod t14b_controller_globals_tests;

mod character_attack;
#[cfg(all(test, feature = "repo-tests"))]
mod t14a_character_attack_tests;

pub(crate) mod buff_actions;
#[cfg(all(test, feature = "repo-tests"))]
mod t14b_buff_actions_tests;

mod character_attack_events;
#[cfg(all(test, feature = "repo-tests"))]
mod t14a_character_attack_events_tests;

pub(crate) mod buff_new;
pub(crate) mod buff_binding;
#[cfg(all(test, feature = "repo-tests"))]
mod t14b_buff_new_tests;

pub(crate) mod buff_container;
#[cfg(all(test, feature = "repo-tests"))]
mod t14b_buff_container_tests;

pub(crate) mod collection_ctor;
#[cfg(all(test, feature = "repo-tests"))]
mod t14b_collection_ctor_tests;

mod buff_reset_header;
#[cfg(all(test, feature = "repo-tests"))]
mod t14b_buff_reset_header_tests;

mod buff_reset_blackboard;
#[cfg(all(test, feature = "repo-tests"))]
mod t14b_buff_reset_blackboard_tests;

mod character_attack_state;
#[cfg(all(test, feature = "repo-tests"))]
mod t15a_character_attack_state_tests;

mod buff_reset_timing;
#[cfg(all(test, feature = "repo-tests"))]
mod t14b_buff_reset_timing_tests;

mod reference_list_growth;
mod global_buff_list;
#[cfg(all(test, feature = "repo-tests"))]
mod t15b_global_list_repair_tests;

mod obscured_int;
mod controller_life;
#[cfg(all(test, feature = "repo-tests"))]
mod t15b_controller_life_tests;

mod list_dict_life;
#[cfg(all(test, feature = "repo-tests"))]
mod t15b_life_dictionary_tests;

mod life_equality;
#[cfg(all(test, feature = "repo-tests"))]
mod t15b_life_equality_tests;

mod life_dictionary_ctor;
#[cfg(all(test, feature = "repo-tests"))]
mod t15b_life_dictionary_ctor_tests;

mod native_managed_object;
#[cfg(all(test, feature = "repo-tests"))]
mod t15b_native_managed_object_tests;

mod controller_dictionary_stage;
#[cfg(all(test, feature = "repo-tests"))]
mod t15b_controller_dictionary_stage_tests;

mod native_gc_slow;
#[cfg(all(test, feature = "repo-tests"))]mod t15b_native_gc_slow_tests;

mod buff_reset_tail;
#[cfg(all(test, feature = "repo-tests"))]mod t15b_buff_reset_tail_tests;

mod buff_modifier;
#[cfg(all(test, feature = "repo-tests"))]mod t15b_buff_modifier_tests;

mod buff_entry;
#[cfg(all(test, feature = "repo-tests"))]mod t16b_buff_entry_tests;

mod blackboard_query;
#[cfg(all(test, feature = "repo-tests"))]mod t16b_blackboard_query_tests;

mod native_floor_int;
#[cfg(all(test, feature = "repo-tests"))]mod t16b_blackboard_integer_tests;

mod unity_object;
mod unit_unity_lifecycle;
#[cfg(all(test, feature = "repo-tests"))]mod unit_unity_lifecycle_tests;
#[cfg(all(test, feature = "repo-tests"))]mod t16b_unity_object_tests;

mod buff_priority;
#[cfg(all(test, feature = "repo-tests"))]mod t16b_buff_priority_tests;

mod buff_load_actions;
#[cfg(all(test, feature = "repo-tests"))]mod t16b_buff_load_actions_tests;

mod native_fp;
mod native_collection_empty;
#[cfg(all(test, feature = "repo-tests"))]mod t16b_priority_auto_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod r2_review_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t18a_attack_group_tests;

mod character_attack_flow;
#[cfg(all(test, feature = "repo-tests"))] mod t18b_attack_control_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod t18b_attack_cadence_tests;

pub mod attack_group;
#[cfg(all(test, feature = "repo-tests"))]
mod t18a_group_sequence_tests;

pub mod selectable_group;
#[cfg(all(test, feature = "repo-tests"))]
mod t18a_selectable_group_tests;

pub mod buff_key_trigger;
#[cfg(all(test, feature = "repo-tests"))] mod t19a_buff_key_trigger_tests;

#[cfg(all(test, feature = "repo-tests"))] mod t19a_selectable_lifecycle_tests;

#[cfg(all(test, feature = "repo-tests"))] mod t19a_group_interrupt_tests;

#[cfg(all(test, feature = "repo-tests"))] mod t19a_skill_child_payload_tests;

pub(crate) mod enemy_skill_projectile;
pub mod skill_no_level;

pub mod talent_misc;

pub mod talent_small_a;
pub mod talent_small_c;

pub mod enemy_casting_buff;
pub(crate) mod enemy_global_unique_environment_hosts;
pub(crate) mod enemy_cast_targets_hosts;
pub(crate) mod enemy_hold_body_hosts;
#[cfg(all(test, feature = "repo-tests"))]
#[path="../../ak_game/tests/support/text_enemy_global_unique_cross.rs"]
mod enemy_global_unique_cross_tests;
pub mod enemy_casting_animation_sequence_hosts;
pub mod enemy_attack_animation_multihit_hosts;
pub mod enemy_attack_payload_hosts;
pub mod enemy_headshot_payload_hosts;
pub mod enemy_toggle_checkers;
pub(crate) mod enemy_casting_card;
pub(crate) mod roguelike_game_mode;
pub(crate) mod enemy_casting_cleanup;
pub(crate) mod enemy_casting_rope;
pub(crate) mod enemy_element_block_nodes;
pub(crate) mod enemy_casting_steal;
pub(crate) mod enemy_casting_sui;
pub(crate) mod enemy_casting_trace;
pub(crate) mod enemy_casting_complex;
pub(crate) mod enemy_casting_bridge;
pub(crate) mod enemy_casting_trigger;

pub(crate) mod enemy_casting_line;

pub(crate) mod enemy_casting_move;

pub(crate) mod enemy_casting_tile;
pub(crate) mod enemy_tile_cast_deployment_hosts;
pub(crate) mod enemy_tile_spatial_tokens;
pub mod enemy_tile_spatial_nodes;

pub(crate) mod enemy_casting_transport;

pub(crate) mod enemy_casting_nodes;
pub mod enemy_environment_tile_condition_hosts;
pub(crate) mod enemy_casting_seal;
pub(crate) mod enemy_casting_adjacent;
pub(crate) mod enemy_casting_end;
pub(crate) mod enemy_casting_side;
pub(crate) mod enemy_casting_tokens;

pub(crate) mod enemy_casting_component;
pub(crate) mod enemy_reborn_lifecycle;

pub(crate) mod enemy_casting_lazy;

pub(crate) mod enemy_casting_extra;

#[cfg(all(test, feature = "repo-tests"))]
mod enemy_casting_finish_text;

pub mod relic_buff_lifecycle;

pub mod relic_global_remaining;

#[cfg(all(test, feature = "repo-tests"))]
mod enemy_stage_fixes_tests;

pub(crate) mod enemy_stage_abilities;

pub mod relic_global_remaining_spatial;

pub mod relic_global_remaining_events;
pub mod relic_global_remaining_conditions;

pub mod relic_dynamic_abilities;

pub mod enemy_passive_blackboard;

pub mod enemy_global_aura_runtime;
pub(crate) mod operator_mode_aura;
pub mod enemy_projectile_talents;

pub mod module_runtime_modes;
pub mod module_runtime_skill_modes;
pub mod module_runtime_effects;

pub mod module_runtime_wave53;
pub mod module_runtime_wave54;
pub mod module_runtime_wave54_modes;
pub mod module_runtime_wave54_goal;
pub mod module_runtime_wave54_irene;
pub mod module_runtime_wave54_shadow;
pub mod module_runtime_wave54_phoenix;
pub mod module_runtime_wave54_rosmon;
pub mod module_runtime_wave54_sandbox;
pub mod module_runtime_wave54_remaining;
pub mod module_runtime_wave53_talents;
pub mod module_runtime_wave53_groups;
pub mod module_runtime_wave53_modes;

pub mod enemy_ability_groups;

pub mod enemy_special_ranged_hosts;
pub mod enemy_projectile_payload_hosts;

pub mod enemy_casting_owner_action_hosts;
pub mod enemy_template_summon_action_hosts;

pub mod enemy_attack_context_hosts;
mod enemy_attack_spatial_timing_payload_hosts;

pub mod enemy_passive_attachment_appearance_hosts;

pub mod enemy_element_attack_payload_hosts;
pub mod filter_buff_checker;
pub mod global_buff_data;

pub mod enemy_damage_acceptance_defense_hosts;
pub mod enemy_attack_multitarget_mode_payload_hosts;

mod enemy_attack_board_scale_hosts;
pub mod predefined_summon;
pub(crate) mod scheduler_enemy_data;
pub(crate) mod rune_class_registry;
mod predefined_combat;
/// A6 g9j: talent RangedAttack cast by TriggerAbilityUseSelectorMergeBB.
pub mod talent_selector_cast;
mod predefined_animated;
mod three_part_oneshot;
mod unit_data_flow;
mod ep_modifier_events;
mod creep_tile_log;
#[cfg(all(test, feature = "repo-tests"))]
mod g4_creep_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod a6_g4_selective_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod a6_s23_module_talent_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod p3_case1_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod census_rescue_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod attach_gate_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod attack_count_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod enemy_attr_rows_probe_tests;
pub(crate) mod selector_rest_post_sort;
#[cfg(all(test, feature = "repo-tests"))]
mod a6_g9b_owner_action_slot_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod a6_g5b_owner_heal_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod a6_g9j_radian_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod a7_family_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod a6_smephi_heal_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod a6_g9d_fixed_time_slot_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod a6_g9f_rgcssm_switch_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod a6_g9i_dychss_tests;
mod tile_blackboard_nodes;
pub mod session;
pub mod battle_stats;
pub mod extra_skill;
pub mod device_work;
pub mod side_any;
pub mod fan_buff;
pub mod fan_only;
pub mod unit_rules;
pub mod range_buffs;
pub mod operator_buffs;
pub mod fan_templates;
pub mod finish_rules;
pub mod faction_tiles;
pub mod act27_environment;
mod act44_environment;
pub mod native_card_cost;
pub mod native_card_misc;
mod native_card_placement;
mod native_display_range;
#[cfg(all(test, feature = "repo-tests"))]mod native_card_placement_tests;
mod act44_environment_battle;
mod act27_environment_battle;
pub mod card_respawn_timer;
pub mod faction_entities;
pub mod faction_buffs;
#[cfg(all(test, feature = "repo-tests"))]
mod deterministic_tick_tests;

pub mod native_component_source;
mod token_native_roots;

#[cfg(all(test, feature = "repo-tests"))]
mod act46_environment_battle_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod character_skill_buff_event_tests;

#[cfg(all(test, feature = "repo-tests"))]
mod enemy_duo_ranged_tests;

pub mod g6_passive_hosts;

#[cfg(all(test, feature = "repo-tests"))]
mod g6_passive_hosts_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod g6b_condtr_tests;
#[cfg(all(test, feature = "repo-tests"))]
mod a6_g6c_lpeopl_tests;
