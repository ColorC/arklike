//! lifecycle tests run the ordinary Battle store and graph dispatcher.
use crate::battle::{Battle, BattleOpts};
use crate::buff::{BuffSpec, OverrideType, SourceKind};
use crate::event::NullSink;
use crate::fp::Fp;
use crate::nodes::{BbRef, Ev, Graph, Op, RtInit};
use std::sync::Arc;

fn battle() -> (Battle<NullSink>, u32) {
    crate::c21_tests::battle_with_enemy().expect("gamedata and live enemy")
}

fn increment(slot: u8) -> Op {
    Op::BbAdd { key: BbRef::Rt(slot), add: None, addition: 1, max: None, out: slot, float: false }
}

fn probe(b: &mut Battle<NullSink>, key: &str, priority: i64, life: Option<Fp>) -> u32 {
    let mut s = BuffSpec::simple(key, SourceKind::EnemyTalent, life, Vec::new());
    s.priority = priority;
    s.graph = Some(Arc::new(Graph {
        events: vec![
            (Ev::BuffStart, vec![Op::BbAssign { key: 0, copy: None, value: 7.0 }]),
            (Ev::BuffEnable, vec![increment(1), Op::BbAssign { key: 4, copy: Some(BbRef::Rt(0)), value: 0.0 }]),
            (Ev::BuffDisable, vec![increment(2)]),
            (Ev::BuffFinish, vec![increment(3)]),
            (Ev::BuffTrigger, vec![increment(5)]),
        ],
        rt: vec![RtInit { init: Some(0.0), own: true }; 6],
        ..Default::default()
    }));
    b.buffs.register(s)
}

fn count(b: &Battle<NullSink>, buff: u32, slot: u8) -> f32 {
    b.bb_get(buff, BbRef::Rt(slot)).unwrap()
}

#[test]
fn start_then_enable_and_mark_finish_then_container_finish_are_distinct() {
    let (mut b, e) = battle();
    let s = probe(&mut b, "g2a_lifecycle_order", 0, None);
    let p = b.add_buff(s, e, Some(e)).unwrap();
    assert_eq!(count(&b, p, 1), 1.0);
    assert_eq!(count(&b, p, 4), 7.0, "Enable observes OnStart writes");
    b.remove_buff(p, "test_remove");
    assert!(b.buffs.insts[p as usize].finished);
    assert!(!b.buffs.insts[p as usize].enabled);
    assert_eq!(count(&b, p, 2), 1.0, "Disable runs at MarkFinish");
    assert_eq!(count(&b, p, 3), 0.0, "OnFinish awaits container cleanup");
    b.tick_buffs(e);
    assert_eq!(count(&b, p, 3), 1.0);
    b.remove_buff(p, "again");
    b.tick_buffs(e);
    assert_eq!(count(&b, p, 2), 1.0);
    assert_eq!(count(&b, p, 3), 1.0);
}

#[test]
fn override_suppression_promotion_refresh_and_clear_dispatch_only_real_changes() {
    let (mut b, e) = battle();
    let low = probe(&mut b, "g2a_lifecycle_group", 1, None);
    let high = probe(&mut b, "g2a_lifecycle_group", 2, None);
    let p = b.add_buff(low, e, Some(e)).unwrap();
    let q = b.add_buff(high, e, Some(e)).unwrap();
    assert_eq!(count(&b, p, 2), 1.0);
    assert_eq!(count(&b, q, 1), 1.0);
    let waiting = b.add_buff(low, e, Some(e)).unwrap();
    assert_eq!(count(&b, waiting, 0), 7.0, "waiting buff still starts");
    assert_eq!(count(&b, waiting, 1), 0.0);
    b.remove_buff(q, "test_promote");
    assert_eq!(count(&b, q, 2), 1.0);
    assert_eq!(count(&b, p, 1), 2.0, "incumbent is enabled again");
    assert_eq!(count(&b, waiting, 1), 0.0);
    b.clear_buffs(e, "test_clear");
    assert_eq!(count(&b, p, 2), 2.0);
    assert_eq!(count(&b, waiting, 1), 0.0, "Clear does not promote waiting buffs");
    assert_eq!(count(&b, waiting, 2), 0.0, "never-enabled buff has no Disable");
    assert_eq!(count(&b, p, 3), 1.0);
    let refresh = probe(&mut b, "g2a_lifecycle_refresh", 0, Some(Fp::ONE));
    b.buffs.specs[refresh as usize].override_type = OverrideType::Extend;
    let r = b.add_buff(refresh, e, Some(e)).unwrap();
    assert_eq!(b.add_buff(refresh, e, Some(e)), Some(r));
    assert_eq!(count(&b, r, 1), 1.0, "refresh has no enabled transition");
}

#[test]
fn expiring_incumbent_promotes_before_the_waiting_buffs_own_tick() {
    let (mut b, e) = battle();
    let dt = b.dt;
    let high = probe(&mut b, "g2a_lifecycle_tick", 2, Some(dt));
    let low = probe(&mut b, "g2a_lifecycle_tick", 1, None);
    let p = b.add_buff(high, e, Some(e)).unwrap();
    let q = b.add_buff(low, e, Some(e)).unwrap();
    b.buff_triggers.insert(q, Fp::ZERO);
    b.tick_buffs(e);
    assert_eq!(count(&b, p, 2), 1.0);
    assert_eq!(count(&b, p, 3), 1.0);
    assert_eq!(count(&b, q, 1), 1.0);
    assert_eq!(count(&b, q, 5), 1.0, "per-instance OnTick sees promotion immediately");
}

