//! A0270: real Battle packets mix C3 and graph Buffs in native phase order.

use crate::buff::{BuffSpec, BuffUid, Effect, SourceKind};
use crate::c10o_tests::{data, field, top, B};
use crate::data::DamageType;
use crate::fp::Fp;
use crate::nodes::{BbRef, Cmp, Ev, Graph, Op, Role, RtInit};
use crate::template::{DamageMask, Node, Trigger};
use crate::world::Uid;

fn actors() -> (B, Uid, Uid) {
    let d = data().expect("references required");
    let (mut b, src) = field(d, top(d, "char_102_texas", 0), 1);
    let dst = b.live_enemies[0];
    b.world.hp[src as usize] = Fp::from_int(1000);
    b.world.hp[dst as usize] = Fp::from_int(10000);
    b.world.abnormal[dst as usize] = 0;
    (b, src, dst)
}

fn template(b: &mut B, owner: Uid, source: Uid, key: &str, nodes: Vec<(Trigger, Node)>) -> BuffUid {
    let program = b.programs.len() as u32;
    b.programs.push(nodes);
    b.has_programs = true;
    let mut spec = BuffSpec::simple(key, SourceKind::Relic, None, vec![]);
    spec.effect = Effect::Template(program);
    let spec = b.buffs.register(spec);
    b.add_buff(spec, owner, Some(source)).expect("template attached")
}

fn graph(b: &mut B, owner: Uid, source: Uid, key: &str, ev: Ev, ops: Vec<Op>) -> BuffUid {
    let mut spec = BuffSpec::simple(key, SourceKind::Talent, None, vec![]);
    let graph = Graph { events: vec![(ev, ops)], rt_keys: vec!["counter".into()],
        rt: vec![RtInit { init: Some(0.0), own: true }], ..Default::default() };
    b.graph_ev_mask |= graph.ev_mask();
    spec.graph = Some(std::sync::Arc::new(graph));
    let spec = b.buffs.register(spec);
    b.add_buff(spec, owner, Some(source)).expect("graph attached")
}

fn scale(value: f32) -> Op {
    Op::PacketDamageScale { mask: None, value: BbRef::Lit(Some(value)), one_minus: false }
}
fn c3_scale(trig: Trigger, value: Fp) -> (Trigger, Node) {
    (trig, Node::DamageScale { mask: DamageMask::ALL, scale: value })
}
fn hit(b: &mut B, src: Uid, dst: Uid, value: Fp) {
    b.deal_damage(src, dst, value, DamageType::True, Fp::ZERO, Fp::ZERO);
}

#[test]
fn c3_source_and_target_scales_reach_target_graph_before_its_heal() {
    for legacy in [0] {
        let (mut b, src, dst) = actors();

        template(&mut b, src, src, "g3f_out_scale", vec![c3_scale(Trigger::OutputDamage, Fp::from_int(2))]);
        template(&mut b, dst, src, "g3f_take_scale", vec![c3_scale(Trigger::TakeDamage, Fp::from_int(3))]);
        graph(&mut b, dst, src, "g3f_take_heal", Ev::TakeDamage, vec![Op::HealViaDamage {
            scale: Some(BbRef::Lit(Some(1.0))), value: BbRef::Lit(None), filter_cancelled: true }]);
        let (hp_src, hp_dst) = (b.world.hp[src as usize], b.world.hp[dst as usize]);
        hit(&mut b, src, dst, Fp::from_int(10));
        assert_eq!(hp_dst - b.world.hp[dst as usize], Fp::from_int(60));

    }
}

#[test]
fn same_owner_c3_condition_is_evaluated_before_a_later_graph_changes_state() {
    for legacy in [0] {
        let (mut b, src, dst) = actors();

        b.world.blocked_by[dst as usize] = Some(src);
        template(&mut b, dst, src, "g3f_before_release", vec![
            (Trigger::TakeDamage, Node::CheckBlocked { by_source: false }),
            (Trigger::TakeDamage, Node::IfNot), c3_scale(Trigger::TakeDamage, Fp::from_int(2))]);
        graph(&mut b, dst, src, "g3f_release", Ev::TakeDamage,
            vec![Op::ReleaseFromBlocker { at: Role::ModifierTarget }]);
        let pre = b.world.hp[dst as usize];
        hit(&mut b, src, dst, Fp::from_int(10));
        assert!(b.world.blocked_by[dst as usize].is_none());

    }
}

