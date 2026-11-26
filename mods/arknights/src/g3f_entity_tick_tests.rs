//! Pending Entity.OnTick boundaries: real operator Battle paths only.
//! Enemy hooks remain a integration requirement; guard defaults false.

use crate::attributes::{Attr, FormulaItem};

use crate::buff::{BuffSpec, SourceKind, ABN_SP_RECOVER_STOPPED, ABN_STUNNED};
use crate::c10o_tests::{data, field, top, B};
use crate::fp::Fp;
use crate::nodes::{BbRef, Ev, Graph, Op, Role, RtInit};
use crate::systems::combat::{OP_BORN, OP_IDLE, OP_STUN};
use crate::world::Uid;
use std::sync::Arc;

fn operator() -> (B, Uid) {
    let d = data().expect("references gamedata required");
    let (mut b, uid) = field(d, top(d, "char_4051_akkord", 0), 1);
    for _ in 0..60 {
        if b.world.op_state[uid as usize] != OP_BORN { break; }
        b.tick();
    }
    assert_ne!(b.world.op_state[uid as usize], OP_BORN);
    assert!(b.node_modify_sp(uid, -Fp::from_int(1000), true));
    b.world.sp_recovery_timer[uid as usize] = None;
    b.world.op_state[uid as usize] = OP_IDLE;
    b.sink.out.clear();
    (b, uid)
}

fn expiring_stop(b: &mut B, uid: Uid) -> u32 {
    let mut spec = BuffSpec::simple("g3f_expiring_stun", SourceKind::Skill, Some(Fp::ONE), vec![]);
    spec.abnormal = ABN_STUNNED | ABN_SP_RECOVER_STOPPED;
    let id = b.buffs.register(spec);
    b.add_buff(id, uid, Some(uid)).unwrap()
}

#[test]
fn g3f_entity_order_is_native_by_default_and_rollback_still_expires_buffs() {
    for enable_host in [true, false] {
        let (mut b, uid) = operator();
        assert!(b.entity_tick_hooks_ready, "Battle runs the native Entity.OnTick order");
        b.entity_tick_hooks_ready = enable_host;
        assert_eq!(b.entity_tick_order_enabled(), enable_host);
        b.dt = Fp::ONE;
        let stop = expiring_stop(&mut b, uid);
        b.world.attack[uid as usize].as_mut().unwrap().timer.remaining = Fp::from_int(3);
        b.tick();
        assert!(b.buffs.insts[stop as usize].finished);

    }
}

#[test]
fn g3f_entity_operator_fsm_observes_expiring_flag_then_recovery_and_ability_follow() {
    let (mut b, uid) = operator();
    let u = uid as usize;
    b.entity_tick_hooks_ready = true;
    b.dt = Fp::ONE;
    let stop = expiring_stop(&mut b, uid);
    b.world.attack[u].as_mut().unwrap().timer.remaining = Fp::from_int(3);
    b.tick();
    assert_eq!(b.world.op_state[u], OP_STUN, "FSM saw stun before this tick's expiration");
    assert!(b.buffs.insts[stop as usize].finished);
    assert_eq!(b.world.abnormal[u] & (ABN_STUNNED | ABN_SP_RECOVER_STOPPED), 0);
    assert_eq!(b.entity_sp(uid).0, Fp::ONE, "SP phase sees expired recovery-stop flag");
    assert_eq!(b.world.attack[u].as_ref().unwrap().timer.remaining, Fp::from_int(2), "ability cooldown ran after the common boundary");
    // This assertion covers this operator only. Other unintegrated hosts
    // may refuse; adding their legal hook later must not invalidate it.
    let missing = format!("Entity.OnTick after-FSM hook missing: uid {uid}");
    assert!(!b.refused.iter().any(|(m, why)| *m == crate::backend::Mech::BuffLifetime && why == &missing));
}

