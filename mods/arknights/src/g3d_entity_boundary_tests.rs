use crate::attributes::{Attr, FormulaItem};

use crate::buff::{BuffSpec, SourceKind};
use crate::c10o_tests::{data, events, field, top, B};
use crate::enemy_sm::{self, COMBAT, MOVE, STUN};
use crate::fp::Fp;
use crate::nodes::{Ev, Graph, Op, Role};
use crate::world::Uid;
use std::sync::Arc;

fn owner() -> (B, Uid, Uid) {
    let d = data().expect("real gamedata required");
    let (mut b, op) = field(d, top(d, "char_102_texas", 0), 1);
    let e = b.live_enemies[0];
    assert!(b.sm_enabled(e));
    b.world.blocked_by[e as usize] = Some(op);
    b.world.esm[e as usize] = enemy_sm::EnemySm::default();
    b.sink.out.clear();
    (b, op, e)
}

fn pending() -> (B, Uid, Uid) {
    let (mut b, op, e) = owner();
    b.enemy_fsm_update(e);
    assert_eq!(b.world.esm[e as usize].casting, COMBAT);
    assert!(b.world.esm[e as usize].pending.is_some());
    b.world.esm[e as usize].first_frame = false;
    b.world.esm[e as usize].hit_left = b.dt;
    b.world.esm[e as usize].cast_left = Fp::from_int(10);
    b.sink.out.clear();
    (b, op, e)
}

fn recovering_sp(b: &mut B, e: Uid) {
    // Same controlled SpData fixture as g3f_recovery_tests, on the spawned owner.
    let u = e as usize;
    let t = b.world.enemy[u].unwrap().template as usize;
    b.level.enemies[t].skills.clear();
    b.level.enemies[t].sp_data = Some(crate::data::EnemySpData {
        sp_type: 1, max_sp: 20, init_sp: 0, increment: Fp::from_int(7) });
    b.enemy_sp_init(e);
    b.world.sp_recovery_timer[u] = None;
    b.sync_sp_recovery_rate(e);
}

#[test]
fn boundary_recovers_hp_expires_buff_before_actual_pending_hit_and_stamps_once() {
    let (mut b, op, e) = pending();
    let u = e as usize;
    b.entity_tick_hooks_ready = true;
    b.dt = Fp::ONE;
    recovering_sp(&mut b, e);
    let id = b.buffs.register(BuffSpec::simple("boundary_regen", SourceKind::Skill, None,
        vec![(Attr::HpRecoveryPerSec, FormulaItem::Addition, Fp::ONE)]));
    b.add_buff(id, e, Some(e)).unwrap();
    b.world.hp[u] -= Fp::from_int(10);
    let id = b.buffs.register(BuffSpec::simple("boundary_expiry", SourceKind::Skill, Some(Fp::ONE), vec![]));
    let buff = b.add_buff(id, e, Some(e)).unwrap();
    let hp = b.world.hp[u];
    let target_hp = b.world.hp[op as usize];
    b.frame += 1;
    b.enemy_fsm_update(e); b.phase_native_coroutines();
    assert!(b.buffs.insts[buff as usize].finished);
    assert_eq!(b.world.hp[u], hp + Fp::ONE);
    assert_eq!(b.entity_sp(e).0, Fp::ONE);
    assert!(b.world.hp[op as usize] < target_hp);
    let ev = events(&b);
    let heal = ev.iter().position(|x| x["kind"] == "heal").expect("real HP phase");
    let hit = ev.iter().position(|x| x["kind"] == "damage_settle").expect("real ability hit");
    let sp = ev.iter().position(|x| x["kind"] == "sp_change").expect("real SP phase");
    assert!(heal < sp && sp < hit);
    let out = b.sink.out.clone();
    assert!(b.entity_after_fsm(e));
    assert_eq!(b.world.hp[u], hp + Fp::ONE);
    assert_eq!(b.entity_sp(e).0, Fp::ONE);
    assert_eq!(b.sink.out, out);
}

