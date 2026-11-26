//! inherited Unit._modes are fed to the ordinary enemy state machine.
use crate::battle::{ Battle, BattleOpts};
use crate::enemy_sm::{self, SlotKind, MOVE, STUN};
use crate::event::NullSink;
use crate::fp::Fp;

#[test]
fn inherited_unit_modes_preserve_the_serialized_order_and_rollback() {
    // PropLikeEnemy, not the exact Enemy class. The two serialized modes
    // are Default (ranged) then DieMode (no attack or combat).
    let key = "enemy_2101_dyspll";
    let m = enemy_sm::modes_of(key);
    assert_eq!(m.len(), 2);
    assert_eq!(m[0].attack.as_ref().unwrap().kind, SlotKind::Ranged(Some("projectile_enemy_dyspll")));
    assert_eq!(m[0].attack.as_ref().unwrap().clip, Some(Fp::from_data(0.5)));
    assert!(m[1].attack.is_none() && m[1].combat_own.is_none());

    // The pre-existing exact-Enemy asset keeps the old slots.
    let old = "enemy_1101_plkght";
    let a = enemy_sm::modes_of(old);

}

#[test]
fn inherited_enemy_uses_fsm_and_ticks_stun_in_a_loaded_battle() {
    let Some(data) = crate::c10e_tests::data() else { return };
    let snapshot = crate::c10e_tests::snap(
        "rogue_2", "ro2_n_5_8", &serde_json::json!("Obt/Roguelike/RO2/level_rogue2_5-8"),
    );
    let mut b = Battle::new_with(data, &snapshot, NullSink, false, BattleOpts::default()).unwrap();
    let ti = b.level.enemies.iter().position(|t| t.prefab == "enemy_1288_duskls_2").expect("serialized subclass in level");
    assert!(!b.sm_modes[ti].is_empty());
    let e = loop {
        b.tick();
        if let Some(&e) = b.live_enemies.iter().find(|&&e| b.world.enemy[e as usize].is_some_and(|e| e.template as usize == ti)) { break e }
        assert!(b.frame < 20000 && b.outcome.is_none(), "subclass did not spawn");
    };
    assert!(b.sm_enabled(e));
    b.world.esm[e as usize].state = MOVE;
    b.world.esm[e as usize].combat_cd = Fp::from_int(10);
    let stun = b.stun_spec(Fp::ONE);
    b.add_buff(stun, e, None);
    let cd = b.world.esm[e as usize].combat_cd;
    b.tick();
    assert_eq!(b.world.esm[e as usize].state, STUN);
    assert!(b.world.esm[e as usize].combat_cd < cd, "Entity.OnTick ticks abilities while stunned");
    let pos = b.world.pos[e as usize];
    let mut left = false;
    for _ in 0..40 {
        b.tick();
        if b.world.esm[e as usize].state == STUN {
            assert_eq!(b.world.pos[e as usize], pos);
        } else {
            assert_eq!(b.world.esm[e as usize].state, MOVE);
            assert_eq!(b.world.pos[e as usize], pos, "SwitchState enters MOVE; its tick waits until the next frame");
            left = true;
            break;
        }
    }
    assert!(left);
    assert!(!b.refused.iter().any(|(m, d)| *m == crate::backend::Mech::EnemyStateMachine && d.starts_with("enemy_1288_duskls_2:")));

    let old = Battle::new_with(data, &snapshot, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    assert!(old.sm_modes[ti].is_empty());
}

#[test]
fn owner_action_empty_slot_casts_without_a_damage_action() {
    let Some(data) = crate::c10e_tests::data() else { return };
    let (mut b, op) = crate::c10o_tests::field(data, crate::c10o_tests::top(data, "char_102_texas", 0), 1);
    let e = b.live_enemies[0];
    let u = e as usize;
    let ti = b.world.enemy[u].unwrap().template as usize;
    // Use the actual dycast serialized slot in the normal FSM, with a
    // controlled blocker. Source has no damage action for.
    b.sm_modes[ti] = enemy_sm::modes_of("enemy_2104_dycast");
    let slot = b.sm_modes[ti][0].combat_own.as_ref().unwrap();
    assert_eq!(slot.kind, SlotKind::OwnerActions);
    assert!(slot.timing.is_some());
    assert!(b.sm_refusals(ti).is_empty());

    // A class with real summon actions never strips its actions into the
    // empty profile: A6 g9b admits it as its own action-list kind (the
    // compiled `_actions` run at the spell, a6_g9b_owner_action_slot_tests).
    assert_eq!(enemy_sm::modes_of("enemy_2143_shwksc")[0].combat_own.as_ref().unwrap().kind, SlotKind::OwnerActionList);
    // Outside the hosted profile (`_activeBuffs` non-empty) the class refusal stays.
    assert!(matches!(enemy_sm::modes_of("enemy_10104_mjcbln_2")[0].combat_own.as_ref().unwrap().kind, SlotKind::Refused("AnimatedActionToOwnerAbility")));
    b.world.blocked_by[u] = Some(op);
    b.world.esm[u] = enemy_sm::EnemySm::default();
    b.sink.out.clear();
    let hp = b.world.hp[op as usize];
    b.enemy_fsm_update(e);
    assert_eq!(b.world.esm[u].state, enemy_sm::COMBAT);
    assert_eq!(b.world.esm[u].casting, enemy_sm::COMBAT);
    let left = b.world.esm[u].cast_left;
    assert!(left > Fp::ZERO, "the no-animation ability holds the cast for its native cooldown");
    assert!(b.world.esm[u].pending.is_some_and(|h| h.owner_actions));
    // Hold the next cast so the observed finish belongs to this cast.
    b.world.esm[u].combat_cd = Fp::from_int(1000);
    let mut elapsed = Fp::ZERO;
    for _ in 0..1000 {
        b.enemy_fsm_update(e);
        elapsed += b.dt;
        if b.world.esm[u].casting == 0 { break }
    }
    assert_eq!(b.world.esm[u].casting, 0);
    assert!(elapsed + Fp::from_raw(enemy_sm::IS_ZERO_RAW) >= left, "elapsed {elapsed:?}, cast {left:?}");
    assert!(b.world.esm[u].pending.is_none());
    assert_eq!(b.world.hp[op as usize], hp, "an empty owner-action list never becomes a melee damage packet");
    assert!(!crate::c10o_tests::events(&b).iter().any(|x| x["kind"] == "damage_settle" && x["src"]["uid"].as_u64() == Some(e as u64)));
}

#[test]
fn random_group_uses_native_children_instead_of_a_melee_alias() {
    for key in ["enemy_1254_lypa", "enemy_1254_lypa_2", "enemy_2008_flking"] {
        let modes = enemy_sm::modes_of(key);
        let groups: Vec<_> = modes.iter().filter_map(|m| m.combat_own.as_ref()).filter(|s| s.kind == SlotKind::RandomGroup).collect();
        assert!(!groups.is_empty(), "{key}: {modes:?}");
        for group in groups {
            let g = group.group.as_ref().unwrap();
            assert_eq!(g.children.len(), 2);
            assert!(g.children.iter().all(|s| s.kind == SlotKind::Melee && s.clip.is_some() && s.timing.is_some()));
        }

    }
    // No generic success for unsupported group subclasses.
    assert!(matches!(enemy_sm::modes_of("enemy_10162_mnctpt")[0].combat_own.as_ref().unwrap().kind, SlotKind::Refused("AbilitySelectableGroup")));
}

fn group_field(key: &str) -> Option<(crate::c10o_tests::B, u32, u32)> {
    let data = crate::c10e_tests::data()?;
    let (mut b, op) = crate::c10o_tests::field(data, crate::c10o_tests::top(data, "char_102_texas", 0), 1);
    let e = b.live_enemies[0];
    let u = e as usize;
    let ti = b.world.enemy[u].unwrap().template as usize;
    b.level.enemies[ti].prefab = key.into();
    b.sm_modes[ti] = enemy_sm::modes_of(key);
    b.world.blocked_by[u] = Some(op);
    b.world.esm[u] = enemy_sm::EnemySm::default();
    b.world.attack[u].as_mut().unwrap().timer.period = Fp::from_int(3);
    b.sink.out.clear();
    Some((b, op, e))
}

#[test]
fn random_group_draws_then_casts_child_and_keeps_two_cooldowns() {
    let Some((mut b, op, e)) = group_field("enemy_1254_lypa") else { return };
    let u = e as usize;
    let rolls = b.rng_rolls;
    let mut expected = b.rng.clone();
    let picked = ((expected.next_f64() * 2.0) as usize).min(1);
    b.enemy_fsm_update(e); b.phase_native_coroutines();
    assert_eq!(b.rng_rolls, rolls + 1);
    assert_eq!(b.world.esm[u].groups[1].last, Some(picked as u8));
    assert_eq!(b.world.esm[u].groups[1].current, Some(picked as u8));
    let period = b.world.attack[u].unwrap().timer.period;
    assert_eq!(b.world.esm[u].groups[1].cooldowns[picked], period);
    assert_eq!(b.world.esm[u].combat_cd, period);
    assert_eq!(b.world.esm[u].casting, enemy_sm::COMBAT);
    assert!(b.world.esm[u].cast_left < period, "the child animation ends before the wrapper's cooldown");
    let hp = b.world.hp[op as usize];
    for _ in 0..100 {
        b.enemy_fsm_update(e); b.phase_native_coroutines();
        if b.world.esm[u].casting == 0 { break }
    }
    assert_eq!(b.world.esm[u].casting, 0);
    assert!(b.world.hp[op as usize] < hp, "the selected child lands its real attack");
    assert!(b.world.esm[u].combat_cd > Fp::ZERO, "child completion does not clear the group cooldown");
    assert_eq!(b.world.esm[u].groups[1].cooldowns, [Fp::ZERO; enemy_sm::MAX_GROUP_CHILDREN]);
    assert_eq!(b.world.esm[u].groups[1].current, None);
    assert_eq!(b.rng_rolls, rolls + 1, "finish callback never re-draws before wrapper readiness");
    assert_eq!(crate::c10o_tests::events(&b).iter().filter(|x| x["kind"] == "damage_settle" && x["src"]["uid"].as_u64() == Some(e as u64)).count(), 1);
    // The native picker consumes its random draw before checking readiness;
    // no prefilter or implicit successful fallback to another child.
    b.world.esm[u].groups[1].cooldowns.fill(Fp::from_int(10));
    b.world.esm[u].combat_cd = Fp::ZERO;
    let hp = b.world.hp[op as usize];
    b.enemy_fsm_update(e); b.phase_native_coroutines();
    assert_eq!(b.rng_rolls, rolls + 2);
    assert_eq!(b.world.esm[u].casting, 0);
    assert_eq!(b.world.esm[u].groups[1].current, None);
    assert_eq!(b.world.esm[u].combat_cd, Fp::ZERO, "failed child cast does not reset group cooldown");
    assert_eq!(b.world.hp[op as usize], hp);
}

#[test]
fn random_group_interrupt_and_mode_detach_cancel_the_child_callback() {
    let Some((mut b, op, e)) = group_field("enemy_2008_flking") else { return };
    let u = e as usize;
    b.enemy_fsm_update(e);
    assert!(b.world.esm[u].pending.is_some());
    let hp = b.world.hp[op as usize];
    let cd = b.world.esm[u].combat_cd;
    b.world.abnormal[u] |= crate::buff::ABN_STUNNED;
    b.enemy_fsm_update(e);
    assert_eq!(b.world.esm[u].state, STUN);
    assert_eq!(b.world.esm[u].casting, 0);
    assert!(b.world.esm[u].pending.is_none());
    assert_eq!(b.world.esm[u].groups[1].current, None);
    assert_eq!(b.world.esm[u].groups[1].cooldowns, [Fp::ZERO; enemy_sm::MAX_GROUP_CHILDREN]);
    assert!(b.world.esm[u].combat_cd < cd && b.world.esm[u].combat_cd > Fp::ZERO);
    for _ in 0..60 { b.enemy_fsm_update(e); }
    assert_eq!(b.world.hp[op as usize], hp, "an interrupted child cannot deliver its old pending hit");
    b.world.abnormal[u] &= !crate::buff::ABN_STUNNED;
    b.enemy_fsm_update(e); // STUN -> MOVE only
    b.world.esm[u].combat_cd = Fp::ZERO;
    b.enemy_fsm_update(e); // enter COMBAT and cast a child
    assert!(b.world.esm[u].pending.is_some());
    b.comp_switch_mode(e, 1, "g3d_group_test");
    assert_eq!(b.world.comp[u].as_ref().unwrap().mode, 1);
    assert_eq!(b.world.esm[u].casting, 0);
    assert!(b.world.esm[u].pending.is_none(), "UnitMode detach interrupts the actual sub-ability");
    assert!(b.world.esm[u].groups.iter().all(|g| g.current.is_none()));
}

#[test]
fn group_reset_uses_its_actual_mode_blackboard_and_preserves_invalid_range() {
    let f = enemy_sm::group_random_range_num;
    assert_eq!(f(None, 2), Ok(2));
    assert_eq!(f(Some(0.9), 2), Ok(2));
    assert_eq!(f(Some(1.9), 2), Ok(1));
    assert_eq!(f(Some(20.0), 2), Ok(2));
    assert_eq!(f(Some(-1.5), 2), Ok(-1));
    assert!(f(Some(f64::INFINITY), 2).is_err());
    let Some((mut b, _op, e)) = group_field("enemy_1254_lypa") else { return };
    let u = e as usize;
    let ti = b.world.enemy[u].unwrap().template as usize;
    // This prefab's Talent Passive writes attack@ keys to every mode
    // (_attackBlackboardModeIndex=-1). The group must see the stripped key.
    b.level.enemies[ti].talent_bb.push(("passive.attack@random_range_num".into(), 1.0, None));
    b.enemy_fsm_update(e);
    assert_eq!(b.world.esm[u].groups[1].random_range_num, Some(1));
    assert_eq!(b.world.esm[u].groups[1].last, Some(0), "Range(0,1) consumes a draw but always picks child 0");
    b.enemy_group_detach(e);
    b.level.enemies[ti].talent_bb.last_mut().unwrap().1 = -1.0;
    b.world.esm[u].state = MOVE;
    b.world.esm[u].combat_cd = Fp::ZERO;
    let rolls = b.rng_rolls;
    b.enemy_fsm_update(e);
    assert_eq!(b.world.esm[u].groups[1].random_range_num, Some(-1));
    assert_eq!(b.rng_rolls, rolls, "invalid native range refuses before consuming a sample");
    assert_eq!(b.world.esm[u].casting, 0);
    assert!(b.refused.iter().any(|(m, r)| *m == crate::backend::Mech::EnemyStateMachine && r.contains("Range(0, -1)")));
    b.enemy_group_detach(e);
    b.level.enemies[ti].talent_bb.last_mut().unwrap().1 = 0.0;
    b.level.enemies[ti].talent_bb.push(("passive.attack@atk_scale".into(), 2.0, None));
    b.world.esm[u].state = MOVE;
    b.enemy_fsm_update(e);
    assert_eq!(b.world.esm[u].casting, 0);
    assert!(b.refused.iter().any(|(m, r)| *m == crate::backend::Mech::EnemyStateMachine && r.contains("child blackboard atk_scale")));
}

#[test]
fn combat_target_falls_back_to_the_owners_blocked_list_and_casts() {
    let Some((mut b, op, owner)) = group_field("enemy_1254_lypa") else { return };
    let u = owner as usize;
    let enemy = b.world.enemy[u].unwrap();
    let mut targets = Vec::new();
    for seq in [8, 3] {
        let t = b.world.spawn(crate::event::Side::Enemy, b.world.class[u], b.world.pos[u], b.world.attrs[u]);
        b.world.enemy[t as usize] = Some(enemy);
        b.world.blocked_by[t as usize] = Some(owner);
        b.world.block_seq[t as usize] = seq;
        b.buffs.ensure_owner(t);
        b.live_enemies.push(t);
        targets.push(t);
    }
    assert_eq!(b.sm_combat_target(owner), Some(op), "the owner's blocker takes precedence");
    b.world.blocked_by[u] = None;
    assert_eq!(b.sm_combat_target(owner), Some(targets[1]), "blocked insertion order, not uid order");

    assert_eq!(b.sm_combat_target(owner), None, "historical blocker-only contract");

    b.world.abnormal[targets[1] as usize] |= crate::buff::ABN_INVINCIBLE;
    assert_eq!(b.sm_combat_target(owner), Some(targets[0]));
    b.world.abnormal[targets[1] as usize] = 0;
    b.live_ops.clear(); // no new blocker can take the owner during the probe
    b.world.esm[u].state = crate::enemy_sm::COMBAT;
    b.world.esm[u].combat_cd = Fp::ZERO;
    let hp = b.world.hp[targets[1] as usize];
    for _ in 0..120 {
        b.enemy_fsm_update(owner);
        if b.world.hp[targets[1] as usize] < hp { break; }
    }
    assert!(b.world.hp[targets[1] as usize] < hp, "fallback target receives the real child-ability hit");
}

#[test]
fn combat_keeps_a_running_cast_and_waits_for_its_escape_deadline() {
    let Some((mut b, _op, owner)) = group_field("enemy_1254_lypa") else { return };
    let u = owner as usize;
    b.live_ops.clear();
    b.world.blocked_by[u] = None;
    b.world.esm[u].state = crate::enemy_sm::COMBAT;
    b.world.esm[u].casting = crate::enemy_sm::COMBAT;
    b.world.esm[u].cast_left = Fp::ONE;
    b.world.esm[u].escape_end = b.play_time;
    b.enemy_fsm_update(owner);
    assert_eq!(b.world.esm[u].state, crate::enemy_sm::COMBAT, "cast guard precedes target absence");
    b.world.esm[u].casting = 0;
    b.world.esm[u].cast_left = Fp::ZERO;
    b.world.esm[u].escape_end = b.play_time + Fp::ONE;
    b.enemy_fsm_update(owner);
    assert_eq!(b.world.esm[u].state, crate::enemy_sm::COMBAT);
    let pos = b.world.pos[u];
    b.world.esm[u].escape_end = b.play_time;
    b.enemy_fsm_update(owner);
    assert_eq!(b.world.esm[u].state, MOVE);
    assert_eq!(b.world.pos[u], pos, "switching to MOVE does not tick it in the same call");
}

#[test]
fn idle_when_born_is_read_from_each_serialized_root() {
    assert!(!crate::systems::motion::MotionState::at((Fp::ZERO, Fp::ZERO)).is_hanging);
    let keys = enemy_sm::data().keys();
    let mut idle = 0;
    for key in keys {
        match enemy_sm::idle_when_born(key) {
            Some(true) => idle += 1,
            Some(false) => {},
            None => panic!("{key}: missing serialized _idleWhenBorn"),
        }
    }
    assert_eq!(idle, 23, "direct 2.7.71 binding census of serialized root flag");
    assert_eq!(enemy_sm::idle_when_born("g3d_missing_asset"), None);
}

#[test]
fn zero_clip_timing_preserves_successful_lookup_and_native_float_zero() {
    use crate::attack_timing::{self, Timing};
    for key in ["enemy_10091_hlsttu", "enemy_10091_hlsttu_2", "enemy_2045_smdrn"] {
        let rec = attack_timing::lookup(key, "Default", "Attack").unwrap();
        assert_eq!(rec.clip, Some(0.0), "{key}: found AnimationData");
        assert!(rec.refused.is_none());
        let tm = attack_timing::compile_enemy(Some(rec)).unwrap();
        assert_eq!(tm.clip, Some(Fp::ZERO));
        assert_eq!(tm.times(Fp::from_int(3)), (Fp::ZERO, Fp::ZERO));
        assert_eq!(enemy_sm::cast_length(Fp::from_int(3), Fp::ZERO, tm.max_anim_scale), Fp::ZERO);
        // Uncapped native float division produces Inf; 0*Inf is NaN,
        // and the original ARM FCVTZS #32 converts NaN to raw zero.
        let uncapped = Timing { max_anim_scale: Fp::from_int(-1), ..tm };
        assert_eq!(uncapped.times(Fp::from_int(3)), (Fp::ZERO, Fp::ZERO));
        assert_eq!(uncapped.times(Fp::ZERO), (Fp::ZERO, Fp::ZERO));
        let missing = Timing { clip: None, hit: None, ..tm };
        assert_eq!(missing.times(Fp::from_int(3)), (Fp::from_int(3), Fp::from_int(3)), "lookup failure retains cooldown");
    }
    let m = enemy_sm::modes_of("enemy_2045_smdrn");
    assert_eq!(m[0].attack.as_ref().unwrap().clip, Some(Fp::ZERO));
    assert_eq!(m[0].combat_own.as_ref().unwrap().clip, Some(Fp::ZERO));
    // Review round 1 F1: skgly2's ThreePart `_fixAnimWhenCooldownSlow` no
    // longer refuses (UpdatePlaybackSpeed keeps the cast-start
    // timing); the independent `_timeMode 2` branch stays refused.
    assert!(enemy_sm::modes_of("enemy_2075_skgly2").iter().flat_map(|m| m.combat_own.as_ref()).all(|s| s.timing.is_some()));
    for key in ["enemy_2142_shsggd"] {
        let m = enemy_sm::modes_of(key);
        assert!(m.iter().flat_map(|m| [m.attack.as_ref(), m.combat_own.as_ref()]).flatten().any(|s| s.timing.is_none()));
    }
}

/// Load the real level, deploy its real operator, and execute the level's
/// authored SPAWN action. Enemy template, modes, timing and projectile all
/// come through Battle's normal loader/spawn/component path. Only placement
/// and readiness are controlled to isolate the cast under test.
fn zero_clip_field(key: &str, _unused_config: u32, native_clock: bool) -> Option<(crate::c10o_tests::B, u32, u32)> {
    zero_clip_field_ds3(key, 0, native_clock, 0)
}

fn zero_clip_field_ds3(key: &str, _unused_config: u32, native_clock: bool, _unused_ds3: u32) -> Option<(crate::c10o_tests::B, u32, u32)> {
    use crate::event::JsonlSink;
    let data = crate::c10e_tests::data()?;
    let (topic, level) = match key {
        "enemy_10091_hlsttu_2" => ("rogue_5", "Obt/Roguelike/RO5/level_rogue5_sv-3-b"),
        "enemy_2045_smdrn" => ("rogue_3", "Obt/Roguelike/RO3/level_rogue3_3-5"),
        _ => panic!("not a zero clip fixture"),
    };
    let mut snapshot = crate::c10e_tests::snap(topic, "zero_clip_control", &serde_json::json!(level));
    snapshot.squad = vec![crate::c10o_tests::top(data, "char_102_texas", 0)];
    let initial = Battle::new(data, &snapshot, NullSink, false).unwrap();
    snapshot.deploy_script = crate::sweep::auto_deploy(&initial.level, &initial.ops);
    let mut b = Battle::new_with(data, &snapshot, JsonlSink::new(Vec::new()), false,
        BattleOpts {
            ..Default::default() }).unwrap();
    let ti = b.level.enemies.iter().position(|t| t.prefab == key).expect("real level template");
    let (wave, frag, action) = b.level.waves.iter().enumerate().find_map(|(wi,w)| {
        w.fragments.iter().enumerate().find_map(|(fi,f)| f.actions.iter().position(|a| a.ty == 0 && a.enemy == Some(ti)).map(|ai| (wi,fi,ai)))
    }).expect("authored SPAWN action");
    b.cost = 999;
    b.frame = b.deploy_queue.front().expect("deploy target").tick;
    b.phase_player_input();
    let op = b.live_ops[0];
    b.execute_action(crate::systems::scheduler::Entry { wave_start: Some(b.play_time), time: Fp::ZERO, frag_start: Fp::ZERO, wave, frag, action, k: 0 });
    let e = *b.live_enemies.iter().find(|&&e| b.world.enemy[e as usize].is_some_and(|x| x.template as usize == ti)).expect("actual spawned enemy");
    assert!(b.sm_enabled(e));
    let u = e as usize;
    b.world.pos[u] = (b.world.pos[op as usize].0 + Fp::from_data(0.6), b.world.pos[op as usize].1);
    b.world.blocker[op as usize] = None;
    b.world.blocked_by[u] = None;
    b.world.mover[u] = None;
    b.world.esm[u] = enemy_sm::EnemySm::default();
    b.world.attack[u].as_mut().unwrap().timer.remaining = Fp::ZERO;
    b.sink.out.clear();
    Some((b, op, e))
}

fn zero_clip_tick(b: &mut crate::c10o_tests::B, e: u32) {
    b.frame += 1;
    b.play_time += b.dt;
    b.enemy_fsm_update(e);
    b.phase_native_coroutines();
}

fn zero_clip_events(b: &crate::c10o_tests::B, e: u32, kind: &str) -> usize {
    crate::c10o_tests::events(b).iter().filter(|v| v["kind"] == kind && v["src"]["uid"].as_u64() == Some(e as u64)).count()
}

fn zero_clip_spells(b: &crate::c10o_tests::B, e: u32) -> usize {
    zero_clip_events(b, e, "projectile_emit") + zero_clip_events(b, e, "damage_settle")
}

#[test]
fn zero_clip_real_attack_cycles_keep_pre_post_yields_and_native_cooldown() {
    use enemy_sm::{ATTACK, ZeroClipWait};
    for (key, wait_event) in [("enemy_10091_hlsttu_2", false), ("enemy_2045_smdrn", true)] {
        let Some((mut b, _, e)) = zero_clip_field(key, 0, false) else { return };
        let u = e as usize;
        let ti = b.world.enemy[u].unwrap().template as usize;
        assert_eq!(b.sm_modes[ti][0].attack.as_ref().unwrap().timing.unwrap().wait_event, wait_event);
        assert!(b.sm_refusals(ti).is_empty());
        b.enemy_fsm_update(e);
        let period = b.world.attack[u].unwrap().timer.period;
        assert_eq!((b.world.esm[u].state, b.world.esm[u].casting), (ATTACK, ATTACK), "{key}");
        assert_eq!(b.world.esm[u].cast_left, Fp::ZERO, "native cachedDuration stays zero");
        assert_eq!(b.world.esm[u].zero_clip_wait, ZeroClipWait::Pre);
        assert!(b.world.esm[u].pending.is_some());
        assert_eq!(b.world.attack[u].unwrap().timer.remaining, period, "first-frame ability skip");
        assert_eq!(zero_clip_events(&b, e, "attack_start"), 1);
        assert_eq!(zero_clip_spells(&b, e), 0, "{key}: neither WaitFixed0 nor WaitEvent19(timeout0) resumes immediately");
        // StartCoroutine has yielded once synchronously; the SAME frame's
        // global SimulateTick snapshot resumes that PRE wait.
        b.phase_native_coroutines();
        assert_eq!(b.world.esm[u].state, ATTACK, "cast_left0 must not cause early OnExit");
        assert_eq!(b.world.esm[u].zero_clip_wait, ZeroClipWait::Post);
        assert_eq!(b.world.esm[u].casting, ATTACK);
        assert!(b.world.esm[u].pending.is_none());
        assert_eq!(zero_clip_spells(&b, e), 1, "{key}: real projectile/damage spell after PRE");
        zero_clip_tick(&mut b, e);
        assert_eq!(b.world.esm[u].zero_clip_wait, ZeroClipWait::None);
        assert_eq!(b.world.esm[u].casting, 0, "POST finishes normally");
        assert_eq!(b.world.esm[u].cast_left, Fp::ZERO);
        assert_eq!(zero_clip_spells(&b, e), 1);
        assert!(b.world.attack[u].unwrap().timer.remaining > Fp::ZERO);
        for _ in 0..1000 {
            let before = b.world.attack[u].unwrap().timer.remaining;
            let starts = zero_clip_events(&b, e, "attack_start");
            zero_clip_tick(&mut b, e);
            if zero_clip_events(&b, e, "attack_start") > starts {
                assert!(before <= Fp::ZERO || enemy_sm::is_zero(before), "next cast needs actual cooldown readiness");
                break;
            }
            assert!(b.world.attack[u].unwrap().timer.remaining < period);
        }
        assert_eq!(zero_clip_events(&b, e, "attack_start"), 2, "{key}: a complete repeatable native cycle");
        assert_eq!(b.world.esm[u].zero_clip_wait, ZeroClipWait::Post);
        assert_eq!(zero_clip_spells(&b, e), 2, "the second cast also reaches PRE in its same-frame global phase");
    }
}

#[test]
fn zero_clip_combat_finishes_then_chains_ready_ability_via_callback() {
    use enemy_sm::{COMBAT, ZeroClipWait};
    let Some((mut b, op, e)) = zero_clip_field("enemy_2045_smdrn", 0, true) else { return };
    let u = e as usize;
    b.world.blocked_by[u] = Some(op);
    b.enemy_fsm_update(e);
    assert_eq!(b.world.esm[u].casting, COMBAT);
    assert_eq!(b.world.esm[u].zero_clip_wait, ZeroClipWait::Pre);
    assert_eq!(zero_clip_spells(&b, e), 0);
    let cd = b.world.esm[u].combat_cd;
    b.phase_native_coroutines();
    assert_eq!(b.world.esm[u].zero_clip_wait, ZeroClipWait::Post);
    assert_eq!(zero_clip_spells(&b, e), 1);
    assert_eq!(b.world.esm[u].combat_cd, cd, "the global coroutine phase does not tick ability cooldowns");
    // Isolate the callback's ready branch without modifying the clip or
    // ability period. CombatFinishCallback must chain only after POST.
    b.world.esm[u].combat_cd = Fp::ZERO;
    zero_clip_tick(&mut b, e);
    assert_eq!(b.world.esm[u].casting, COMBAT);
    assert_eq!(b.world.esm[u].zero_clip_wait, ZeroClipWait::Pre);
    assert_eq!(zero_clip_events(&b, e, "attack_start"), 2);
    assert_eq!(zero_clip_spells(&b, e), 1);
    assert_eq!(b.world.esm[u].escape_end, b.play_time, "normal finish callback ran");
    assert!(!b.world.esm[u].first_frame, "the callback cast already had this frame's ability tick");
    zero_clip_tick(&mut b, e);
    assert_eq!(zero_clip_spells(&b, e), 2);
    assert_eq!(b.world.esm[u].zero_clip_wait, ZeroClipWait::Post);
    zero_clip_tick(&mut b, e);
    assert_eq!(b.world.esm[u].casting, 0);
    assert_eq!(b.world.esm[u].zero_clip_wait, ZeroClipWait::None);
}

#[test]
fn zero_clip_pre_interrupt_cancels_real_pending_spells_in_both_slots() {
    use enemy_sm::ZeroClipWait;
    for (key, combat) in [("enemy_10091_hlsttu_2", false), ("enemy_2045_smdrn", false), ("enemy_2045_smdrn", true)] {
        let Some((mut b, op, e)) = zero_clip_field(key, 0, false) else { return };
        let u = e as usize;
        if combat { b.world.blocked_by[u] = Some(op); }
        b.enemy_fsm_update(e);
        assert_eq!(b.world.esm[u].zero_clip_wait, ZeroClipWait::Pre);
        // Interrupt between the synchronous first yield and global phase.
        b.interrupt_cast(e);
        b.world.abnormal[u] |= crate::buff::ABN_STUNNED;
        b.phase_native_coroutines();
        assert_eq!(b.world.esm[u].casting, 0);
        assert_eq!(b.world.esm[u].zero_clip_wait, ZeroClipWait::None);
        assert!(b.world.esm[u].pending.is_none());
        for _ in 0..5 { zero_clip_tick(&mut b, e); }
        assert_eq!(zero_clip_spells(&b, e), 0, "{key} combat={combat}: interrupted PRE cannot deliver later");
    }
}

#[test]
fn zero_clip_rollback_keeps_historical_refusal_and_immediate_cast() {
    use enemy_sm::ZeroClipWait;
    for key in ["enemy_10091_hlsttu_2", "enemy_2045_smdrn"] {
        let Some((mut b, _, e)) = zero_clip_field(key, 0, true) else { return };
        let u = e as usize;
        let ti = b.world.enemy[u].unwrap().template as usize;
        assert!(b.sm_refusals(ti).iter().any(|r| r.contains("no Spine clip")));
        b.enemy_fsm_update(e);
        assert_eq!(b.world.esm[u].zero_clip_wait, ZeroClipWait::None);
        assert!(b.world.esm[u].pending.is_none());
        assert_eq!(zero_clip_spells(&b, e), 1, "historical refused slot still used the old immediate spell");

    }
}

#[test]
fn zero_clip_default_clock_runs_without_the_explicit_flag() {
    // The zero-length clip waits are scheduler phases of the fixed delta; the
    // default host must run them (64 off) without
    // --native-deterministic-animation.
    for key in ["enemy_10091_hlsttu_2", "enemy_2045_smdrn"] {
        let Some((mut b, _, e)) = zero_clip_field(key, 0, false) else { return };
        let u = e as usize;
        let ti = b.world.enemy[u].unwrap().template as usize;
        assert!(b.sm_refusals(ti).is_empty(), "{key}: {:?}", b.sm_refusals(ti));

        b.enemy_fsm_update(e);
        assert!(b.world.esm[u].casting != 0, "{key}: the cast starts on the first frame");
        assert!(!b.native_coroutines.is_empty());
        assert!(!b.refused.iter().any(|(m, why)| *m == crate::backend::Mech::EnemyHitTiming
            && why.contains("zero-clip coroutine clock unavailable")));
    }
}

#[test]
fn zero_clip_rollback_bit_restores_the_explicit_flag_requirement() {
    for key in ["enemy_10091_hlsttu_2", "enemy_2045_smdrn"] {
        let Some((mut b, _, e)) = zero_clip_field_ds3(key, 0, false, 0) else { return };
        let u = e as usize;
        let ti = b.world.enemy[u].unwrap().template as usize;
        assert!(b.sm_refusals(ti).iter().any(|r| r.contains("no Spine clip")));
        b.enemy_fsm_update(e);
        assert_eq!(zero_clip_events(&b, e, "attack_start"), 0);
        assert_eq!(zero_clip_spells(&b, e), 0);
        assert_eq!(b.world.esm[u].casting, 0);
        assert!(b.native_coroutines.is_empty());
        assert!(b.refused.iter().any(|(m, why)| *m == crate::backend::Mech::EnemyHitTiming
            && why.contains("zero-clip coroutine clock unavailable")), "{:?}", b.refused);
    }
}

#[test]
fn group_also_interrupt_current_sub_ability_is_validated() {
    // AbilityRandomGroup.OnCastEnd L42-61 interrupts every child on
    // a reason-1 cast end when `_alsoInterruptCurrentSubAbility` (+0x128) is
    // set; the slot model has no sub-ability instance to interrupt, so the
    // flag is refused instead of ignored (A-6307).
    use serde_json::json;
    let options = |interrupt: Option<i64>| {
        let mut o: std::collections::BTreeMap<String, serde_json::Value> = [
            ("_selectMethod", 0), ("_timeMode", 0), ("_isConfigurableProb", 0),
            ("_diffFromLastOneIfNotFirst", 0), ("_selectAllAtLeastOnce", 0),
            ("_clearInternalCooldownWhenFinish", 1), ("_updateCooldownAfterSubAbilitiesAttached", 0),
        ].iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
        if let Some(v) = interrupt { o.insert("_alsoInterruptCurrentSubAbility".into(), json!(v)); }
        o
    };
    let ability = |options| Box::leak(Box::new(crate::enemy_sm::RawAbility {
        class: Some("AbilityRandomGroup".into()),
        group: Some(crate::enemy_sm::RawGroup { options, children: Vec::new(), unsupported: None, configs: Vec::new() }),
        ..Default::default()
    })) as &'static crate::enemy_sm::RawAbility;
    let e = crate::enemy_sm::group_of(ability(options(None))).unwrap_err();
    assert!(e.contains("child count"), "{e}");
    let e = crate::enemy_sm::group_of(ability(options(Some(0)))).unwrap_err();
    assert!(e.contains("child count"), "{e}");
    let e = crate::enemy_sm::group_of(ability(options(Some(1)))).unwrap_err();
    assert!(e.contains("_alsoInterruptCurrentSubAbility"), "{e}");
    {
        }
}
