//! T06a: Nodes.FilterTargetWithPlayerSide through a live
//! Buff/Graph run: the shipped `log_killed[filter_map_layer]` template
//! compiles, its three player-side gates read the unit's PlayerSide, and the
use crate::battle::{ Battle};
use crate::buff::{BuffSpec, SourceKind};
use crate::event::NullSink;
use crate::nodes::{Ev, Graph, Op, Role};
use crate::systems::nodes::Ctx;
use serde_json::{json, Value};
use std::sync::Arc;

/// The actual serialized body of log_killed[filter_map_layer] (the only
/// template in data/unit_prefabs.json that carries this kind).
fn shipped_body() -> Value {
    let info = crate::prefab::template_info("log_killed[filter_map_layer]")
        .expect("log_killed[filter_map_layer] template");
    info.body.clone().expect("T06a embeds the body once the kind is executable")
}

fn class_of(v: &Value) -> String {
    v["$type"].as_str().unwrap_or("").rsplit('+').next().unwrap_or("").split(',').next().unwrap_or("").to_string()
}

fn shipped_node() -> Value {
    let body = shipped_body();
    body["eventToActions"]["ON_OWNER_KILLED"].as_array().unwrap().iter()
        .find(|n| class_of(n) == "FilterTargetWithPlayerSide").cloned()
        .expect("serialized FilterTargetWithPlayerSide node")
}

fn graph(body: &Value) -> Result<Graph, String> {
    crate::nodes::compile("filter_player_side_probe", body,
        &|k| match k { "yes" => Some(3.0), _ => None }, &|_| None)
}

/// One filter node followed by the shipped LogExtraBattleInfo node with a
/// distinct key, so a passing filter is visible in `extra_battle_info`.
fn probe_body(filter: Value, target: &str) -> Value {
    let log = json!({"$type":"Torappu.Battle.Action.Nodes+LogExtraBattleInfo, Assembly-CSharp",
        "_logType":"SIMPLE","_key":"probe","_loadKeyFromBlackBoard":false,"_countInHostIfToken":false,
        "_additionValue":1,"_additionValueKey":"","_attributeType":"NONE","_target":target});
    json!({"eventToActions":{"ON_OWNER_KILLED":[filter, log]}})
}

fn battle() -> (Battle<NullSink>, u32) {
    crate::c21_tests::battle_with_enemy().expect("gamedata + ordinary Battle required")
}

fn install(b: &mut Battle<NullSink>, owner: u32, body: &Value) -> u32 {
    let mut spec = BuffSpec::simple(format!("filter_player_side_probe:{}", b.buffs.specs.len()),
        SourceKind::EnemyTalent, None, vec![]);
    spec.graph = Some(Arc::new(graph(body).expect("node compiles")));
    let sid = b.buffs.register(spec);
    b.add_buff(sid, owner, Some(owner)).unwrap()
}

fn logged(b: &Battle<NullSink>, owner: u32, key: &str) -> Option<i64> {
    let id = b.world.unit_meta[owner as usize].id.clone();
    b.extra_battle_info.get(&(id, key.to_string())).copied()
}

#[test]
fn the_shipped_log_killed_template_logs_the_owner_kill() {
    assert!(crate::nodes::covers(&["FilterTargetWithPlayerSide".into(), "LogExtraBattleInfo".into()]));
    let (mut b, owner) = battle();
    b.world.unit_meta[owner as usize].player_side = 0;
    let bid = install(&mut b, owner, &shipped_body());
    b.run_buff_graph(bid, Ev::OwnerKilled);
    assert_eq!(logged(&b, owner, "killed"), Some(1), "the filter passed and the log node ran");
}

#[test]
fn a_missing_target_is_false_and_ends_the_list() {
    let mut filter = shipped_node();
    filter["_target"] = json!("TARGET");
    let body = probe_body(filter, "TARGET");
    let g = graph(&body).expect("TARGET is a buff-context role");
    let (mut b, owner) = battle();
    for target in [None, Some(u32::MAX)] {
        b.extra_battle_info.clear();
        assert!(!b.run_list(&Ctx { target, ..Default::default() }, g.ops(Ev::OwnerKilled).unwrap()));
        assert_eq!(logged(&b, owner, "probe"), None, "a false filter ends the list");
    }
    // The shipped node's three gates, as serialized.
    let ops = g.ops(Ev::OwnerKilled).unwrap();
    assert!(matches!(&ops[0], Op::FilterPlayerSide {
        at: Role::Target, src: None, map_layer: true, target_side: false, source_side: false }));
}

