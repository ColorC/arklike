//! [STUB GlobalBuff/Buff.OnTrigger] Literal relic buff events. Timer fields
//! come from the original globalbuffs binding, not from battle observations.
use crate::{
    fp::Fp,
    nodes::{self, Ev, Graph},
    relic::Bb,
};
use serde_json::Value;
use std::sync::{Arc, OnceLock};

const TEMPLATES: &[&str] = &[
    "add_remaining_ammo_by_max_ratio",
    "ammo_skill_start_attri_up",
    "atk_up_when_atk_in_ammo_skill_state",
    "attr_up_on_trigger[def&mag_resist]",
    "attri_up_filter_level_cost",
    "first_deploy_char_attri_up",
    "max_hp_up_by_build_cnt",
    "modify_sp[attack_or_damage]",
    "periodic_damage[stun&frozen&unmovable]",
    "rogue4_modify_fragment_carry_char_attrib[atk]",
    "rogue_1_attack_up_after_skill",
    "rogue_2_atk_up_on_output_damage",
    "rogue_2_camouflage",
    "rogue_2_ensure_block",
    "rogue_2_hp_ratio_to_attr_add[atk]",
    "rogue_2_hp_ratio_to_attr_add[attack_speed]",
    "rogue_2_relic_fight_150",
    "rogue_3_bornShield[via_MaxHp]",
    "rogue_3_createBuffInRange[atk]",
    "rogue_3_createBuffInRange[atk_speed]",
    "rogue_3_damage_block[stack]",
    "rogue_3_enemy_lighter_while_mass_loss",
    "rogue_3_enemy_silence[MassLoss]",
    "rogue_3_enemy_silence[levitate]",
    "rogue_3_enemy_weak[MassLoss]",
    "rogue_3_enemy_weak[levitate]",
    "rogue_3_increaseMaxHP[shield]",
    "rogue_3_lossHP",
    "rogue_3_relic_book_3",
    "rogue_3_relic_fight_27",
    "rogue_3_relic_hand_4",
    "rogue_4_inherit_skzams_hp",
    "rogue_4_relic_encounter_5",
    "rogue_4_special_hand[time]",
    "rogue_5_aoe_fear_via_hp_ratio",
    "rogue_5_attack_speed_up_not_in_skill",
    "rogue_5_attri_up_count_deploy",
    "rogue_5_attri_up_count_deploy[unique]",
    "rogue_5_buff_when_get_abnormal_flag",
    "rogue_5_candle_holder_common_buff[stack]",
    "rogue_5_damage_after_max_cost[global]",
    "rogue_5_deck_buff_attri_up[global]",
    "rogue_5_deck_buff_attri_up_right[global]",
    "rogue_5_deck_buff_left_add[global]",
    "rogue_5_deck_buff_right_add[global]",
    "rogue_5_finalDefense[end_tile]",
    "rogue_5_limit_game_time",
    "rogue_5_lose_sp_limit_game_time",
    "rogue_5_modify_cost[trap]",
    "rogue_5_relic_fight_14",
    "rogue_5_sp_recover_any_char_skill_start_finish",
    "rogue_5_spawn_trap_to_tile_dygmny",
    "rogue_5_token_attri_up_aura",
    "rogue_6_caster_book_2",
    "rogue_6_char_first_shield",
    "rogue_6_char_first_summon_enemy",
    "rogue_6_char_shield_locate",
    "rogue_6_char_shield_no_damage",
    "rogue_6_character_connect_trigger",
    "rogue_6_from_other_layer",
    "rogue_6_relic_11",
    "rogue_6_relic_after_play_time",
    "rogue_6_relic_employ",
    "rogue_6_relic_inventory",
    "rogue_6_sniper_book",
    "rogue_6_tank_book",
];
pub fn supports(key: &str) -> bool {
    TEMPLATES.contains(&key)
}
pub fn compile(
    sub: &str,
    key: &str,
    buff: &str,
    bb: &Bb,
    ally: bool,
) -> Result<Option<Arc<Graph>>, String> {
    if !supports(key) {
        return Ok(None);
    }
    if !matches!(
        key,
        "modify_sp[attack_or_damage]"
            | "periodic_damage[stun&frozen&unmovable]"
            | "attr_up_on_trigger[def&mag_resist]"
    ) {
        let mut graph = Graph::default();
        for event in [
            Ev::BuffStart,
            Ev::BuffFinish,
            Ev::BuffTrigger,
            Ev::SkillStart,
            Ev::SkillFinish,
            Ev::TakeDamage,
            Ev::OutputDamage,
            Ev::AfterOutputDamage,
            Ev::OwnerKilled,
            Ev::OwnerFinish,
        ] {
            graph.events.push((
                event,
                vec![nodes::Op::RelicEvent {
                    key: key.into(),
                    bb: bb.clone(),
                    event,
                }],
            ));
        }
        // Parent/child pollers collapse to the description's effect period.
        let period = match key {
            "rogue_3_relic_book_3" => Some(3.0),
            "add_remaining_ammo_by_max_ratio"
            | "rogue_3_createBuffInRange[atk]"
            | "rogue_3_createBuffInRange[atk_speed]"
            | "rogue_6_tank_book"
            | "rogue_6_char_shield_no_damage"
            | "rogue_3_enemy_silence[levitate]"
            | "rogue_3_enemy_weak[levitate]" => Some(0.1),
            _ => None,
        };
        if let Some(period) = period {
            graph.trigger = Some((Fp::from_data(period), Fp::from_data(period)));
        } else {
            bind_timer(&mut graph, sub, buff, bb)?;
        }
        return Ok(Some(Arc::new(graph)));
    }
    let body = crate::template::prefabs()
        .templates
        .get(key)
        .ok_or_else(|| format!("{key}: event body missing"))?;
    let look = |k: &str| bb.num(k);
    let strings = |k: &str| bb.text(k).map(str::to_string);
    let mut graph = nodes::with_owner_side(!ally, || nodes::compile(key, body, &look, &strings))?;
    // [STUB CheckAbnormalFlag] The text checks the simulator's ordinary status
    // flags, including flags produced by literal skills. Native count metadata
    // is not required to recognize an already applied stun/freeze/bind.
    if key == "periodic_damage[stun&frozen&unmovable]" {
        for (_, ops) in &mut graph.events {
            for op in ops {
                literal_status(op);
            }
        }
    }
    bind_timer(&mut graph, sub, buff, bb)?;
    Ok(Some(Arc::new(graph)))
}
fn literal_status(op: &mut nodes::Op) {
    match op {
        nodes::Op::CheckNativeAbnormal { at, flag, unset } => {
            let bit = match *flag {
                0 => crate::buff::ABN_STUNNED,
                16 => crate::buff::ABN_FROZEN,
                13 => crate::buff::ABN_UNMOVABLE,
                _ => return,
            };
            *op = nodes::Op::CheckAbnormal {
                at: *at,
                bit,
                unset: *unset,
            };
        }
        nodes::Op::IfElse { cond, then, els } => {
            literal_status(cond);
            for op in then.iter_mut().chain(els.iter_mut()) {
                literal_status(op);
            }
        }
        _ => {}
    }
}
/// [STUB Buff.Attributes] Keep literal status projections and native flag
/// readers consistent for buffs created by this family.
pub(crate) fn native_status_mask(flags: u32) -> Result<i64, String> {
    let (mut covered, mut mask) = (0u32, 0i64);
    for index in 0..64 {
        if let Some(projected) =
            crate::buff::abn_from_native(index).or_else(|| crate::buff::abn_from_native_c23(index))
        {
            if flags & projected != 0 {
                covered |= projected;
                mask |= 1i64 << index;
            }
        }
    }
    if flags & !covered != 0 {
        return Err(format!(
            "relic status bits without native identity: {:#x}",
            flags & !covered
        ));
    }
    Ok(mask)
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn created_statuses_keep_native_reader_identity() {
        let flags =
            crate::buff::ABN_CAMOUFLAGE | crate::buff::ABN_FEARED | crate::buff::ABN_SILENCED;
        assert_eq!(
            native_status_mask(flags).unwrap(),
            (1i64 << 17) | (1i64 << 33) | (1i64 << 12)
        );
    }
    #[test]
    fn immediate_start_does_not_create_a_periodic_clock() {
        let g = compile(
            "rogue_5_deck_buff_left_add[global]",
            "rogue_5_deck_buff_left_add[global]",
            "[g]rogue_5_deck_buff_left_add[global]",
            &Bb::default(),
            true,
        )
        .unwrap()
        .unwrap();
        assert!(g.ops(Ev::BuffStart).is_some());
        assert_eq!(g.trigger, None);
        assert_eq!(g.trigger_count, None);
    }
    #[test]
    fn finite_trigger_keeps_count() {
        let bb = Bb::parse(&serde_json::json!({"interval":100,"def":300,"magic_resistance":30}))
            .unwrap();
        let g = compile(
            "attr_up_on_trigger[def&mag_resist]",
            "attr_up_on_trigger[def&mag_resist]",
            "[g]def_resistance_up_on_trigger",
            &bb,
            true,
        );
        if let Ok(Some(g)) = g {
            assert_eq!(g.trigger_count, Some(1));
        } else {
            panic!("{g:?}")
        }
    }
}

fn bind_timer(graph: &mut Graph, sub: &str, buff: &str, bb: &Bb) -> Result<(), String> {
    if graph.ops(Ev::BuffTrigger).is_some() {
        static TIMERS: OnceLock<Value> = OnceLock::new();
        let timers = TIMERS.get_or_init(|| {
            serde_json::from_str(crate::rule_data_str!("relic_buff_event_timers.json")).unwrap()
        });
        let t = &timers[sub.to_ascii_lowercase()][buff];
        let raw: (i64, i64, f64, bool, f64) =
            serde_json::from_value(t.clone()).map_err(|e| format!("{sub}: timer {e}"))?;
        // IMMEDIATELY has no periodic clock. It still runs ON_BUFF_START.
        let data = crate::prefab::PrefabBuff {
            trigger: (raw.0 != 0).then_some(raw),
            ..Default::default()
        };
        graph.trigger = crate::component::trigger_timing(&data, &|k| bb.num(k))?;
        graph.trigger_count = crate::component::trigger_count(&data, &|k| bb.num(k))?;
    }

    Ok(())
}
