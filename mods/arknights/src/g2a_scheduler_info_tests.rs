use crate::battle::{ Battle, BattleOpts, EventLevel};
use crate::data::{Fragment, Wave};
use crate::event::JsonlSink;
use crate::fp::Fp;
use crate::rng::LegacyRandom;
use crate::systems::scheduler::{Entry, Scheduler};
use serde_json::Value;

fn fixture(_unused_config: u32, hidden: bool, spawn: bool) -> Battle<JsonlSink<Vec<u8>>> {
    let data = crate::c10e_tests::data().expect("real source stage data");
    let mut snapshot = crate::c13_tests::basic();
    snapshot.deploy_script.clear();
    snapshot.skill_script.clear();
    let mut b = Battle::new_with(data, &snapshot, JsonlSink::new(Vec::new()), false,
        BattleOpts {  events: EventLevel::Render, ..Default::default() }).unwrap();
    let mut action = b.level.waves.iter().flat_map(|w| &w.fragments)
        .flat_map(|f| &f.actions).find(|a| a.ty == 0 && a.enemy.is_some())
        .expect("fixture has a compiled native SPAWN route").clone();
    action.ty = if spawn { 0 } else { 5 };
    action.key = b.level.enemies[0].key.clone();
    action.enemy = if spawn { Some(0) } else { None };
    action.count = if spawn { 1 } else { 9 };
    action.pre_delay = Fp::ZERO;
    action.interval = Fp::from_int(100);
    if !spawn { action.route = usize::MAX; }
    action.hidden = hidden.then(|| "source_disabled_hidden_group".to_string());
    action.group = None;
    action.pack = None;
    action.block_fragment = true;
    action.auto_display = spawn;
    action.auto_preview = false;
    b.level.waves = vec![Wave { pre_delay: Fp::ZERO, post_delay: Fp::ZERO,
        max_wait: Fp::from_int(-1), fragments: vec![Fragment { pre_delay: Fp::ZERO, actions: vec![action] }] }];
    b.sched = Scheduler::new(&b.level, &[], &mut LegacyRandom::new(0));
    b
}
fn infos(b: &Battle<JsonlSink<Vec<u8>>>) -> Vec<Value> {
    b.sink.out.split(|c| *c == b'\n').filter(|line| !line.is_empty())
        .map(|line| serde_json::from_slice::<Value>(line).unwrap())
        .filter(|event| event["kind"] == "enemy_info").collect()
}
fn ticks(b: &mut Battle<JsonlSink<Vec<u8>>>) {
    for _ in 0..32 { if b.outcome.is_some() { break; } b.tick(); }
}

#[test]
fn scheduler_display_info_is_one_callback_without_spawning_or_counting_enemies() {
    let mut b = fixture(0, false, false);
    let before = b.world.len();
    assert_eq!(b.sched.total_enemies_count, 0);
    ticks(&mut b);
    assert_eq!(b.world.len(), before);
    let events = infos(&b);
    assert_eq!(events.len(), 1, "non-SPAWN executes once despite count=9");
    assert_eq!(events[0]["logic"]["native_event"], 22);
    assert_eq!(events[0]["logic"]["status"], "published");
    assert!(b.sched.done, "blocking action callback runs before its coroutine yield");
    assert!(!b.refused.iter().any(|x| x.0 == crate::backend::Mech::ActionOther));
}

#[test]
fn scheduler_display_info_obeys_hidden_enable_and_independent_rollback() {
    let mut hidden = fixture(0, true, false); ticks(&mut hidden);
    assert!(infos(&hidden).is_empty());
    let mut legacy = fixture(0, false, false); ticks(&mut legacy);

}

#[test]
fn scheduler_spawn_auto_display_uses_the_same_presentation_executor() {
    let mut b = fixture(0, false, true); ticks(&mut b);
    assert_eq!(infos(&b).len(), 1);
    assert_eq!(b.sched.total_enemies_count, 1);
    assert_eq!(b.spawned, 1);
}

#[test]
fn scheduler_real_sami_action5_publishes_info_and_never_uses_its_route() {
    let data = crate::c10e_tests::data().expect("real source stage data");
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-4", "rogue_3");
    let mut b = Battle::new_with(data, &snap, JsonlSink::new(Vec::new()), false,
        BattleOpts { events: EventLevel::Render, ..Default::default() }).unwrap();
    assert_eq!(b.level.waves[0].fragments[2].actions[0].ty, 5);
    let before = b.world.len();
    b.execute_action(Entry { wave_start: Some(Fp::ZERO), time: Fp::ZERO, frag_start: Fp::ZERO,
        wave: 0, frag: 2, action: 0, k: 0 });
    assert_eq!(b.world.len(), before);
    let events = infos(&b);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["logic"]["key"], "enemy_1313_wdfmr");
}

#[test]
fn scheduler_info_does_not_publish_an_asset_without_native_scheduler_data() {
    let mut b=fixture(0,false,false);
    let key=b.level.enemies[0].key.clone();
    b.level.summon_index.retain(|(candidate,_)|candidate!=&key);
    assert!(b.level.enemies.iter().any(|enemy|enemy.key==key));
    b.display_enemy_info(&key);
    let events=infos(&b);
    assert_eq!(events.len(),1);
    assert!(events[0]["logic"]["native_event"].is_null());
    assert_eq!(events[0]["logic"]["status"],"missing_enemy_data");
}
