//! rule engine ARM36-57 -> C124-130.
//! Exact authored Cpp payloads with explicitly controlled animation inputs;
//! these do not supply the missing production Spine/enemy DB assets.
use crate::component::CKind;
use crate::buff::{BuffSpec, SourceKind};

fn failed_start() -> (crate::c10o_tests::B, u32, u32) {
    let (mut b, target, owner) = crate::t18a_selectable_group_tests::field("enemy_10190_pppham");
    let ti = b.world.enemy[owner as usize].unwrap().template as usize;
    let i = b.level.enemies[ti].comp.abilities.iter().position(|a|
        a.path.ends_with("/NormalAttack") && matches!(a.kind, CKind::CastBuff { .. })).unwrap();
    let CKind::CastBuff { event, .. } = &mut b.level.enemies[ti].comp.abilities[i].kind else { unreachable!() };
    // Invoke the original finish action at child cast-start in this fixture.
    // Its nested trigger Host fails; no source template/old expectation edits.
    *event = 2;
    let mut missing = BuffSpec::simple("enemy_pppham[power_attack_trigger]", SourceKind::EnemyTalent, None, vec![]);
    missing.trigger_count = Err("fixture actual trigger count Host unavailable".into());
    let spec = b.buffs.register(missing); b.add_buff(spec, owner, Some(owner)).unwrap();
    b.sink.out.clear(); b.refused.clear();
    (b, target, owner)
}

#[test]
fn failed_real_child_cast_does_not_publish_parent_accepted_config() {
    let (mut b, target, owner) = failed_start();
    let u = owner as usize;
    let hp = b.world.hp[target as usize];
    assert_eq!(b.world.esm[u].groups[1].last, None);
    b.enemy_fsm_update(owner);
    assert!(b.refused.iter().any(|(_, s)| s.contains("fixture actual trigger count Host unavailable")));
    assert!(b.refused.iter().any(|(_, s)| s.contains("real child CastToTarget dependency failed")));
    assert_eq!(b.world.esm[u].groups[1].last, None,
        "06016ae6's success stores are after the actual 06016b06 call");
    assert_eq!(b.world.esm[u].groups[1].loop_index, 0);
    assert_eq!(b.world.esm[u].groups[1].current, None);
    assert_eq!(b.world.esm[u].casting, 0);
    assert_eq!(b.world.hp[target as usize], hp);
    assert!(!crate::c10o_tests::events(&b).iter().any(|e| e["kind"] == "attack_start"));
}

#[test]
fn successful_real_child_runs_once_before_parent_records_it_and_completes_its_buffs() {
    let (mut b, target, owner) = crate::t18a_selectable_group_tests::field("enemy_10190_pppham");
    let u = owner as usize;
    let rolls = b.rng_rolls;
    let hp = b.world.hp[target as usize];
    b.enemy_fsm_update(owner); b.phase_native_coroutines();
    assert_eq!(b.world.esm[u].groups[1].last, Some(1));
    assert_eq!(b.world.esm[u].groups[1].current, Some(1));
    assert_eq!(crate::c10o_tests::events(&b).iter().filter(|e| e["kind"] == "attack_start").count(), 1,
        "outer wrapper must not cast the same child a second time");
    for _ in 0..200 { if b.world.esm[u].casting == 0 { break; } b.enemy_fsm_update(owner); b.phase_native_coroutines(); }
    assert_eq!(b.world.esm[u].groups[1].current, None);
    assert!(b.world.hp[target as usize] < hp);
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    let text = serde_json::to_string(&crate::c10o_tests::events(&b)).unwrap();
    assert!(text.contains("normal_attack_finish"));
    assert!(!text.contains("power_attack_finish"));
    assert_eq!(b.rng_rolls, rolls);
}

#[test]
fn unavailable_child_facing_stops_before_attack_events_and_parent_success() {
    let (mut b, target, owner) = crate::t18a_selectable_group_tests::field("enemy_10190_pppham");
    let u = owner as usize;
    b.world.comp[u].as_mut().unwrap().mode_known = false;
    let hp = b.world.hp[target as usize];
    b.enemy_fsm_update(owner);
    assert!(b.refused.iter().any(|(_, s)| s.contains("current mode source unknown")));
    assert_eq!(b.world.esm[u].groups[1].last, None);
    assert_eq!(b.world.esm[u].groups[1].current, None);
    assert_eq!(b.world.esm[u].casting, 0);
    assert_eq!(b.world.hp[target as usize], hp);
    assert!(!crate::c10o_tests::events(&b).iter().any(|e| e["kind"] == "attack_start"));
}
