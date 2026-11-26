//! Source: rule engine FinishIfNot C44-64;
//! Standard.OnCastEnd C131 before Random/Selectable callbacks.
//! Controlled callback inputs are not native/Battle readiness evidence.
use crate as game;
use crate::{enemy_sm, fp::Fp};
#[path = "../../ak_game/tests/support/group_interrupt.rs"]
mod fixture;
use fixture::{events, fail_selected_end, random_field};
fn started() -> (fixture::B, u32, u32) {
    let (mut b, target, owner) = random_field();
    b.enemy_fsm_update(owner);
    assert_eq!(b.world.esm[owner as usize].casting, enemy_sm::COMBAT);
    assert!(b.world.esm[owner as usize].pending.is_some());
    (b, target, owner)
}

// The authored Cpp behaviours run on SpellEnd(5). To exercise the same
// payload under OnCastEnd(3), this fixture supplies event3 explicitly.
// Preserve the authored-event negative test below; production assets stay5.
fn cpp_end_field(key: &str) -> (crate::c10o_tests::B, u32, u32) {
    let (mut b, target, owner) = crate::t18a_selectable_group_tests::field(key);
    let ti = b.world.enemy[owner as usize].unwrap().template as usize;
    let mut changed = 0;
    for a in &mut b.level.enemies[ti].comp.abilities {
        if let crate::component::CKind::CastBuff { event, .. } = &mut a.kind {
            assert_eq!(
                *event, 5,
                "asset _runActionOnEvent, not an inferred finish label"
            );
            *event = 3;
            changed += 1;
        }
    }
    assert_eq!(changed, 2);
    (b, target, owner)
}
#[test]
fn random_child_end_runs_before_receiver_clear_and_interrupt_is_idempotent() {
    let (mut b, target, owner) = started();
    let u = owner as usize;
    let selected = b.world.esm[u].groups[1].current.unwrap();
    let hp = b.world.hp[target as usize];
    let cd = b.world.esm[u].combat_cd;
    let rolls = b.rng_rolls;
    b.interrupt_cast(owner);
    assert!(events(&b).contains(&format!("fixture_child_{selected}_end")));
    assert!(!events(&b).contains(&format!("fixture_child_{}_end", 1 - selected)));
    assert!(b.world.esm[u].pending.is_none());
    assert_eq!(b.world.esm[u].casting, 0);
    assert_eq!(b.world.esm[u].groups[1].current, None);
    assert!(b.world.esm[u].groups[1]
        .cooldowns
        .iter()
        .all(|v| *v == Fp::ZERO));
    assert_eq!(b.world.esm[u].combat_cd, cd);
    assert_eq!(b.world.hp[target as usize], hp);
    let log = b.sink.out.clone();
    b.interrupt_cast(owner);
    assert_eq!(b.sink.out, log);
    assert_eq!(b.rng_rolls, rolls);
}
#[test]
fn stun_state_exit_runs_selected_child_end_before_parent_completion() {
    let (mut b, _, owner) = started();
    let u = owner as usize;
    let selected = b.world.esm[u].groups[1].current.unwrap();
    b.world.abnormal[u] |= crate::buff::ABN_STUNNED;
    b.enemy_fsm_update(owner);
    assert!(events(&b).contains(&format!("fixture_child_{selected}_end")));
    assert_eq!(b.world.esm[u].state, enemy_sm::STUN);
    assert_eq!(b.world.esm[u].groups[1].current, None);
    assert!(b.world.esm[u].groups[1]
        .cooldowns
        .iter()
        .all(|v| *v == Fp::ZERO));
}
#[test]
fn configured_selectable_normal_end_payload_is_not_lost_on_explicit_interrupt() {
    for key in ["enemy_10190_pppham", "enemy_10190_pppham_2"] {
        let (mut b, _, owner) = cpp_end_field(key);
        b.enemy_fsm_update(owner);
        assert_eq!(b.world.esm[owner as usize].groups[1].current, Some(1));
        b.interrupt_cast(owner);
        let text = events(&b);
        assert!(text.contains("normal_attack_finish"));
        assert!(!text.contains("power_attack_finish"));
        assert_eq!(b.world.esm[owner as usize].groups[1].current, None);
    }
}
#[test]
fn selected_power_child_releases_its_real_flag_on_stun_exit() {
    let (mut b, _, owner) = cpp_end_field("enemy_10190_pppham_2");
    let flag = b.buffs.register(crate::buff::BuffSpec::simple(
        "enemy_pppham[power_attack_flag]",
        crate::buff::SourceKind::EnemyTalent,
        None,
        vec![],
    ));
    b.add_buff(flag, owner, Some(owner));
    b.enemy_fsm_update(owner);
    assert_eq!(b.world.esm[owner as usize].groups[1].current, Some(0));
    b.world.abnormal[owner as usize] |= crate::buff::ABN_STUNNED;
    b.enemy_fsm_update(owner);
    assert!(events(&b).contains("power_attack_finish"));
    assert!(!b
        .buffs
        .contains_enabled(owner, "enemy_pppham[power_attack_flag]", None));
}
#[test]
fn failing_end_leaf_keeps_prefix_and_cooldowns_without_later_leaves() {
    let (mut b, _, owner) = started();
    let u = owner as usize;
    fail_selected_end(&mut b, owner);
    let cds = b.world.esm[u].groups[1].cooldowns;
    let last = b.world.esm[u].groups[1].last;
    b.interrupt_cast(owner);
    assert!(b
        .refused
        .iter()
        .any(|(_, s)| s.contains("fixture unavailable end leaf")));
    assert!(events(&b).contains("fixture_child_"));
    assert!(!events(&b).contains("fixture_late_end_leaf"));
    assert_eq!(b.world.esm[u].groups[1].cooldowns, cds);
    assert_eq!(b.world.esm[u].groups[1].last, last);
    assert_eq!(
        b.world.esm[u].groups[1].current, None,
        "retirement is not successful parent completion"
    );
    assert!(b.world.esm[u].pending.is_none());
    assert_eq!(b.world.esm[u].casting, 0);
}
#[test]
fn failing_end_does_not_publish_new_state_or_mode() {
    for mode in [false, true] {
        let (mut b, _, owner) = started();
        let u = owner as usize;
        fail_selected_end(&mut b, owner);
        b.sink.out.clear();
        if mode {
            b.comp_switch_mode(owner, 1, "source_end_failure");
        } else {
            b.world.abnormal[u] |= crate::buff::ABN_STUNNED;
            b.enemy_fsm_update(owner);
        }
        assert!(
            b.refused
                .iter()
                .any(|(_, s)| s.contains("fixture unavailable end leaf")),
            "{:?}",
            b.refused
        );
        assert_eq!(b.world.esm[u].state, enemy_sm::COMBAT);
        assert_eq!(b.world.comp[u].as_ref().unwrap().mode, 0);
        assert!(!events(&b).contains("mode_change"));
        assert!(b.world.esm[u].groups[1]
            .cooldowns
            .iter()
            .any(|v| *v > Fp::ZERO));
    }
}
#[test]
fn failed_old_child_end_cannot_start_replacement_skill_in_either_interrupt_branch() {
    for interrupt in [0, 1, 2] {
        let (mut b, _, owner) = started();
        let u = owner as usize;
        fail_selected_end(&mut b, owner);
        let ti = b.world.enemy[u].unwrap().template as usize;
        let mut skill = b.level.enemies[ti].comp.abilities[0].clone();
        let timing = b.sm_modes[ti][0]
            .combat_own
            .as_ref()
            .unwrap()
            .group
            .as_ref()
            .unwrap()
            .children[0]
            .timing
            .unwrap();
        skill.kind = crate::component::CKind::SkillCast {
            alias: "controlled_replacement".into(),
            family: 3,
            timing,
            cooldown: Some(Fp::ONE),
            facing: Default::default(),
        };
        let i = b.level.enemies[ti].comp.abilities.len();
        b.level.enemies[ti].comp.abilities.push(skill);
        b.comp_specs[ti].push(Default::default());
        assert!(!b.trigger_enemy_skill(owner, i, interrupt));
        assert!(b
            .refused
            .iter()
            .any(|(_, s)| s.contains("fixture unavailable end leaf")));
        assert_eq!(b.world.esm[u].skill, None);
        assert_eq!(b.world.esm[u].casting, 0);
    }
}
#[test]
fn normal_completion_failure_retires_captured_slot_without_successful_group_reset() {
    let (mut b, _, owner) = started();
    let u = owner as usize;
    fail_selected_end(&mut b, owner);
    b.world.esm[u].combat_cd = Fp::from_int(1000);
    for _ in 0..200 {
        b.enemy_fsm_update(owner);
        if b.world.esm[u].casting == 0 {
            break;
        }
    }
    assert!(b
        .refused
        .iter()
        .any(|(_, s)| s.contains("fixture unavailable end leaf")));
    assert_eq!(b.world.esm[u].groups[1].current, None);
    assert!(b.world.esm[u].groups[1]
        .cooldowns
        .iter()
        .any(|v| *v > Fp::ZERO));
}

#[test]
fn authored_spell_end5_payload_does_not_run_on_early_cast_end3() {
    let (mut b, _, owner) = crate::t18a_selectable_group_tests::field("enemy_10190_pppham_2");
    let flag = b.buffs.register(crate::buff::BuffSpec::simple(
        "enemy_pppham[power_attack_flag]",
        crate::buff::SourceKind::EnemyTalent,
        None,
        vec![],
    ));
    b.add_buff(flag, owner, Some(owner));
    b.enemy_fsm_update(owner);
    assert_eq!(b.world.esm[owner as usize].groups[1].current, Some(0));
    b.sink.out.clear();
    b.interrupt_cast(owner);
    assert!(!events(&b).contains("power_attack_finish"));
    assert!(!events(&b).contains("normal_attack_finish"));
    assert!(b
        .buffs
        .contains_enabled(owner, "enemy_pppham[power_attack_flag]", None));
}
