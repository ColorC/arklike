
use crate::operator_attack_slots::{self as slots, Mode};
use serde_json::Value;
use std::collections::BTreeMap;

fn all_modes() -> BTreeMap<String, Vec<Mode>> {
    let v: Value = serde_json::from_str(crate::rule_data_str!("operator_attack_slots.json")).unwrap();
    serde_json::from_value(v["units"].clone()).unwrap()
}

#[test]
fn native_census_retains_all_52_never_slots_and_all_authored_mode_indices() {
    let all = all_modes();
    assert_eq!(all.len(), 40);
    assert_eq!(all.values().map(Vec::len).sum::<usize>(), 149);
    let mut never = 0;
    for (unit, modes) in &all {
        for (index, mode) in modes.iter().enumerate() {
            assert_eq!(&slots::modes(unit).unwrap()[index], mode);
            if mode.attack_trigger.as_ref().is_some_and(|t| t.class == "NeverTrigger") {
                never += 1;
                assert!(mode.attack.is_some());
                assert!(mode.combat.is_none());
                assert!(slots::suppress_search(unit, Some(index), false).unwrap());
            } else {
                assert!(!slots::suppress_search(unit, Some(index), false).unwrap());
            }
        }
    }
    assert_eq!(never, 52);
}

#[test]
fn actual_mlynar_attack_is_animattack_and_never_trigger_not_s1_or_a_fabricated_attack_path() {
    let modes = slots::modes("char_4064_mlynar").unwrap();
    assert_eq!(modes.len(), 4);
    let attack = modes[0].attack.as_ref().unwrap();
    assert_eq!(attack.path, "char_4064_mlynar/Modes/Default/Body/AnimAttack");
    assert_eq!(attack.class, "EmptyAnimatedAbility");
    let trigger = modes[0].attack_trigger.as_ref().unwrap();
    assert_eq!(trigger.path, attack.path);
    assert_ne!(trigger.path_id, attack.path_id, "two components at the same GameObject are different objects");
    assert_eq!(trigger.class, "NeverTrigger");
    assert!(slots::suppress_search("char_4064_mlynar", Some(0), false).unwrap());
    assert!(!slots::suppress_search("char_4064_mlynar", Some(1), false).unwrap());
    // Q10a resolves the authored AnimAttack reference. It must remain the
    // actual EmptyAnimatedAbility, with its own unsupported _timeMode 1,
    // rather than inventing timing or borrowing the skill's S1 attack.
    let timing=crate::attack_timing::record_for_slot("char_4064_mlynar",0,false).unwrap().unwrap();
    assert_eq!(timing.class,"EmptyAnimatedAbility");
    assert_eq!(timing.refused.as_deref(),Some("_timeMode 1"));
    assert!(std::ptr::eq(timing,crate::attack_timing::lookup_path(&attack.path).unwrap()));
}

#[test]
fn replacement_and_combat_producers_cannot_be_discarded_to_apply_a_base_never_trigger() {
    let mode = slots::modes("char_4064_mlynar").unwrap()[0].clone();
    assert!(slots::never_search(&mode, true).unwrap_err().contains("replacement trigger"));
    let mut combat = mode.clone(); combat.combat = combat.attack.clone();
    assert!(slots::never_search(&combat, false).unwrap_err().contains("combat slot"));
    let mut no_attack = mode; no_attack.attack = None;
    assert!(slots::never_search(&no_attack, false).unwrap_err().contains("actual attack object"));
}

#[test]
fn unknown_mode_is_an_error_and_non_never_branch_keeps_its_own_host() {
    assert!(slots::suppress_search("char_4064_mlynar", None, false).unwrap_err().contains("unknown"));
    assert!(slots::suppress_search("char_4064_mlynar", Some(4), false).unwrap_err().contains("outside"));
    assert!(!slots::suppress_search("not_in_this_class_census", None, false).unwrap());
    let mut mode = slots::modes("char_4064_mlynar").unwrap()[0].clone();
    mode.attack_trigger.as_mut().unwrap().class = "SelectorTrigger".into();
    assert!(!slots::never_search(&mode, true).unwrap(), "this sub-contract does not suppress other triggers");
}

#[test]
fn production_operator_update_observes_never_before_starting_a_cast() {
    let data = crate::c10o_tests::data().expect("gamedata");
    for legacy in [false] {
        let (mut b, owner) = crate::c10o_tests::field(data, crate::c10o_tests::top(data, "char_4064_mlynar", 0), 1);
        // Exercise the older ds2 contract independently of Q13 control.

        let target = b.live_enemies[0];
        b.world.pos[target as usize] = b.world.pos[owner as usize];
        let before_hp = b.world.hp[target as usize];
        b.refused.clear();
        let events = crate::c17_tests::start(&mut b, owner, target);
        assert_eq!(b.world.hp[target as usize], before_hp, "neither branch restores immediate fake damage");
        assert!(b.world.op_cast[owner as usize].is_none());
        if legacy {
            assert!(b.refused.iter().any(|(_, r)| r.contains("Default/Attack: _timeMode 1")),
                "the actual unsupported AnimAttack is refused; no missing record or fabricated S1 cast");
        } else {
            assert!(!b.refused.iter().any(|(_, r)| r.contains("no attack slot record")), "NeverTrigger does not attempt the cast");
            assert_eq!(b.world.op_state[owner as usize], crate::systems::combat::OP_IDLE);
            assert!(!events.iter().any(|e| e["kind"] == "attack_start" || e["kind"] == "target_select"));
        }
    }
}

#[test]
fn same_trigger_suppresses_a_melee_slot_and_unknown_runtime_mode_refuses() {
    let data = crate::c10o_tests::data().expect("gamedata");
    let (mut b, owner) = crate::c10o_tests::field(data, crate::c10o_tests::top(data, "char_486_takila", 0), 1);

     // explicitly enable the A-8101 candidate
    let target = b.live_enemies[0];
    b.world.pos[target as usize] = b.world.pos[owner as usize];
    assert_eq!(slots::modes("char_486_takila").unwrap()[0].attack.as_ref().unwrap().class, "MeleeAttack");
    let events = crate::c17_tests::start(&mut b, owner, target);
    assert!(!events.iter().any(|e| e["kind"] == "attack_start"));
    assert!(b.world.op_cast[owner as usize].is_none());
    b.world.comp[owner as usize].as_mut().unwrap().mode_known = false;
    b.refused.clear();
    crate::c17_tests::start(&mut b, owner, target);
    assert!(b.refused.iter().any(|(_, r)| r.contains("native current mode is unknown")));
    b.world.comp[owner as usize].as_mut().unwrap().mode_known = true;

    let events = crate::c17_tests::start(&mut b, owner, target);

}