#[test]
fn disable_finish_reentrancy_still_promotes_the_waiting_group_member_once() {
    let (mut b, e) = battle();
    let high = probe(&mut b, "g2a_lifecycle_reentrant", 2, None);
    let low = probe(&mut b, "g2a_lifecycle_reentrant", 1, None);
    let g = Arc::make_mut(b.buffs.specs[high as usize].graph.as_mut().unwrap());
    g.events.iter_mut().find(|(ev, _)| *ev == Ev::BuffDisable).unwrap().1.push(Op::FinishBuff);
    let p = b.add_buff(high, e, Some(e)).unwrap();
    let q = b.add_buff(low, e, Some(e)).unwrap();
    b.remove_buff(p, "outer_finish");
    assert!(b.buffs.insts[p as usize].finished);
    assert!(b.buffs.insts[q as usize].enabled);
    assert_eq!(count(&b, p, 2), 1.0);
    assert_eq!(count(&b, q, 1), 1.0, "recursive FinishBuff still updates the original override group");
    b.tick_buffs(e);
    assert_eq!(count(&b, p, 3), 1.0);
    assert_eq!(count(&b, q, 1), 1.0);
}

#[test]
fn motion_rollback_keeps_the_previous_no_enable_disable_dispatch() {
    let (mut b, e) = battle();

    let s = probe(&mut b, "g2a_lifecycle_已删除的旧路径", 0, None);
    let p = b.add_buff(s, e, Some(e)).unwrap();
    assert_eq!(count(&b, p, 1), 0.0);
    b.remove_buff(p, "test_remove");
    assert_eq!(count(&b, p, 2), 0.0);

}

#[test]
fn finish_cleanup_reentry_preserves_the_incoming_createbuff_blackboard() {
    let (mut b, e) = battle();
    let parent = probe(&mut b, "g2a_lifecycle_parent", 0, None);
    let outer = probe(&mut b, "g2a_lifecycle_outer", 0, None);
    for r in &mut Arc::make_mut(b.buffs.specs[outer as usize].graph.as_mut().unwrap()).rt {
        r.own = false;
    }
    let data = crate::prefab::PrefabBuff { key: "g2a_lifecycle_nested".into(), template: "enemy_smcar_exp".into(), life_type: 2, bb: vec![("base_exp".into(), 5.0, None)], ..Default::default() };
    let mut child = crate::component::bind_buff(&data, &|_| None, true, true).unwrap().unwrap();
    child.graph = b.buffs.specs[outer as usize].graph.clone();
    let nested = Op::CreateBuff { buff: crate::nodes::ChildBuff(Arc::new(child)), owner: crate::nodes::Role::BuffOwner, source: None, derived: false, finish_if_parent_done: false, count: 1 };
    Arc::make_mut(b.buffs.specs[parent as usize].graph.as_mut().unwrap()).events.iter_mut().find(|(ev, _)| *ev == Ev::BuffFinish).unwrap().1 = vec![nested];
    let p = b.add_buff(parent, e, Some(e)).unwrap();
    b.remove_buff(p, "test_parent_finish");
    b.rt_parent = Some(vec![Some(42.0); 6].into_boxed_slice());
    let q = b.add_buff(outer, e, Some(e)).unwrap();
    assert_eq!(count(&b, q, 5), 42.0, "nested finish CreateBuff cannot steal this call's inheritance");
    assert!(b.rt_parent.is_none());
    for (index, ty) in [OverrideType::Stack, OverrideType::Extend, OverrideType::Unique].into_iter().enumerate() {
        let spec = probe(&mut b, &format!("g2a_lifecycle_consumed_{index}"), 0, None);
        b.buffs.specs[spec as usize].override_type = ty;
        b.add_buff(spec, e, Some(e)).unwrap();
        b.rt_parent = Some(vec![Some(99.0)].into_boxed_slice());
        b.add_buff(spec, e, Some(e));
        assert!(b.rt_parent.is_none(), "non-New add consumes its own input inheritance: {ty:?}");
    }
}

#[test]
fn real_takeoff_template_disable_finishes_the_buff_and_restores_the_unit_mode() {
    let d = crate::c10e_tests::data().expect("gamedata");
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-2", "rogue_3");
    let mut b = Battle::new_with(d, &snap, NullSink, false, BattleOpts::default()).unwrap();
    let e = (0..36000).find_map(|_| {
        b.tick();
        b.live_enemies.iter().copied().find(|&u| b.world.enemy[u as usize].is_some_and(|t| b.level.enemies[t.template as usize].prefab.contains("cbrokt")))
    }).expect("Sami TakeOff enemy spawns");
    let data = crate::prefab::PrefabBuff { override_on_event_priority: Some(true), on_event_priority: Some(serde_json::json!(0)), key: "g2a_takeoff_lifecycle".into(), template: "enemy_cbrokt_s_switch_mode".into(), life_type: 2, ..Default::default() };
    let compiled = crate::component::bind_buff(&data, &|_| None, true, true).unwrap().unwrap();
    let spec = b.buffs.register(crate::systems::components::spec_of(&compiled, SourceKind::EnemyTalent, &mut b.programs));
    let p = b.add_buff(spec, e, Some(e)).unwrap();
    assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode, 1);
    b.remove_buff(p, "test_disable");
    assert!(b.buffs.insts[p as usize].finished, "ON_BUFF_DISABLE FinishBuff is reentrant and finite");
    b.tick_buffs(e);
    assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode, 0, "real ON_BUFF_FINISH SwitchMode executes");
}
