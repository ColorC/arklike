//! A6 g6c: enemy_3005_lpeopl `Talent/Move` (`lpeopl_t[move_next_tri]`).
//! * Nodes.CheckEnemyCurrentCheckpoint.Execute,
//!   DirectionCursor.GetCurCheckpointType.
//! * Nodes.IgnoreAllButMoveCp.Execute,
//!   BasicCursor.IgnoreAllButMoveCp, _MoveNext
//!   .
//! ro4_t_2 (`level_rogue4_t-2`) overrides `Move.isBossLevel` = 1, so there the
//! talent's ON_BUFF_START finishes the Buff and the wait is never skipped;
//! the skip itself is exercised on the compiled template with isBossLevel 0
//! (the enemy_database value).
use crate::{
    battle::Battle,
    enemy_empty_animated::Effect,
    event::NullSink,
    fp::Fp,
    g6_passive_hosts::Plan,
    nodes::{Ev, Op, Role},
    route::Step,
    systems::{movement::CursorCheckpoint, nodes::Ctx},
    world::Uid,
};
type B = Battle<NullSink>;

const LPEOPL: &str = "enemy_3005_lpeopl";
const MOVE_TALENT: &str = "lpeopl_t[move_next_tri]";
const JUDGE: &str = "already_dec_sp_judge";
/// level_rogue4_t-2 route 1: MOVE (3,7), WAIT_FOR_SECONDS 26.
const ROUTE_WAIT: usize = 1;
/// level_rogue4_t-2 route 9: MOVE (1,7), WAIT 26, MOVE (0,5), DISAPPEAR,
/// WAIT 3, APPEAR_AT_POS (4,2).
const ROUTE_TELEPORT: usize = 9;

fn level() -> Option<B> {
    let data = crate::c10e_tests::data()?;
    let s = crate::c10e_tests::snap("rogue_4", "ro4_t_2", &serde_json::json!("Obt/Roguelike/RO4/level_rogue4_t-2"));
    let mut b = Battle::new(data, &s, NullSink, false).unwrap();
    b.sched.done = true;
    Some(b)
}

fn spawn(b: &mut B, route: usize) -> Uid {
    let t = b.level.enemies.iter().position(|t| t.key == LPEOPL).expect("lpeopl in ro4_t_2");
    let u = b.world.len() as Uid;
    b.spawn_enemy(t, route, Fp::ZERO, Fp::ZERO, (0, 0, 0));
    assert!(b.world.enemy[u as usize].is_some(), "{:?}", b.refused);
    u
}

fn steps(b: &B, route: usize) -> Vec<Step> {
    b.plans[route].as_ref().expect("route plan").steps.clone()
}

fn native(b: &B, route: usize) -> bool {
    b.plans[route].as_ref().expect("route plan").native.is_some()
}

fn first(steps: &[Step], from: usize, pred: impl Fn(&Step) -> bool) -> usize {
    (from..steps.len()).find(|&i| pred(&steps[i])).expect("step present")
}

fn set_step(b: &mut B, u: Uid, step: usize, wait_until: Option<Fp>) {
    let mv = b.world.mover[u as usize].as_mut().expect("mover");
    mv.step = step as u16;
    mv.wait_until = wait_until;
}

fn step_of(b: &B, u: Uid) -> usize {
    b.world.mover[u as usize].expect("mover").step as usize
}

/// A live Buff of the lpeopl: the snapshot BUFF_OWNER of the node context.
fn owner_ctx(b: &B, u: Uid) -> Ctx {
    let pb = *b.buffs.by_owner[u as usize].iter().find(|&&i| !b.buffs.insts[i as usize].finished).expect("lpeopl carries a live Buff");
    Ctx { buff: Some(pb), source: Some(u), target: Some(u), ..Default::default() }
}

fn check(types: &[i32]) -> Op {
    Op::G6Passive(Box::new(Plan::CheckEnemyCurrentCheckpoint { types: types.to_vec() }))
}

fn ignore(value: bool) -> Op {
    Op::EmptyAnimated(Box::new(Effect::IgnoreCheckpoints { target: Role::BuffOwner, ignore: value }))
}

fn live_buff(b: &B, u: Uid, key: &str) -> bool {
    b.buffs.by_owner[u as usize].iter().any(|&i| b.buffs.spec_of(i).key == key && !b.buffs.insts[i as usize].finished)
}

fn refusals(b: &B, pred: impl Fn(&str) -> bool) -> Vec<String> {
    b.refused.iter().map(|(_, d)| d.clone()).chain(b.level.load_refusals.iter().map(|(_, d)| d.clone())).filter(|d| pred(d.as_str())).collect()
}

