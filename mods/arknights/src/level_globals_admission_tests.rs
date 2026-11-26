//! Concrete NativeAddHost failure-vs-null contracts; source fixture class is
//! ordinary GlobalBuff. Controlled unknown priority is an unproduced dependency,
//! not a claim about a game observation or the native enum's complete domain.
use super::*;
use crate::event::NullSink;
use serde_json::json;
use std::rc::Rc;
fn field() -> (Battle<NullSink>, Uid) {
    let mut b = Battle::new(
        crate::c10e_tests::data().expect("real data"),
        &crate::c13_tests::basic(),
        NullSink,
        false,
    )
    .unwrap();
    while b.live_ops.is_empty() {
        assert!(b.frame < 100);
        b.tick();
    }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    let uid = b.live_ops[0];
    (b, uid)
}
fn spec(b: &mut Battle<NullSink>, rows: Vec<Value>, limit: i32) -> LevelGlobalSpec {
    let assets: Value =
        serde_json::from_str(crate::rule_data_str!("level_global_assets.json")).unwrap();
    let mut fields = assets["prefabs"]["periodic_damage"].clone();
    fields["_buffs"] = Value::Array(rows);
    let row = json!({"prefabKey":"periodic_damage","blackboard":[],"overrideCameraEffect":null,
        "passProfessionMaskFlag":false,"professionMask":0,"playerSideMask":0,"useExtraData":false,
        "extraRuntimeData":null,"source":null});
    let spec = b.global_from_initialized_prefab(&row, &fields).unwrap();
    spec.native.as_ref().unwrap().state.limit.set(limit);
    spec
}
fn raw(key: &str) -> Value {
    let assets: Value =
        serde_json::from_str(crate::rule_data_str!("level_global_assets.json")).unwrap();
    let mut row = assets["prefabs"]["periodic_damage"]["_buffs"][0].clone();
    row["templateKey"] = json!("empty");
    row["buffKey"] = json!(key);
    row["overrideOnEventPriority"] = json!(true);
    row["onEventPriority"] = json!(0);
    row
}
#[test]
fn refused_runtime_add_keeps_first_instance_but_aborts_later_buff_and_count_suffix() {
    let (mut b, owner) = field();
    let first = raw("controlled_first");
    let mut unknown = raw("controlled_unproduced_priority");
    unknown["onEventPriority"] = json!(12345);
    let third = raw("controlled_must_not_run");
    let spec = spec(&mut b, vec![first, unknown, third], 3);
    let native = spec.native.as_ref().unwrap().clone();
    let before = b.buffs.insts.len();
    let epoch = b.node_refusal_epoch;
    b.apply_level_global(&spec, owner);
    assert!(b.node_refusal_epoch > epoch);
    assert!(
        b.refused
            .iter()
            .any(|(_, why)| why.contains("invalid onEventPriority")),
        "{:?}",
        b.refused
    );
    assert_eq!(
        b.buffs.insts.len(),
        before + 1,
        "runtime refusal must not admit the third Buff"
    );
    assert_eq!(
        spec.members.borrow()[&owner],
        vec![before as u32],
        "successful source prefix remains registered"
    );
    assert_eq!(
        native.state.count(&b.world.unit_meta[owner as usize].id),
        None,
        "failed call cannot consume add_times"
    );
    assert!(Rc::ptr_eq(spec.native.as_ref().unwrap(), &native));
}
#[test]
fn ordinary_add_returning_null_without_refusal_still_consumes_one_native_call() {
    let (mut b, owner) = field();
    let spec = spec(&mut b, vec![raw("controlled_dead_owner")], 1);
    let native = spec.native.as_ref().unwrap().clone();
    let before = b.buffs.insts.len();
    let epoch = b.node_refusal_epoch;
    // Base TargetOptions have no alive test. NewBuff's ordinary dead-owner
    // branch returns null before allocation, so ObjectPtr registration is not read.
    b.world.alive[owner as usize] = false;
    b.apply_level_global(&spec, owner);
    assert_eq!(b.node_refusal_epoch, epoch);
    assert_eq!(b.buffs.insts.len(), before);
    assert!(spec.members.borrow().is_empty());
    assert_eq!(
        native.state.count(&b.world.unit_meta[owner as usize].id),
        Some(1)
    );
}
#[test]
fn known_empty_immediate_bind_is_not_reclassified_as_a_dependency_failure() {
    let (mut b, owner) = field();
    let mut empty = raw("controlled_no_lasting_instance");
    empty["lifeTimeType"] = json!(0);
    empty["lifeTime"] = json!(0.);
    let spec = spec(&mut b, vec![empty], 1);
    let before = b.buffs.insts.len();
    let epoch = b.node_refusal_epoch;
    b.apply_level_global(&spec, owner);
    assert_eq!(b.node_refusal_epoch, epoch);
    assert_eq!(b.buffs.insts.len(), before);
    assert_eq!(
        spec.native
            .as_ref()
            .unwrap()
            .state
            .count(&b.world.unit_meta[owner as usize].id),
        Some(1)
    );
}
#[test]
fn native_creator_strings_reach_the_registered_buff_without_losing_case_or_duplicates() {
    let (mut b, owner) = field();
    let spec = spec(&mut b, vec![raw("controlled_creator_strings")], 1);
    *spec.native.as_ref().unwrap().state.blackboard.borrow_mut() = Some(vec![
        json!({"key":"ENEMY_KEY","value":0.,"valueStr":""}),
        json!({"key":"ENEMY_KEY","value":0.,"valueStr":"first"}),
        json!({"key":"enemy_key","value":0.,"valueStr":"second"}),
    ]);
    let epoch = b.node_refusal_epoch;
    crate::nodes::with_rt_keys(&["enemy_key"], || b.apply_level_global(&spec, owner));
    assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    let id = spec.members.borrow()[&owner][0];
    let graph = b.buffs.specs[b.buffs.insts[id as usize].spec as usize]
        .graph.as_ref().unwrap();
    assert_eq!(graph.bound_strings.iter().find(|(key,_)| key == "enemy_key")
        .map(|(_,value)|value.as_str()), Some("first"));
}
#[test]
fn native_creator_string_failure_prevents_registration_and_call_count() {
    let (mut b, owner) = field();
    let spec = spec(&mut b, vec![raw("controlled_creator_failure")], 1);
    // A controlled malformed string operand leaves the numeric query valid;
    // failure must come from binding the actual runtime string slot.
    *spec.native.as_ref().unwrap().state.blackboard.borrow_mut() = Some(vec![
        json!({"key":"enemy_key","value":0.,"valueStr":123}),
    ]);
    let before = b.buffs.insts.len();
    let epoch = b.node_refusal_epoch;
    crate::nodes::with_rt_keys(&["enemy_key"], || b.apply_level_global(&spec, owner));
    assert!(b.node_refusal_epoch > epoch);
    assert_eq!(b.buffs.insts.len(), before);
    assert!(spec.members.borrow().is_empty());
    assert_eq!(spec.native.as_ref().unwrap().state.count(
        &b.world.unit_meta[owner as usize].id), None);
    assert!(b.refused.iter().any(|(_,why)|why.contains("not a native string/null")));
}
fn three_registered(b: &mut Battle<NullSink>, owner: Uid) -> [Uid; 3] {
    let class = b.world.class[owner as usize];
    let attrs = b.world.attrs[owner as usize];
    let pos = b.world.pos[owner as usize];
    let second = b.world.spawn(crate::event::Side::Ally, class, pos, attrs);
    let third = b.world.spawn(crate::event::Side::Ally, class, pos, attrs);
    // Isolate the native array enumeration contract from the stage scheduler.
    b.world.registered_units = vec![owner, second, third];
    [owner, second, third]
}
#[test]
fn runtime_global_allunits_enumerator_observes_callback_appends_in_native_index_order() {
    let (mut b, owner) = field();
    let [first, second, third] = three_registered(&mut b, owner);
    let class = b.world.class[owner as usize];
    let attrs = b.world.attrs[owner as usize];
    let pos = b.world.pos[owner as usize];
    let mut visited = Vec::new();
    let mut appended = None;
    b.for_each_registered_global_target(|battle, uid| {
        visited.push(uid);
        if uid == first {
            appended = Some(
                battle
                    .world
                    .spawn(crate::event::Side::Ally, class, pos, attrs),
            );
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(visited, vec![first, second, third, appended.unwrap()]);
}
#[test]
fn runtime_global_allunits_enumerator_keeps_native_swap_remove_skip_semantics() {
    let (mut b, owner) = field();
    let [first, second, third] = three_registered(&mut b, owner);
    let mut visited = Vec::new();
    b.for_each_registered_global_target(|battle, uid| {
        visited.push(uid);
        if uid == first {
            battle.world.unregister_unit(first);
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(b.world.registered_units, vec![third, second]);
    assert_eq!(
        visited,
        vec![first, second],
        "native increments index after callback; it does not revisit the swapped slot"
    );
}
#[test]
fn runtime_global_allunits_failure_stops_before_later_targets_without_undoing_prefix() {
    let (mut b, owner) = field();
    let [first, second, _] = three_registered(&mut b, owner);
    let mut visited = Vec::new();
    let error = b
        .for_each_registered_global_target(|_, uid| {
            visited.push(uid);
            if uid == second {
                Err("controlled native dependency failure".into())
            } else {
                Ok(())
            }
        })
        .unwrap_err();
    assert_eq!(visited, vec![first, second]);
    assert!(error.contains("dependency failure"));
}
