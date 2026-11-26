//! total SP and SP modifier branches, through real battle/node paths.

use crate::buff::{ABN_SP_MODIFY_STOPPED, ABN_SP_RECOVER_STOPPED, ABN_STUNNED};
use crate::c10o_tests::{data, field, top, B};
use crate::fp::Fp;
use crate::nodes::{Cmp, Op, Role, SpVal};
use crate::systems::nodes::Ctx;
use crate::world::Uid;

/// A real two-charge skill, deployed by the normal snapshot input path.
fn charge_op() -> (B, Uid) {
    let d = data().expect("references gamedata required for G3-F integration tests");
    let (mut b, uid) = field(d, top(d, "char_4051_akkord", 0), 1);
    let s = b.world.op[uid as usize].as_ref().unwrap().skill.unwrap();
    let def = b.ops[s.def as usize].skill.as_ref().unwrap();
    assert_eq!((def.sp_cost, def.max_charge), (Fp::from_int(8), 2));
    assert!(b.skill_spec_of(uid).is_some(), "the real skill is runnable");
    if let Some(active) = s.active {
        b.remove_buff(active, "time_up");
        b.tick_buffs(uid);
    }
    assert!(b.node_modify_sp(uid, -Fp::from_int(1000), true));
    b.sink.out.clear();
    (b, uid)
}

fn modify(val: SpVal, minus: bool, force: bool) -> Op {
    Op::ModifySp { at: Role::Target, mask: None, val, minus, force, dont_show_ui: false }
}

fn context(uid: Uid) -> Ctx {
    Ctx { target: Some(uid), buff: Some(0), ..Default::default() }
}

fn charge_state(b: &B, uid: Uid) -> (Fp, u32) {
    let s = b.world.op[uid as usize].as_ref().unwrap().skill.unwrap();
    (s.sp, s.charges)
}

#[test]
fn g3f_sp_nodes_query_modify_and_spend_total_charges() {
    let (mut b, uid) = charge_op();
    let cx = context(uid);
    assert!(b.run_list(&cx, &[modify(SpVal::Int(16), false, false)]));
    assert_eq!(b.entity_sp(uid), (Fp::from_int(16), 16, 1, Fp::from_int(8)));
    assert_eq!(charge_state(&b, uid), (Fp::from_int(8), 1));
    assert!(b.run_list(&cx, &[Op::CheckHasSp { at: Role::Target, cmp: Cmp::Ge, value: Fp::from_int(15) }]));
    assert!(b.run_list(&cx, &[Op::FilterSpRatio { at: Role::Target, cmp: Cmp::Ge, value: Fp::from_f32(0.9) }]));
    // Native one-cost consumption remains exact across a stored charge and the final full bar.
    assert!(b.skill_ready(uid));
    assert!(b.cast_skill(uid, "manual"));
    assert_eq!(b.entity_sp(uid).0, Fp::from_int(8));
    assert_eq!(charge_state(&b, uid), (Fp::from_int(8), 0));
    let active = b.world.op[uid as usize].as_ref().unwrap().skill.unwrap().active.unwrap();
    b.remove_buff(active, "time_up");
    b.tick_buffs(uid);
    assert!(b.skill_ready(uid));
    assert!(b.cast_skill(uid, "manual"));
    assert_eq!(b.entity_sp(uid).0, Fp::ZERO);
    let active = b.world.op[uid as usize].as_ref().unwrap().skill.unwrap().active.unwrap();
    b.remove_buff(active, "time_up");
    b.tick_buffs(uid);
    assert!(!b.skill_ready(uid));
    let changes: Vec<_> = crate::c10o_tests::events(&b).into_iter().filter(|e| e["kind"] == "sp_change").collect();
    assert_eq!(changes[0]["post"]["sp"], serde_json::json!(16.0));
}

#[test]
fn g3f_sp_ratios_cost_saturation_and_fractional_split_round_trip() {
    let (mut b, uid) = charge_op();
    let cx = context(uid);
    assert!(b.run_list(&cx, &[modify(SpVal::Int(15), false, false)]));
    // Current-ratio uses 15 total, so RoundToInt(7.5) is 8, not bar/2.
    assert!(b.run_list(&cx, &[modify(SpVal::CurRatio(Fp::from_f32(0.5)), true, false)]));
    assert_eq!(b.entity_sp(uid).0, Fp::from_int(7));
    assert!(b.run_list(&cx, &[modify(SpVal::Cost, false, false)]));
    assert_eq!(b.entity_sp(uid).0, Fp::from_int(15));
    assert!(b.run_list(&cx, &[modify(SpVal::MaxRatio(Fp::from_f32(0.25)), true, false)]));
    assert_eq!(b.entity_sp(uid).0, Fp::from_int(11));
    assert!(b.run_list(&cx, &[modify(SpVal::Int(100), false, false)]));
    assert_eq!(charge_state(&b, uid), (Fp::from_int(8), 1));
    assert_eq!(b.entity_sp(uid).0, Fp::from_int(16));
    assert!(b.node_modify_sp(uid, -Fp::from_f32(4.5), false));
    assert_eq!(charge_state(&b, uid), (Fp::from_f32(3.5), 1));
    assert_eq!(b.entity_sp(uid).0, Fp::from_f32(11.5));
    assert!(b.run_list(&cx, &[modify(SpVal::Int(12), true, false)]));
    assert_eq!(charge_state(&b, uid), (Fp::ZERO, 0));
}