#[test]
fn g3f_entity_after_fsm_is_idempotent_per_uid_and_frame() {
    let (mut b, uid) = operator();
    b.entity_tick_hooks_ready = true;
    b.dt = Fp::ONE;
    let mut spec = BuffSpec::simple("g3f_once_per_frame", SourceKind::Skill, Some(Fp::from_int(3)), vec![]);
    spec.graph = Some(Arc::new(Graph {
        events: vec![(Ev::BuffFinish, vec![Op::BbAdd { key: BbRef::Rt(0), add: None, addition: 1, max: None, out: 0, float: false }])],
        rt: vec![RtInit { init: Some(0.0), own: true }], ..Default::default()
    }));
    let id = b.buffs.register(spec);
    let buff = b.add_buff(id, uid, Some(uid)).unwrap();
    b.frame += 1;
    assert!(b.entity_after_fsm(uid));
    assert_eq!(b.buffs.insts[buff as usize].remaining, Some(Fp::from_int(2)));
    assert_eq!(b.entity_sp(uid).0, Fp::ONE);
    assert!(b.entity_after_fsm(uid));
    assert_eq!(b.buffs.insts[buff as usize].remaining, Some(Fp::from_int(2)));
    assert_eq!(b.entity_sp(uid).0, Fp::ONE);
    b.frame += 1;
    assert!(b.entity_after_fsm(uid));
    b.frame += 1;
    assert!(b.entity_after_fsm(uid));
    assert!(b.entity_after_fsm(uid));
    assert_eq!(b.bb_get(buff, BbRef::Rt(0)), Some(1.0), "OnFinish ran exactly once");
    assert_eq!(b.entity_sp(uid).0, Fp::from_int(3));
}

#[test]
fn g3f_entity_buff_finish_death_stops_hp_sp_and_ability_tail() {
    let (mut b, uid) = operator();
    b.entity_tick_hooks_ready = true;
    b.dt = Fp::ONE;
    let regen = b.buffs.register(BuffSpec::simple("g3f_pending_regen", SourceKind::Skill, None, vec![(Attr::HpRecoveryPerSec, FormulaItem::Addition, Fp::ONE)]));
    b.add_buff(regen, uid, Some(uid)).unwrap();
    b.world.hp[uid as usize] -= Fp::from_int(10);
    let mut spec = BuffSpec::simple("g3f_finish_kills_owner", SourceKind::Skill, Some(Fp::ONE), vec![]);
    spec.graph = Some(Arc::new(Graph { events: vec![(Ev::BuffFinish, vec![Op::InstantKill { at: Role::BuffOwner, no_source: true, skip_reborn: true }])], ..Default::default() }));
    let spec = b.buffs.register(spec);
    b.add_buff(spec, uid, Some(uid)).unwrap();
    b.sink.out.clear();
    b.frame += 1;
    assert!(!b.entity_after_fsm(uid));
    assert!(!b.world.alive[uid as usize]);
    let events = crate::c10o_tests::events(&b);
    assert!(!events.iter().any(|e| e["kind"] == "heal" || e["kind"] == "sp_change"));
    assert!(!b.entity_after_fsm(uid), "repeat after death has no second lifecycle tick");
}

#[test]
fn g3f_entity_boundary_reuses_supported_status_dt_for_disabled_buff_lifetime() {
    let (mut b, uid) = operator();
    b.entity_tick_hooks_ready = true;
    b.dt = Fp::from_f32(0.25);
    let resist = b.buffs.register(BuffSpec::simple("g3f_status_scale", SourceKind::Skill, None, vec![(Attr::OneMinusStatusResistance, FormulaItem::Addition, -Fp::from_f32(0.5))]));
    b.add_buff(resist, uid, Some(uid)).unwrap();
    let mut low = BuffSpec::simple("g3f_dt_low", SourceKind::Skill, Some(Fp::ONE), vec![]);
    low.status_resistable = true;
    low.override_key = "g3f_dt_group".into();
    low.priority = 1;
    let mut high = low.clone(); high.key = "g3f_dt_high".into(); high.priority = 2; high.life = None;
    let low = b.buffs.register(low); let high = b.buffs.register(high);
    let buff = b.add_buff(low, uid, Some(uid)).unwrap();
    b.add_buff(high, uid, Some(uid)).unwrap();
    assert!(!b.buffs.insts[buff as usize].enabled);
    b.frame += 1;
    b.entity_after_fsm(uid);
    assert_eq!(b.buffs.insts[buff as usize].remaining, Some(Fp::from_f32(0.5)));
    b.frame += 1;
    b.entity_after_fsm(uid);
    assert!(b.buffs.insts[buff as usize].finished, "disabled unfinished buffs still count down processed dt");
}