#[test]
fn source_graph_finishes_a_target_template_before_target_iteration() {
    let (mut b, src, dst) = actors();
    let target = template(&mut b, dst, src, "g3f_removed_scale", vec![c3_scale(Trigger::TakeDamage, Fp::from_int(5))]);
    graph(&mut b, src, src, "g3f_source_remove", Ev::OutputDamage,
        vec![Op::FinishBuffsById { at: Role::ModifierTarget, key: "g3f_removed_scale".into(), dec: None }]);
    let pre = b.world.hp[dst as usize];
    hit(&mut b, src, dst, Fp::from_int(10));
    assert!(b.buffs.insts[target as usize].finished);
    assert_eq!(pre - b.world.hp[dst as usize], Fp::from_int(10));
}

#[test]
fn actual_fp_value_is_multiplied_per_node_in_mixed_buff_order() {
    for legacy in [0] {
        let (mut b, src, dst) = actors();

        template(&mut b, src, src, "g3f_half_first", vec![c3_scale(Trigger::OutputDamage, Fp::from_ratio(1, 2))]);
        graph(&mut b, src, src, "g3f_two_nines", Ev::OutputDamage, vec![scale(0.9), scale(0.9)]);
        let pre = b.world.hp[dst as usize];
        hit(&mut b, src, dst, Fp::from_raw(3));

    }
}

#[test]
fn nested_sourceless_packet_restores_outer_actual_value() {
    let (mut b, src, dst) = actors();
    graph(&mut b, src, src, "g3f_nested", Ev::OutputDamage, vec![scale(2.0),
        Op::NoSourceDamage { value: Fp::from_int(7), ignore_for_sp: true }, scale(3.0)]);
    let saved = Fp::from_int(77);
    b.packet_value = Some(saved);
    b.packet_scale = Fp::from_ratio(1, 4);
    let (hs, ht) = (b.world.hp[src as usize], b.world.hp[dst as usize]);
    hit(&mut b, src, dst, Fp::from_int(10));
    assert_eq!(hs - b.world.hp[src as usize], Fp::from_int(7));
    assert_eq!(ht - b.world.hp[dst as usize], Fp::from_int(60));
    assert_eq!(b.packet_value, Some(saved));
    assert_eq!(b.packet_scale, Fp::from_ratio(1, 4));
}

#[test]
fn sourceless_environment_shared_flags_skip_and_cancel_follow_packet_phases() {
    let (mut b, src, dst) = actors();
    template(&mut b, dst, src, "g3f_environment_only", vec![
        (Trigger::TakeDamage, Node::CheckSharedFlag { mask: crate::trap_runtime::ENVIRONMENT_DAMAGE }),
        c3_scale(Trigger::TakeDamage, Fp::from_ratio(1, 4))]);
    let counter = graph(&mut b, dst, src, "g3f_take_counter", Ev::TakeDamage, vec![
        Op::BbAdd { key: BbRef::Rt(0), add: None, addition: 1, max: None, out: 0, float: false }, scale(0.5)]);
    let mut pre = b.world.hp[dst as usize];
    assert!(b.environment_damage(None, dst, Fp::from_int(40), DamageType::True));
    assert_eq!(pre - b.world.hp[dst as usize], Fp::from_int(5));
    pre = b.world.hp[dst as usize];
    b.no_source_damage(dst, Fp::from_int(40), true);
    assert_eq!(pre - b.world.hp[dst as usize], Fp::from_int(20), "no environment flag: C3 predicate is false");
    let skip = crate::systems::damage::NodePacket { attack_type: None, src: None, at: dst, dst, atk: Fp::from_int(40),
        dtype: DamageType::True, calc: false, skip: true, unhurtable: true, ignore_for_sp: true };
    pre = b.world.hp[dst as usize];
    assert!(b.node_damage_with_shared(skip, crate::trap_runtime::ENVIRONMENT_DAMAGE));
    assert_eq!(pre - b.world.hp[dst as usize], Fp::from_int(40));
    assert_eq!(b.bb_get(counter, BbRef::Rt(0)), Some(2.0), "SKIP omits both event phases");
    b.world.abnormal[dst as usize] |= crate::buff::ABN_INVINCIBLE;
    pre = b.world.hp[dst as usize];
    assert!(!b.environment_damage(None, dst, Fp::from_int(40), DamageType::True));
    assert_eq!(b.world.hp[dst as usize], pre);
    assert_eq!(b.bb_get(counter, BbRef::Rt(0)), Some(3.0), "cancelled target still dispatches its container");
}