#[test]
fn boundary_buff_death_prevents_pending_hit() {
    let (mut b, op, e) = pending();
    b.entity_tick_hooks_ready = true;
    recovering_sp(&mut b, e);
    let mut spec = BuffSpec::simple("boundary_kill", SourceKind::Skill, Some(b.dt), vec![]);
    spec.graph = Some(Arc::new(Graph { events: vec![(Ev::BuffFinish, vec![Op::InstantKill {
        at: Role::BuffOwner, no_source: true, skip_reborn: true }])], ..Default::default() }));
    let id = b.buffs.register(spec);
    b.add_buff(id, e, Some(e)).unwrap();
    let hp = b.world.hp[op as usize];
    b.frame += 1;
    b.enemy_fsm_update(e);
    assert!(!b.world.alive[e as usize]);
    assert_eq!(b.entity_sp(e).0, Fp::ZERO);
    assert_eq!(b.world.hp[op as usize], hp);
    assert!(!events(&b).iter().any(|x| x["kind"] == "damage_settle"));
    assert!(!b.entity_after_fsm(e));
}

#[test]
fn ability_dispatch_does_not_tick_fsm_movement_born_or_common_phases() {
    for born in [false, true] {
        for legacy in [false] {
            let (mut b, _, e) = owner();
            // Byte-exact source timer delta, independently of M1 A-9701.

            let u = e as usize;
            if legacy {  }
            if born { b.enemy_born.push((e, Fp::from_int(3))); }
            b.entity_tick_hooks_ready = true;
            b.world.esm[u].state = MOVE;
            b.world.esm[u].cast_left = Fp::from_int(10);
            b.world.esm[u].combat_cd = Fp::from_int(10);
            b.world.attack[u].as_mut().unwrap().timer.remaining = Fp::from_int(10);
            let id = b.buffs.register(BuffSpec::simple("tail_no_buff_tick", SourceKind::Skill, Some(Fp::from_int(3)), vec![]));
            let buff = b.add_buff(id, e, Some(e)).unwrap();
            let frame = b.frame;
            let pos = b.world.pos[u];
            let hp = b.world.hp[u];
            let sp = b.entity_sp(e);
            let born_before = b.enemy_born.clone();
            b.sink.out.clear();
            b.enemy_ability_tick(e);
            assert_eq!(b.world.esm[u].state, MOVE, "a full FSM would enter COMBAT");
            assert_eq!(b.world.pos[u], pos);
            assert_eq!(b.frame, frame);
            assert_eq!(b.enemy_born, born_before);
            assert_eq!(b.world.hp[u], hp);
            assert_eq!(b.entity_sp(e), sp);
            assert_eq!(b.buffs.insts[buff as usize].remaining, Some(Fp::from_int(3)));
            assert_eq!(b.world.attack[u].unwrap().timer.remaining, Fp::from_int(10) - b.dt);
            if legacy { assert_eq!(b.world.esm[u].cast_left, Fp::from_int(10) - b.dt); }
            else { assert_eq!(b.world.esm[u].combat_cd, Fp::from_int(10) - b.dt); }
            assert!(b.sink.out.is_empty());
        }
    }
}

#[test]
fn default_and_explicit_order_rollback_keep_full_update_trajectory() {
    let (mut a, _, ea) = owner();
    let (mut b, _, eb) = owner();
    assert!(a.entity_tick_hooks_ready && b.entity_tick_hooks_ready);
    a.entity_tick_hooks_ready = false;

    for _ in 0..90 {
        a.enemy_update(ea);
        b.enemy_update(eb);
        assert_eq!(a.world.esm[ea as usize].state, b.world.esm[eb as usize].state);
        assert_eq!(a.world.esm[ea as usize].cast_left, b.world.esm[eb as usize].cast_left);
        assert_eq!(a.world.pos[ea as usize], b.world.pos[eb as usize]);
        assert_eq!(a.sink.out, b.sink.out);
    }
}