#[test]
fn a_co_op_player_side_refuses_instead_of_passing_the_gate() {
    // `filterMapLayer` first: a co-op map layer has no Host in M1.
    let (mut b, owner) = battle();
    b.world.unit_meta[owner as usize].player_side = 1;
    let bid = install(&mut b, owner, &probe_body(shipped_node(), "BUFF_OWNER"));
    b.run_buff_graph(bid, Ev::OwnerKilled);
    assert_eq!(logged(&b, owner, "probe"), None);
    assert!(b.refused.iter().any(|(_, why)| why.contains("FilterTargetWithPlayerSide") && why.contains("map layer")),
        "a nonzero PlayerSide needs the co-op map-layer host: {:?}", b.refused);
    // `filterTargetPlayerSide` alone reads the local player side.
    let (mut b, owner) = battle();
    b.world.unit_meta[owner as usize].player_side = 1;
    let mut filter = shipped_node();
    filter["filterMapLayer"] = json!(false);
    filter["filterTargetPlayerSide"] = json!(true);
    let bid = install(&mut b, owner, &probe_body(filter, "BUFF_OWNER"));
    b.run_buff_graph(bid, Ev::OwnerKilled);
    assert_eq!(logged(&b, owner, "probe"), None);
    assert!(b.refused.iter().any(|(_, why)| why.contains("FilterTargetWithPlayerSide") && why.contains("isMine")),
        "a nonzero PlayerSide needs the co-op isMine host: {:?}", b.refused);
}

#[test]
fn unreadable_fields_and_roles_refuse_at_compile() {
    let valid = shipped_node();
    let mut bad = valid.clone();
    bad.as_object_mut().unwrap().remove("_target");
    assert!(graph(&probe_body(bad, "BUFF_OWNER")).unwrap_err().contains("FilterTargetWithPlayerSide _target"));
    let mut bad = valid.clone();
    bad["_target"] = json!("MAIN_TARGET");
    assert!(graph(&probe_body(bad, "BUFF_OWNER")).unwrap_err().contains("FilterTargetWithPlayerSide _target"));
    let mut bad = valid.clone();
    bad["filterSourcePlayerSide"] = json!(true);
    bad["_source"] = json!("MAIN_TARGET");
    assert!(graph(&probe_body(bad, "BUFF_OWNER")).unwrap_err().contains("FilterTargetWithPlayerSide _source"));
    // The source role is only read when filterSourcePlayerSide asks for it.
    let mut ok = valid;
    ok["_source"] = json!("MAIN_TARGET");
    assert!(graph(&probe_body(ok, "BUFF_OWNER")).is_ok());
}

#[test]
fn the_source_gate_compares_the_two_player_sides() {
    let (mut b, owner) = battle();
    let mut filter = shipped_node();
    filter["filterSourcePlayerSide"] = json!(true);
    let bid = install(&mut b, owner, &probe_body(filter, "BUFF_OWNER"));
    b.run_buff_graph(bid, Ev::OwnerKilled);
    assert_eq!(logged(&b, owner, "probe"), Some(1), "both sides are PlayerSide 0");
    // A source that is absent keeps the result ( L83-89).
    let (mut b, owner) = battle();
    let op = Op::FilterPlayerSide { at: Role::Target, src: Some(Role::Source),
        map_layer: false, target_side: false, source_side: true };
    assert!(b.run_list(&Ctx { target: Some(owner), source: None, ..Default::default() }, &[op]));
    // A source with a different PlayerSide fails the gate.
    let (mut b, owner) = battle();
    let other = Some(u32::MAX);
    let op = Op::FilterPlayerSide { at: Role::Target, src: Some(Role::Source),
        map_layer: false, target_side: false, source_side: true };
    assert!(b.run_list(&Ctx { target: Some(owner), source: other, ..Default::default() }, &[op]) == false,
        "an unregistered source has no PlayerSide to match");
}