#[test]
fn g3f_sp_modifier_flags_force_and_delta_sign_are_independent() {
    let (mut b, uid) = charge_op();
    let cx = context(uid);
    let initial = Fp::from_f32(6.5);
    for force in [false, true] {
        for modify_stopped in [false, true] {
            for recover_stopped in [false, true] {
                for delta in [-2, 0, 2] {
                    b.world.abnormal[uid as usize] = 0;
                    let current = b.entity_sp(uid).0;
                    assert!(b.node_modify_sp(uid, initial - current, true));
                    b.world.abnormal[uid as usize] = if modify_stopped { ABN_SP_MODIFY_STOPPED } else { 0 }
                        | if recover_stopped { ABN_SP_RECOVER_STOPPED } else { 0 };
                    let ok = force || !modify_stopped;
                    let apply = ok && (force || !recover_stopped || delta < 0);
                    assert_eq!(b.run_list(&cx, &[modify(SpVal::Int(delta), false, force)]), ok,
                        "force={force}, modifyStopped={modify_stopped}, recoverStopped={recover_stopped}, delta={delta}");
                    let want = if apply { initial + Fp::from_int(delta) } else { initial };
                    assert_eq!(b.entity_sp(uid).0, want);
                }
            }
        }
    }
    // Native stun flag 0 is not either SP stop flag (1 / 29).
    b.world.abnormal[uid as usize] = ABN_STUNNED;
    let pre = b.entity_sp(uid).0;
    assert!(b.run_list(&cx, &[modify(SpVal::Int(1), true, false)]));
    assert_eq!(b.entity_sp(uid).0, pre - Fp::ONE);
    b.world.alive[uid as usize] = false;
    assert!(!b.run_list(&cx, &[modify(SpVal::Int(1), false, true)]));
}

#[test]
fn g3f_sp_enemy_cost_node_uses_enemy_max_sp() {
    let (mut b, uid) = crate::c21_tests::battle_with_enemy().expect("normal enemy spawn");
    let u = uid as usize;
    let t = b.world.enemy[u].unwrap().template as usize;
    b.level.enemies[t].skills.clear();
    b.level.enemies[t].sp_data = Some(crate::data::EnemySpData { sp_type: 2, max_sp: 9, init_sp: 0, increment: Fp::ONE });
    b.enemy_sp_init(uid);
    assert_eq!(b.entity_sp(uid), (Fp::ZERO, 9, 2, Fp::from_int(9)));
    assert!(b.run_list(&context(uid), &[modify(SpVal::Cost, false, false)]));
    assert_eq!(b.world.enemy_sp[u], Fp::from_int(9));
    assert!(b.run_list(&context(uid), &[modify(SpVal::Cost, true, false)]));
    assert_eq!(b.world.enemy_sp[u], Fp::ZERO);

    assert_eq!(b.entity_sp(uid).3, Fp::ZERO);
    assert!(b.run_list(&context(uid), &[modify(SpVal::Cost, false, false)]));
    assert_eq!(b.world.enemy_sp[u], Fp::ZERO);
}

#[test]
fn g3f_sp_relic_born_modifier_shares_total_primitive_and_rollback() {
    let (mut b, uid) = charge_op();
    assert!(b.node_modify_sp(uid, Fp::from_int(3), true));
    let t = b.world.op[uid as usize].as_ref().unwrap().template as usize;
    b.ops[t].talent_born_sp = Fp::from_int(20);
    b.relic_on_born(uid);
    assert_eq!(b.entity_sp(uid).0, Fp::from_int(16));
    assert_eq!(charge_state(&b, uid), (Fp::from_int(8), 1));

    // the existing stored-charge fields untouched.

    b.world.op[uid as usize].as_mut().unwrap().skill.as_mut().unwrap().sp = Fp::ONE;
    b.relic_on_born(uid);
    assert_eq!(b.entity_sp(uid), (Fp::from_int(8), 8, 1, Fp::from_int(8)));
    assert_eq!(charge_state(&b, uid), (Fp::from_int(8), 1));
    b.world.abnormal[uid as usize] = ABN_STUNNED;
    assert!(b.node_modify_sp(uid, -Fp::ONE, false));
    assert_eq!(charge_state(&b, uid), (Fp::from_int(8), 1));
}

