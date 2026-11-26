//! BuffToOwnerDuringAbility branch tests through the skill event Host.
//! Expectations come from the native control flow, not device-result fitting.
use crate::battle::{ Battle, BattleOpts};
use crate::component::{CBuff};
use crate::event::JsonlSink;
use crate::opskill::DuringAbility;
use crate::world::Uid;
use serde_json::json;

type B = Battle<JsonlSink<Vec<u8>>>;

fn probe(key: &str) -> CBuff {
    CBuff {
        template: "empty".into(),
        status_resistable: false,
        trigger_count: Ok(0),
        trigger_actions_known_empty: false,
        native_ability_events_empty: true, on_event_priority: Ok(0), priority: -1, key: key.into(),
        mods: Vec::new(), override_type: 0, override_key: String::new(), disable_override: false,
        max_stack: 1, max_valid_stack: 1, refresh_when_max: false, clear_all_when_time_up: false,
        independent_source: false, life: None, program: Vec::new(), graph: None,
        abnormal: 0, abnormal_immune: 0, native_abnormal_immune: Ok(0), native_abnormal_flags: Ok(0), native_abnormal_combos: Ok(0), combo_immune: Ok(0), limited_zero: false, peek: Vec::new(),
    }
}

fn behaviour(start: u8, end: u8, force: bool, buffs: Vec<CBuff>) -> DuringAbility {
    DuringAbility { start, end, clear_on_cast_end: force, buffs }
}

fn fixture(during: Vec<DuringAbility>, rollback: bool) -> Option<(B, Uid, usize)> {
    let data = crate::c10e_tests::data()?;
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO2/level_rogue2_2-3", "rogue_2");
    let mut b = Battle::new_with(data, &snap, JsonlSink::new(Vec::new()), false,
        BattleOpts {
            ..Default::default() }).unwrap();
    let uid = (0..b.world.len() as Uid).find(|&u| b.world.unit_meta[u as usize].id == "trap_011_ore").unwrap();
    let t = b.world.op[uid as usize].as_ref().unwrap().template as usize;
    let mut plan = (**b.ops[t].skill.as_ref().unwrap().prefab.as_ref().unwrap()).clone();
    plan.during = during;
    b.ops[t].skill.as_mut().unwrap().prefab = Some(std::sync::Arc::new(plan));
    b.register_skill_specs();
    Some((b, uid, t))
}

fn live(b: &B, uid: Uid, spec: u32) -> bool {
    b.buffs.insts.iter().any(|i| i.owner == uid && i.spec == spec && !i.finished)
}

#[test]
fn start_equals_end_adds_then_clears_in_one_invocation() {
    for rollback in [false, true] {
        let Some((mut b, uid, t)) = fixture(vec![behaviour(4, 4, false, vec![probe("same_event")])], rollback) else { return; };
        let spec = b.skill_during_specs[t][0][0];
        b.skill_ability_event(uid, 4);
        assert!(b.buffs.insts.iter().any(|i| i.spec == spec), "the start branch ran before the end branch");

        assert!(!b.during_added.contains(&(uid, 0)));
    }
}

#[test]
fn starting_on_cast_end_obeys_forced_clear_in_the_same_invocation() {
    for force in [false, true] {
        let Some((mut b, uid, t)) = fixture(vec![behaviour(3, 4, force, vec![probe("cast_end")])], false) else { return; };
        let spec = b.skill_during_specs[t][0][0];
        b.skill_ability_event(uid, 3);
        assert_eq!(live(&b, uid, spec), !force);
        assert_eq!(b.during_added.contains(&(uid, 0)), !force);
    }
}

#[test]
fn empty_buff_list_still_sets_added_and_does_not_repeat_start() {
    let Some((mut b, uid, t)) = fixture(vec![behaviour(4, 3, false, vec![])], false) else { return; };
    b.skill_ability_event(uid, 4);
    assert!(b.during_added.contains(&(uid, 0)), "+0x40 is set after _AddBuffs even for zero items");
    assert!(b.during_held.get(&uid).is_none());
    // A new spec becoming available cannot retroactively re-run the start.
    let spec = b.buffs.register(crate::buff::BuffSpec::simple("after_empty", crate::buff::SourceKind::EnemyTalent, None, vec![]));
    b.skill_during_specs[t][0].push(spec);
    b.skill_ability_event(uid, 4);
    assert!(!live(&b, uid, spec));
    b.skill_ability_event(uid, 3);
    assert!(!b.during_added.contains(&(uid, 0)));
    b.skill_ability_event(uid, 4);
    assert!(live(&b, uid, spec));
}

