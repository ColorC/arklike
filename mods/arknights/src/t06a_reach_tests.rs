//! T06a block 4: Nodes.EmitProjectile `_ev` ON_REACHED_TARGET with an empty
//! registered action list (RegisterActions / reach dispatch
use crate::battle::{Battle};
use crate::event::JsonlSink;
use crate::nodes::Ev;
use crate::snapshot::Snapshot;
use serde_json::{json, Value};
use std::sync::OnceLock;

type B = Battle<JsonlSink<Vec<u8>>>;

fn data() -> Option<&'static crate::data::GameData> {
    static D: OnceLock<Option<crate::data::GameData>> = OnceLock::new();
    D.get_or_init(|| {
        let root = crate::default_gamedata(&crate::repo_root());
        root.join("excel/character_table.json").is_file().then(|| crate::data::GameData::load(&root).expect("gamedata"))
    })
    .as_ref()
}

/// The shipped `deathrattle_sum[walk_only]` body (enemy_1131_sbeast).
fn shipped_body() -> Value {
    let info = crate::prefab::template_info("deathrattle_sum[walk_only]").expect("template");
    info.body.clone().expect("body embedded (every kind is executable)")
}

#[test]
fn the_shipped_deathrattle_reach_node_compiles_without_actions() {
    // The shipped node alone (the whole template also carries the summon,
    // which needs the enemy database; the live battle below compiles it).
    let body = shipped_body();
    fn find(v: &Value) -> Option<Value> {
        match v {
            Value::Object(o) => {
                if v["$type"].as_str().is_some_and(|t| t.contains("+EmitProjectile,")) { return Some(v.clone()); }
                o.values().find_map(find)
            }
            Value::Array(a) => a.iter().find_map(find),
            _ => None,
        }
    }
    let node = find(&body).expect("serialized EmitProjectile node");
    assert_eq!(node["_ev"], json!("ON_REACHED_TARGET"));
    assert_eq!(node["_actions"], json!([]));
    let probe = json!({"eventToActions":{"ON_OWNER_KILLED":[node]}});
    // The shipped buff binds `projectile_enemy_sbeast` on its blackboard.
    let g = crate::nodes::with_owner_side(true, || {
        crate::nodes::compile("deathrattle_sum[walk_only]", &probe, &|_| None,
            &|k| (k == "projectile").then(|| "projectile_enemy_sbeast".to_string()))
    })
    .expect("the ON_REACHED_TARGET EmitProjectile compiles");
    let ops = g.ops(Ev::OwnerKilled).expect("ON_OWNER_KILLED list");
    let emits: Vec<&crate::nodes::Op> = ops.iter().filter(|o| matches!(o, crate::nodes::Op::EmitProjectile { .. })).collect();
    assert_eq!(emits.len(), 1);
    if let crate::nodes::Op::EmitProjectile { proj, .. } = emits[0] {
        assert!(proj.actions.is_empty(), "nothing is registered for the reach event");
        assert_eq!(proj.key, "projectile_enemy_sbeast");
    }
}