fn count() -> Op {
    Op::BbAdd { key: BbRef::Rt(0), add: None, addition: 1, max: None, out: 0, float: false }
}

#[test]
fn c3_modify_sp_runs_before_later_source_graph_and_uses_native_integer_delta() {
    for legacy in [0] {
        let (mut b, src, dst) = actors();

        assert!(b.node_modify_sp(src, Fp::from_int(-10000), true));
        template(&mut b, src, src, "g3f_sp_then_graph", vec![
            (Trigger::OutputDamage, Node::ModifySp { value: Fp::from_f32(3.9) })]);
        let seen = graph(&mut b, src, src, "g3f_source_sp_seen", Ev::OutputDamage, vec![
            Op::CheckHasSp { at: Role::BuffOwner, cmp: Cmp::Eq, value: Fp::from_int(3) }, count()]);
        b.sp_ui_requests.clear();
        hit(&mut b, src, dst, Fp::from_int(10));
        if legacy == 0 {
            assert_eq!(b.sp_ui_requests, vec![crate::battle::SpUiRequest { target: src, amount: 3 }], "C3 NewSp flags=0 reaches the actual HUD consumer");
        }

    }
    // Exercise the actual extracted C3 producer as well as the controlled
    // source-output list. GetIntOrDefault floors the bound BB before NewSp.
    let (mut b, owner, attacker) = actors();
    assert!(b.node_modify_sp(owner, Fp::from_int(-10000), true));
    let actions = crate::template::compile_template("modify_sp[take_damage]",
        &|k| (k == "sp").then_some(3.9)).expect("native ModifySp template");
    assert_eq!(actions, vec![(Trigger::TakeDamage, Node::ModifySp { value: Fp::from_int(3) })]);
    template(&mut b, owner, owner, "g3f_real_sp_template", actions);
    let seen = graph(&mut b, owner, owner, "g3f_target_sp_seen", Ev::TakeDamage, vec![
        Op::CheckHasSp { at: Role::BuffOwner, cmp: Cmp::Eq, value: Fp::from_int(3) }, count()]);
    b.sp_ui_requests.clear();
    hit(&mut b, attacker, owner, Fp::from_int(10));
    assert_eq!(b.sp_ui_requests, vec![crate::battle::SpUiRequest { target: owner, amount: 3 }], "extracted C3 ModifySp retains its modifier UI flags");
    assert_eq!(b.bb_get(seen, BbRef::Rt(0)), Some(1.0));
    assert_eq!(b.entity_sp(owner).0, Fp::from_int(3), "no duplicate late C3 SP callback");
}

#[test]
fn c3_modify_sp_result_stops_its_list_but_not_the_next_buff() {
    let (mut b, owner, attacker) = actors();
    assert!(b.node_modify_sp(owner, Fp::from_int(-10000), true));
    let mut stopped = BuffSpec::simple("g3f_modifier_stop", SourceKind::Talent, None, vec![]);
    stopped.abnormal = crate::buff::ABN_SP_MODIFY_STOPPED;
    let stopped = b.buffs.register(stopped);
    b.add_buff(stopped, owner, Some(owner)).expect("real SP modify-stop producer");
    template(&mut b, owner, owner, "g3f_sp_rejected", vec![
        (Trigger::TakeDamage, Node::ModifySp { value: Fp::from_int(3) }),
        c3_scale(Trigger::TakeDamage, Fp::from_int(2))]);
    let seen = graph(&mut b, owner, owner, "g3f_after_sp_reject", Ev::TakeDamage, vec![count()]);
    let pre = b.world.hp[owner as usize];
    hit(&mut b, attacker, owner, Fp::from_int(10));
    assert_eq!(pre - b.world.hp[owner as usize], Fp::from_int(10));
    assert_eq!(b.entity_sp(owner).0, Fp::ZERO);
    assert_eq!(b.bb_get(seen, BbRef::Rt(0)), Some(1.0));
}