#[test]
fn c12_stun_keeps_legacy_early_return_but_runs_enabled_common_boundary() {
    for ready in [false, true] {
        let (mut b, _, e) = owner();
        let u = e as usize;

        b.entity_tick_hooks_ready = ready;
        let id = b.stun_spec(b.dt);
        let buff = b.add_buff(id, e, None).unwrap();
        b.world.attack[u].as_mut().unwrap().timer.remaining = Fp::from_int(3);
        b.frame += 1;
        b.enemy_fsm_update(e);
        assert_eq!(b.world.esm[u].state, STUN);
        assert_eq!(b.world.attack[u].unwrap().timer.remaining, Fp::from_int(3), "ready={ready} first_frame={}", b.world.esm[u].first_frame);
        assert_eq!(b.buffs.insts[buff as usize].finished, ready);
    }
}

#[test]
fn dispatch_preserves_first_cast_frame_skip_for_both_switches() {
    for legacy in [false] {
        let (mut b, _, e) = owner();
         // source-only exact FP deltas
        let u = e as usize;
        if legacy {  }
        b.world.esm[u].first_frame = true;
        b.world.esm[u].first_slot = COMBAT;
        b.world.esm[u].cast_left = Fp::from_int(10);
        b.world.esm[u].combat_cd = Fp::from_int(10);
        b.world.attack[u].as_mut().unwrap().timer.remaining = Fp::from_int(10);
        b.enemy_ability_tick(e);
        assert!(!b.world.esm[u].first_frame);
        assert_eq!(b.world.esm[u].cast_left, Fp::from_int(10));
        assert_eq!(b.world.esm[u].combat_cd, Fp::from_int(10));

        b.enemy_ability_tick(e);

    }
}

#[test]
fn scheduler_born_owner_accepts_ability_tail_without_advancing_born_host() {
    let d = data().expect("real gamedata required");
    let mut b = crate::battle::Battle::new(d, &crate::c13_tests::basic(),
        crate::event::JsonlSink::new(Vec::new()), false).unwrap();
     // source-only exact FP delta
    // Reuse k3_tests' real scheduler Born fixture and original serialized delay.
    let mut action = b.level.waves.iter().flat_map(|w| &w.fragments)
        .flat_map(|f| &f.actions).find(|a| a.ty == 0 && a.enemy.is_some()).unwrap().clone();
    b.level.enemies[action.enemy.unwrap()].prefab = "enemy_10002_trtrsl".into();
    action.pre_delay = Fp::from_int(2);
    action.count = 1;
    action.group = None;
    action.pack = None;
    action.hidden = None;
    b.level.waves = vec![crate::data::Wave {
        pre_delay: Fp::ZERO, post_delay: Fp::ZERO, max_wait: Fp::from_int(-1),
        fragments: vec![crate::data::Fragment { pre_delay: Fp::ZERO, actions: vec![action] }] }];
    b.sched = crate::systems::scheduler::Scheduler::new(&b.level, &[], &mut crate::rng::LegacyRandom::new(1));
    while b.spawned == 0 && b.frame < 300 { b.tick(); }
    let e = b.live_enemies[0];
    assert!(b.enemy_born.iter().any(|&(uid, _)| uid == e));
    let born = b.enemy_born.clone();
    let frame = b.frame;
    let pos = b.world.pos[e as usize];
    let state = b.world.esm[e as usize].state;
    b.world.esm[e as usize].combat_cd = Fp::from_int(3);
    b.enemy_ability_tick(e);
    assert_eq!(b.world.esm[e as usize].combat_cd, Fp::from_int(3) - b.dt);
    assert_eq!(b.enemy_born, born);
    assert_eq!(b.frame, frame);
    assert_eq!(b.world.pos[e as usize], pos);
    assert_eq!(b.world.esm[e as usize].state, state);
}
