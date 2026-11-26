//! normal melee active buffs belong to the actual casting slot.
use crate::battle::{ Battle, BattleOpts};
use crate::event::{JsonlSink, NullSink};
use crate::fp::Fp;
use crate::enemy_sm;

pub(crate) fn field(key: &str, _unused_config: u32) -> (crate::c10o_tests::B, u32, u32) {
    let data = crate::c10e_tests::data().expect("gamedata installed");
    let (topic, level) = match key {
        "enemy_2103_dykens" => ("rogue_5", "Obt/Roguelike/RO5/level_rogue5_2-3"),
        "enemy_1511_mdrock" => ("rogue_4", "Obt/Roguelike/RO4/level_rogue4_5-1"),
        "enemy_2142_shsggd" => ("rogue_6", "Obt/Roguelike/RO6/level_rogue6_b-2"),
        _ => panic!("fixture"),
    };
    let mut snap = crate::c10e_tests::snap(topic, "mode_buff_control", &serde_json::json!(level));
    snap.squad = vec![crate::c10o_tests::top(data, "char_102_texas", 0)];
    let initial = Battle::new(data, &snap, NullSink, false).unwrap();
    snap.deploy_script = crate::sweep::auto_deploy(&initial.level, &initial.ops);
    let mut b = Battle::new_with(data, &snap, JsonlSink::new(Vec::new()), false,
        BattleOpts {  ..Default::default() }).unwrap();
    let ti = b.level.enemies.iter().position(|t| t.prefab == key).unwrap();
    let (wave, frag, action) = b.level.waves.iter().enumerate().find_map(|(wi,w)|
        w.fragments.iter().enumerate().find_map(|(fi,f)| f.actions.iter().position(|a| a.ty == 0 && a.enemy == Some(ti)).map(|ai| (wi,fi,ai)))).unwrap();
    b.cost = 999;
    b.frame = b.deploy_queue.front().unwrap().tick;
    b.phase_player_input();
    let op = b.live_ops[0];
    // Finish the real deployment/born sequence before target selection.
    for _ in 0..90 { b.tick(); }
    b.execute_action(crate::systems::scheduler::Entry { wave_start: Some(b.play_time), time: Fp::ZERO, frag_start: Fp::ZERO, wave, frag, action, k: 0 });
    let e = *b.live_enemies.iter().find(|&&e| b.world.enemy[e as usize].unwrap().template as usize == ti).unwrap();
    let pos = b.world.pos[op as usize];
    b.world.pos[e as usize] = (pos.0 + Fp::from_data(0.6), pos.1);
    b.world.mover[e as usize] = None;
    b.world.blocker[op as usize] = None;
    b.world.blocked_by[e as usize] = None;
    b.world.esm[e as usize] = enemy_sm::EnemySm::default();
    b.world.attack[e as usize].as_mut().unwrap().timer.remaining = Fp::ZERO;
    b.sink.out.clear();
    (b, op, e)
}

#[test]
fn real_check_sp_passive_switches_both_modes_and_rollback_refuses() {
    let (mut b, _, e) = field("enemy_2103_dykens", 0);
    let ti = b.world.enemy[e as usize].unwrap().template as usize;
    assert!(b.level.enemies[ti].comp.abilities.iter().any(|a| a.path.ends_with("CommonAbilities/CheckSp")), "{:?}", b.level.enemies[ti].comp.refused);
    assert!(b.node_modify_sp(e, Fp::from_int(-10000), true));
    for _ in 0..10 { b.frame += 1; b.play_time += b.dt; b.tick_buffs(e); }
    assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode, 1);
    assert!(b.node_modify_sp(e, Fp::from_int(10000), true));
    for _ in 0..10 { b.frame += 1; b.play_time += b.dt; b.tick_buffs(e); }
    assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode, 0);
    let (old, _, e) = field("enemy_2103_dykens", 0);
    let ti = old.world.enemy[e as usize].unwrap().template as usize;
    assert!(old.level.enemies[ti].comp.refused.iter().any(|s| s.contains("SwitchMode 0: mode 0 attack _atkScale / _activeBuffs")));
}

#[test]
fn real_melee_buffs_bind_to_every_actual_mode_and_casting_path() {
    use crate::component::CKind;
    for mode in 0..6 {
        let (mut b, op, e) = field("enemy_1511_mdrock", 0);
        let ti = b.world.enemy[e as usize].unwrap().template as usize;
        b.comp_switch_mode(e, mode, "control");
        let path = b.sm_modes[ti][mode as usize].combat_own.as_ref().unwrap().path.clone();
        let specs = b.comp_normal_attack_buffs(e, &path);
        assert!(!specs.is_empty(), "mode {mode}: {:?}", b.level.enemies[ti].comp.refused);
        assert!(b.level.enemies[ti].comp.abilities.iter().any(|a| a.path == path && a.mode == Some(mode) && matches!(a.kind, CKind::AttachOnHit { .. })));
        // Apply the actual bound attack to a live target through normal
        // melee damage, with no synthetic replacement buffs.
        b.world.hp[op as usize] = b.world.stats[op as usize].max_hp;
        let before = b.buffs.insts.len();
        let hp = b.world.hp[op as usize];
        b.enemy_strike_hit_with_buffs(e, op, 0, false, crate::data::DamageType::Physical,
            crate::systems::combat::EnemyProj::Key(None), false, Some(specs.clone()));
        assert!(b.world.hp[op as usize] < hp);
        let packets = crate::c10o_tests::events(&b);
        let packet = packets.iter().rev().find(|x| x["kind"] == "damage_settle" && x["src"]["uid"].as_u64() == Some(e as u64)).unwrap();
        assert!((packet["logic"]["atk"].as_f64().unwrap() - b.world.stats[e as usize].atk.to_f64()).abs() < 0.001,
            "ApplyDamage reads source attack after this hit's active buff: {packet}");
        assert!(b.buffs.insts[before..].iter().any(|i| i.owner == op && specs.contains(&i.spec)), "mode {mode}: actual active buff was applied");
        assert!(b.world.alive[op as usize], "controlled target survives mode {mode}");
    }
}

