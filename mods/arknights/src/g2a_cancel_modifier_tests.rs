//! Draft only: actual Battle/CBuff graph dispatcher; not executed in child task.

use crate::buff::{BuffSpec, BuffUid, Effect, SourceKind};
use crate::c10o_tests::{data, field, top, B};
use crate::data::DamageType;
use crate::fp::Fp;
use crate::nodes::{BbRef, Ev, Graph, Op, RtInit};
use crate::systems::nodes::{CancelReason, Ctx};
use crate::template::{DamageMask, Node, Trigger};
use crate::world::Uid;
use serde_json::json;

fn actors() -> (B, Uid, Uid) {
    let d = data().expect("references required");
    let (mut b, src) = field(d, top(d, "char_102_texas", 0), 1);
    let dst = b.live_enemies[0];
    b.world.hp[src as usize] = Fp::from_int(1000);
    b.world.hp[dst as usize] = Fp::from_int(10000);
    b.world.abnormal[dst as usize] = 0;
    (b, src, dst)
}
fn graph(b: &mut B, owner: Uid, source: Uid, key: &str, ev: Ev, ops: Vec<Op>) -> BuffUid {
    let graph = Graph { events: vec![(ev, ops)], rt_keys: vec!["counter".into()],
        rt: vec![RtInit { init: Some(0.0), own: true }], ..Default::default() };
    b.graph_ev_mask |= graph.ev_mask();
    let mut spec = BuffSpec::simple(key, SourceKind::Talent, None, vec![]);
    spec.graph = Some(std::sync::Arc::new(graph));
    let spec = b.buffs.register(spec);
    b.add_buff(spec, owner, Some(source)).expect("attached actual graph")
}
fn count() -> Op { Op::BbAssign { key: 0, copy: None, value: 1.0 } }
fn hit(b: &mut B, src: Uid, dst: Uid) {
    b.deal_damage(src, dst, Fp::from_int(10), DamageType::True, Fp::ZERO, Fp::ZERO);
}

#[test]
fn cancel_none_then_interrupt_keeps_first_reason_and_native_list_result() {
    let (mut b, src, dst) = actors();
    let before = graph(&mut b, dst, src, "cancel_before", Ev::BeforeApplyingModifier, vec![
        Op::CancelModifier { reason: CancelReason::None },
        Op::CancelModifier { reason: CancelReason::Interrupt }, count()]);
    let output = graph(&mut b, src, src, "cancel_output", Ev::OutputDamage, vec![count()]);
    let applied = graph(&mut b, dst, src, "cancel_applied", Ev::AppliedModifier, vec![count()]);
    let hp = b.world.hp[dst as usize];
    hit(&mut b, src, dst);
    assert_eq!(b.world.hp[dst as usize], hp, "NONE cancels delta, not just a reason label");
    assert_eq!(b.bb_get(before, BbRef::Rt(0)), Some(1.0), "both native Executes return true");
    assert_eq!(b.bb_get(output, BbRef::Rt(0)), Some(1.0), "second Cancel cannot overwrite NONE with INTERRUPT");
    assert_eq!(b.bb_get(applied, BbRef::Rt(0)), Some(0.0));
    assert!(b.live_modifier.is_none());
}

#[test]
fn before_interrupt_stops_apply_before_source_output() {
    let (mut b, src, dst) = actors();
    let before = graph(&mut b, dst, src, "interrupt_before", Ev::BeforeApplyingModifier,
        vec![Op::CancelModifier { reason: CancelReason::Interrupt }, count()]);
    let output = graph(&mut b, src, src, "interrupt_output", Ev::OutputDamage, vec![count()]);
    let hp = b.world.hp[dst as usize];
    hit(&mut b, src, dst);
    assert_eq!(b.world.hp[dst as usize], hp);
    assert_eq!(b.bb_get(before, BbRef::Rt(0)), Some(1.0));
    assert_eq!(b.bb_get(output, BbRef::Rt(0)), Some(0.0));
    assert!(b.live_modifier.is_none());
}

