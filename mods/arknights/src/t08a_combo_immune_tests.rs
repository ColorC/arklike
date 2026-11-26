//! T08a: `Nodes.CheckAbnormalComboImmune` ->
//! `Attributes.CheckAbnormalComboImmune` ->
//! `AbnormalComboManager.CheckAbnormalComboImmune`.
use crate::battle::{ Battle, BattleOpts};
use crate::buff::{BuffSpec, SpecId, SourceKind};
use crate::combo_immune::{self, ISOLATE, SHELTERING, SLEEPING};
use crate::event::NullSink;
use crate::fp::Fp;
use serde_json::json;

#[test]
fn native_combo_names_map_to_the_three_counters() {
    assert_eq!(combo_immune::value(&json!("SLEEPING")), Ok(SLEEPING));
    assert_eq!(combo_immune::value(&json!("SHELTERING")), Ok(SHELTERING));
    assert_eq!(combo_immune::value(&json!("ISOLATE")), Ok(ISOLATE));
    assert_eq!(combo_immune::value(&json!(2)), Ok(ISOLATE));
    // The manager's arrays are three entries long (ctor ).
    assert!(combo_immune::value(&json!("COLD")).is_err());
    assert!(combo_immune::value(&json!(3)).is_err());
    assert_eq!(combo_immune::mask(&["\"SLEEPING\"".into(), "1".into()]), Ok(0b011));
    assert!(combo_immune::mask(&["\"COLD\"".into()]).is_err());
}

#[test]
fn the_enabled_buff_is_the_counter_source() {
    let Some(d) = crate::c10e_tests::data() else { return };
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_1-1", "rogue_1");
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let u = {
        // the first spawned unit of either side
        let mut rounds = 0;
        loop {
            b.tick();
            if let Some(&x) = b.live_enemies.first().or_else(|| b.live_ops.first()) {
                break x;
            }
            rounds += 1;
            assert!(rounds < 3000, "no unit spawned");
        }
    };
    assert_eq!(b.combo_immune_mask(u), Ok(0));
    let mut sleep = BuffSpec::simple("t08a_sleep_immune", SourceKind::Talent, None, Vec::new());
    sleep.combo_immune = Ok(1 << SLEEPING);
    b.buffs.specs.push(sleep);
    let id = (b.buffs.specs.len() - 1) as SpecId;
    let uid = b.add_buff(id, u, None).expect("buff added");
    assert_eq!(b.combo_immune_mask(u), Ok(1 << SLEEPING), "an enabled source pushes its combo bit");
    b.remove_buff(uid, "test");
    assert_eq!(b.combo_immune_mask(u), Ok(0), "the removed source pops it");
    // An entry set the extractor only counted is an error, never zero.
    let mut lost = BuffSpec::simple("t08a_lost_entries", SourceKind::Talent, None, Vec::new());
    lost.combo_immune = Err("entries lost".into());
    b.buffs.specs.push(lost);
    let id = (b.buffs.specs.len() - 1) as SpecId;
    b.add_buff(id, u, None);
    assert!(b.combo_immune_mask(u).is_err());
}

#[test]
fn the_kafka_template_binds_only_with_the_bit() {
    use crate::prefab::PrefabBuff;
    let b = PrefabBuff { key: "c8_probe".into(), template: "enemy_syshop_s[kafka]".into(), life_type: 2, ..Default::default() };
    let g = crate::component::bind_buff(&b, &|_| None, true, false).expect("template binds");
    assert!(g.is_some(), "IfElse/CheckAbnormalComboImmune/FinishBuff/HealViaMaxHpRatio is a graph");
    }

#[test]
fn the_real_level_drops_the_node_refusal() {
    let Some(d) = crate::c10e_tests::data() else { return };
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO2/level_rogue2_ev-5", "rogue_2");
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let _ = b.run();
    assert!(
        !b.refused.iter().any(|(_, k)| k.contains("CheckAbnormalComboImmune")),
        "{:?}",
        b.refused
    );
}