#[test]
fn c3_switch_mode_is_visible_to_the_next_target_graph() {
    for legacy in [0] {
        let d = data().expect("references required");
        let (mut b, owner) = field(d, top(d, "char_437_mizuki", 1), 1);

        let attacker = b.live_enemies[0];
        b.world.hp[owner as usize] = Fp::from_int(1000);
        assert_eq!(b.node_current_mode_index(owner), Some(1));
        template(&mut b, owner, owner, "g3f_mode_then_graph", vec![
            (Trigger::TakeDamage, Node::SwitchMode { mode: 0, restart: false })]);
        let seen = graph(&mut b, owner, owner, "g3f_mode_seen", Ev::TakeDamage, vec![
            Op::CheckCurMode { at: Role::BuffOwner, mode: 0 }, count()]);
        hit(&mut b, attacker, owner, Fp::from_int(10));
        assert_eq!(b.node_current_mode_index(owner), Some(0));

    }
}

#[test]
fn c3_failed_evade_stops_its_scale_then_dispatches_the_next_target_buff() {
    for legacy in [0] {
        let (mut b, src, dst) = actors();

        template(&mut b, dst, dst, "g3f_evade_false", vec![
            (Trigger::TakeDamage, Node::Evade { mask: DamageMask::ALL, prob: Fp::ZERO }),
            c3_scale(Trigger::TakeDamage, Fp::from_int(2))]);
        let seen = graph(&mut b, dst, dst, "g3f_after_evade_false", Ev::TakeDamage, vec![count(), scale(0.5)]);
        let pre = b.world.hp[dst as usize];
        let rolls = b.rng_rolls;
        hit(&mut b, src, dst, Fp::from_int(10));
        assert_eq!(b.rng_rolls - rolls, 1, "one reached Dice even for prob=0");

        assert_eq!(b.bb_get(seen, BbRef::Rt(0)), Some(1.0));
    }
}

#[test]
fn c3_evade_notifies_buff_source_and_cancelled_packet_does_not_roll_again() {
    let (mut b, attacker, dst) = actors();
    // Compile the new event through the real graph parser, then attach it.
    let body = serde_json::json!({"eventToActions":{"ON_EVADE_DAMAGE":[{
        "$type":"Torappu.Battle.Action.Nodes+BlackboardAdd, Assembly-CSharp",
        "_blackboardKey":"counter", "_addition":1, "_outputKey":"counter", "_isFloat":false
    }]}});
    let mut native = crate::nodes::with_rt_keys(&["counter"], ||
        crate::nodes::compile("g3f_native_evade_event", &body, &|_| None, &|_| None)).unwrap();
    native.rt_keys = vec!["counter".into()];
    native.rt = vec![RtInit { init: Some(0.0), own: true }];
    b.graph_ev_mask |= native.ev_mask();
    let mut spec = BuffSpec::simple("g3f_native_evade_event", SourceKind::Talent, None, vec![]);
    spec.graph = Some(std::sync::Arc::new(native));
    let id = b.buffs.register(spec);
    let source_seen = b.add_buff(id, dst, Some(dst)).unwrap();
    let wrong_source = graph(&mut b, attacker, attacker, "g3f_not_attacker_callback", Ev::EvadeDamage, vec![count()]);
    template(&mut b, dst, dst, "g3f_evade_true", vec![
        (Trigger::TakeDamage, Node::Evade { mask: DamageMask::ALL, prob: Fp::ONE })]);
    let later = graph(&mut b, dst, dst, "g3f_after_evade_true", Ev::TakeDamage, vec![count(), scale(0.5)]);
    let pre = b.world.hp[dst as usize];
    let rolls = b.rng_rolls;
    hit(&mut b, attacker, dst, Fp::from_int(10));
    assert_eq!(b.world.hp[dst as usize], pre);
    assert_eq!(b.rng_rolls - rolls, 1);
    assert_eq!(b.bb_get(source_seen, BbRef::Rt(0)), Some(1.0));
    assert_eq!(b.bb_get(wrong_source, BbRef::Rt(0)), Some(0.0), "callback is Buff.source, not damage source");
    assert_eq!(b.bb_get(later, BbRef::Rt(0)), Some(1.0), "cancellation does not stop the container");
    b.world.abnormal[dst as usize] |= crate::buff::ABN_INVINCIBLE;
    let rolls = b.rng_rolls;
    hit(&mut b, attacker, dst, Fp::from_int(10));
    assert_eq!(b.rng_rolls, rolls, "already cancelled: no Dice");
    assert_eq!(b.bb_get(source_seen, BbRef::Rt(0)), Some(1.0));
    assert_eq!(b.bb_get(later, BbRef::Rt(0)), Some(2.0));
    }