#[test]
// Field contract of both classes: `_checkpointTypes` names map to the
// CheckpointType values; null array / unknown name / unknown field refuse.
// IgnoreAllButMoveCp.ctor defaults: `_ownerType` 3, `_ignore` true.
fn node_fields_compile_by_the_native_contract() {
    let ok = serde_json::json!({"$type": "Torappu.Battle.Action.Nodes+CheckEnemyCurrentCheckpoint, Assembly-CSharp", "_checkpointTypes": ["WAIT_FOR_SECONDS", "INVALID", 0]});
    match crate::g6_passive_hosts::compile("CheckEnemyCurrentCheckpoint", &ok) {
        Some(Ok(Op::G6Passive(p))) => assert_eq!(*p, Plan::CheckEnemyCurrentCheckpoint { types: vec![1, 11, 0] }),
        other => panic!("{other:?}"),
    }
    for bad in [
        serde_json::json!({"_checkpointTypes": null}),
        serde_json::json!({"_checkpointTypes": ["WAIT"]}),
        serde_json::json!({"_checkpointTypes": [12]}),
        serde_json::json!({"_checkpointTypes": [], "_other": 1}),
    ] {
        assert!(matches!(crate::g6_passive_hosts::compile("CheckEnemyCurrentCheckpoint", &bad), Some(Err(_))), "{bad}");
    }
    let none = |_: &str| -> Option<f64> { None };
    let none_s = |_: &str| -> Option<String> { None };
    let e = crate::enemy_empty_animated::compile("IgnoreAllButMoveCp", &serde_json::json!({}), &none, &none_s).unwrap();
    assert_eq!(e, Effect::IgnoreCheckpoints { target: Role::BuffOwner, ignore: true });
    let e = crate::enemy_empty_animated::compile("IgnoreAllButMoveCp", &serde_json::json!({"_ownerType": "TARGET", "_ignore": false}), &none, &none_s).unwrap();
    assert_eq!(e, Effect::IgnoreCheckpoints { target: Role::Target, ignore: false });
    assert!(crate::enemy_empty_animated::compile("IgnoreAllButMoveCp", &serde_json::json!({"_x": 1}), &none, &none_s).is_err());
    // The interpreter now covers the whole template.
    let ti = crate::prefab::template_info(MOVE_TALENT).expect("template info");
    assert!(crate::nodes::covers(&ti.kinds), "{:?}", ti.kinds);
    assert!(ti.body.is_some(), "g6 host embeds the body");
}

#[test]
// GetCurCheckpointType over Mover.step: WAIT_FOR_SECONDS at the wait step,
// INVALID past the authored checkpoints, MOVE only where the native plan
// marks the checkpoint boundary; no cursor -> false.
fn check_enemy_current_checkpoint_reads_the_cursor() {
    let Some(mut b) = level() else { return };
    let u = spawn(&mut b, ROUTE_TELEPORT);
    let st = steps(&b, ROUTE_TELEPORT);
    let w = first(&st, 0, |s| matches!(s, Step::WaitSeconds(_)));
    let cx = owner_ctx(&b, u);
    set_step(&mut b, u, w, None);
    assert_eq!(b.cursor_checkpoint_type(u), CursorCheckpoint::Type(1));
    assert!(b.run_list(&cx, &[check(&[1])]));
    assert!(!b.run_list(&cx, &[check(&[0, 3, 4])]));
    // The MOVE checkpoint right after the wait.
    set_step(&mut b, u, w + 1, None);
    if native(&b, ROUTE_TELEPORT) {
        assert_eq!(b.cursor_checkpoint_type(u), CursorCheckpoint::Type(0));
        assert!(b.run_list(&cx, &[check(&[0])]));
        // The final route-end map is past the authored checkpoints.
        set_step(&mut b, u, st.len() - 1, None);
        assert!(b.run_list(&cx, &[check(&[11])]));
        assert!(!b.run_list(&cx, &[check(&[0])]));
    } else {
        assert_eq!(b.cursor_checkpoint_type(u), CursorCheckpoint::MoveOrEnd);
        assert!(!b.run_list(&cx, &[check(&[1])]), "a cell step is no wait");
        assert!(refusals(&b, |d| d.contains("CheckEnemyCurrentCheckpoint")).is_empty());
        assert!(!b.run_list(&cx, &[check(&[0])]));
        assert!(!refusals(&b, |d| d.contains("CheckEnemyCurrentCheckpoint: legacy route plan")).is_empty());
        b.refused.clear();
    }
    set_step(&mut b, u, st.len(), None);
    assert_eq!(b.cursor_checkpoint_type(u), CursorCheckpoint::Type(11));
    assert!(b.run_list(&cx, &[check(&[11])]));
    // No cursor -> false.
    let mv = b.world.mover[u as usize].take();
    assert!(!b.run_list(&cx, &[check(&[0, 1, 11])]));
    b.world.mover[u as usize] = mv;
}