#[test]
fn cancel_keeps_actual_c3_scaled_value_for_later_native_graph() {
    let (mut b, src, dst) = actors();
    let p = b.programs.len() as u32;
    b.programs.push(vec![(Trigger::OutputDamage, Node::DamageScale { mask: DamageMask::ALL, scale: Fp::from_int(2) })]);
    b.has_programs = true;
    let mut s = BuffSpec::simple("cancel_pre_scale", SourceKind::Relic, None, vec![]);
    s.effect = Effect::Template(p);
    let s = b.buffs.register(s);
    b.add_buff(s, src, Some(src)).unwrap();
    graph(&mut b, dst, src, "cancel_take", Ev::TakeDamage,
        vec![Op::CancelModifier { reason: CancelReason::Blocked }]);
    graph(&mut b, dst, src, "cancel_heal", Ev::TakeDamage,
        vec![Op::HealViaDamage { scale: Some(BbRef::Lit(Some(1.0))), value: BbRef::Lit(None), filter_cancelled: false }]);
    let (hs, hd) = (b.world.hp[src as usize], b.world.hp[dst as usize]);
    hit(&mut b, src, dst);
    assert_eq!(b.world.hp[dst as usize], hd);
    assert_eq!(b.world.hp[src as usize] - hs, Fp::from_int(20), "cancel retains value; scale=0 would fail");
}

#[test]
fn nested_real_packet_restores_outer_cancel_value_and_host_scope() {
    let (mut b, src, dst) = actors();
    graph(&mut b, src, src, "cancel_nested", Ev::OutputDamage, vec![
        Op::CancelModifier { reason: CancelReason::Blocked },
        Op::NoSourceDamage { value: Fp::from_int(7), ignore_for_sp: true }]);
    b.packet_value = Some(Fp::from_int(77));
    b.packet_scale = Fp::from_ratio(1, 4);
    let (hs, hd) = (b.world.hp[src as usize], b.world.hp[dst as usize]);
    hit(&mut b, src, dst);
    assert_eq!(hs - b.world.hp[src as usize], Fp::from_int(7));
    assert_eq!(b.world.hp[dst as usize], hd, "inner packet cannot uncancel the outer packet");
    assert_eq!(b.packet_value, Some(Fp::from_int(77)));
    assert_eq!(b.packet_scale, Fp::from_ratio(1, 4));
    assert!(b.live_modifier.is_none());
}

#[test]
fn missing_mutable_host_is_explicit_refusal_and_does_not_continue_list() {
    let (mut b, src, dst) = actors();
    let carrier = graph(&mut b, dst, src, "no_live_host", Ev::TakeDamage, vec![]);
    let cx = Ctx { buff: Some(carrier), source: Some(src), target: Some(dst),
        modifier: Some((Some(src), dst)), packet_base: Some(Fp::from_int(10)), ..Default::default() };
    b.packet_value = Some(Fp::from_int(10));
    let epoch = b.node_refusal_epoch;
    assert!(!b.run_list(&cx, &[Op::CancelModifier { reason: CancelReason::None }, count()]));
    assert!(b.node_refusal_epoch > epoch);
    assert_eq!(b.bb_get(carrier, BbRef::Rt(0)), Some(0.0));
    assert_eq!(b.packet_value, Some(Fp::from_int(10)));
}

#[test]
fn compile_requires_live_event_reason_and_enabled_native_pipeline() {
    let node = json!({"$type":"Torappu.Battle.Action.Nodes+CancelModifier, Assembly-CSharp", "_reason":"NONE"});
    let compile = |event: &str, n: serde_json::Value| {
        let body = json!({"eventToActions":{event:[n]}});
        crate::nodes::with_owner_side(true, || crate::nodes::compile("cancel_compile", &body, &|_|None, &|_|None))
    };
    assert!(compile("ON_BEFORE_APPLYING_MODIFIER", node.clone()).is_ok());
    for event in ["ON_BUFF_START", "ON_APPLIED_MODIFIER", "ON_BEFORE_TRY_SET_HP_ZERO"] {
        assert!(compile(event, node.clone()).is_err(), "{event}");
    }
    assert!(compile("ON_BEFORE_APPLYING_MODIFIER", json!({"$type":"Torappu.Battle.Action.Nodes+CancelModifier, Assembly-CSharp"})).is_err());
    assert!(compile("ON_BEFORE_APPLYING_MODIFIER", json!({"$type":"Torappu.Battle.Action.Nodes+CancelModifier, Assembly-CSharp","_reason":"UNKNOWN"})).is_err());
    {
        }
    }
