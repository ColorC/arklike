//! A6 g4 #3: trap_061_creep `Talents/1` GlobalAuraAbility TargetValidator
//! `_targetOptions` with `ignoreTargetFree 1` + `onlyIgnoreSomeOfTargetFreeCase 1`
//! + `abnormalFlag 5` (INVINCIBLE) + `abnormalCombo 2` (ISOLATE).
//! Native: TargetOptions._VerifyAdvanced a40eb0 L85-97 ->
//! Entity.IsStillTargetFreeWithImmuneFlag 727280 L45-50 ->
//! isTargetFreeWithImmuneFlag 73aa30 L44-74 ->
//! Attributes.GetAbnormalFlagWithImmune 677c50.
use crate::{
    attributes::{Attr, AttrSet, N_ATTR},
    battle::Battle,
    component::TargetFilter,
    event::{NullSink, Side},
    fp::Fp,
    world::Uid,
};
type B = Battle<NullSink>;

fn validator(flag: i64, combo: i64) -> crate::prefab::Comp {
    crate::prefab::Comp {
        class: "TargetValidator".into(),
        opts: std::collections::BTreeMap::from([(
            "_targetOptions".into(),
            serde_json::json!({"targetSide": 2, "targetMotion": 1, "targetCategory": 1, "enableAdvancedOptions": 1,
                "ignoreTargetFree": 1, "onlyIgnoreSomeOfTargetFreeCase": 1, "abnormalFlag": flag, "abnormalCombo": combo}),
        )]),
        ..Default::default()
    }
}

fn unit(b: &mut B, side: Side, x: f64) -> Uid {
    let mut a = [Fp::ZERO; N_ATTR];
    a[Attr::MaxHp.idx()] = Fp::from_int(1000);
    let u = b.world.spawn(side, 1, (Fp::from_data(x), Fp::from_data(2.0)), AttrSet::new(a));
    b.buffs.ensure_owner(u);
    u
}

fn scene() -> (B, Uid, Uid) {
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO2/level_rogue2_4-5", "rogue_2");
    let mut b = Battle::new(crate::c10e_tests::data().unwrap(), &s, NullSink, false).unwrap();
    b.sched.done = true;
    let owner = unit(&mut b, Side::Ally, 1.0);
    let target = unit(&mut b, Side::Enemy, 2.0);
    b.refused.clear();
    (b, owner, target)
}

#[test]
// The creep validator compiles to the selective branch: the ordinary
// other-side isTargetFree test is off, (flag 5, combo 2) is kept.
fn creep_validator_keeps_the_selective_flag_and_combo() {
    let f = crate::component::target_filter(&validator(5, 2)).unwrap();
    assert_eq!(f.selective, Some((5, 2)));
    assert!(!f.tf);
    assert!(f.atf);
    // Out-of-enum values refuse instead of being ignored.
    assert!(crate::component::target_filter(&validator(47, 2)).is_err());
    assert!(crate::component::target_filter(&validator(5, 4)).is_err());
    // Other `_targetOptions` readers still refuse the branch.
    assert!(TargetFilter::target_free_checks(&|k| match k {
        "enableAdvancedOptions" | "ignoreTargetFree" | "onlyIgnoreSomeOfTargetFreeCase" => 1,
        _ => 0,
    })
    .is_err());
}

#[test]
// A direct INVINCIBLE (RebornState modifier, native bits 3/5/8) is
// suppressed by immune flag 5, so the target still passes; with no
// suppression (flag 0x2e, combo 3) the same target fails; a disappeared
// target always fails (727280 L45-50).
fn creep_selective_validator_exempts_only_direct_invincible() {
    let (mut b, owner, target) = scene();
    let creep = crate::component::target_filter(&validator(5, 2)).unwrap();
    let plain = crate::component::target_filter(&validator(46, 3)).unwrap();
    assert!(b.passes(owner, target, creep));
    assert!(b.passes(owner, target, plain));
    b.reborn_state_modifiers.insert(target);
    assert!(b.passes(owner, target, creep), "direct INVINCIBLE is the exempted flag");
    assert!(!b.passes(owner, target, plain), "without the exemption INVINCIBLE is target-free");
    b.reborn_state_modifiers.remove(&target);
    b.world.disappeared[target as usize] = true;
    assert!(!b.passes(owner, target, creep));
    b.world.disappeared[target as usize] = false;
    b.tick();
    assert!(b.refused.is_empty(), "{:?}", b.refused);
}

#[test]
// Both creep levels now create trap_061_creep with no load refusal.
fn creep_levels_create_the_creep_without_refusals() {
    let data = crate::c10e_tests::data().expect("real gamedata");
    for level in ["Obt/Roguelike/RO2/level_rogue2_4-5", "Obt/Roguelike/RO2/level_rogue2_5-7"] {
        let s = crate::c13_tests::level_snap(level, "rogue_2");
        let b = Battle::new(data, &s, NullSink, false).unwrap();
        let decl = b.level.predefined.iter().find(|p| p.key == "trap_061_creep").expect("declaration");
        assert_eq!(decl.creation_refusal, None, "{level}");
        assert!(b.level.load_refusals.is_empty(), "{level}: {:?}", b.level.load_refusals);
    }
}