#[test]
// BasicCursor.IgnoreAllButMoveCp: true jumps over the wait at
// once (no OnBegin), false only clears the flag (the running wait keeps its
// timer). The lpeopl pair true;false is therefore a one-shot skip.
fn ignore_all_but_move_cp_skips_the_current_wait_at_once() {
    let Some(mut b) = level() else { return };
    let u = spawn(&mut b, ROUTE_TELEPORT);
    let st = steps(&b, ROUTE_TELEPORT);
    let w = first(&st, 0, |s| matches!(s, Step::WaitSeconds(_)));
    let cx = owner_ctx(&b, u);
    // battle.rs compiles every ground route natively: one step per checkpoint.
    assert!(native(&b, ROUTE_TELEPORT) && w > 0);
    // On a MOVE step: true;false changes nothing.
    let until = Some(b.play_time + Fp::from_int(26));
    set_step(&mut b, u, w - 1, None);
    assert!(b.run_list(&cx, &[ignore(true), ignore(false)]));
    assert_eq!(step_of(&b, u), w - 1);
    // false alone at a wait: flag cleared, timer untouched.
    set_step(&mut b, u, w, until);
    assert!(b.run_list(&cx, &[ignore(false)]));
    assert_eq!(step_of(&b, u), w);
    assert_eq!(b.world.mover[u as usize].unwrap().wait_until, until);
    // true;false at the wait: the cursor rests on the next MOVE step.
    assert!(b.run_list(&cx, &[ignore(true), ignore(false)]));
    assert_eq!(step_of(&b, u), w + 1);
    assert!(matches!(st[w + 1], Step::MoveTo { .. }));
    assert_eq!(b.world.mover[u as usize].unwrap().wait_until, None);
    assert!(!b.enemy_casting_held.ignore_non_move.contains(&u));
    assert!(refusals(&b, |d| d.contains("IgnoreAllButMoveCp")).is_empty(), "{:?}", b.refused);
    // A non-Enemy owner -> false ( isinst Enemy).
    let op = b.live_ops.iter().copied().next();
    if let Some(op) = op {
        let other = b.buffs.by_owner[op as usize].iter().copied().find(|&i| !b.buffs.insts[i as usize].finished);
        if let Some(pb) = other {
            assert!(!b.run_list(&Ctx { buff: Some(pb), ..Default::default() }, &[ignore(true)]));
        }
    }
    // The second wait follows DISAPPEAR: the jump would reach APPEAR_AT_POS
    // without its OnBegin -> refused, cursor kept.
    if let Some(w3) = (w + 1..st.len()).find(|&i| matches!(st[i], Step::WaitSeconds(_))) {
        if matches!(st.get(w3 + 1), Some(Step::AppearAt { .. })) {
            set_step(&mut b, u, w3, None);
            assert!(!b.run_list(&cx, &[ignore(true)]));
            assert_eq!(step_of(&b, u), w3);
            assert!(!refusals(&b, |d| d.contains("IgnoreAllButMoveCp") && d.contains("APPEAR_AT_POS")).is_empty(), "{:?}", b.refused);
        }
    }
}

