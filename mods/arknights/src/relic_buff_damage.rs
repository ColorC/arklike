//! [STUB GlobalBuff damage/heal/element nodes] Literal effects from relic
//! usage text and the original blackboard. No battle observations are used.
use crate::{
    nodes::{Ev, Graph, Op},
    relic::Bb,
};
use std::sync::Arc;

pub fn supports(key: &str) -> bool {
    matches!(
        key,
        "damage_block_once"
            | "damage_resistance_by_source_in_attack_range"
            | "damage_via_cur_hp_ratio[magic]"
            | "enemy_first_damage_down"
            | "enemy_shchmr_reborn_damage"
            | "extra_damage_to_low_hp[pure]"
            | "extra_magic_damage[filter_tag]"
            | "rogue_1_damage_scale_by_distance"
            | "rogue_2_damage_block[stack]"
            | "rogue_3_DamageScale[ViaTargetHPRatio]"
            | "rogue_3_dmgPenetrate[filter_tag]"
            | "rogue_3_relic_book_5"
            | "rogue_3_relic_book_7"
            | "rogue_4_extra_aoe_damage[hand]"
            | "rogue_5_enemy_damage_scale_by_distance"
            | "rogue_5_next_atk_up[evade_or_block]"
            | "rogue_6_char_first_damage"
            | "rogue_6_char_shield_damage_scale"
            | "rogue_6_damage_scale_by_distance"
            | "rogue_6_enemy_blocked_damage_scale"
            | "rogue_6_shield_hp_ratio"
            | "heal_scale"
            | "damage_scale[ep]"
            | "element_resistance"
            | "first_deploy_char_element_damage_resistance"
            | "modify_sp[take_ep_damage]"
            | "rogue_3_chargeSP[GetHealed]"
            | "rogue_1_enable_es_modifier_flag"
            | "rogue_1_damage_via_es"
    )
}
pub fn compile(key: &str, bb: &Bb) -> Result<Option<Arc<Graph>>, String> {
    if !supports(key) {
        return Ok(None);
    }
    let required: &[&str] = match key {
        "heal_scale" => &["heal_scale"],
        "damage_scale[ep]" => &["ep_damage_scale"],
        "element_resistance" | "first_deploy_char_element_damage_resistance" => {
            &["ep_damage_resistance"]
        }
        "modify_sp[take_ep_damage]" | "rogue_3_chargeSP[GetHealed]" => &["sp"],
        "rogue_1_enable_es_modifier_flag" => &["max_es_ratio"],
        "rogue_1_damage_via_es" => &["atk_scale"],
        "damage_block_once" | "rogue_2_damage_block[stack]" => &[],
        "damage_resistance_by_source_in_attack_range"
        | "enemy_first_damage_down"
        | "rogue_6_enemy_blocked_damage_scale" => &["damage_resistance"],
        "damage_via_cur_hp_ratio[magic]"
        | "extra_damage_to_low_hp[pure]"
        | "rogue_6_shield_hp_ratio" => &["hp_ratio"],
        "enemy_shchmr_reborn_damage"
        | "rogue_5_next_atk_up[evade_or_block]"
        | "rogue_6_char_first_damage"
        | "rogue_6_char_shield_damage_scale" => &["damage_scale"],
        "extra_magic_damage[filter_tag]" => &["atk_scale"],
        "rogue_1_damage_scale_by_distance"
        | "rogue_5_enemy_damage_scale_by_distance"
        | "rogue_6_damage_scale_by_distance" => &["min_dist", "max_dist", "damage_scale"],
        "rogue_3_DamageScale[ViaTargetHPRatio]" => &[
            "min_hp_ratio",
            "max_hp_ratio",
            "min_add_on_scale",
            "max_add_on_scale",
        ],
        "rogue_3_dmgPenetrate[filter_tag]" => {
            &["def_penetrate", "magic_resist_penetrate", "sluggish"]
        }
        "rogue_3_relic_book_5" => &["damage_resistance_factor", "max_value"],
        "rogue_3_relic_book_7" => &["damage_scale_factor", "damage_scale_base", "max_value"],
        "rogue_4_extra_aoe_damage[hand]" => &["prob", "atk_scale", "range_radius"],
        _ => unreachable!(),
    };
    for k in required {
        if bb.num(k).is_none() {
            return Err(format!("{key}: blackboard {k} missing"));
        }
    }
    if matches!(
        key,
        "extra_magic_damage[filter_tag]" | "rogue_3_dmgPenetrate[filter_tag]"
    ) && bb.text("tag").is_none()
    {
        return Err(format!("{key}: tag missing"));
    }
    if key.contains("damage_scale_by_distance") && bb.num("max_dist") <= bb.num("min_dist") {
        return Err(format!("{key}: distance interval invalid"));
    }
    if key == "rogue_3_DamageScale[ViaTargetHPRatio]"
        && bb.num("max_hp_ratio") == bb.num("min_hp_ratio")
    {
        return Err(format!("{key}: HP interval invalid"));
    }
    let mut g = Graph::default();
    for ev in [
        Ev::BuffStart,
        Ev::BuffFinish,
        Ev::ApplyingModifier,
        Ev::AppliedModifier,
        Ev::OutputDamage,
        Ev::TakeDamage,
        Ev::AfterOutputDamage,
        Ev::EvadeDamage,
        Ev::BeforeTrySetHpZero,
    ] {
        g.events.push((
            ev,
            vec![Op::RelicEvent {
                key: key.into(),
                bb: bb.clone(),
                event: ev,
            }],
        ));
    }
    Ok(Some(Arc::new(g)))
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn missing_packet_values_are_errors() {
        for k in [
            "heal_scale",
            "damage_scale[ep]",
            "element_resistance",
            "modify_sp[take_ep_damage]",
        ] {
            assert!(compile(k, &Bb::default()).is_err());
        }
        assert!(compile("unhandled_damage_node", &Bb::default())
            .unwrap()
            .is_none());
    }
}
