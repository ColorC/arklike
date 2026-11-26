//! Rule modules. Each file is one rule family operating on `Battle`.
pub(crate) mod enemy_slot_clock;
pub(crate) mod enemy_passive_templates;
mod enemy_element_attack_payload_hosts;
mod enemy_attack_payload_hosts;
mod enemy_hold_body_hosts;
mod enemy_environment_tile_condition_hosts;
mod enemy_toggle_checkers;
mod enemy_toggle_environment;
pub(crate) mod enemy_passive_event_hosts;
mod enemy_damage_event_hosts;
mod g6_passive_hosts;
mod enemy_modifier_damage_event_hosts;
mod enemy_buff_lifecycle_hosts;
mod fan_only;
mod enemy_route_movement_lifecycle_hosts;
mod enemy_target_range_selector_hosts;
pub mod buffs;
pub mod combat;
pub mod equipment_runtime;
pub(crate) mod module_runtime_effects;
pub(crate) mod module_runtime_wave53;
pub(crate) mod module_runtime_wave54;
pub(crate) mod module_runtime_wave54_modes;
pub(crate) mod module_runtime_wave54_goal;
mod module_runtime_wave54_irene;
mod module_runtime_wave54_shadow;
mod module_runtime_wave54_phoenix;
mod module_runtime_wave54_rosmon;
mod module_runtime_wave54_sandbox;
mod module_runtime_wave54_remaining;
pub mod trait_support;
pub mod trait_combat;
mod mystic_charge;
pub(crate) mod trait_summon;
pub(crate) mod cammou_funnel;
pub mod components;
pub(crate) mod enemy_aura_runtime;
pub mod damage;
pub mod cond;
pub mod deploy;
pub mod element;
pub mod enemy_fsm;
pub mod events;
pub mod movement;
pub mod nodes;
pub mod opcc;
pub mod projectile;
mod projectile_stop_buffs;
pub mod random_k3;
pub mod relics;
pub(crate) mod relic_remaining;
pub(crate) mod relic_remaining_layers;
pub(crate) mod relic_remaining_misc;
pub(crate) mod relic_remaining_assets;
pub mod scheduler;
pub mod sched_k2;
pub mod skills;
pub(crate) mod passive;
pub mod ammo;
pub(crate) mod burst_attack;
pub(crate) mod ammo_tokens;
pub mod healing_skill;
pub mod instant_damage;
pub(crate) mod instant_damage_remaining;
pub(crate) mod replacement_remaining;
pub(crate) mod next_attack_extra;
pub(crate) mod next_attack_range;
pub(crate) mod talent_probability_cost;
pub(crate) mod talent_passive_buff;
pub(crate) mod talent_aura;
pub(crate) mod talent_global_aura;
pub(crate) mod talent_passive_tokens;
pub(crate) mod instant_damage_extra;
pub(crate) mod instant_damage_special;
mod multi_target;
pub(crate) mod area_lifetime;
mod area_defense;
mod area_trap;
mod area_support;
pub(crate) mod area_mode;
mod prefab_active_buff;
pub(crate) mod prefab_active_wz;
mod prefab_active_wz_support;
pub(crate) mod prefab_active_tv_core;
pub(crate) mod prefab_active_tv_attack;
pub(crate) mod prefab_active_tv_support;
pub(crate) mod prefab_active_tv_tokens;

mod prefab_active_wz_funnel;
pub(crate) mod prefab_active_lp_core;
pub(crate) mod prefab_active_lp_special;
pub(crate) mod prefab_active_lp_attack;
pub(crate) mod prefab_active_lp_support;
pub(crate) mod prefab_active_extra;
pub(crate) mod prefab_active_clauses;
pub(crate) mod prefab_active_attack;
pub(crate) mod prefab_active_support;
pub(crate) mod prefab_active_talent;
pub(crate) mod prefab_active_field;
pub(crate) mod prefab_active_duration;
pub(crate) mod prefab_active_cooperation;
pub(crate) mod prefab_active_recovery;
pub(crate) mod prefab_active_brand;
pub(crate) mod prefab_active_hunter;
pub(crate) mod prefab_active_terrain;
pub(crate) mod area_funnel;
pub mod crowd_control;
pub mod crowd_displacement;
pub mod crowd_summons;
pub mod crowd_special;
mod healing_modes;
mod healing_special;
mod target_skill;
pub(crate) mod prefab_target_cast;
pub(crate) mod prefab_target_cast_element;
pub(crate) mod prefab_target_cast_tokens;
pub(crate) mod group_skill;
pub mod talent;

pub mod facing;
pub mod motion;
pub mod tiles;
pub mod map_rng;

pub mod controller_tick;
pub mod tiles_cast;
mod tiles_creep;
mod tiles_extra;

pub mod common_ability;
pub(crate) mod native_sequence_lane;

mod active_buff;
mod enemy_active_buff;
mod enemy_energy_buff_hosts;

mod map_passability;

pub(crate) mod ability_context;

pub(crate) mod controller_globals;

pub(crate) mod buff_actions;

mod buff_new;

mod buff_container;

