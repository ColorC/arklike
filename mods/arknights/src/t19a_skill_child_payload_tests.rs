//! rule engine C143-200 /: stop at an
//! unavailable child leaf, preserve prior effects, do not fabricate success.
use crate as game;
use crate::{enemy_skill::EnemySkillImpl as Skill, fp::Fp};
#[path = "../../ak_game/tests/support/skill_child_payload.rs"]
mod fixture;
use fixture::*;
#[test]
fn missing_middle_buff_stops_later_buff_and_damage_in_both_cast_hosts() {
    for random in [false, true] {
        let (mut b, owner, _) = field(random, 3);
        let u = owner as usize;
        let prefix = marker(&mut b, "payload_prefix");
        let error = bad(&mut b);
        let late = marker(&mut b, "payload_late");
        set_rows(&mut b, owner, random, vec![prefix, error, late]);
        let hp = b.world.hp[u];
        let draws = b.rng_rolls;
        b.enemy_skill_tick(owner);
        assert!(b.buffs.contains_enabled(owner, "payload_prefix", None));
        assert!(!b.buffs.contains_enabled(owner, "payload_late", None));
        assert_eq!(b.world.hp[u], hp, "active-buff failure must precede damage");
        assert!(b
            .refused
            .iter()
            .any(|(_, s)| s.contains("controlled payload leaf")));
        assert_eq!(
            b.world.enemy_skill_cd[u][0].1, 1,
            "keep the existing cast-start prefix, do not invent a refund"
        );
        assert_eq!(b.rng_rolls, draws + u64::from(random));
        if random {
            assert_eq!(b.world.enemy_sp[u], Fp::from_int(3));
        }
    }
}
#[test]
fn invalid_later_spec_preserves_first_effect_instead_of_panicking() {
    let (mut b, owner, _) = field(true, 2);
    let prefix = marker(&mut b, "id_prefix");
    set_rows(&mut b, owner, true, vec![prefix, u32::MAX]);
    b.enemy_skill_tick(owner);
    assert!(b.buffs.contains_enabled(owner, "id_prefix", None));
    assert!(b
        .refused
        .iter()
        .any(|(_, s)| s.contains("buff spec") && s.contains("unproduced")));
}
#[test]
fn missing_or_incomplete_rows_never_turn_into_empty_child_success() {
    for random in [false, true] {
        for missing in [true, false] {
            let (mut b, owner, _) = field(random, 1);
            let u = owner as usize;
            let t = b.world.enemy[u].unwrap().template as usize;
            if random {
                if missing {
                    b.enemy_skill_child_specs[t][0].clear();
                } else {
                    b.enemy_skill_child_specs[t][0] = vec![vec![], vec![]];
                }
            } else if missing {
                b.enemy_skill_specs[t].clear();
            } else {
                b.enemy_skill_specs[t][0].clear();
            }
            let hp = b.world.hp[u];
            b.enemy_skill_tick(owner);
            assert_eq!(b.world.hp[u], hp);
            assert!(
                b.refused.iter().any(|(_, s)| s.contains("spec row")
                    && (s.contains("unproduced") || s.contains("incomplete"))),
                "{:?}",
                b.refused
            );
        }
    }
}
#[test]
fn known_empty_row_can_damage_but_an_unproduced_row_cannot_impersonate_it() {
    let (mut b, owner, _) = field(false, 0);
    let hp = b.world.hp[owner as usize];
    b.enemy_skill_tick(owner);
    assert!(
        b.world.hp[owner as usize] < hp,
        "positive control exercises the following damage stage"
    );
    let (mut b, owner, _) = field(false, 0);
    let u = owner as usize;
    let t = b.world.enemy[u].unwrap().template as usize;
    b.enemy_skill_specs[t].clear();
    let hp = b.world.hp[u];
    b.enemy_skill_tick(owner);
    assert_eq!(b.world.hp[u], hp);
    assert!(b
        .refused
        .iter()
        .any(|(_, s)| s.contains("spec row unproduced")));
}
#[test]
fn legal_immediate_buff_does_not_mean_dependency_failure() {
    let (mut b, owner, _) = field(true, 2);
    let mut instant = crate::buff::BuffSpec::simple(
        "payload_immediate",
        crate::buff::SourceKind::EnemyTalent,
        Some(Fp::ZERO),
        vec![],
    );
    instant.finish_immediately = true;
    let instant = b.buffs.register(instant);
    let late = marker(&mut b, "payload_after_immediate");
    set_rows(&mut b, owner, true, vec![instant, late]);
    b.enemy_skill_tick(owner);
    assert!(b
        .buffs
        .contains_enabled(owner, "payload_after_immediate", None));
    assert!(!b
        .refused
        .iter()
        .any(|(_, s)| s.contains("child buff dependency refused")));
}
#[test]
fn selected_child_selector_missing_is_not_a_successful_noop() {
    let (mut b, owner, _) = field(true, 1);
    let u = owner as usize;
    let t = b.world.enemy[u].unwrap().template as usize;
    let Skill::CooldownRandomCast { children, .. } = &mut b.level.enemies[t].skills[0] else {
        unreachable!()
    };
    for child in children {
        child.ability_selector = None;
    }
    let draws = b.rng_rolls;
    b.enemy_skill_tick(owner);
    assert_eq!(b.rng_rolls, draws + 1);
    assert!(b
        .refused
        .iter()
        .any(|(_, s)| s.contains("selector Host unproduced")));
}
#[test]
fn empty_group_refuses_before_rng_sp_or_trigger_consumption() {
    let (mut b, owner, _) = field(true, 1);
    let u = owner as usize;
    let t = b.world.enemy[u].unwrap().template as usize;
    let Skill::CooldownRandomCast { children, .. } = &mut b.level.enemies[t].skills[0] else {
        unreachable!()
    };
    children.clear();
    let draws = b.rng_rolls;
    b.enemy_skill_tick(owner);
    assert_eq!(b.rng_rolls, draws);
    assert_eq!(b.world.enemy_sp[u], Fp::from_int(5));
    assert_eq!(b.world.enemy_skill_cd[u][0].1, 0);
    assert!(b
        .refused
        .iter()
        .any(|(_, s)| s.contains("child array is empty")));
}
#[test]
fn failed_immediate_child_does_not_advance_to_the_next_enemy_skill() {
    let (mut b, owner, _) = field(false, 1);
    let u = owner as usize;
    let t = b.world.enemy[u].unwrap().template as usize;
    let error = bad(&mut b);
    set_rows(&mut b, owner, false, vec![error]);
    let second = b.level.enemies[t].skills[0].clone();
    b.level.enemies[t].skills.push(second);
    let late = marker(&mut b, "other_skill_must_wait");
    b.enemy_skill_specs[t].push(vec![late]);
    b.enemy_skill_after_specs[t].push(vec![]);
    b.enemy_skill_child_specs[t].push(vec![]);
    b.world.enemy_skill_cd[u].push((Fp::ZERO, 0));
    b.enemy_skill_tick(owner);
    assert_eq!(b.world.enemy_skill_cd[u][1].1, 0);
    assert!(!b
        .buffs
        .contains_enabled(owner, "other_skill_must_wait", None));
}
#[test]
fn delayed_failure_is_consumed_once_and_keeps_other_pending_work_unexecuted() {
    let (mut b, owner, _) = field(false, 1);
    let u = owner as usize;
    let error = bad(&mut b);
    set_rows(&mut b, owner, false, vec![error]);
    b.world.enemy_skill_cd[u][0] = (Fp::from_int(1000), 1);
    b.pending_enemy_casts.push((owner, 0, b.play_time, None));
    b.pending_enemy_casts.push((owner, 0, b.play_time, None));
    let hp = b.world.hp[u];
    b.enemy_skill_tick(owner);
    assert_eq!(b.pending_enemy_casts.len(), 1);
    assert_eq!(b.world.hp[u], hp);
    assert_eq!(b.world.enemy_skill_cd[u][0].1, 1);
    assert!(b
        .refused
        .iter()
        .any(|(_, s)| s.contains("child buff dependency refused")));
}
#[test]
fn missing_projectile_does_not_fall_back_to_direct_damage() {
    let (mut b, owner, _) = field(false, 0);
    let u = owner as usize;
    let t = b.world.enemy[u].unwrap().template as usize;
    let Skill::CooldownCast { projectile, .. } = &mut b.level.enemies[t].skills[0] else {
        unreachable!()
    };
    *projectile = Some("missing_payload_projectile".into());
    let hp = b.world.hp[u];
    b.enemy_skill_tick(owner);
    assert_eq!(b.world.hp[u], hp);
    assert!(b
        .refused
        .iter()
        .any(|(_, s)| s.contains("asset/motion Host unavailable")));
}
#[test]
fn actual_after_plan_cannot_hide_behind_a_missing_after_spec_row() {
    let (mut b, owner, sample) = field(false, 0);
    let u = owner as usize;
    let t = b.world.enemy[u].unwrap().template as usize;
    let Skill::CooldownCast { after, .. } = &mut b.level.enemies[t].skills[0] else {
        unreachable!()
    };
    after.push(sample);
    b.enemy_skill_after_specs[t].clear();

    let hp = b.world.hp[u];
    b.enemy_skill_tick(owner);
    assert_eq!(b.world.hp[u], hp);
    assert!(b
        .refused
        .iter()
        .any(|(_, s)| s.contains("native affecting lifecycle missing")));
}

