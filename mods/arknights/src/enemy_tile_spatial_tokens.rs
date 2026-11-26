//! [STUB Trap/SpawnTokenOnTileAbility] Permanent scenery tokens use real
//! entity ownership and the ordinary cell occupancy/removal lifecycle.
use crate::{data::OperatorTemplate, fp::Fp};
use serde_json::Value;

/// Old scenery prefabs have no CharacterData row in the current table. Admit
/// only a completely inert native shape: one Trap, one empty TrapMode, visuals.
/// Unknown abilities stay errors instead of becoming an empty marker.
pub(crate) fn scenery_template(key: &str, asset: &Value) -> Result<OperatorTemplate, String> {
    let components = asset["components"].as_array().ok_or("scenery components missing")?;
    let mut roots = 0;
    let mut modes = 0;
    for c in components {
        let class = c["class"].as_str().ok_or("scenery class missing")?;
        let f = &c["fields"];
        match class {
            "Trap" => {
                roots += 1;
                if f["_commonAbilities"].as_array().is_none_or(|a| !a.is_empty())
                    || !f["_traitAbility"].is_null()
                    || f["_modes"].as_array().is_none_or(|a| a.len() != 1)
                    || f["_blockMode"].as_i64() != Some(0)
                    || f["_occupiedRemainingCharacterCnt"].as_i64() != Some(0)
                {
                    return Err(format!("scenery {key}: active Trap dependency"));
                }
            }
            "TrapMode" => {
                modes += 1;
                if ["_combat", "_attack", "_attackTrigger"].iter().any(|k| !f[*k].is_null())
                    || f["_generalAbilities"].as_array().is_none_or(|a| !a.is_empty())
                {
                    return Err(format!("scenery {key}: active TrapMode dependency"));
                }
            }
            other if crate::component::is_presentation(other) => {}
            other => return Err(format!("scenery {key}: unsupported component {other}")),
        }
    }
    if roots != 1 || modes != 1 {
        return Err(format!("scenery {key}: Trap/TrapMode cardinality"));
    }
    // Text specifies permanent deployment exclusion, not combat attributes.
    // Assumption: an unselectable invincible scenery UID has a one-HP internal
    // container, no attack, card cost, blocker, skill, or regeneration. This is
    // not a fabricated CharacterData row and does not replace active traps.
    Ok(OperatorTemplate {
        level_token_card: None,
        talent_effect_items: Default::default(), equipment_talent_origins: Default::default(),
        predefined_attacks: Vec::new(),
        predefined_ranged_extra: Vec::new(),
        unhosted_modes: Default::default(), equipment_talent_hosts: vec![],
        equipment_token_hosts: vec![], equipment_attack_hosts: vec![],
        equipment_controlled_marks: vec![], equipment_mode_plans: vec![],
        equipment_trait_hosts: vec![], equipment_family_hosts: vec![],
        equipment_charge_plan: None, equipment_tokens: Default::default(),
        equipment_effects: vec![], trait_combat: None, summon_trait: None,
        airborne_on_deploy: false, default_mode_index: Some(0), default_prior_abnormal: None,
        group_range_input_known_absent: true, support_trait: None,
        char_id: key.into(), name: key.into(), melee: false,
        profession: "TRAP".into(), relic_extra_professions: Default::default(),
        max_hp: Fp::ONE, atk: Fp::ZERO, def: Fp::ZERO, res: Fp::ZERO,
        cost: 0, block_cnt: 0, base_attack_time: Fp::ONE,
        attack_speed: Fp::from_int(100), range: vec![], skill_range: None,
        damage_type: crate::data::DamageType::Physical, fly_first: false,
        skill: None, refusals: vec![], sub_profession: "notchar2".into(), evolve_phase: 0,
        sp_recovery: Fp::ZERO, initial_cost_bonus: 0, card_cost_delta: 0,
        talent_born_sp: Fp::ZERO, cost_on_kill: 0, cond_parts: vec![],
        all_blocked: false, combat_split: None, split_skill_unscaled: false,
        skill_mode: Default::default(), stars: 1, comp_talents: vec![],
        passive_talents: Default::default(), small_a_talents: Default::default(),
        small_b_talents: Default::default(), misc_talents: vec![],
        small_c_talents: Default::default(), aura_talents: vec![],
        global_talents: vec![], talent_text_diffs: vec![], comp_talent_idx: vec![],
        skill_switch: None, skill_text_diffs: vec![], battle_attrs: false,
        predefined: true, has_combat: (false, false), respawn_time: 0,
        respawn_time_data: None, withdraw_ratio: (0., 1.),
        attack_hits: None, area_melee: None, attack_motion: (None, None),
    })
}

pub(crate) const SCENERY_FLAGS: u32 = crate::buff::ABN_TARGET_FREE
    | crate::buff::ABN_ALLY_TARGET_FREE | crate::buff::ABN_INVINCIBLE
    | crate::buff::ABN_HEAL_FREE;

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    include!("../../ak_game/tests/support/text_enemy_tile_spatial_tokens.rs");
}