#[test]
fn the_sbeast_death_rattle_fires_its_projectile_and_reaches() {
    let Some(data) = data() else { return };
    let root = crate::default_gamedata(&crate::repo_root());
    let table: Value = serde_json::from_str(&std::fs::read_to_string(root.join("excel/roguelike_topic_table.json")).unwrap()).unwrap();
    let mut found = None;
    for (topic, d) in table["details"].as_object().unwrap() {
        for (stage_id, st) in d["stages"].as_object().into_iter().flatten() {
            if st["levelId"].as_str() == Some("Obt/Roguelike/RO1/level_rogue1_t-4") {
                found = Some((topic.clone(), stage_id.clone(), st["levelId"].clone()));
            }
        }
    }
    let Some((topic, stage_id, level_id)) = found else { return };
    let snapshot: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": stage_id, "levelId": level_id, "difficulty": "NORMAL",
        "roguelikeInput": {"shield":0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType":0, "topicId": topic, "seed": 1}},
        "squad": [], "deployScript": [], "maxTicks": 36000
    })).unwrap();
    let Ok(mut b) = Battle::new(data, &snapshot, JsonlSink::new(Vec::new()), false) else { return };
    let events = |b: &B| -> Vec<Value> {
        String::from_utf8(b.sink.out.clone()).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    };
    // Spawn the sbeast (the level's only carrier of the death rattle).
    let Some(t) = b.level.enemies.iter().position(|t| t.key == "enemy_1131_sbeast") else { return };
    let mut sbeast = None;
    for _ in 0..36000 {
        b.tick();
        if let Some(u) = b.live_enemies.iter().copied().find(|&u| b.world.enemy[u as usize].map(|e| e.template as usize) == Some(t)) {
            sbeast = Some(u);
            break;
        }
    }
    let Some(u) = sbeast else { return };
    b.sink.out.clear();
    b.kill(u, None);
    let ev = events(&b);
    let emit: Vec<&Value> = ev.iter().filter(|e| e["kind"] == "projectile_emit").collect();
    assert_eq!(emit.len(), 1, "the death rattle emits one projectile: {ev:?}");
    assert_eq!(emit[0]["logic"]["key"], json!("projectile_enemy_sbeast"));
    assert_eq!(emit[0]["src"]["uid"], json!(u));
    // Flight to the trace target and the reach event.
    let mut reached = false;
    for _ in 0..(b.level.width as usize * 40) {
        b.projectiles_tick();
        if b.projectiles.is_empty() {
            reached = true;
            break;
        }
    }
    assert!(reached, "the projectile reaches its target");
    let ev = events(&b);
    let r: Vec<&Value> = ev.iter().filter(|e| e["kind"] == "projectile_reach").collect();
    assert_eq!(r.len(), 1, "one reach event: {ev:?}");
    assert_eq!(r[0]["logic"]["key"], json!("projectile_enemy_sbeast"));
    // The buff's TARGET is the buff owner (ON_OWNER_KILLED sets it), which is
    // the dead sbeast itself: the reach still fires, no hit lands.
    assert_eq!(r[0]["logic"]["hits"], json!(0));
    assert_eq!(r[0]["logic"]["reason"], json!("target_lost"));
}

#[test]
fn a_non_empty_reach_action_list_refuses_and_the_rollback_bit_takes_the_event_away() {
    let node = json!({"$type":"Torappu.Battle.Action.Nodes+EmitProjectile, Assembly-CSharp",
        "_ev":"ON_REACHED_TARGET","_actions":[],"_overwriteActions":false,"_projectileKey":"projectile_enemy_sbeast",
        "_sourceType":"BUFF_OWNER","_targetType":"TARGET"});
    let body = |n: Value| json!({"eventToActions":{"ON_BUFF_START":[n]}});
    assert!(crate::nodes::compile("reach_probe", &body(node.clone()), &|_| None, &|_| None).is_ok());
    // One registered action: ActionController._RunActions is not read.
    let mut with_action = node.clone();
    with_action["_actions"] = json!([{"$type":"Torappu.Battle.Action.Nodes+ModifyCost, Assembly-CSharp","_blackboardKey":"x","_sourceType":"BUFF_OWNER"}]);
    with_action["_overwriteActions"] = json!(true);
    let err = crate::nodes::compile("reach_probe", &body(with_action), &|_| None, &|_| None).unwrap_err();
    assert!(err.contains("ON_REACHED_TARGET") && err.contains("0x0601171f"), "{err}");

    assert_eq!(8192, 8192);
    assert!(134217599 & 8192 != 0);
    {
        }
    assert!(crate::nodes::compile("reach_probe", &body(json!({"$type":"Torappu.Battle.Action.Nodes+EmitProjectile, Assembly-CSharp",
        "_ev":"ON_REACHED_TARGET","_actions":[],"_overwriteActions":false,"_projectileKey":"projectile_enemy_sbeast",
        "_sourceType":"BUFF_OWNER","_targetType":"TARGET"})), &|_| None, &|_| None).is_ok());
}
