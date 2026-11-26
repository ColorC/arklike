//! C24 tests: a medic whose prefab normal attack is a damage attack (the
//! incantation medics) attacks enemies with the prefab damage type, behind

use crate::backend::Mech;
use crate::battle::{ Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::data::DamageType;
use crate::event::NullSink;
use crate::snapshot::{Snapshot, SquadChar};

fn sc(id: &str, phase: usize, level: i64) -> SquadChar {
    serde_json::from_value(serde_json::json!({"charId": id, "evolvePhase": phase, "level": level})).unwrap()
}

#[test]
fn incantation_medics_attack_enemies_with_the_prefab_damage_type() {
    // operators.json `Modes/Default/Body/Attack`: RangedAttack `_damageType`
    // 2, AdvancedSelector `_targetSide` 2 for hbisc2 / vendla / reed2 / titi;
    // physician / chain / ring / wander medics have Heal / RangedHeal.
    let Some(d) = data() else { return };
    for id in ["char_1020_reed2", "char_1024_hbisc2", "char_494_vendla", "char_4056_titi"] {
        let t = {

            d.operator(&sc(id, 0, 1)).unwrap()
        };
        assert_eq!(t.damage_type, DamageType::Magical, "{id}");
        // The trait heal (TraitHealRange) is still not executed.
        assert!(t.refusals.iter().any(|(m, _)| *m == Mech::MedicHealOther), "{id}");

    }
    for id in ["char_212_ansel", "char_181_flower", "char_4071_peper"] {

        assert_eq!(d.operator(&sc(id, 0, 1)).unwrap().damage_type, DamageType::Heal, "{id}");
    }
}

fn redace_2_3() -> Snapshot {
    // Sami 2-3 (082330-009): reed2 deployed at (row 4, col 2) facing DOWN
    // at tick 243; the device's first redace hit is at sample 294 (473 hp).
    serde_json::from_value(serde_json::json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "c24", "levelId": "Obt/Roguelike/RO3/level_rogue3_2-3", "difficulty": "NORMAL",
        "roguelikeInput": {"shield":0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType":0, "topicId": "rogue_3", "seed": 1}},
        "squad": [{"charId": "char_1020_reed2", "evolvePhase": 1, "level": 80, "mainSkillLvl": 7, "skillIndex": 1}],
        "deployScript": [{"tick": 243, "charId": "char_1020_reed2", "row": 4, "col": 2, "direction": "DOWN"}],
        "maxTicks": 36000
    }))
    .unwrap()
}

fn redace_hit_by(opts: BattleOpts, until: u32) -> bool {
    let d = data().unwrap();
    let mut b = Battle::new_with(d, &redace_2_3(), NullSink, false, opts).unwrap();
    while b.frame < until && b.outcome.is_none() {
        b.tick();
        for &u in &b.live_enemies {
            let e = b.world.enemy[u as usize].unwrap();
            if b.level.enemies[e.template as usize].key == "enemy_1136_redace" && b.world.hp[u as usize] < b.world.stats[u as usize].max_hp {
                return true;
            }
        }
    }
    false
}

#[test]
fn reed2_hits_the_first_redace_soon_after_deploy() {
    let Some(_) = data() else { return };
    assert!(redace_hit_by(BattleOpts::default(), 400), "reed2 attacks redace before frame 400 (device 294)");
    // C4 stand-in: reed2 only heals, nothing hits the first redace.

    // An effective 3 (every earlier baseline) implies 1.

}
