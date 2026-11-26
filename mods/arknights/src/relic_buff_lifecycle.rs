//! [STUB BuffTemplateNodes] Relic lifecycle effects from item usage and BB.
use crate::{
    nodes::{Ev, Graph, Op},
    relic::Bb,
};
use std::sync::Arc;

pub fn supports(key: &str) -> bool {
    matches!(
        key,
        "atk_up_on_skill_start"
            | "atk_up_on_skill_start[stacked]"
            | "rogue_2_sp_recovery_up[stack]"
            | "rogue_4_pioneer_hand[skill]"
            | "charge_sp_when_first_skill_end"
            | "rogue_6_sp_skill_end"
            | "shield_on_skill_start"
            | "rogue_6_char_skill_add_cost"
            | "rogue_5_atk_up_when_skill_start_finish"
            | "rogue_5_atk_up_when_skill_start[global]"
            | "rogue_5_relic_farmer_6[modify_sp]"
            | "rogue_6_char_kill_add_sp"
            | "rogue_3_levitate[castSkill]"
            | "rogue_5_extra_aoe_damage[skill_start]"
            | "ensure_block"
            | "kill_enemy_to_add_cost"
            | "rogue_3_decreaseDeployCost"
            | "stun_on_reach_exit"
            | "damage_on_reach_exit"
            | "add_sp_on_reach_exit"
            | "damage_resistance[stun&cold&frozen]"
            | "rogue_3_extraDamage[afterAttack]"
            | "rogue_3_hostAtkUp"
            | "rogue_3_relic_book_9"
            | "rogue_3_relic_fight_34"
            | "rogue_3_respwanSpeedUp"
            | "rogue_4_log_final_locate"
            | "rogue_3_enemy_get_damage[levitate]"
            | "rogue_3_enemy_get_damage[MassLoss]"
            | "rogue_4_enemy_weak[levitate]"
            | "rogue_4_enemy_weak[MassLoss]"
            | "rogue_4_enemy_weak[unbalance]"
            | "rogue_5_character_cost_damage"
            | "rogue_6_char_loss_hp"
            | "rogue_5_enemy_fear_blocked_first"
            | "rogue_5_get_atk_when_blocked[stack]"
            | "rogue_5_attri_down[unbalance]"
            | "enemy_finish_aoe_cold_enemy"
            | "rogue_6_shield_when_attack"
            | "rogue_6_take_off_damage"
            | "rogue_6_land_damage"
            | "rogue_6_ep_dark_fix"
            | "rogue_6_ep_fire_fix"
            | "rogue_6_ep_sanity_fix"
            | "rogue_6_ep_water_fix"
            | "rogue_6_ep_anger_fix"
    )
}
pub fn compile(key: &str, bb: &Bb) -> Result<Option<Arc<Graph>>, String> {
    if !supports(key) {
        return Ok(None);
    }
    let required: &[&str] = match key {
        "atk_up_on_skill_start" | "rogue_5_atk_up_when_skill_start[global]" => &["atk", "duration"],
        "atk_up_on_skill_start[stacked]" => &["atk", "max_stack_cnt"],
        "rogue_2_sp_recovery_up[stack]" => &["sp_recovery_per_sec", "max_stack_cnt"],
        "rogue_4_pioneer_hand[skill]" => &["atk", "def", "max_stack_cnt"],
        "charge_sp_when_first_skill_end"
        | "rogue_6_sp_skill_end"
        | "rogue_5_relic_farmer_6[modify_sp]"
        | "rogue_6_char_kill_add_sp" => &["sp"],
        "shield_on_skill_start" => &["hp_ratio", "duration"],
        "rogue_6_char_skill_add_cost" => &["cost"],
        "rogue_5_atk_up_when_skill_start_finish" => &["atk"],
        "rogue_3_levitate[castSkill]" => &["levitate_duration"],
        "rogue_5_extra_aoe_damage[skill_start]" => &["atk_scale"],
        "kill_enemy_to_add_cost" => &["cost"],
        "rogue_3_decreaseDeployCost"
        | "rogue_3_extraDamage[afterAttack]"
        | "rogue_3_enemy_get_damage[levitate]"
        | "rogue_3_enemy_get_damage[MassLoss]" => &["value"],
        "stun_on_reach_exit" => &["stun"],
        "damage_on_reach_exit" => &["damage"],
        "add_sp_on_reach_exit" => &["sp"],
        "damage_resistance[stun&cold&frozen]" => &["damage_resistance"],
        "rogue_3_hostAtkUp" => &["atk"],
        "rogue_3_relic_book_9" => &["respawn_time_factor", "min_value"],
        "rogue_3_relic_fight_34" => &[
            "atk",
            "one_minus_status_resistance",
            "status_resistance[limit]",
        ],
        "rogue_3_respwanSpeedUp" => &["remaining_respawn_time"],
        "rogue_4_enemy_weak[levitate]"
        | "rogue_4_enemy_weak[MassLoss]"
        | "rogue_4_enemy_weak[unbalance]" => &["damage_scale", "weak[limit]"],
        "rogue_5_character_cost_damage" => &["atk_scale", "cost_stun", "stun"],
        "rogue_6_char_loss_hp" => &["hp_ratio"],
        "rogue_5_enemy_fear_blocked_first" => &["fear"],
        "rogue_5_get_atk_when_blocked[stack]" => &["each_atk", "max_stack_cnt"],
        "rogue_5_attri_down[unbalance]" => &["def", "magic_resistance", "weak[limit]"],
        "enemy_finish_aoe_cold_enemy" => &["cold"],
        "rogue_6_shield_when_attack" => &["value", "add_shield"],
        "rogue_6_take_off_damage" => &["atk_scale"],
        "rogue_6_land_damage" => &["atk_scale", "stun"],
        "rogue_6_ep_dark_fix" => &["damage_scale", "atk"],
        "rogue_6_ep_fire_fix" => &["damage_scale", "magic_resistance"],
        "rogue_6_ep_sanity_fix" => &["damage_scale", "damage", "interval"],
        "rogue_6_ep_water_fix" => &["damage", "interval", "trig_cnt", "def"],
        "rogue_6_ep_anger_fix" => &["attack_speed"],
        _ => &[],
    };
    for field in required {
        if bb.num(field).is_none() {
            return Err(format!("{key}: blackboard {field} missing"));
        }
    }
    let mut graph = Graph::default();
    for event in [
        Ev::BuffStart,
        Ev::BuffFinish,
        Ev::SkillStart,
        Ev::SkillFinish,
        Ev::TakeDamage,
        // [STUB BuffTemplateNodes] Literal deployment effects are attached
        // before Unit.PostBorn, after Entity.OnBorn has already happened.
        Ev::OwnerPostBorn,
        Ev::OwnerKilled,
        Ev::OwnerReachExit,
        Ev::OwnerBlockeeChanged,
        Ev::TargetKilled,
    ] {
        graph.events.push((
            event,
            vec![Op::RelicEvent {
                key: key.into(),
                bb: bb.clone(),
                event,
            }],
        ));
    }
    Ok(Some(Arc::new(graph)))
}