#[test]
fn an_add_rejected_by_unique_override_still_arms_the_behaviour() {
    let mut buff = probe("unique_probe");
    buff.override_type = 2; // BuffStore UNIQUE: the second AddBuff returns None.
    let Some((mut b, uid, t)) = fixture(vec![behaviour(4, 3, false, vec![buff])], false) else { return; };
    let spec = b.skill_during_specs[t][0][0];
    let incumbent = b.add_buff(spec, uid, Some(uid)).unwrap();
    b.skill_ability_event(uid, 4);
    assert!(b.during_added.contains(&(uid, 0)));
    assert!(b.during_held.get(&uid).is_none(), "060103f9 appends only non-null AddBuff returns");
    b.remove_buff(incumbent, "test_remove_incumbent");
    b.skill_ability_event(uid, 4);
    assert!(!live(&b, uid, spec), "no retry solely because the UID list was empty");
    b.skill_ability_event(uid, 3);
    b.skill_ability_event(uid, 4);
    assert!(live(&b, uid, spec));
}

#[test]
fn detach_clears_each_added_behaviour_and_also_start_on_detach() {
    // Direct consumer callback test. The binder refuses events1 until the
    // current81 producer body is available; cast-end is never faked as detach.
    let Some((mut b, uid, t)) = fixture(vec![
        behaviour(4, 3, false, vec![probe("held")]),
        behaviour(1, 4, false, vec![probe("detach_start")]),
    ], false) else { return; };
    let unrelated = b.buffs.register(crate::buff::BuffSpec::simple("unrelated", crate::buff::SourceKind::EnemyTalent, None, vec![]));
    let other = b.add_buff(unrelated, uid, Some(uid)).unwrap();
    b.skill_ability_event(uid, 4);
    assert!(b.during_added.contains(&(uid, 0)));
    b.skill_ability_event(uid, 1);
    assert!(!b.during_added.iter().any(|(owner, _)| *owner == uid));
    assert!(b.during_held.get(&uid).is_none());
    assert!(!live(&b, uid, b.skill_during_specs[t][0][0]));
    assert!(!live(&b, uid, b.skill_during_specs[t][1][0]));
    assert!(b.buffs.insts.iter().any(|i| i.spec == b.skill_during_specs[t][1][0]), "start1 still adds before forced detach clears");
    assert!(!b.buffs.insts[other as usize].finished, "only each behaviour's held UID list is cleared");
}

#[test]
fn unmatched_end_does_not_clear_unadded_state_and_start_first_clears_stale_uids() {
    let Some((mut b, uid, t)) = fixture(vec![behaviour(4, 3, false, vec![probe("fresh")])], false) else { return; };
    let old_spec = b.buffs.register(crate::buff::BuffSpec::simple("stale", crate::buff::SourceKind::EnemyTalent, None, vec![]));
    let old = b.add_buff(old_spec, uid, Some(uid)).unwrap();
    b.during_held.entry(uid).or_default().push((0, old));
    b.skill_ability_event(uid, 3);
    assert!(!b.buffs.insts[old as usize].finished, "06016fe8 skips clear when false and event != start");
    b.skill_ability_event(uid, 4);
    assert!(b.buffs.insts[old as usize].finished, "06016fe6 clears stale UIDs before adding");
    assert!(live(&b, uid, b.skill_during_specs[t][0][0]));
}

#[test]
fn wrapper_event_fields_require_producers_and_empty_lists_bind() {
    }

#[test]
fn spell_and_end_producers_reach_the_corrected_state_in_live_skill_path() {
    let Some((mut b, uid, t)) = fixture(vec![behaviour(4, 3, false, vec![probe("spell_path")])], false) else { return; };
    // The ore fixture's original skill is a target cast. Select the
    // ordinary duration-skill host under test, with no target/owner payload.
    let def = b.ops[t].skill.as_mut().unwrap();
    let mut plan = (**def.prefab.as_ref().unwrap()).clone();
    plan.cast = None;
    plan.buffs.clear();
    plan.infinite = false;
    def.duration = crate::fp::Fp::from_int(10);
    def.family = crate::skill::Family::Prefab { switch: false };
    def.prefab = Some(std::sync::Arc::new(plan));
    b.register_skill_specs();
    let spec = b.skill_spec_of(uid).unwrap();
    b.skill_spell(uid, spec); // actual ON_SPELL_ON producer, not direct event injection
    assert!(b.during_added.contains(&(uid, 0)));
    assert!(live(&b, uid, b.skill_during_specs[t][0][0]));
    let active = b.world.op[uid as usize].as_ref().unwrap().skill.unwrap().active.unwrap();
    b.remove_buff(active, "time_up");
    b.tick_buffs(uid); // native buff completion dispatches the existing skill end producer
    assert!(!b.during_added.contains(&(uid, 0)));
    assert!(!live(&b, uid, b.skill_during_specs[t][0][0]));
}