#[test]
fn g3f_sp_clamped_noop_still_records_the_accepted_modifier_attempt() {
    let (mut b, uid) = charge_op();
    b.sink.out.clear();
    assert!(b.node_modify_sp(uid, -Fp::from_int(3), false));
    assert_eq!(b.entity_sp(uid).0, Fp::ZERO);
    let rows=crate::c10o_tests::events(&b);
    let receipt=rows.iter().find(|e|e["kind"]=="sp_change").expect("accepted attempt receipt even at clamp");
    assert_eq!(receipt["logic"]["value"],serde_json::json!(-3.0));
    assert_eq!(receipt["pre"]["sp"],receipt["post"]["sp"]);
}

#[test]
fn g3f_sp_ui_shared_flag_reaches_headless_hud_consumer() {
    let (mut b, uid) = charge_op();
    b.sp_ui_requests.clear();
    let cx = context(uid);
    let hidden = Op::ModifySp { at: Role::Target, mask: None, val: SpVal::Int(3), minus: false, force: false, dont_show_ui: true };
    assert!(b.run_list(&cx, &[hidden.clone()]));
    assert_eq!(b.entity_sp(uid).0, Fp::from_int(3));
    assert!(b.sp_ui_requests.is_empty());
    assert!(b.node_modify_sp_with_ui(uid, -Fp::from_int(3), true, true));
    assert!(b.run_list(&cx, &[modify(SpVal::Int(3), false, false)]));
    assert_eq!(b.entity_sp(uid).0, Fp::from_int(3), "visibility flag leaves the same SP result");
    assert_eq!(b.sp_ui_requests, vec![crate::battle::SpUiRequest { target: uid, amount: 3 }]);
    // The modifier owns its flags: an intervening nested list cannot poison siblings.
    b.sp_ui_requests.clear();
    assert!(b.run_list(&cx, &[Op::IfElse { cond: Box::new(hidden.clone()), then: vec![hidden], els: vec![] }, modify(SpVal::Int(3), false, false)]));
    assert_eq!(b.sp_ui_requests.len(), 1);
}

#[test]
fn g3f_sp_ui_failed_noop_and_force_branches() {
    let (mut b, uid) = charge_op();
    b.sp_ui_requests.clear();
    let cx = context(uid);
    assert!(b.modify_entity_sp(uid, Fp::ONE, true, "sp_recovery"));
    assert!(b.sp_ui_requests.is_empty(), "direct controller recovery is not a modifier event");
    assert!(b.modify_entity_sp(uid, -Fp::ONE, true, "sp_recovery"));
    b.world.abnormal[uid as usize] |= ABN_SP_MODIFY_STOPPED;
    assert!(!b.run_list(&cx, &[modify(SpVal::Int(4), false, false)]));
    assert!(b.sp_ui_requests.is_empty());
    // Force bypasses SP stop, but does not bypass the HUD flag check.
    assert!(b.node_modify_sp_with_ui(uid, Fp::from_int(4), true, true));
    assert_eq!(b.entity_sp(uid).0, Fp::from_int(4));
    assert!(b.sp_ui_requests.is_empty());
    assert!(b.node_modify_sp_with_ui(uid, Fp::from_int(100), true, false));
    // HUD text uses finalDelta, even when actualDelta is smaller after clamping.
    assert_eq!(b.sp_ui_requests[0].amount, 100);
    b.sp_ui_requests.clear();
    assert!(b.node_modify_sp_with_ui(uid, Fp::from_int(1), true, false));
    assert!(b.sp_ui_requests.is_empty(), "actualDelta=0 has no floating text");
    assert!(b.node_modify_sp_with_ui(uid, -Fp::from_int(1), true, false));
    assert!(b.sp_ui_requests.is_empty(), "SP drain does not request positive SP text");
    assert!(b.node_modify_sp_with_ui(uid, Fp::from_raw(42_950), true, false));
    assert!(b.sp_ui_requests.is_empty(), "MathUtil.GT excludes the native epsilon boundary");
    b.world.alive[uid as usize] = false;
    assert!(!b.node_modify_sp_with_ui(uid, -Fp::from_int(1), true, false));
    assert!(b.sp_ui_requests.is_empty());
}

#[test]
fn g3f_sp_ui_natural_recovery_crosses_period_without_modifier_text() {
    let (mut b, uid) = charge_op();
    b.sp_ui_requests.clear();
    b.world.sp_recovery_timer[uid as usize] = None;
    b.dt = Fp::from_f32(0.25);
    for _ in 0..3 { b.tick(); }
    assert_eq!(b.entity_sp(uid).0, Fp::ZERO);
    b.tick();
    assert_eq!(b.entity_sp(uid).0, Fp::ONE);
    assert!(b.sp_ui_requests.is_empty());
}

#[test]
fn g3f_sp_ui_final_delta_uses_native_fp_round() {
    let (mut b, uid) = charge_op();
    b.sp_ui_requests.clear();
    assert!(b.node_modify_sp_with_ui(uid, Fp::from_f32(0.5), true, false));
    assert!(b.node_modify_sp_with_ui(uid, Fp::from_f32(1.5), true, false));
    assert_eq!(b.sp_ui_requests.iter().map(|r| r.amount).collect::<Vec<_>>(), vec![0, 2]);
}
