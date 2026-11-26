//! PrecisePeriodicTimer through deployed units, buffs and battle ticks.

use crate::attributes::{Attr, FormulaItem};

use crate::buff::{BuffSpec, SourceKind, ABN_SP_MODIFY_STOPPED, ABN_SP_RECOVER_STOPPED, ABN_STUNNED};
use crate::c10o_tests::{data, field, top, B};
use crate::fp::Fp;
use crate::world::Uid;

fn operator() -> (B, Uid) {
    let d = data().expect("references gamedata required");
    let (mut b, uid) = field(d, top(d, "char_4051_akkord", 0), 1);
    assert_eq!(b.world.attrs[uid as usize].get(Attr::SpRecoverRatio), Fp::ONE);
    assert!(b.node_modify_sp(uid, -Fp::from_int(1000), true));
    b.world.sp_recovery_timer[uid as usize] = None;
    b.sink.out.clear();
    (b, uid)
}

fn recover(b: &mut B, uid: Uid, dt: Fp) {
    b.dt = dt;
    b.tick_sp_recovery(uid);
}

fn change_rate(b: &mut B, uid: Uid, key: &str, attr: Attr, formula: FormulaItem, value: Fp) -> u32 {
    let spec = b.buffs.register(BuffSpec::simple(key, SourceKind::Skill, None, vec![(attr, formula, value)]));
    b.add_buff(spec, uid, Some(uid)).expect("attribute buff added")
}

fn flag(b: &mut B, uid: Uid, key: &str, abnormal: u32) -> u32 {
    let mut spec = BuffSpec::simple(key, SourceKind::Skill, None, vec![]);
    spec.abnormal = abnormal;
    let spec = b.buffs.register(spec);
    b.add_buff(spec, uid, Some(uid)).expect("flag buff added")
}

#[test]
fn g3f_recovery_battle_tick_remains_discrete_after_the_first_period() {
    let (mut b, uid) = operator();
    assert_eq!(b.world.op_state[uid as usize], crate::systems::combat::OP_BORN, "real deployment fixture is in BORN");
    b.dt = Fp::from_f32(0.25);
    // This goes through the actual phase_units hook, including BORN.
    b.tick();
    assert_eq!(b.entity_sp(uid).0, Fp::ZERO);
    assert_eq!(b.world.sp_recovery_timer[uid as usize].unwrap().remaining, Fp::from_f32(0.75));
    b.tick();
    b.tick();
    assert_eq!(b.entity_sp(uid).0, Fp::ZERO);
    b.tick();
    assert_eq!(b.entity_sp(uid).0, Fp::ONE);
    // No duplicate continuous recovery from operator_update/gain_sp.

    b.tick();
    // SpController.OnTick consumes whole PrecisePeriodicTimer periods;
    // the following quarter-period cannot become continuous SP.
    assert_eq!(b.entity_sp(uid).0, Fp::ONE);
}

#[test]
fn g3f_recovery_rate_changes_keep_elapsed_seconds_and_settle_zero_tick() {
    let (mut b, uid) = operator();
    recover(&mut b, uid, Fp::from_f32(0.5));
    assert_eq!(b.entity_sp(uid).0, Fp::ZERO);
    let speed = change_rate(&mut b, uid, "g3f_speed", Attr::SpRecoveryPerSec, FormulaItem::Addition, Fp::ONE);
    let timer = b.world.sp_recovery_timer[uid as usize].unwrap();
    assert_eq!((timer.period, timer.remaining), (Fp::from_f32(0.5), Fp::ZERO));
    // A second attribute change in the same frame first OnTick(0)s the
    // ready old timer. Polling only the final rate would lose this SP.
    let ratio = change_rate(&mut b, uid, "g3f_ratio", Attr::SpRecoverRatio, FormulaItem::FinalScaler, Fp::from_f32(0.5));
    assert_eq!(b.entity_sp(uid).0, Fp::ONE);
    assert_eq!(b.world.sp_recovery_timer[uid as usize].unwrap().period, Fp::ONE);
    b.remove_buff(ratio, "test_rate_change");
    b.tick_buffs(uid);
    recover(&mut b, uid, Fp::from_f32(0.25));
    let timer = b.world.sp_recovery_timer[uid as usize].unwrap();
    assert_eq!((timer.period, timer.remaining), (Fp::from_f32(0.5), Fp::from_f32(0.25)));
    b.remove_buff(speed, "test_rate_change");
    b.tick_buffs(uid);
    // Old elapsed.25 sec is preserved: 1 -.25 =.75 remaining.
    assert_eq!(b.world.sp_recovery_timer[uid as usize].unwrap().remaining, Fp::from_f32(0.75));
    recover(&mut b, uid, Fp::from_f32(0.5));
    assert_eq!(b.entity_sp(uid).0, Fp::ONE);
    recover(&mut b, uid, Fp::from_f32(0.25));
    assert_eq!(b.entity_sp(uid).0, Fp::from_int(2));
}

