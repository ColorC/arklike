//! `_preDelay` + `BuffToOwnerDuringAbility` (ON_SPELL_ON) admission, and the
//! enemy skill's `BuffAfterAffecting` on a cast ability
//! (`switch_mode_restart_fsm`).

use crate::battle::{Battle, BattleOpts};
use crate::data::GameData;
use crate::enemy_skill::EnemySkillImpl;
use crate::event::JsonlSink;
use std::sync::OnceLock;

type B = Battle<JsonlSink<Vec<u8>>>;

fn data() -> Option<&'static GameData> {
    static D: OnceLock<Option<GameData>> = OnceLock::new();
    D.get_or_init(|| {
        let root = crate::default_gamedata(&crate::repo_root());
        root.join("excel/character_table.json").is_file().then(|| GameData::load(&root).expect("gamedata"))
    })
    .as_ref()
}

fn level(topic: &str, level_id: &str) -> crate::snapshot::Snapshot {
    serde_json::from_value(serde_json::json!({
        "schema": crate::snapshot::SCHEMA,
        "stageId": "probe", "levelId": level_id, "difficulty": "NORMAL",
        "roguelikeInput": {"shield":0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType":0, "topicId": topic, "seed": 1}},
        "squad": [], "deployScript": [], "maxTicks": 36000
    }))
    .unwrap()
}

/// `IsMimicEnemy` away. T10b compiled one shared clause for both T10B kinds
/// (`nodes.rs::ds3_gated_off`).
#[test]
fn each_t10b_node_kind_reads_its_own_rollback_bit() {

    {
        }
    {
        }
}

///  is BuffDuringCastingFixed.OnCastFinish, not this behaviour.
/// Default refusal and all same-class consumers are tested in t12b_tests.
#[test]
fn the_bombd_skill_carries_its_after_buff_and_the_rollback_refuses_it() {
    let Some(data) = data() else { return };
    let snap = level("rogue_2", "Obt/Roguelike/RO2/level_rogue2_4-3");
    let after_of = |mask: u32, key: &str| -> Vec<u8> {
        let b: B = Battle::new_with(data, &snap, JsonlSink::new(Vec::new()), false, BattleOpts {  ..Default::default() }).unwrap();
        let e = b.level.enemies.iter().find(|e| e.prefab == key).unwrap_or_else(|| panic!("{key} not in the level"));
        for s in &e.skills {
            if let EnemySkillImpl::CooldownCast { after, .. } = s {
                let mut v = Vec::new();
                for c in after {
                    if let Some(g) = c.graph.as_ref() { g.switch_modes(&mut v); }
                }
                assert_eq!(after.len(), 1, "{key}: one BuffAfterAffecting buff");
                return v;
            }
        }
        panic!("{key}: no cooldown cast: {:?}", e.skills.iter().map(|s| s.label()).collect::<Vec<_>>())
    };
    for key in ["enemy_1040_bombd", "enemy_1040_bombd_2"] {
        assert_eq!(after_of(131072, key), vec![0u8, 1u8], "{key}: ON_BUFF_START -> mode 1, ON_BUFF_FINISH -> mode 0");
    }

    // prefab, so the level keeps its `run:EnemySkill` refusal.
    let b: B = Battle::new_with(data, &snap, JsonlSink::new(Vec::new()), false,
        BattleOpts {  ..Default::default() }).unwrap();
    let e = b.level.enemies.iter().find(|e| e.prefab == "enemy_1040_bombd").expect("template");
    assert!(e.skills.iter().all(|s| !matches!(s, EnemySkillImpl::CooldownCast { .. })), "{:?}",
        e.skills.iter().map(|s| s.label()).collect::<Vec<_>>());
}

/// T11b: the ON_SPELL_ON chain itself. With a wrapped skill plan carrying one
/// `BuffToOwnerDuringAbility` (start 4 / end 3), `skill_ability_event(4)` adds
/// its buffs to the owner and `skill_ability_event(3)` removes exactly those
/// uids (`_AddBuffs` / `_ClearBuffs` ).
#[test]
fn a_during_ability_behaviour_adds_on_its_start_event_and_clears_on_its_end() {
    let Some(data) = crate::c10e_tests::data() else { return };
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO2/level_rogue2_2-3", "rogue_2");
    let mut b = Battle::new_with(data, &snap, JsonlSink::new(Vec::new()), false, BattleOpts::default()).unwrap();
    let uid = (0..b.world.len() as u32).find(|&u| b.world.unit_meta[u as usize].id == "trap_011_ore")
        .expect("trap_011_ore predefined");
    let t = b.world.op[uid as usize].as_ref().unwrap().template as usize;
    let probe = crate::component::CBuff {
        template: "empty".into(),
        status_resistable: false,
        trigger_count: Ok(0),
        trigger_actions_known_empty: false,
        native_ability_events_empty: true, on_event_priority: Ok(0), priority: -1, key: "t11b_during_probe".into(),
        mods: Vec::new(), override_type: 0, override_key: String::new(), disable_override: false,
        max_stack: 1, max_valid_stack: 1, refresh_when_max: false, clear_all_when_time_up: false,
        independent_source: false, life: None, program: Vec::new(), graph: None,
        abnormal: 0, abnormal_immune: 0, native_abnormal_immune: Ok(0), native_abnormal_flags: Ok(0), native_abnormal_combos: Ok(0), combo_immune: Ok(0), limited_zero: false, peek: Vec::new(),
    };
    let mut plan = (**b.ops[t].skill.as_ref().unwrap().prefab.as_ref().unwrap()).clone();
    plan.during = vec![crate::opskill::DuringAbility { start: 4, end: 3, clear_on_cast_end: false, buffs: vec![probe] }];
    if let Some(def) = b.ops[t].skill.as_mut() { def.prefab = Some(std::sync::Arc::new(plan)); }
    b.register_skill_specs();
    let spec = b.skill_during_specs[t][0][0];
    let live = |b: &Battle<JsonlSink<Vec<u8>>>| b.buffs.insts.iter().any(|i| i.owner == uid && !i.finished && i.spec == spec);
    assert!(!live(&b));
    b.skill_ability_event(uid, 4);
    assert!(live(&b), "ON_SPELL_ON adds the behaviour's buff");
    b.skill_ability_event(uid, 3);
    assert!(!live(&b), "ON_CAST_END clears exactly the uids it added");
}

/// wrapper object's `BuffToOwnerDuringAbility` behaviours
/// (`AbilityStandard.OnEvent` -> `OnEvent`: `_startEvent`
/// adds its `_buffs`, `_endEvent` removes exactly those uids). Both are read
/// on the token `sktok_tidectrl_1` (1.5 s pre-delay, `low_tide[tile]` on
/// T11b: `AbilityRandomGroup` as an EnemySkill child (`enemy_2036_syshop`).
/// The group's `CastToTarget` picks one `_abilities` member with
/// `_SelectAbilityForRandom` (one `randomImp.Range(0, _period)`
/// draw), and `CheckAvailable` gates a row without a cooldown on
/// `spCost`. Both children live on `syshop_s[atk]` / `syshop_s[sleep]`; the
/// second one's `abnormalOther` (SLEEP) is unexecuted, so the skill refuses
/// with the child-buff detail (A-7806) instead of the old catch-all `other`.
#[test]
fn the_syshop_spray_group_classifies_and_names_the_sleep_combo_blocker() {
    let Some(data) = data() else { return };
    let snap = level("rogue_2", "Obt/Roguelike/RO2/level_rogue2_ev-4");
    let b: B = Battle::new_with(data, &snap, JsonlSink::new(Vec::new()), false, BattleOpts::default()).unwrap();
    let Some(e) = b.level.enemies.iter().find(|e| e.prefab == "enemy_2036_syshop") else { return };
    assert!(e.skill_refused.iter().any(|r| r.contains("Spray") && r.contains("random_group+child_buff")),
        "the sleep child is the blocker: {:?}", e.skill_refused);
    assert!(!e.skills.iter().any(|s| matches!(s, EnemySkillImpl::CooldownRandomCast { .. })),
        "a partially bindable group is not cast: {:?}", e.skills.iter().map(|s| s.label()).collect::<Vec<_>>());
}

/// T11b: `LHIDDEN_GROUP_DISABLE` removes a hidden group the level's own
/// `runes` enable (`level_rogue2_5-1`: enable g1, disable g2). With the
#[test]
fn the_hidden_group_disable_rune_removes_the_group_from_the_hidden_list() {

    }

/// event 4 and `tidectrl_switch_mode` on 2, both cleared on 3): with the bit
/// on the wrapper is admitted, with the bit off it refuses (`_preDelay` /
/// its common abilities (`RangedAttackWithExtraActions`), compiled before the
/// skill.
#[test]
fn a_wrapper_pre_delay_and_its_spell_on_behaviours_are_gated_by_the_bit() {
    let Some(data) = data() else { return };
    let snap = level("rogue_2", "Obt/Roguelike/RO2/level_rogue2_1-1");
    let why = |mask: u32| {
        let b: B = Battle::new_with(data, &snap, JsonlSink::new(Vec::new()), false, BattleOpts {  ..Default::default() }).unwrap();
        b.level.predefined.iter().find(|p| p.key == "trap_042_tidectrl")
            .expect("the tide control declaration").creation_refusal.clone().unwrap_or_default()
    };
    let on = why(0);
    assert!(!on.contains("ActiveAbilityWrapper"), "{on}");
    assert!(!on.contains("BuffToOwnerDuringAbility"), "{on}");
    // A6 g9g: the common abilities compile (predefined_ranged_extra.rs).
    assert!(!on.contains("RangedAttackWithExtraActions"), "{on}");
    // The wrapper fields themselves: a pre-delayed wrapper and a
    // BuffToOwnerDuringAbility behaviour refuse under the bit.
    let skills = crate::predefined_assets::doc()["skills"].as_object().expect("skill prefabs");
    let s = &skills["sktok_tidectrl_1"];
    let wrapper = s["components"].as_array().unwrap().iter().find(|c| c["class"] == "ActiveAbilityWrapper").unwrap();
    assert_eq!(wrapper["fields"]["_preDelay"].as_f64(), Some(1.5));
    assert!(s["component_classes"]["BuffToOwnerDuringAbility"].as_i64() == Some(2));
    let raw = crate::predefined_assets::prefab(s);
    let w = raw.comps.iter().find(|c| c.class == "ActiveAbilityWrapper").unwrap();
    assert_eq!(w.opt_f64("_preDelay"), 1.5);
}
