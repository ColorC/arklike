//! T11a block 3 (`A-6704`): the mode's `_attack` / `_combat` attack scale is
//! `BattleUtil.MergeScale (_atkScale, attack-blackboard
//! .GetFloatOrDefault(_atkScaleKey, 1.0))` (`AbstractBasicAttack.DoSetData
//! `), the ability's `_metadata.blackboardPrefix` namespacing the
//! key. `enemy_1272_nhtank`'s COMBAT `MeleeAttack` carries prefix `chuang_`,
//! and the talent blackboard's `Empty.attack@chuang_atk_scale` = 2 -- that is
//! the reader the T06a default-off gate was waiting for.
//!

use crate::fp::Fp;

const LEVELS: [&str; 5] = [
    "Obt/Roguelike/RO2/level_rogue2_2-4",
    "Obt/Roguelike/RO2/level_rogue2_3-6",
    "Obt/Roguelike/RO2/level_rogue2_4-6",
    "Obt/Roguelike/RO2/level_rogue2_5-6",
    "Obt/Roguelike/RO2/level_rogue2_t-3",
];

fn enemies(level: &str, topic: &str, _unused_config: u32) -> Option<Vec<crate::data::EnemyTemplate>> {
    let d = crate::c10e_tests::data()?;
    let s = crate::c13_tests::level_snap(level, topic);

    let l = crate::data::Level::load(d, &s).ok()?;
    Some(l.enemies)
}

#[test]
fn the_nhtank_combat_melee_scale_is_the_prefixed_attack_blackboard() {
    // enemy_1272_nhtank/Modes/Default/Body/Combat#MeleeAttack: `_atkScale` 1,
    // `_atkScaleKey` "atk_scale", prefix "chuang_"; the DB row
    // `Empty.attack@chuang_atk_scale` = 2.
    let Some(es) = enemies("Obt/Roguelike/RO3/level_rogue3_2-6", "rogue_3", 0) else { return };
    let t = es.iter().find(|t| t.key == "enemy_1272_nhtank").expect("nhtank in RO3 2-6");
    assert_eq!(t.comp.combat_mode_scales.first().copied(), Some(Fp::from_int(2)),
        "MergeScale(_atkScale 1, bb 2): {:?} / refused {:?}", t.comp.combat_mode_scales, t.comp.refused);
    assert!(!t.talent_refused.iter().any(|k| k.contains("chuang_atk_scale")),
        "the key is consumed: {:?}", t.talent_refused);
}

#[test]
fn every_tile_height_level_compiles_the_selector_and_the_scale() {
    // The five levels whose only gap was `AdvancedSelectorWithTileHeightType`
    // (A-6704): the class is on by default, so each carries a compiled
    // height-filtered normal attack and no refusal for it.
    let mut seen = 0;
    for level in LEVELS {
        let Some(es) = enemies(level, "rogue_2", 0) else { continue };
        seen += 1;
        let carriers: Vec<&crate::data::EnemyTemplate> =
            es.iter().filter(|t| t.comp.attack_height_type.is_some()).collect();
        assert!(!carriers.is_empty(), "{level}: no compiled height-filtered attack: {:?}",
            es.iter().map(|t| (&t.key, &t.comp.refused)).collect::<Vec<_>>());
        for t in carriers {
            assert!(!t.comp.refused.iter().any(|r| r.contains("AdvancedSelectorWithTileHeightType")),
                "{level} {}: {:?}", t.key, t.comp.refused);
        }
    }
    assert!(seen > 0, "the gamedata is present");
}

#[test]
fn an_unprefixed_mode_attack_keeps_the_literal_scale() {
    // enemy_1311_mhkryk's `_attack` MeleeAttack has `_atkScale` 15 with the
    // default key/prefix; MergeScale(15, 1.0) = 15.
    let Some(es) = enemies("Obt/Roguelike/RO2/level_rogue2_2-4", "rogue_2", 0) else { return };
    let t = match es.iter().find(|t| t.key == "enemy_1311_mhkryk") {
        Some(t) => t,
        None => return,
    };
    if let Some(v) = t.comp.attack_mode_scales.first() {
        assert_eq!(*v, Fp::from_int(15), "{:?}", t.comp.attack_mode_scales);
    }
}