#[test]
fn g3f_recovery_stop_and_full_freeze_phase_modify_stop_does_not() {
    let (mut b, uid) = operator();
    recover(&mut b, uid, Fp::from_f32(0.25));
    let stopped = flag(&mut b, uid, "g3f_recover_stopped", ABN_SP_RECOVER_STOPPED);
    recover(&mut b, uid, Fp::from_int(8));
    assert_eq!(b.entity_sp(uid).0, Fp::ZERO);
    assert_eq!(b.world.sp_recovery_timer[uid as usize].unwrap().remaining, Fp::from_f32(0.75));
    b.remove_buff(stopped, "test_recover_resume");
    b.tick_buffs(uid);
    flag(&mut b, uid, "g3f_modify_stopped", ABN_SP_MODIFY_STOPPED);
    recover(&mut b, uid, Fp::from_f32(0.75));
    assert_eq!(b.entity_sp(uid).0, Fp::ONE, "recovery is a setter, not a ModifySp modifier");
    assert!(b.node_modify_sp(uid, Fp::from_int(100), true));
    let frozen = b.world.sp_recovery_timer[uid as usize].unwrap().remaining;
    recover(&mut b, uid, Fp::from_int(9));
    assert_eq!(b.world.sp_recovery_timer[uid as usize].unwrap().remaining, frozen);
    assert!(b.node_modify_sp(uid, -Fp::from_int(2), true));
    recover(&mut b, uid, Fp::from_f32(0.5));
    assert_eq!(b.entity_sp(uid).0, Fp::from_int(14));
    recover(&mut b, uid, Fp::from_f32(0.5));
    assert_eq!(b.entity_sp(uid).0, Fp::from_int(15));
}

#[test]
fn g3f_recovery_zero_rate_invalidates_and_restart_waits_a_period() {
    let (mut b, uid) = operator();
    recover(&mut b, uid, Fp::from_f32(0.75));
    let zero = change_rate(&mut b, uid, "g3f_zero_rate", Attr::SpRecoverRatio, FormulaItem::FinalScaler, Fp::ZERO);
    let timer = b.world.sp_recovery_timer[uid as usize].unwrap();
    assert_eq!((timer.period, timer.remaining), (-Fp::ONE, -Fp::ONE));
    recover(&mut b, uid, Fp::from_int(10));
    assert_eq!(b.entity_sp(uid).0, Fp::ZERO);
    b.remove_buff(zero, "test_rate_restart");
    b.tick_buffs(uid);
    assert_eq!(b.world.sp_recovery_timer[uid as usize].unwrap().remaining, Fp::ONE);
    recover(&mut b, uid, Fp::from_f32(0.75));
    assert_eq!(b.entity_sp(uid).0, Fp::ZERO);
    recover(&mut b, uid, Fp::from_f32(0.25));
    assert_eq!(b.entity_sp(uid).0, Fp::ONE);
}

