//! T11a block 4: the two level runes whose bodies became readable.
//!
//! * `LGlobalBuffNew.PreprocessLevelData `: `valid` -> the rune's
//!   `m_globalBuffData` (+0x20), when non-null, is appended to
//!   `extraData.globalBuffs` (+0x10) -- the list
//!   `BattleController._CreateAndInitGlobalBuffs ` turns into
//!   `GlobalBuff` instances. `level_rogue1_3-5`'s `env_gbuff_new` carries
//!   `key` = `deploy_damage` and `hp_ratio` 0.5.
//! * `EDynamicAbilityNew.DoPreprocessEnemy `: the rune's `key`
//!   blackboard string becomes a `DynamicAbilityData` (+0x18 key, +0x20 a
//!   blackboard copy) appended to the level enemy's list; `Unit.
//!   AssignDynamicAbility ` later resolves that key to a prefab
//!   ability object and skips it when the key resolves to nothing.

// Default producer refusal is covered by data::env_global_buff_source_tests.

const LEVEL: &str = "Obt/Roguelike/RO1/level_rogue1_3-5";

fn level() -> Option<crate::data::Level> {
    let d = crate::c10e_tests::data()?;
    let s = crate::c13_tests::level_snap(LEVEL, "rogue_1");

    Some(crate::data::Level::load(d, &s).expect("level loads"))
}

#[test]
fn the_env_gbuff_rune_adds_its_global_buff_row() {
    // The rune's `key` names the GlobalBuff prefab and the rest of the rune
    // blackboard is that row's blackboard.
    let Some(l) = level() else { return };
    let row = l.global_buffs.iter().find(|r| r["prefabKey"] == "deploy_damage")
        .unwrap_or_else(|| panic!("deploy_damage row: {:?}", l.global_buffs));
    assert_eq!(row["playerSideMask"].as_u64(), Some(0), "playerSideMask");
    let hp = row["blackboard"].as_array().unwrap().iter()
        .find(|b| b["key"] == "hp_ratio").expect("hp_ratio blackboard entry");
    assert_eq!(hp["value"].as_f64(), Some(0.5), "decision-A difficulty 0.5");
    assert!(!l.load_refusals.iter().any(|(m, k)| *m == crate::backend::Mech::RuneOther && k == "env_gbuff_new"),
        "{:?}", l.load_refusals.iter().filter(|(m, _)| *m == crate::backend::Mech::RuneOther).collect::<Vec<_>>());
}

#[test]
fn the_env_gbuff_row_compiles_into_a_level_global() {
    // GlobalBuff `deploy_damage` = one buff whose template runs
    // `DamageViaMaxHpRatio` on ON_OWNER_POST_BORN.
    let Some(l) = level() else { return };
    let row = l.global_buffs.iter().find(|r| r["prefabKey"] == "deploy_damage").expect("row");
    let key = row["prefabKey"].as_str().unwrap();
    assert!(crate::level_globals::template_info("deploy_damage").is_some(),
        "{key}: the current GlobalBuff prefab/template source is in data/level_global_assets.json");
}

#[test]
fn a_level_without_the_rune_has_no_such_row() {
    // The row is the rune's doing, not the level's own `globalBuffs`
    // (level_rogue1_3-5 ships an empty list).
    let Some(d) = crate::c10e_tests::data() else { return };
    for other in ["Obt/Roguelike/RO1/level_rogue1_3-4", "Obt/Roguelike/RO1/level_rogue1_4-4"] {
        let s = crate::c13_tests::level_snap(other, "rogue_1");
        let Ok(l) = crate::data::Level::load(d, &s) else { continue };
        assert!(!l.global_buffs.iter().any(|r| r["prefabKey"] == "deploy_damage"),
            "{other} has no env_gbuff_new rune: {:?}", l.global_buffs);
    }
}

#[test]
fn the_row_becomes_a_level_global_in_a_running_battle() {
    let Some(d) = crate::c10e_tests::data() else { return };
    let s = crate::c13_tests::level_snap(LEVEL, "rogue_1");
    let mut b = crate::battle::Battle::new_with(d, &s, crate::event::NullSink, false, crate::battle::BattleOpts {   ..Default::default() })
        .expect("battle");
    b.tick();
    assert!(b.level_global_specs.iter().any(|sp| sp.key.eq_ignore_ascii_case("deploy_damage")),
        "the rune row compiled into a level GlobalBuff: refused {:?}",
        b.refused.iter().filter(|(_, d)| d.contains("GlobalBuff")).collect::<Vec<_>>());
}
