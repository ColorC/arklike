//! [STUB CDynamicAbilityNew] Literal dynamic abilities from relic description
//! and blackboard. The selector chooses carriers; each carrier owns its ordinary
//! buffs on receivers, so leaving range or removing the ability restores them.
use crate::relic::{Bb, Selector};
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub key: String,
    pub bb: Bb,
    pub sel: Selector,
}
pub fn compile(bb: &Bb) -> Result<Plan, String> {
    let key = bb
        .text("key")
        .ok_or("dynamic ability key missing")?
        .to_ascii_lowercase();
    let required: &[&str] = match key.as_str() {
        "tokenatkup[support]"
        | "atkdown[support]"
        | "rogue_2_atk_up_in_range"
        | "atkup[blockjustone]"
        | "atkup[noallyinrange]" => &["atk"],
        "defdown[support]" => &["def", "magic_resistance"],
        // Older client snapshots attach this same life-gated ability to chars;
        // current tables use the root entry. Both use the shared runtime below.
        "attackspeedup[lifepoint]" | "rogue_2_attack_speed_up[life_point]" => {
            &["life_point", "attack_speed"]
        }
        "statusresistance[medic]" => &["one_minus_status_resistance"],
        "attackspeedup[noallyinrange]"
        | "attackspeedup[nocharinrange]"
        | "rogue_2_attack_speed_up[no_ally_in_range]"
        | "rogue_4_attack_speed_up[life_point]" => &["attack_speed"],
        "hprecoveryup[blockthreeormore]" => &["hp_recovery_per_sec"],
        "rogue_2_relic_fight_155" | "rogue_4_magic_resistance_up[life_point]" => {
            &["magic_resistance"]
        }
        "rogue_3_defincreaseaura" | "rogue_4_def_up[life_point]" => &["def"],
        "rogue_3_maxhpincreaseaura" | "rogue_3_relic_fight_35" => &["max_hp"],
        "rogue_3_relic_book_4" => &["atk", "max_valid_stack_cnt"],
        "rogue_3_relic_book_6" => &["attack_speed", "max_valid_stack_cnt"],
        "rogue_3_relic_book_8" => &["sp_recovery_per_sec", "max_valid_stack_cnt"],
        "rogue_3_relic_book_10" => &["move_speed", "max_valid_stack_cnt"],
        "rogue_2_block_cnt[life_point]" => &["sp", "interval", "block_cnt"],
        "rogue_4_recover_hp[life_point]" => &["hp_ratio", "interval"],
        "rogue_4_maxhp_up[life_point][lordoffiends_suit]" => &[
            "rogue_4_maxhp_up[lordoffiends_suit].max_hp",
            "rogue_4_maxhp_up[lordoffiends_suit][bonus].max_hp",
        ],
        "passive_hp_ratio_to_attr_add[atk]" => {
            &["min_hp_ratio", "max_hp_ratio", "min_atk", "max_atk"]
        }
        "rogue_6_hp_ratio_to_attr_add[sp_recover]" => &[
            "min_hp_ratio",
            "max_hp_ratio",
            "min_sp_recovery_per_sec",
            "max_sp_recovery_per_sec",
        ],
        "rogue_6_medic_book_2" => &["block_cnt"],
        "rogue_6_char_invisible_aura" => &["atk"],
        "rogue_2_occupy_zero[token]"
        | "rogue_3_duplicate_self"
        | "autoskilltrigger"
        | "rogue_6_medic_book" => &[],
        "periodicdamageviadeftoblockees[magic]"
        | "periodicdamageviaatktoblockees[magic]"
        | "rogue_2_damage_in_attack_range" => &["atk_scale"],
        "rogue_3_unmovableanddmgaura" => &[
            "atk_scale",
            "range_radius",
            "unmovable_duration",
            "interval",
        ],
        "rogue_1_random_damage_on_born" => &["damage", "range_radius"],
        "rogue_6_random_damage_on_born" => &["atk_scale"],
        "rogue_2_projectile_on_killed[stun]" => &["stun"],
        "atkanddefup[blocktwoormore]" => &["atk", "def", "duration"],
        "atkspeedupandevade[blockthreeormore]" => &["attack_speed", "prob", "duration"],
        "rogue_3_relic_hand_5" => &["hp_ratio"],
        "rogue_2_frozen[limited]" => &["freeze"],
        "rogue_4_bleed[has_char_in_range]" => &["damage"],
        "attribute_down_to_blockees" => &["damage_hitrate_magical", "damage_hitrate_physical"],
        "rogue_6_damage_scale_in_range" => &["damage_scale", "respawn_time", "cost_scale"],
        "rogue_6_special_book_magic" => &["weak[magic][limit]", "damage_scale", "atk_scale"],
        "rogue_6_special_book_physics" => &["weak[phy][limit]", "damage_scale", "atk_scale"],
        "rogue_6_warrior_book_2" => &["prob"],
        "rogue_6_sniper_book_2" => &["atk_scale"],
        _ => return Err(format!("dynamic ability {key} not implemented")),
    };
    for &k in required {
        if !bb.num(k).is_some_and(f64::is_finite) {
            return Err(format!("{key}: numeric {k} required"));
        }
    }
    let mut sel = Selector::parse(bb)?;
    // Two authored death rows use the older bare selector spelling.
    if let Some(id) = bb.text("selector") {
        sel.chars = Some(id.split('|').map(str::to_string).collect());
    }
    // NONE on support props is a category marker; selector.char is authoritative.
    if sel.chars.is_some() && sel.profession.as_ref().is_some_and(|p| p == &["NONE"]) {
        sel.profession = None;
    }
    Ok(Plan {
        key,
        bb: bb.clone(),
        sel,
    })
}
/// [STUB HpRatioToAttribute] Linear interpolation between the two written
/// endpoints; text does not specify rounding, so retain fixed-point precision.
pub fn hp_value(bb: &Bb, ratio: f64, lo: &str, hi: &str) -> f64 {
    let min = bb.num("min_hp_ratio").unwrap();
    let max = bb.num("max_hp_ratio").unwrap();
    let t = ((ratio - min) / (max - min)).clamp(0., 1.);
    bb.num(lo).unwrap() * (1. - t) + bb.num(hi).unwrap() * t
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn unknown_and_missing_values_refuse() {
        assert!(compile_root(&Bb::parse(&serde_json::json!({"key":"rogue_6_fly_aura"})).unwrap()).is_err());
        assert!(compile_root(&Bb::parse(&serde_json::json!({"key":"unknown"})).unwrap()).is_err());
        assert!(compile(&Bb::parse(&serde_json::json!({"key":"unknown"})).unwrap()).is_err());
        assert!(
            compile(&Bb::parse(&serde_json::json!({"key":"AtkUp[BlockJustOne]"})).unwrap())
                .is_err()
        );
    }
}

