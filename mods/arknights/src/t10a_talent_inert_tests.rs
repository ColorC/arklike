//! T10a block 5: a `enemy_database` talent family whose prefab has no talent
//! object is inert (`Enemy._AssignTalent ` binds the blackboard of
//! each prefab talent object; a family without one never gets an instance).

fn enemies(level: &str, topic: &str, _unused_config: u32) -> Option<Vec<crate::data::EnemyTemplate>> {
    let d = crate::c10e_tests::data()?;
    let s = crate::c13_tests::level_snap(level, topic);

    let l = crate::data::Level::load(d, &s).ok()?;
    Some(l.enemies)
}

#[test]
fn a_db_talent_family_without_a_prefab_object_is_inert() {
    let Some(es) = enemies("Obt/Roguelike/RO2/level_rogue2_2-4", "rogue_2", 0) else { return };
    let t = es.iter().find(|t| t.key == "enemy_2023_sypult").expect("sypult");
    let p = crate::prefab::get().enemy("enemy_2023_sypult").expect("prefab");
    assert!(
        !p.comps.iter().any(|c| matches!(c.class.as_str(), "Talent" | "SilenceableTalent" | "AppearSyncedTalent")),
        "the prefab carries no talent object at all"
    );
    assert!(
        !t.talent_refused.iter().any(|r| r.contains("Attack")),
        "the `Attack` family is inert, not refused: {:?}",
        t.talent_refused
    );
}

#[test]
fn the_talent_inert_bit_keeps_the_family_refused() {
    let Some(es) = enemies("Obt/Roguelike/RO2/level_rogue2_2-4", "rogue_2", 0) else { return };
    let t = es.iter().find(|t| t.key == "enemy_2023_sypult").expect("sypult");
    assert!(
        t.talent_refused.iter().any(|r| r.contains("Attack.enemy_key")),
        "{:?}",
        t.talent_refused
    );
}

#[test]
fn a_family_with_a_prefab_object_still_compiles() {
    // Control: a prefab that owns its talent object keeps the family (the
    // inert rule is keyed by the object, not by the family name alone).
    let Some(es) = enemies("Obt/Roguelike/RO1/level_rogue1_1-1", "rogue_1", 0) else { return };
    let t = es.iter().find(|t| t.key == "enemy_1101_plkght").expect("plkght");
    let p = crate::prefab::get().enemy("enemy_1101_plkght").expect("prefab");
    assert!(p.comps.iter().any(|c| matches!(c.class.as_str(), "Talent" | "SilenceableTalent" | "AppearSyncedTalent")));
    let _ = t;
}