#[test]
fn ranged_child_buffs_and_damage_wait_for_the_actual_carrier_hit() {
    let (mut b, owner, _) = field(false, 1);
    let u = owner as usize;
    let t = b.world.enemy[u].unwrap().template as usize;
    let Skill::CooldownCast { projectile, .. } = &mut b.level.enemies[t].skills[0] else {
        unreachable!()
    };
    *projectile = Some("projectile_enemy_rockman".into());
    let hp = b.world.hp[u];
    b.enemy_skill_tick(owner);
    assert_eq!(b.world.hp[u], hp);
    assert!(!b.buffs.contains_enabled(owner, "payload_marker_0", None));
    assert_eq!(b.projectiles.len(), 1);
    b.projectiles_tick();
    assert!(b.buffs.contains_enabled(owner, "payload_marker_0", None));
    assert!(b.world.hp[u] < hp);
    assert!(
        !b.refused
            .iter()
            .any(|(_, s)| s.contains("enemy skill projectile")),
        "{:?}",
        b.refused
    );
}
#[test]
fn projectile_hit_failure_keeps_buff_prefix_and_stops_later_buffs_and_damage() {
    let (mut b, owner, _) = field(false, 3);
    let u = owner as usize;
    let t = b.world.enemy[u].unwrap().template as usize;
    let bad = bad(&mut b);
    let row = b.enemy_skill_specs[t][0].clone();
    set_rows(&mut b, owner, false, vec![row[0], bad, row[2]]);
    let Skill::CooldownCast { projectile, .. } = &mut b.level.enemies[t].skills[0] else {
        unreachable!()
    };
    *projectile = Some("projectile_enemy_rockman".into());
    let hp = b.world.hp[u];
    b.enemy_skill_tick(owner);
    assert_eq!(b.world.hp[u], hp);
    assert!(!b.buffs.contains_enabled(owner, "payload_marker_0", None));
    b.projectiles_tick();
    assert!(b.buffs.contains_enabled(owner, "payload_marker_0", None));
    assert!(!b.buffs.contains_enabled(owner, "payload_marker_2", None));
    assert_eq!(b.world.hp[u], hp);
    assert!(b
        .refused
        .iter()
        .any(|(_, s)| s.contains("child buff dependency refused")));
}
#[test]
fn unproduced_projectile_controller_is_a_refusal_not_launch_buffs_or_direct_damage() {
    let (mut b, owner, _) = field(false, 1);
    let u = owner as usize;
    let t = b.world.enemy[u].unwrap().template as usize;
    let Skill::CooldownCast { projectile, .. } = &mut b.level.enemies[t].skills[0] else {
        unreachable!()
    };
    *projectile = Some("controlled_missing_controller".into());
    b.proj_specs.insert(
        "controlled_missing_controller".into(),
        Some(std::sync::Arc::new(crate::nodes::ProjSpec {
            key: "controlled_missing_controller".into(),
            speed: crate::fp::Fp::ONE,
            area: None,
            actions: vec![],
            reached_actions: vec![],
            hits: None,
        })),
    );
    let hp = b.world.hp[u];
    b.enemy_skill_tick(owner);
    assert_eq!(b.world.hp[u], hp);
    assert!(!b.buffs.contains_enabled(owner, "payload_marker_0", None));
    assert!(b.projectiles.is_empty());
    assert!(b
        .refused
        .iter()
        .any(|(_, s)| s.contains("A-9309") && s.contains("controller evidence missing")));
}

