//! [STUB GlobalBuff/BuffTemplateNodes] Literal finite and event-driven relics.
use crate::{
    nodes::{Ev, Graph, Op},
    relic::Bb,
};
use std::sync::Arc;
pub fn supports(key: &str) -> bool {
    matches!(
        key,
        "take_damage_via_max_hp_blocked[magic]" | "enemy_def_up[down_when_take_dmg]"
            | "rogue_2_attr_up[limited]"
            | "rogue_2_attr_up[limited][effect]"
            | "character_take_cost_back"
            | "character_trigger_heal_limit_time"
            | "rogue_5_lose_hp_limit_time"
            | "rogue_4_special_hand[pair]"
            | "enemy_damage_resistance[inf]"
            | "rogue_3_relic_fight_31"
            | "enemy_feared_after_first_damage"
            | "rogue_5_enemy_speed_random_change[global]"
            | "rogue_5_character_respawn_self[when_finished]"
            | "rogue_5_character_sp_zone_attri_up"
            | "rogue_5_character_random_sp_modify[global]"
            | "rogue_5_character_recover_cost_withdraw"
            | "rogue_5_character_respawn_time_scale[in_dygmny]"
            | "rogue_5_trigger_damage[exclude_dygmny_tile]"
            | "rogue_5_trap_rgdysm_dead_log"
            | "rogue_5_enemy_minus_magic_resistance[take_damage]"
            | "rogue_5_deploy_direction_buff"
            | "rogue_5_skill_finish_push_enemy"
            | "rogue_5_skill_start_drag_enemy"
            | "rogue_5_last_character_get_buff"
            | "rogue_5_enemy_killed_recover_cost"
    )
}
pub fn compile(key: &str, bb: &Bb) -> Option<Arc<Graph>> {
    if !supports(key) {
        return None;
    }
    let mut g = Graph::default();
    for event in [
        Ev::BuffStart,
        Ev::BuffFinish,
        Ev::BuffTrigger,
        Ev::BeforeAttack,
        Ev::AfterOutputDamage,
        Ev::TakeDamage,
        Ev::OwnerKilled,
        Ev::OwnerFinish,
        Ev::SkillStart,
        Ev::SkillFinish,
        Ev::TargetKilled,
    ] {
        g.events.push((
            event,
            vec![Op::RelicEvent {
                key: key.into(),
                bb: bb.clone(),
                event,
            }],
        ));
    }
    let period = bb.num("interval").unwrap_or(1.0);
    g.trigger = Some((
        crate::fp::Fp::from_data(period),
        crate::fp::Fp::from_data(period),
    ));
    Some(Arc::new(g))
}

pub fn validate(key: &str, bb: &Bb) -> Result<(), String> {
    let required: &[&str] = match key {
        "take_damage_via_max_hp_blocked[magic]"=> &["hp_ratio"],
        "enemy_def_up[down_when_take_dmg]" => &["def", "def_down[stack].def", "max_stack_count"],
        "rogue_2_attr_up[limited]" | "rogue_2_attr_up[limited][effect]" => {
            &["duration", "atk", "def", "block_cnt", "attack_speed"]
        }
        "character_trigger_heal_limit_time" | "rogue_5_lose_hp_limit_time" => {
            &["hp_ratio", "duration"]
        }
        "enemy_damage_resistance[inf]" => &["damage_resistance"],
        "rogue_3_relic_fight_31" => &["cold"],
        "enemy_feared_after_first_damage" => &["fear"],
        "rogue_5_enemy_killed_recover_cost" => &["cost"],
        "rogue_5_enemy_minus_magic_resistance[take_damage]" => {
            &["magic_resistance", "max_stack_cnt"]
        }
        "rogue_5_deploy_direction_buff" => &["direction", "attack_speed"],
        "rogue_5_skill_finish_push_enemy" | "rogue_5_skill_start_drag_enemy" => &["force"],
        "rogue_4_special_hand[pair]" => &["max_stack_cnt_override"],
        "rogue_5_last_character_get_buff" => &["atk", "max_hp", "attack_speed", "sp"],
        "rogue_5_character_respawn_time_scale[in_dygmny]" => &["respawn_time"],
        "rogue_5_character_recover_cost_withdraw" => &["withdraw_cost_recover_ratio"],
        "rogue_1_encore_life_point_deck_buff" => &["value", "life_point"],
        "rogue_6_relic_inventory_cost" => &["value", "cnt"],
        "rogue_5_enemy_speed_random_change[global]" => &[
            "prob",
            "interval",
            "rogue_5_enemy_speed_random_change[up].move_speed",
            "rogue_5_enemy_speed_random_change[down].move_speed",
        ],
        "rogue_5_character_random_sp_modify[global]" => &[
            "prob",
            "interval",
            "rogue_5_character_random_sp_modify[gain].sp",
            "rogue_5_character_random_sp_modify[lose].sp",
        ],
        "rogue_5_trigger_damage[exclude_dygmny_tile]" => &["value"],
        _ => &[],
    };
    for &k in required {
        if bb.num(k).is_none() {
            return Err(format!("{key}: blackboard {k} missing"));
        }
    }
    Ok(())
}

pub fn host_supports(key: &str) -> bool {
    matches!(
        key,
        "rogue_1_encore_first_life_point_reduce"
            | "rogue_1_encore_life_point_deck_buff"
            | "rogue_6_relic_inventory_cost"
            | "rogue_6_medic_book_2_mark"
            | "rogue_5_enemy_speed_random_change[global]"
            | "rogue_5_character_random_sp_modify[global]"
            | "rogue_5_trigger_damage[exclude_dygmny_tile]"
    )
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        buff::SourceKind,
        fp::Fp,
        relic::{self, Effect, Resolution, Row},
    };
    use serde_json::json;
    #[test]
    fn finite_effect_requires_real_duration() {
        let make = |bb| Row {
            source: SourceKind::Relic,
            owner: "limited".into(),
            key: "global_buff_normal".into(),
            layer: 1,
            bb: Bb::parse(&bb).unwrap(),
        };
        let bb = json!({"key":"rogue_2_attr_up[limited]","duration":10.,"atk":0.,"def":0.,"block_cnt":0.,"attack_speed":40.});
        let Resolution::Applied(Effect::Global { buffs, .. }) = relic::compile(&make(bb.clone()))
        else {
            panic!("finite compile")
        };
        assert_eq!(buffs[0].life, Some(Fp::from_int(10)));
        let mut missing = bb;
        missing.as_object_mut().unwrap().remove("duration");
        assert!(matches!(
            relic::compile(&make(missing)),
            Resolution::Refused(_)
        ));
    }
}