// Authored 魔王 collection membership, shared across the two topics.
pub fn lord_relic(id: &str) -> bool {
    matches!(
        id,
        "rogue_4_relic_fight_14"
            | "rogue_4_relic_fight_15"
            | "rogue_4_relic_fight_28"
            | "rogue_5_relic_return_27"
            | "rogue_5_relic_return_28"
            | "rogue_5_relic_return_29"
    )
}

/// [STUB CDynamicAbilityNewAtRoot] One battle-root controller; the selector
/// chooses receivers, never requiring a deployed operator to carry the root.
/// Reuse the existing Host's refresh/lifetime and damage/occupancy consumers.
pub fn compile_root(bb:&Bb)->Result<Plan,String>{
 let key=bb.text("key").ok_or("root ability key missing")?.to_ascii_lowercase();
 let required:&[&str]=match key.as_str(){
  "rogue_1_encore_life_point_buff"=>&["sp_recover_ratio","life_point"],
  "rogue_1_encore_cost_buff"=>&["cost","atk"],
  "attackspeedup[lifepoint]"|"rogue_2_attack_speed_up[life_point]"=>&["life_point","attack_speed"],
  "rogue_2_atk_up[life_point][king_suit]"=>&["rogue_2_atk_up[king_suit].atk","rogue_2_atk_up[king_suit][bonus].atk"],
  "get_evade_when_blocked[stack]"=>&["prob_add","prob_max"],
  "rogue_5_attribute_up_when_in_range"=>&["def","magic_resistance"],
  "rogue_5_max_hp_when_in_range"=>&["max_hp"],
  "rogue_6_character_connect"=>&["atk_scale","sluggish"],
  "rogue_6_fly_aura"=>&["atk"],"rogue_6_land_aura"=>&["def"],
  // Root and carrier entries share the selector-scoped automatic skill host.
  "rogue_2_occupy_zero[token]"|"autoskilltrigger"=>&[],
  _=>return Err(format!("root ability {key} not implemented"))
 };
 for &k in required {if !bb.num(k).is_some_and(f64::is_finite){return Err(format!("root {key}: {k} required"));}}
 Ok(Plan{key,bb:bb.clone(),sel:Selector::parse(bb)?})
}