mod collection_ctor;

mod buff_reset_header;

mod buff_reset_blackboard;

mod buff_reset_timing;

mod controller_life;

mod buff_reset_tail;

mod buff_modifier;

mod buff_entry;

mod blackboard_query;

mod unity_object;

mod buff_priority;

mod buff_load_actions;

mod native_fp;
mod native_collection_empty;

pub(crate) mod prefab_ability_group;
pub(crate) mod prefab_ranged_extra;
pub(crate) mod prefab_around_target;
pub(crate) mod prefab_other_lz;
pub(crate) mod prefab_other_lz_tokens;
pub(crate) mod prefab_other_lz_attacks;
pub(crate) mod prefab_other_ak;
pub(crate) mod skill_other_remaining;
pub(crate) mod skill_other_dependencies;
pub(crate) mod skill_other_modes;
pub(crate) mod prefab_other_ak_support;
pub(crate) mod prefab_other_ak_attack;
pub(crate) mod prefab_other_ak_moves;
pub(crate) mod prefab_other_ak_tokens;
pub(crate) mod prefab_other_ak_social;
pub(crate) mod prefab_other_ak_modes;
pub(crate) mod skill_no_level;

pub(crate) mod talent_misc;

pub(crate) mod talent_small_a;
pub(crate) mod talent_small_c;
pub(crate) mod talent_small_b;

pub(crate) mod enemy_casting_buff;
mod enemy_empty_animated;
mod enemy_casting_card;
mod enemy_casting_cleanup;
mod enemy_casting_rope;
mod enemy_element_block_nodes;
mod enemy_casting_steal;
pub(crate) mod enemy_casting_sui;
pub(crate) mod enemy_casting_trace;
pub(crate) mod enemy_casting_late;
pub(crate) mod enemy_casting_complex;
pub(crate) mod enemy_template_summon_action_hosts;
mod enemy_casting_bridge;
pub(crate) mod relic_buff_events;
pub(crate) mod relic_buff_damage;
pub(crate) mod relic_buff_events_context;
pub(crate) mod relic_buff_events_cards;

pub(crate) mod enemy_casting_line;

pub(crate) mod enemy_casting_move;

pub(crate) mod enemy_casting_tile;
mod enemy_tile_cast_deployment_hosts;
mod enemy_tile_spatial_nodes;

pub(crate) mod enemy_casting_transport;

pub(crate) mod enemy_casting_nodes;
pub(crate) mod enemy_casting_seal;
pub(crate) mod enemy_casting_adjacent;
pub(crate) mod enemy_casting_end;
pub(crate) mod enemy_casting_side;
pub(crate) mod enemy_casting_tokens;

pub(crate) mod enemy_casting_component;

pub(crate) mod enemy_casting_lazy;

pub(crate) mod enemy_casting_extra;

pub(crate) mod relic_buff_lifecycle;
pub(crate) mod equipment_talent_hosts;
pub(crate) mod equipment_next;
pub(crate) mod equipment_wave46;
pub(crate) mod equipment_wave47;
pub(crate) mod equipment_wave48_a;
pub(crate) mod equipment_wave48_c;
pub(crate) mod equipment_wave48_b;
pub(crate) mod equipment_native_helpers;
mod equipment_native_conditions_remaining;
pub(crate) mod equipment_talent_extensions;
pub(crate) mod equipment_talent_damage;
pub(crate) mod equipment_talent_lifecycle;
pub(crate) mod equipment_token_hosts;
pub(crate) mod equipment_attack_hosts;
pub(crate) mod equipment_projectile_hosts;
pub(crate) mod equipment_mode_hosts;
pub(crate) mod equipment_mode_remaining;
pub(crate) mod equipment_trait_hosts;
pub(crate) mod equipment_family_hosts;
pub(crate) mod equipment_charge_hosts;

pub(crate) mod relic_global_remaining;

pub(crate) mod relic_global_remaining_spatial;

pub(crate) mod relic_global_remaining_events;
pub(crate) mod relic_global_remaining_hosts;

pub(crate) mod relic_dynamic_abilities;

pub(crate) mod relic_dynamic_events;

pub(crate) mod enemy_passive_blackboard;
pub(crate) mod enemy_owner_buff_hosts;

pub(crate) mod enemy_global_aura_runtime;
pub(crate) mod talent_selector_cast;
pub(crate) mod predefined_ranged_extra;
pub(crate) mod operator_mode_aura;
pub(crate) mod enemy_projectile_talents;

pub(crate) mod enemy_special_ranged_hosts;

mod enemy_casting_owner_action_hosts;

pub mod enemy_attack_context_hosts;
mod enemy_projectile_payload_hosts;
mod enemy_headshot_payload_hosts;

mod enemy_casting_animation_sequence_hosts;
mod enemy_passive_attachment_appearance_hosts;
mod enemy_bounce_physics_hosts;

mod enemy_damage_acceptance_defense_hosts;
mod talent_effects;
pub mod enemy_attack_multitarget_mode_payload_hosts;

pub(crate) mod skill_clock;
pub(crate) mod operator_attack_cast;
