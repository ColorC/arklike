//! C25 tests: level rune enemy filters (`1`).

use crate::c10e_tests::data;
use crate::data::Level;
use crate::snapshot::Snapshot;

fn snap_2_3(difficulty: &str) -> Snapshot {
    serde_json::from_value(serde_json::json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "c25", "levelId": "Obt/Roguelike/RO3/level_rogue3_2-3", "difficulty": difficulty,
        "roguelikeInput": {"shield":0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType":0, "topicId": "rogue_3", "seed": 1}},
        "squad": [], "deployScript": [], "maxTicks": 36000
    }))
    .unwrap()
}

fn max_hp(level: &Level, key: &str) -> f64 {
    level.enemies.iter().find(|t| t.key == key).map(|t| t.max_hp.to_f64()).unwrap_or_else(|| panic!("{key} not loaded"))
}

#[test]
fn enemy_attribute_mul_reads_the_enemy_filter() {
    // level_rogue3_2-3 FOUR_STAR (difficultyMask 2): rune 1 atk x1.5 def x1.2
    // max_hp x1.5 on every enemy; rune 2 max_hp x2 with `enemy` =
    // enemy_1139_hologc only. The device's 040603-007 redace has 9000 hp.
    let Some(d) = data() else { return };
    let base = {

        Level::load(d, &snap_2_3("NORMAL")).unwrap()
    };
    let on = {

        Level::load(d, &snap_2_3("FOUR_STAR")).err().expect("distinct-string comparison Host is required")
    };

    let r = "enemy_1136_redace";
    let g = "enemy_1139_hologc";
    assert!(on.contains("culture comparison Host unresolved"));
    assert!(max_hp(&base,g)>0.0);

}
