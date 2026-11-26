//! Actual ordinary producers and explicit unsupported-value boundary.
use crate::attributes::{Attr, AttrSet, N_ATTR};
use crate::battle::{Battle, BattleOpts};
use crate::event::NullSink;
use crate::fp::Fp;

#[test]
fn native_slowdown_real_enemy_and_deployed_character_keep_source_ctor_one() {
    let data = crate::c10e_tests::data().expect("real gamedata for source producer fixture");
    for rollback in [0, 507903] {
        let mut battle = Battle::new_with(data, &crate::c13_tests::basic(), NullSink, false,
            BattleOpts {  ..Default::default() }).unwrap();
        while battle.live_ops.is_empty() || battle.live_enemies.is_empty() {
            assert!(battle.frame < 8000, "actual deployed Character and scheduler Enemy");
            battle.tick();
        }
        for uid in battle.live_ops.iter().chain(battle.live_enemies.iter()).copied() {
            assert_eq!(battle.world.attrs[uid as usize].raw[Attr::SlowDown.idx()], Fp::ONE);
            if rollback == 0 {
                assert_eq!(battle.entity_slow_down(uid).unwrap(), Fp::ONE);
                assert_eq!(battle.entity_anim_slow_down(uid).unwrap(), Fp::ONE);
            } else {
                assert!(battle.entity_slow_down(uid).unwrap_err().contains("2048"));
            }
        }
    }
}

#[test]
fn native_slowdown_real_predefined_character_uses_same_raw_constructor_field() {
    let data = crate::c10e_tests::data().expect("real gamedata for predefined source producer");
    let snapshot = crate::c13_tests::level_snap("Obt/Roguelike/RO5/level_rogue5_1-1", "rogue_5");
    let battle = Battle::new_with(data, &snapshot, NullSink, false, BattleOpts::default()).unwrap();
    let units: Vec<_> = (0..battle.world.len() as u32)
        .filter(|&uid| battle.world.unit_meta[uid as usize].predefined).collect();
    assert!(!units.is_empty(), "source stage has actual predefined entities");
    for uid in units {
        assert_eq!(battle.world.attrs[uid as usize].raw[Attr::SlowDown.idx()], Fp::ONE);
        assert_eq!(battle.entity_slow_down(uid).unwrap(), Fp::ONE);
    }
}

#[test]
fn native_slowdown_missing_nondefault_or_modified_host_never_returns_one() {
    let mut attributes = AttrSet::new([Fp::ZERO; N_ATTR]);
    assert!(crate::slowdown::supported_value(&attributes).is_err());
    attributes.raw[Attr::SlowDown.idx()] = Fp::ONE;
    attributes.fin[Attr::SlowDown.idx()] = Fp::ONE;
    assert_eq!(crate::slowdown::supported_value(&attributes).unwrap(), Fp::ONE);
    attributes.raw[Attr::SlowDown.idx()] = Fp::from_ratio(1, 2);
    assert!(crate::slowdown::supported_value(&attributes).is_err());
    attributes.raw[Attr::SlowDown.idx()] = Fp::ONE;
    attributes.fin[Attr::SlowDown.idx()] = Fp::from_ratio(1, 2);
    assert!(crate::slowdown::supported_value(&attributes).is_err());
    assert_eq!(Attr::from_native(36), None);
    assert_eq!(Attr::from_bb_key("slow_down"), None);
}

#[test]
fn converted_anim_kernel_preserves_original_fp_literal_clamp() {
    assert_eq!(crate::slowdown::converted_anim(Fp::ONE), Fp::ONE);
    assert_eq!(crate::slowdown::converted_anim(Fp::ZERO), Fp::from_f32(f32::from_bits(0x3cf5c28f)));
    assert_eq!(crate::slowdown::converted_anim(Fp::from_int(5)), Fp::from_int(4));
    assert_eq!(crate::slowdown::converted_anim(Fp::from_ratio(1, 2)), Fp::from_ratio(1, 2));
}