#[test]
fn fsm_applies_real_active_buff_before_a_lethal_melee_packet() {
    for legacy in [0] {
        let (mut b, op, e) = field("enemy_1511_mdrock", 0);
        b.world.hp[op as usize] = Fp::ONE;
        b.world.blocked_by[e as usize] = Some(op);
        for _ in 0..500 {
            b.enemy_fsm_update(e);
            if !b.world.alive[op as usize] { break; }
            b.frame += 1;
            b.play_time += b.dt;
        }
        assert!(!b.world.alive[op as usize], "real COMBAT cast reached its melee spell");
        let events = crate::c10o_tests::events(&b);
        let damage = events.iter().position(|x| x["kind"] == "damage_settle"
            && x["src"]["uid"].as_u64() == Some(e as u64)
            && x["dst"]["uid"].as_u64() == Some(op as u64)).unwrap();
        let added = events.iter().position(|x| (x["kind"] == "buff_add" || x["kind"] == "buff_remove")
            && x["logic"]["buff_key"].as_str().is_some_and(|k| k.starts_with("enemy_mdrock_s_1"))
            && x["dst"]["uid"].as_u64() == Some(op as u64));
        if legacy == 0 { assert!(added.is_some_and(|i| i < damage), "{events:?}"); }
        else { assert!(added.is_none(), "historical post-damage host skips dead targets"); }
    }
}

#[test]
fn mode_detach_obeys_the_actual_casting_ability_flag_and_keeps_old_list() {
    for (key, next_mode, interrupt) in [("enemy_2103_dykens", 1, true), ("enemy_1511_mdrock", 5, false)] {
        // The summon Host is independently unavailable. The explicit

        let legacy = if interrupt { 512 } else { 0 };
        let (mut b, op, e) = field(key, 0);
        let u = e as usize;
        let ti = b.world.enemy[u].unwrap().template as usize;
        b.world.blocked_by[u] = Some(op);
        // Isolate owner detach behavior from this level's protection of
        // the controlled target (which correctly prevents target picks).
        b.world.abnormal[op as usize] &= !crate::buff::ABN_INVINCIBLE;
        b.enemy_fsm_update(e); b.phase_native_coroutines();
        assert!(b.world.esm[u].pending.is_some(), "{key}: real pre-delay");
        let slot = if b.world.esm[u].casting == enemy_sm::COMBAT { b.sm_modes[ti][0].combat_own.as_ref() } else { b.sm_modes[ti][0].attack.as_ref() }.unwrap();
        assert_eq!(slot.interrupt_on_detach, Some(interrupt));
        let path = slot.path.clone();
        let specs = b.comp_normal_attack_buffs(e, &path);
        b.comp_switch_mode(e, next_mode, "control during PRE");
        if interrupt {
            assert_eq!(b.world.esm[u].casting, 0);
            assert!(b.world.esm[u].pending.is_none());
        } else {
            assert!(b.world.esm[u].pending.is_some());
            assert_eq!(b.world.esm[u].cast_mode, 0);
            let before = b.buffs.insts.len();
            for _ in 0..500 {
                b.frame += 1; b.play_time += b.dt;
                b.enemy_fsm_update(e); b.phase_native_coroutines();
                if b.world.esm[u].pending.is_none() { break; }
            }
            assert!(b.buffs.insts[before..].iter().any(|i| specs.contains(&i.spec) && i.owner == op), "detached false ability keeps its old active list");
        }
    }
}

#[test]
fn detached_cast_callbacks_retain_the_original_mode() {
    use crate::component::{CAbility, CKind};
    use crate::buff::{BuffSpec, SourceKind};
    use crate::systems::components::CSpecs;
    let (mut b, _, e) = field("enemy_1511_mdrock", 0);
    let ti = b.world.enemy[e as usize].unwrap().template as usize;
    b.comp_switch_mode(e, 5, "controlled current mode");
    for (mode, key) in [(0, "old_cast_callback"), (5, "new_mode_callback")] {
        let spec = b.buffs.register(BuffSpec::simple(key, SourceKind::EnemyTalent, None, Vec::new()));
        b.level.enemies[ti].comp.abilities.push(CAbility { skill_inactive: false, toggle_group: None, alias: String::new(), selector: None,
            path: format!("mode_callback_{mode}"), class: "BuffToOwner".into(), talent: false, mode: Some(mode),
            kind: CKind::CastBuff { buffs: Vec::new(), slots: 2, event: 4, only_once: false } });
        b.comp_specs[ti].push(CSpecs { main: vec![spec], ..Default::default() });
        b.world.comp[e as usize].as_mut().unwrap().cast_run.push(false);
    }
    b.world.esm[e as usize].cast_mode = 0;
    b.comp_cast_event(e, 2, 4);
    let keys:Vec<_> = b.buffs.by_owner[e as usize].iter().map(|&i| b.buffs.specs[b.buffs.insts[i as usize].spec as usize].key.as_str()).collect();
    assert!(keys.contains(&"old_cast_callback"));
    assert!(!keys.contains(&"new_mode_callback"));
}