#[test]
// The compiled `lpeopl_t[move_next_tri]` ON_BUFF_TRIGGER with the database
// isBossLevel 0: first trigger at a WAIT_FOR_SECONDS marks
// already_dec_sp_judge; with full SP the next trigger skips the wait, the
// enemy walks on instead of waiting out the 26 s.
fn move_talent_skips_the_wait_once_sp_is_full() {
    let Some(mut b) = level() else { return };
    let u = spawn(&mut b, ROUTE_WAIT);
    let ti = crate::prefab::template_info(MOVE_TALENT).expect("template");
    let body = ti.body.as_ref().expect("body");
    let bb = |k: &str| match k.to_ascii_lowercase().as_str() {
        "isbosslevel" => Some(0.0),
        "sp_ratio" => Some(1.0),
        "sp" => Some(-20.0),
        _ => None,
    };
    let g = crate::nodes::with_owner_side(true, || crate::nodes::compile(MOVE_TALENT, body, &bb, &|_| None)).expect("template compiles");
    let trig = g.ops(Ev::BuffTrigger).expect("ON_BUFF_TRIGGER");
    let st = steps(&b, ROUTE_WAIT);
    let w = first(&st, 0, |s| matches!(s, Step::WaitSeconds(_)));
    let cx = owner_ctx(&b, u);
    let (_, max, _, _) = b.entity_sp(u);
    assert!(max > 0, "lpeopl spData maxSp");
    assert!(native(&b, ROUTE_WAIT) && w > 0);
    // Not at a wait: nothing happens.
    set_step(&mut b, u, w - 1, None);
    b.run_list(&cx, trig);
    assert!(!live_buff(&b, u, JUDGE));
    // At the wait, SP 0: the judge Buff is created, no skip.
    let until = Some(b.play_time + Fp::from_int(26));
    set_step(&mut b, u, w, until);
    b.world.enemy_sp[u as usize] = Fp::ZERO;
    b.run_list(&cx, trig);
    assert!(live_buff(&b, u, JUDGE));
    assert_eq!(step_of(&b, u), w);
    b.run_list(&cx, trig);
    assert_eq!(step_of(&b, u), w, "SP ratio below sp_ratio keeps waiting");
    // Full SP: IgnoreAllButMoveCp true;false skips the wait, judge finished.
    b.world.enemy_sp[u as usize] = Fp::from_int(max);
    b.run_list(&cx, trig);
    assert_eq!(step_of(&b, u), w + 1);
    assert!(!live_buff(&b, u, JUDGE));
    assert!(!b.enemy_casting_held.ignore_non_move.contains(&u));
    assert!(refusals(&b, |d| d.contains("lpeopl") || d.contains("IgnoreAllButMoveCp") || d.contains("CheckEnemyCurrentCheckpoint")).is_empty(), "{:?}", b.refused);
    // Observable: the enemy walks toward the exit within the 26 s wait.
    let before = b.world.pos[u as usize];
    for _ in 0..60 {
        b.tick();
    }
    assert!(b.world.alive[u as usize]);
    assert_ne!(b.world.pos[u as usize], before, "left the wait checkpoint");
}

#[test]
// ro4_t_2: the refusal is gone at load and at run time; the level's
// `Move.isBossLevel` = 1 makes ON_BUFF_START (IsBlackboardZero -> IfNot ->
// FinishBuff) end the talent Buff, so a full-SP lpeopl still waits out its
// WAIT_FOR_SECONDS.
fn ro4_t_2_compiles_and_the_boss_level_keeps_the_wait() {
    let Some(mut b) = level() else { return };
    let bad = |d: &str| d.contains(MOVE_TALENT) || d.contains("CheckEnemyCurrentCheckpoint") || d.contains("IgnoreAllButMoveCp");
    let t = b.level.enemies.iter().find(|t| t.key == LPEOPL).expect("lpeopl");
    assert!(!t.comp.refused.iter().any(|d| bad(d.as_str())), "{:?}", t.comp.refused);
    assert!(refusals(&b, bad).is_empty(), "{:?}", b.refused);
    let u = spawn(&mut b, ROUTE_WAIT);
    for _ in 0..3 {
        b.tick();
    }
    assert!(refusals(&b, bad).is_empty(), "{:?}", b.refused);
    assert!(b.buffs.insts.iter().enumerate().any(|(i, inst)| inst.owner == u && b.buffs.spec_of(i as _).key == MOVE_TALENT), "Move talent attached");
    assert!(!live_buff(&b, u, MOVE_TALENT), "isBossLevel 1 finishes the talent Buff at start");
    // Reach the wait, fill SP, and keep waiting.
    let st = steps(&b, ROUTE_WAIT);
    let w = first(&st, 0, |s| matches!(s, Step::WaitSeconds(_)));
    let mut guard = 0;
    while step_of(&b, u) < w && guard < 3000 {
        b.tick();
        guard += 1;
    }
    assert_eq!(step_of(&b, u), w, "lpeopl reaches its WAIT_FOR_SECONDS");
    let (_, max, _, _) = b.entity_sp(u);
    b.world.enemy_sp[u as usize] = Fp::from_int(max);
    let start = b.play_time;
    while b.play_time < start + Fp::from_int(5) {
        b.tick();
    }
    assert!(b.world.alive[u as usize]);
    assert_eq!(step_of(&b, u), w, "no skip on a boss level");
    assert!(!b.buffs.by_owner[u as usize].iter().any(|&i| b.buffs.spec_of(i).key == JUDGE));
    assert!(refusals(&b, bad).is_empty(), "{:?}", b.refused);
}
