//! T08a block 3b: a switched mode that has no own `_attack` /
//! `_attackTrigger` and melees through `_combat` does not use the ranged
//! mode's SelectorTrigger tree, so the mode-0 tree comparison must not refuse
use crate::battle::{ Battle, BattleOpts};
use crate::event::NullSink;

const LEVEL: &str = "Obt/Roguelike/RO2/level_rogue2_4-1";

fn syufo(_unused_config: u32) -> Option<crate::data::EnemyTemplate> {
    let d = crate::c10e_tests::data()?;
    let s = crate::c13_tests::level_snap(LEVEL, "rogue_2");
    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    Some(b.level.enemies.iter().find(|t| t.prefab == "enemy_2025_syufo").expect("syufo template").clone())
}

#[test]
fn the_melee_mode_is_compiled_with_its_own_profile() {
    let Some(t) = syufo(0) else { return };
    // Fly (mode 0) is the RangedAttack; Normal (mode 1) melees through _combat
    // and owns no trigger objects.
    assert_eq!(t.comp.attack_modes.len(), 2);
    assert!(t.comp.attack_modes[1].is_some(), "mode 1 carries its own melee attack: {:?}", t.comp.attack_modes);
    assert!(
        !t.comp.refused.iter().any(|r| r.contains("mode 1 attack selector / trigger objects differ from mode 0")),
        "{:?}",
        t.comp.refused
    );
}