#[test]
fn unavailable_projectile_buff_context_keeps_only_the_prior_prefix() {
    let (mut b, owner, _) = field(false, 3);
    let u = owner as usize;
    let t = b.world.enemy[u].unwrap().template as usize;
    let row = b.enemy_skill_specs[t][0].clone();
    b.buffs.specs[row[1] as usize].graph =
        Some(std::sync::Arc::new(crate::nodes::Graph::default()));
    let Skill::CooldownCast { projectile, .. } = &mut b.level.enemies[t].skills[0] else {
        unreachable!()
    };
    *projectile = Some("projectile_enemy_rockman".into());
    let hp = b.world.hp[u];
    b.enemy_skill_tick(owner);
    b.projectiles_tick();
    assert!(b.buffs.contains_enabled(owner, "payload_marker_0", None));
    assert!(!b.buffs.contains_enabled(owner, "payload_marker_1", None));
    assert!(!b.buffs.contains_enabled(owner, "payload_marker_2", None));
    assert_eq!(b.world.hp[u], hp);
    assert!(b
        .refused
        .iter()
        .any(|(_, s)| s.contains("A-9309") && s.contains("Context Host unavailable")));
}

#[test]
fn serialized_projectile_behaviour_cannot_hide_behind_a_flat_proj_spec() {
    let (mut b, owner, _) = field(false, 1);
    let u = owner as usize;
    let t = b.world.enemy[u].unwrap().template as usize;
    let Skill::CooldownCast { projectile, .. } = &mut b.level.enemies[t].skills[0] else {
        unreachable!()
    };
    *projectile = Some("projectile_enemy_smsha_s".into());
    let hp = b.world.hp[u];
    b.enemy_skill_tick(owner);
    assert!(b.projectiles.is_empty());
    assert!(!b.buffs.contains_enabled(owner, "payload_marker_0", None));
    assert_eq!(b.world.hp[u], hp);
    assert!(
        b.refused
            .iter()
            .any(|(_, s)| s.contains("A-9310") && s.contains("ChainLightning")),
        "{:?}",
        b.refused
    );
}
