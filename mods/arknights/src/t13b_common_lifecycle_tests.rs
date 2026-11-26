//! Actual Common cast/queue/BuffStore tests using the authored wdyjd ability.
//! Callback observation is test instrumentation, not a gameplay replacement.
use crate::battle::{ Battle, BattleOpts};
use crate::common_ability::{NativeCoroutineTarget, STANDARD_EVENTS};
use crate::component::{CKind};
use crate::event::NullSink;
use crate::nodes::{Ev, Op};
use crate::world::Uid;
use serde_json::json;

type B = Battle<NullSink>;
thread_local! {
    static FINISH: std::cell::RefCell<Vec<(u8, bool, usize, usize)>> = const { std::cell::RefCell::new(Vec::new()) };
    static REENTER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
fn observer(b: &mut B, owner: Uid, ability: usize, reason: u8) -> Result<(), String> {
    let life = b.common_lifecycle(owner, ability)?;
    let held = b.common_casts.iter().filter(|c| c.owner == owner && c.ability as usize == ability)
        .flat_map(|c| &c.held).map(Vec::len).sum();
    FINISH.with(|f| f.borrow_mut().push((reason, life.attached, life.subscriptions.len(), held)));
    if REENTER.with(|r| r.get()) {
        assert!(b.common_cast_direct(owner, ability).unwrap_err().contains("reentrant"));
    }
    Ok(())
}

fn fixture() -> (B, Uid, usize, usize) {
    let data = crate::c10e_tests::data().expect("original gamedata");
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-4", "rogue_3");
    let mut b = Battle::new_with(data, &snap, NullSink, false,
        // Controlled engine input; missing-input behaviour has separate clock tests.
        BattleOpts {    ..Default::default() }).unwrap();
    let mut found = None;
    for _ in 0..36000 {
        b.tick();
        found = b.live_enemies.iter().copied().find(|&u| b.world.enemy[u as usize]
            .is_some_and(|e| b.level.enemies[e.template as usize].prefab == "enemy_1315_wdyjd"));
        if found.is_some() { break; }
    }
    let uid = found.expect("authored level spawns the common-ability owner");
    let t = b.world.enemy[uid as usize].unwrap().template as usize;
    let ability = b.level.enemies[t].comp.abilities.iter().position(|a|
        a.path == "enemy_1315_wdyjd/CommonAbilities/SwitchMode" && matches!(a.kind, CKind::CommonAnimated { .. })).unwrap();
    b.common_finish_observer = Some(observer);
    FINISH.with(|f| f.borrow_mut().clear()); REENTER.with(|r| r.set(false));
    (b, uid, t, ability)
}
fn queued(b: &B, owner: Uid, ability: usize) -> bool {
    b.native_coroutines.iter().any(|(_, c)| matches!(c,
        NativeCoroutineTarget::Common { owner: o, ability: a } if *o == owner && *a as usize == ability))
}
fn stop_node(name: &str) -> serde_json::Value {
    json!({"$type":"Torappu.Battle.Action.Nodes+InterruptAbility, Assembly-CSharp",
        "_ownerType":"BUFF_OWNER", "_abilityName":name, "_loadFromBlackboard":false,
        "_stopAffect":true, "_emitAttackFinishOnly":false, "_useCurrentAbility":false,
        "_useBlackboardCardUidAsOwner":false})
}
fn graph(node: serde_json::Value) -> Result<crate::nodes::Graph, String> {
    crate::nodes::with_owner_side(true, || crate::nodes::compile("lifecycle_probe",
        &json!({"eventToActions":{"ON_BUFF_TRIGGER":[node]}}), &|_|None, &|_|None))
}

#[test]
fn detach_without_interrupt_cancels_the_real_coroutine_without_cast_end() {
    let (mut b, uid, _, ability) = fixture();
    assert!(b.common_lifecycle(uid, ability).unwrap().registered);
    assert!(b.comp_trigger_ability(uid, "SwitchMode"));
    assert_eq!(b.common_lifecycle(uid, ability).unwrap().cast_frame, b.frame);
    let cast = b.common_casts.last().unwrap(); let id = cast.id;
    assert!(cast.held.iter().any(|h| !h.is_empty()));
    assert_eq!(b.common_lifecycle(uid, ability).unwrap().subscriptions.iter().copied().collect::<Vec<_>>(), STANDARD_EVENTS);
    b.comp_detach(uid, ability);
    let life = b.common_lifecycle(uid, ability).unwrap();
    assert!(!life.registered && !life.attached && !life.transitioning);
    assert_eq!(life.cast_frame, 0); assert!(life.subscriptions.is_empty());
    assert!(!b.common_cast_is_live(id, uid, ability as u16)); assert!(!queued(&b, uid, ability));
    assert!(b.common_casts.last().unwrap().held.iter().all(Vec::is_empty));
    assert!(FINISH.with(|f| f.borrow().is_empty()), "false flag does not emit OnCastEnd");
    for _ in 0..16 { b.tick(); }
    assert!(FINISH.with(|f| f.borrow().is_empty()), "cancelled snapshot cannot later finish");
    assert_eq!(b.world.comp[uid as usize].as_ref().unwrap().mode, 0, "end-event SwitchMode was not fabricated");
    assert!(!b.comp_trigger_ability(uid, "SwitchMode"), "detached object is absent from named attached lookup");
}

#[test]
fn detach_removes_named_membership_before_the_held_buff_finish_callback() {
    let (mut b, uid, t, ability) = fixture();
    let CKind::CommonAnimated { plan } = &b.level.enemies[t].comp.abilities[ability].kind else { unreachable!() };
    let first = plan.behaviours.iter().find_map(|behaviour| match behaviour {
        crate::common_ability::Behaviour::During { first, len } if *len > 0 => Some(*first),
        _ => None,
    }).unwrap();
    let spec = b.comp_specs[t][ability].main[first];
    let body = json!({"eventToActions":{"ON_BUFF_FINISH":[{
        "$type":"Torappu.Battle.Action.Nodes+TriggerAbility, Assembly-CSharp",
        "_ownerType":"BUFF_OWNER", "_targetType":"BUFF_OWNER", "_abilityName":"SwitchMode",
        "_castDirectly":true, "_checkCanUseAblityFlag":false, "_useFirstActiveAbility":false,
        "_useCastResult":false, "_triggerHostAbility":false, "_notInterruptAbilityIfCasting":false
    }]}});
    let g = crate::nodes::with_owner_side(true, || crate::nodes::compile("detach_reentry_probe",
        &body, &|_|None, &|_|None)).unwrap();
    b.graph_ev_mask |= g.ev_mask();
    b.buffs.specs[spec as usize].graph = Some(std::sync::Arc::new(g));
    b.buffs.specs[spec as usize].native_ability_events_empty = true;
    assert!(b.common_cast_direct(uid, ability).unwrap());
    let count = b.common_casts.len(); let refused = b.refused.len();
    b.comp_detach(uid, ability);
    assert_eq!(b.common_casts.len(), count, "native named lookup no longer sees this ability");
    assert_eq!(b.refused.len(), refused, "absence precedes the reentrant-cast Host guard");
    assert!(!b.common_lifecycle(uid, ability).unwrap().attached);
    assert!(b.common_casts.last().unwrap().held.iter().all(Vec::is_empty));
    assert!(FINISH.with(|f| f.borrow().is_empty()));
}

#[test]
fn detach_true_finishes_before_detaching_and_double_detach_is_idempotent() {
    let (mut b, uid, t, ability) = fixture();
    let CKind::CommonAnimated { plan } = &mut b.level.enemies[t].comp.abilities[ability].kind else { unreachable!() };
    plan.interrupt_on_detach = true; // Native field branch under controlled input.
    assert!(b.comp_trigger_ability(uid, "SwitchMode"));
    b.comp_detach(uid, ability);
    assert_eq!(FINISH.with(|f| f.borrow().clone()), [(1, true, 0, 0)]);
    assert!(!b.common_lifecycle(uid, ability).unwrap().attached);
    assert_eq!(b.world.comp[uid as usize].as_ref().unwrap().mode, 1);
    b.comp_detach(uid, ability);
    assert_eq!(FINISH.with(|f| f.borrow().len()), 1);
    b.comp_attach(uid, t, ability); b.comp_attach(uid, t, ability);
    assert!(b.common_lifecycle(uid, ability).unwrap().attached);
    assert!(b.common_cast_direct(uid, ability).unwrap());
    assert_eq!(b.common_lifecycle(uid, ability).unwrap().subscriptions.len(), 4);
}

#[test]
fn stop_node_uses_the_real_finish_and_buff_pipeline_but_idle_interrupt_is_false() {
    let (mut b, uid, _, ability) = fixture();
    assert_eq!(b.common_named_control(uid, "SwitchMode", false), Some(Ok(false)));
    assert_eq!(b.common_named_control(uid, "SwitchMode", true), Some(Ok(true)));
    assert!(b.comp_trigger_ability(uid, "SwitchMode"));
    let g = graph(stop_node("SwitchMode")).unwrap();
    assert!(matches!(g.ops(Ev::BuffTrigger).unwrap()[0], Op::StopAffectAbility { .. }));
    let mut spec = crate::buff::BuffSpec::simple("stop_probe", crate::buff::SourceKind::EnemyTalent, None, vec![]);
    spec.native_ability_events_empty = true; // Fixture body only has ON_BUFF_TRIGGER.
    b.graph_ev_mask |= g.ev_mask(); spec.graph = Some(std::sync::Arc::new(g));
    let spec = b.buffs.register(spec); let buff = b.add_buff(spec, uid, Some(uid)).unwrap();
    b.run_buff_graph(buff, Ev::BuffTrigger);
    assert!(!queued(&b, uid, ability));
    assert_eq!(FINISH.with(|f| f.borrow().clone()), [(1, true, 0, 0)]);
    assert_eq!(b.world.comp[uid as usize].as_ref().unwrap().mode, 1, "real event3 buff ran");
    assert!(b.common_lifecycle(uid, ability).unwrap().attached, "StopAffect is not Detach");
    b.run_buff_graph(buff, Ev::BuffTrigger);
    assert_eq!(FINISH.with(|f| f.borrow().len()), 1, "idle Stop does not invent another cast end");
    assert_eq!(b.common_named_control(uid, "SwitchMode", false), Some(Ok(false)));
}

#[test]
fn cleanup_is_per_ability_and_cannot_resume_an_old_id_after_reattach() {
    let (mut b, uid, t, first) = fixture();
    let mut second = b.level.enemies[t].comp.abilities[first].clone(); second.alias = "Second".into();
    let second_index = b.level.enemies[t].comp.abilities.len();
    b.level.enemies[t].comp.abilities.push(second);
    let specs = b.comp_specs[t][first].clone(); b.comp_specs[t].push(specs);
    b.comp_attach(uid, t, second_index);
    assert!(b.common_cast_direct(uid, first).unwrap()); let old_id = b.common_casts.last().unwrap().id;
    assert!(b.common_cast_direct(uid, second_index).unwrap()); let second_id = b.common_casts.last().unwrap().id;
    b.comp_detach(uid, first);
    assert!(b.common_cast_is_live(second_id, uid, second_index as u16));
    assert!(queued(&b, uid, second_index)); assert!(!queued(&b, uid, first));
    b.comp_attach(uid, t, first); assert!(b.common_cast_direct(uid, first).unwrap());
    let new_id = b.common_casts.last().unwrap().id; assert_ne!(old_id, new_id);
    let before = b.common_casts.last().unwrap().frames_left;
    b.common_native_coroutine_tick(old_id, uid, first as u16);
    assert_eq!(b.common_casts.last().unwrap().frames_left, before);
    assert!(b.common_cast_is_live(new_id, uid, first as u16));
}

#[test]
fn finish_callback_reentry_is_explicitly_refused_before_another_cast() {
    let (mut b, uid, _, ability) = fixture();
    assert!(b.comp_trigger_ability(uid, "SwitchMode"));
    REENTER.with(|r| r.set(true));
    assert!(b.common_finish_cast(uid, ability, 1));
    assert_eq!(b.common_casts.len(), 1);
    assert!(!b.common_lifecycle(uid, ability).unwrap().transitioning);
    assert!(b.common_cast_direct(uid, ability).unwrap(), "later ordinary casts are still allowed");
}

#[test]
fn missing_finish_host_does_not_become_successful_stop() {
    let (mut b, uid, _, ability) = fixture();
    assert!(b.comp_trigger_ability(uid, "SwitchMode"));
    let unknown = b.buffs.register(crate::buff::BuffSpec::simple("unknown_callback_fixture",
        crate::buff::SourceKind::EnemyTalent, None, vec![]));
    b.add_buff(unknown, uid, Some(uid)).unwrap();
    assert!(b.common_named_control(uid, "SwitchMode", true).unwrap().is_err());
    assert!(b.refused.iter().any(|(_, why)| why.contains("unknown/subscribed")));
    assert!(!queued(&b, uid, ability), "known cleanup prefix is preserved before failure");
    assert!(FINISH.with(|f| f.borrow().is_empty()));
    assert_eq!(b.world.comp[uid as usize].as_ref().unwrap().mode, 0);
    assert!(b.common_lifecycle(uid, ability).unwrap().attached);
}

#[test]
fn lookup_keeps_missing_detached_ambiguous_and_unhosted_objects_distinct() {
    let (mut b, uid, t, ability) = fixture();
    assert_eq!(b.common_named_control(uid, "switchmode", true), Some(Ok(false)));
    assert_eq!(b.common_named_control(uid, "absent", true), Some(Ok(false)));
    b.comp_detach(uid, ability);
    assert_eq!(b.common_named_control(uid, "SwitchMode", true), Some(Ok(false)));
    b.comp_attach(uid, t, ability);
    let mut duplicate = b.level.enemies[t].comp.abilities[ability].clone();
    duplicate.path.push_str("_fixture");
    let index = b.level.enemies[t].comp.abilities.len();
    b.level.enemies[t].comp.abilities.push(duplicate);
    let specs = b.comp_specs[t][ability].clone(); b.comp_specs[t].push(specs);
    b.comp_attach(uid, t, index);
    assert!(b.common_named_control(uid, "SwitchMode", true).unwrap().unwrap_err().contains("order Host"));
    b.level.enemies[t].comp.abilities[index].alias = "Other".into();
    b.level.enemies[t].comp.abilities[index].kind = CKind::Dormant;
    assert!(b.common_named_control(uid, "Other", true).unwrap().unwrap_err().contains("lifecycle Host"));
}

#[test]
fn node_rollback_and_unhosted_options_keep_the_original_guards() {
    let node = stop_node("SwitchMode");
    assert!(graph(node.clone()).is_ok());
    {
        }
    for option in ["_emitAttackFinishOnly", "_useCurrentAbility", "_useBlackboardCardUidAsOwner"] {
        let mut raw = node.clone(); raw[option] = json!(true);
        assert!(graph(raw).unwrap_err().contains(option));
    }

}
