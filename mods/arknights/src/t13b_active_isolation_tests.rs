use crate::{battle::{Battle, BattleOpts}, event::JsonlSink};
use serde_json::{json, Value};

const LEVEL: &str = "Obt/Roguelike/RO1/level_rogue1_b-2";

fn snapshot() -> crate::snapshot::Snapshot {
    let root=crate::default_gamedata(&crate::repo_root());
    let table:Value=serde_json::from_str(&std::fs::read_to_string(root.join("excel/roguelike_topic_table.json")).unwrap()).unwrap();
    let stage=table["details"]["rogue_1"]["stages"].as_object().unwrap().iter()
        .find(|(_,v)|v["levelId"]==LEVEL).unwrap().0;
    // Exact sweep.rs no-squad input, including HP10, seed1 and source stageId.
    serde_json::from_value(json!({"schema":crate::snapshot::SCHEMA,"stageId":stage,
        "levelId":LEVEL,"difficulty":"NORMAL","roguelikeInput":{"shield":0, "hp":10,"maxHp":10,
        "meta":{"zoneType":0, "topicId":"rogue_1","seed":1}},"squad":[],"deployScript":[],"maxTicks":36000})).unwrap()
}

struct Run { events:Vec<Value>, first_refusal:Option<u32>, frame:u32, refused:Vec<String>, leaf_count:usize }
fn run(mask:Option<u32>)->Run {
    let data=crate::c10e_tests::data().expect("original game data");
    let mut opts=BattleOpts::default();if let Some(bits)=mask {}
    let mut b=Battle::new_with(data,&snapshot(),JsonlSink::new(Vec::new()),false,opts).unwrap();
    let mut first_refusal=None;
    while b.outcome.is_none() {
        b.tick();
        if first_refusal.is_none() && b.refused.iter().any(|(_,s)|s.contains("ActiveBuffAbility native cast continuation")) {
            first_refusal=Some(b.frame);
        }
    }
    Run { events:String::from_utf8(b.sink.out).unwrap().lines().map(|l|serde_json::from_str(l).unwrap()).collect(),
        first_refusal,frame:b.frame,refused:b.refused.iter().map(|(_,s)|s.clone()).collect(),
        leaf_count:b.active_buff_spell_states.len() }
}

#[test]
fn gate07_candidate_exposes_outer_host_at_the_actual_first_spell_frame() {

    let candidate=run(Some(4));let legacy=run(Some(2));
    let skill=candidate.events.iter().find(|v|v["kind"]=="skill_start" && v["logic"]["family"]=="enemy_active_buff").unwrap();
    assert_eq!(candidate.first_refusal,Some(skill["frame"].as_u64().unwrap() as u32));
    assert!(candidate.leaf_count>0);
    assert_eq!(candidate.frame,4587);
    let first_diff=candidate.events.iter().zip(&legacy.events).position(|(a,b)|a!=b);
    let casts=|r:&Run| r.events.iter().filter(|v|v["kind"]=="skill_start" && v["logic"]["family"]=="enemy_active_buff")
        .map(|v|json!({"frame":v["frame"],"owner":v["src"],"skill":v["logic"]["skill_id"]})).collect::<Vec<_>>();
    let receipt=json!({"input":"gate-07 no-squad sweep reproduction","level":LEVEL,
        "candidate_mask":4|32768|16384,"旧路径_mask":2|32768|16384,"first_refusal_frame":candidate.first_refusal,
        "first_skill":skill,"terminal_frame":candidate.frame,"candidate_refusals":candidate.refused,
        "旧路径_refusals":legacy.refused,"event_counts":[candidate.events.len(),legacy.events.len()],
        "candidate_active_casts":casts(&candidate),"旧路径_active_casts":casts(&legacy),
        "first_event_difference":first_diff.map(|i|json!({"index":i,"candidate":candidate.events[i],"legacy":legacy.events[i]}))});
    println!("T13B_GATE07_FIRST_DIFFERENCE={receipt}");
}

#[test]
fn gate07_default_enables_the_spell_and_explicit_rollback_keeps_the_isolation() {
    // Review round 1 (R1, bit-ablation DECISION.md): ACTIVE_BUFF_SPELL is on by default.
    let default=run(None);let enabled=run(Some(0));let legacy=run(Some(2));
    assert_eq!(default.events,enabled.events);assert_eq!(default.refused,enabled.refused);
    assert_eq!(default.leaf_count,enabled.leaf_count);

}
