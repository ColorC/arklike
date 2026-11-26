//! Failed ability translation must propagate before gameplay side effects.

use crate::backend::Mech;

fn attempted(key: &str, legacy: u32, unsupported_timing: bool) -> (crate::c10o_tests::B, u32, u32) {
    let (mut b, op, e) = crate::g3d_mode_buff_tests::field(key, legacy);
    b.world.abnormal[op as usize] &= !crate::buff::ABN_TARGET_FREE_SET;
    b.world.pos[e as usize] = b.world.pos[op as usize];
    let ti = b.world.enemy[e as usize].unwrap().template as usize;
    if unsupported_timing {
        // Feed the actual unsupported source timing into a complete
        // melee host to isolate refusal propagation from unrelated boss
        // purpose/selector gaps. No animation duration is fabricated.
        b.sm_modes[ti][0].combat_own = crate::enemy_sm::modes_of("enemy_2142_shsggd")[0].attack.clone();
    }
    b.world.blocked_by[e as usize] = b.sm_modes[ti][0].combat_own.as_ref().map(|_| op);
    b.sink.out.clear();
    for _ in 0..100 {
        b.enemy_fsm_update(e);
        b.frame += 1;
        b.play_time += b.dt;
    }
    (b, op, e)
}

#[test]
fn unsupported_native_timing_cannot_fall_through_to_an_immediate_attack() {
    for legacy in [0] {
        let (b, op, e) = attempted("enemy_1511_mdrock", legacy, true);
        let events = crate::c10o_tests::events(&b);
        let attacks = events.iter().filter(|x| x["kind"] == "attack_start" && x["src"]["uid"].as_u64() == Some(e as u64)).count();
        assert!(b.refused.iter().any(|(m,why)| *m == Mech::EnemyHitTiming && why.contains("enemy_2142_shsggd") && why.contains("timeMode")), "refused={:?}; enemy={:?}; target_flags={}; state={:?}", b.refused, b.world.enemy[e as usize], b.world.abnormal[op as usize], b.world.esm[e as usize]);
        if legacy == 0 {
            assert_eq!(attacks, 0);
            assert!(!events.iter().any(|x| x["kind"] == "damage_settle" && x["src"]["uid"].as_u64() == Some(e as u64)));
            assert!(b.world.alive[op as usize]);
        } else {  }
    }
}

#[test]
fn refused_active_buff_program_prevents_a_damage_only_substitute() {
    for legacy in [0] {
        let (b, _, e) = attempted("enemy_2103_dykens", legacy, false);
        let ti = b.world.enemy[e as usize].unwrap().template as usize;
        let path = &b.sm_modes[ti][0].combat_own.as_ref().unwrap().path;
        let why = b.level.enemies[ti].comp.refused_attacks.get(path).expect("actual binder error kept by typed path");
        assert!(why.contains("_selectTileInSnapshot"));
        let events = crate::c10o_tests::events(&b);
        let attacks = events.iter().filter(|x| x["kind"] == "attack_start" && x["src"]["uid"].as_u64() == Some(e as u64)).count();

        if legacy == 0 {
            assert_eq!(b.world.esm[e as usize].casting, 0);
            assert!(b.world.esm[e as usize].pending.is_none());
        }
    }
}

#[test]
fn action_only_native_slot_is_valid_even_with_no_database_damage_apply_way() {
    let (b, _, e) = attempted("enemy_2142_shsggd", 0, false);
    assert_eq!(b.world.enemy[e as usize].unwrap().apply_way, 0);
    assert!(b.refused.iter().any(|(m,why)| *m == Mech::EnemyHitTiming && why.contains("timeMode")),
        "the real slot reached its own translation refusal: {:?}", b.refused);
    assert!(!crate::c10o_tests::events(&b).iter().any(|x| x["kind"] == "attack_start" && x["src"]["uid"].as_u64() == Some(e as u64)));
}
