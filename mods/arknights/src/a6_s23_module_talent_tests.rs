//! A6 S2-3 #2: a module TALENT whose prefabKey differs from every original
//! talent is added beside the original (UniEquipUtil.AddEquipTalentData
//! f03120 + BattleDataConverter._ConvertInternal b0b0f0 +
//! UniEquipUtil.ReplaceTalentPrefab f046a0 match by prefabKey only).
//! Device evidence: PC2 S2-3 Android capture, char_112_siege E2 80 pot 5,
//! uniequip_002_siege level 2, panel ATK 763.28 / DEF 517.36 (base talent
//! +10% plus module +6%), sampled 185 frames after deployment.
use crate::attributes::Attr;
use crate::battle::{Battle, BattleOpts};
use crate::event::NullSink;
use crate::fp::Fp;
use crate::snapshot::{Direction, Snapshot};
use crate::data::Cell;
use serde_json::json;

fn siege_battle() -> Battle<NullSink> {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "sub_02-03", "levelId": "Obt/Main/level_sub_02-03",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 5, "maxHp": 5, "meta": {"seed": 1}},
        "squad": [{"charId": "char_112_siege", "evolvePhase": 2, "level": 80, "mainSkillLvl": 7, "skillIndex": 0,
                   "potentialRank": 5, "favorPoint": 25570, "currentEquip": "{\"key\": \"uniequip_002_siege\", \"level\": 2}"}]
    })).unwrap();
    Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap()
}

#[test]
fn siege_module_two_panel_matches_the_device() {
    let mut b = siege_battle();
    b.cost = 99;
    let u = b.deploy_squad_unit(0, Cell { row: 4, col: 6 }, Direction::Right, 0);
    for _ in 0..185 { b.tick(); }
    let a = &b.world.attrs[u as usize];
    let (atk, def) = (a.get(Attr::Atk), a.get(Attr::Def));
    assert!((atk - Fp::from_data(763.28)).abs() <= Fp::from_data(0.01), "ATK {} != 763.28", atk.to_f64());
    assert!((def - Fp::from_data(517.36)).abs() <= Fp::from_data(0.01), "DEF {} != 517.36", def.to_f64());
    assert!(b.refused.is_empty(), "{:?}", b.refused);
}