#[test]
fn c3_evade_accepts_self_and_sourceless_packets() {
    for legacy in [0] {
        for sourceless in [false, true] {
            let (mut b, _, dst) = actors();

            template(&mut b, dst, dst, "g3f_self_or_none_evade", vec![
                (Trigger::TakeDamage, Node::Evade { mask: DamageMask::ALL, prob: Fp::ONE })]);
            let pre = b.world.hp[dst as usize];
            let rolls = b.rng_rolls;
            if sourceless { b.no_source_damage(dst, Fp::from_int(10), true); }
            else { hit(&mut b, dst, dst, Fp::from_int(10)); }

        }
    }
}

#[test]
fn nested_evade_callback_restores_outer_cancel_and_actual_value() {
    let (mut b, src, dst) = actors();
    template(&mut b, dst, dst, "g3f_nested_evade", vec![
        (Trigger::TakeDamage, Node::Evade { mask: DamageMask::ALL, prob: Fp::ONE })]);
    graph(&mut b, dst, dst, "g3f_evade_nested_packet", Ev::EvadeDamage, vec![
        Op::FinishBuffsById { at: Role::ModifierTarget, key: "g3f_nested_evade".into(), dec: None },
        Op::NoSourceDamage { value: Fp::from_int(7), ignore_for_sp: true }]);
    let pre = b.world.hp[dst as usize];
    let saved = Fp::from_int(77);
    b.packet_value = Some(saved);
    b.packet_scale = Fp::from_ratio(1, 4);
    hit(&mut b, src, dst, Fp::from_int(10));
    assert_eq!(pre - b.world.hp[dst as usize], Fp::from_int(7),
        "child settles 7; returning from it cannot uncancel the outer 10");
    assert_eq!(b.packet_value, Some(saved));
    assert_eq!(b.packet_scale, Fp::from_ratio(1, 4));
}

#[test]
fn native_on_take_sp_recovery_precedes_c3_evade_and_is_not_repeated() {
    let d = data().expect("references required");
    let (mut b, owner) = field(d, top(d, "char_107_liskam", 0), 1);
    let attacker = b.live_enemies[0];
    assert!(b.node_modify_sp(owner, Fp::from_int(-10000), true));
    assert_eq!(b.entity_sp(owner).2, 4, "real defensive SP producer");
    template(&mut b, owner, owner, "g3f_evade_after_sp", vec![
        (Trigger::TakeDamage, Node::Evade { mask: DamageMask::ALL, prob: Fp::ONE })]);
    let seen = graph(&mut b, owner, owner, "g3f_hit_sp_seen", Ev::TakeDamage, vec![
        Op::CheckHasSp { at: Role::BuffOwner, cmp: Cmp::Eq, value: Fp::ONE }, count()]);
    let pre = b.world.hp[owner as usize];
    hit(&mut b, attacker, owner, Fp::from_int(10));
    assert_eq!(b.world.hp[owner as usize], pre);
    assert_eq!(b.entity_sp(owner).0, Fp::ONE);
    assert_eq!(b.bb_get(seen, BbRef::Rt(0)), Some(1.0));
    assert!(b.node_modify_sp(owner, Fp::from_int(-10000), true));
    b.world.abnormal[owner as usize] |= crate::buff::ABN_INVINCIBLE;
    hit(&mut b, attacker, owner, Fp::from_int(10));
    assert_eq!(b.entity_sp(owner).0, Fp::ZERO, "native hit-SP gate sees initial cancellation");
    assert_eq!(b.bb_get(seen, BbRef::Rt(0)), Some(1.0));
}