#[test]
fn g3f_recovery_enemy_uses_integer_period_count_not_sp_increment() {
    let (mut b, uid) = crate::c21_tests::battle_with_enemy().expect("normal enemy spawn");
    let u = uid as usize;
    assert_eq!(b.world.attrs[u].get(Attr::SpRecoveryPerSec), Fp::ONE);
    assert_eq!(b.world.attrs[u].get(Attr::SpRecoverRatio), Fp::ONE);
    let t = b.world.enemy[u].unwrap().template as usize;
    b.level.enemies[t].skills.clear();
    b.level.enemies[t].sp_data = Some(crate::data::EnemySpData { sp_type: 1, max_sp: 20, init_sp: 0, increment: Fp::from_int(7) });
    b.enemy_sp_init(uid);
    b.world.sp_recovery_timer[u] = None;
    b.sync_sp_recovery_rate(uid);
    let speed = b.buffs.register(BuffSpec::simple("g3f_enemy_rate", SourceKind::Skill, None, vec![(Attr::SpRecoveryPerSec, FormulaItem::Addition, Fp::ONE)]));
    b.add_buff(speed, uid, Some(uid)).unwrap();
    b.dt = Fp::from_f32(2.5);
    b.tick_sp_recovery(uid);
    assert_eq!(b.world.enemy_sp[u], Fp::from_int(5));
    assert_eq!(b.world.sp_recovery_timer[u].unwrap().remaining, Fp::from_f32(0.5));
    // A native stun bit alone does not impersonate SP_RECOVER_STOPPED.
    b.world.abnormal[u] |= ABN_STUNNED;
    b.dt = Fp::from_f32(0.5);
    b.tick_sp_recovery(uid);
    assert_eq!(b.world.enemy_sp[u], Fp::from_int(6));
    // Mixed spType bits still include natural recovery, matching the bit gate.
    b.level.enemies[t].sp_data.as_mut().unwrap().sp_type = 3;
    b.tick_sp_recovery(uid);
    assert_eq!(b.world.enemy_sp[u], Fp::from_int(7));
}

#[test]
fn g3f_recovery_real_skill_asset_produces_the_stop_flag_until_finish() {
    let (mut b, uid) = operator();
    let u = uid as usize;
    assert_eq!(crate::opskill::sp_recovery_asset("skchr_akkord_1"), Some(false));
    assert_eq!(crate::opskill::sp_recovery_asset("skchr_svash2_1"), Some(true));
    recover(&mut b, uid, Fp::from_f32(0.25));
    assert!(b.node_modify_sp(uid, Fp::from_int(16), true));
    assert!(b.cast_skill(uid, "manual"));
    assert_eq!(b.entity_sp(uid).0, Fp::from_int(8));
    assert_ne!(b.world.abnormal[u] & ABN_SP_RECOVER_STOPPED, 0);
    assert_eq!(b.native_buff_any_flag(uid, &[1]), Ok(true), "BasicSkill original flag2 reaches native query");
    recover(&mut b, uid, Fp::from_int(3));
    assert_eq!(b.entity_sp(uid).0, Fp::from_int(8));
    assert_eq!(b.world.sp_recovery_timer[u].unwrap().remaining, Fp::from_f32(0.75));
    let active = b.world.op[u].as_ref().unwrap().skill.unwrap().active.unwrap();
    b.remove_buff(active, "time_up");
    b.tick_buffs(uid);
    // PC BasicSkill.UpdateSpRecovery998830 runs after the owner's SP
    // update. Finishing a Buff does not remove the skill modifier itself.
    assert_ne!(b.world.abnormal[u] & ABN_SP_RECOVER_STOPPED, 0);
    recover(&mut b,uid,Fp::from_int(3));
    assert_eq!(b.entity_sp(uid).0,Fp::from_int(8));
    b.basic_skill_tick(uid);
    assert_eq!(b.world.abnormal[u] & ABN_SP_RECOVER_STOPPED, 0);
    assert_eq!(b.native_buff_any_flag(uid, &[1]), Ok(false), "BasicSkill modifier was unregistered");
    recover(&mut b, uid, Fp::from_f32(0.75));
    assert_eq!(b.entity_sp(uid).0, Fp::from_int(9));
    // A missing original field is a source rejection, not default false.
    let def = b.world.op[u].as_ref().unwrap().skill.unwrap().def as usize;
    let skill = b.ops[def].skill.as_mut().unwrap();
    skill.prefab_id = Some("g3f_missing_recovery_asset".into());
    // A different physical resource invalidates the compiled plan too;
    // keep semantic skill_id unchanged so it cannot hide the missing leaf.
    skill.prefab = None;
    b.register_skill_specs();
    assert!(b.skill_spec_of(uid).is_none());
    assert!(b.refused.iter().any(|(m, detail)| *m == crate::backend::Mech::SpRecoveryAttribute && detail.contains("missing BasicSkill")));
}

#[test]
fn g3f_recovery_precise_ready_comparison_uses_native_epsilon() {
    let (mut b, uid) = operator();
    let early = Fp::from_raw(42_949);
    recover(&mut b, uid, Fp::ONE - early);
    assert_eq!(b.entity_sp(uid).0, Fp::ONE);
    assert_eq!(b.world.sp_recovery_timer[uid as usize].unwrap().remaining, Fp::ONE + early);
}
