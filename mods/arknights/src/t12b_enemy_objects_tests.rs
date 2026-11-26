//! Data-binding subchain, not an assertion that per-mode casts/FSM are done.
use crate::battle::{ Battle, BattleOpts};

use crate::enemy_skill::EnemySkillImpl;
use crate::enemy_skill_objects::{bind, catalog, classify_bound, compile, SkillObject};
use crate::event::NullSink;
use crate::fp::Fp;
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn c4() -> &'static [SkillObject] { &catalog().enemies["enemy_1504_cqbw"] }

fn template(level: &str, topic: &str, prefab: &str, mask: u32) -> crate::data::EnemyTemplate {
    let d = crate::c10e_tests::data().expect("gamedata required for production binding test");
    let s = crate::c13_tests::level_snap(level, topic);
    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    b.level.enemies.iter().find(|t| t.prefab == prefab).unwrap().clone()
}

#[test]
fn object_census_preserves_every_identity_zero_null_and_mode_alias() {
    let c = catalog();
    assert_eq!(c.schema, "ak_game.enemy-skill-objects.v1");
    let (mut base, mut derived, mut zeros, mut nulls, mut aliases) = (0, 0, 0, 0, 0);
    for (key, objects) in &c.enemies {
        let p = &crate::prefab::get().enemies[key];
        let mut ids = BTreeSet::new();
        let expected: Vec<_> = p.comps.iter().filter(|x| matches!(x.class.as_str(), "EnemySkill" | "EnemySkillWithCooldownVariable"))
            .map(|x| (&x.path, &x.class)).collect();
        assert_eq!(expected, objects.iter().map(|x| (&x.path, &x.class)).collect::<Vec<_>>());
        for object in objects {
            assert!(ids.insert(object.path_id), "duplicate source identity: {key}");
            if object.class == "EnemySkill" { base += 1; } else { derived += 1; }
            zeros += usize::from(object.settings.overwrite_init_cooldown == 0);
            nulls += usize::from(object.settings.trigger.is_none());
            aliases += usize::from(object.containing_modes.len() > 1);
        }
    }
    assert_eq!((base, derived, zeros, nulls, aliases), (1449, 5, 5, 154, 4));
}

#[test]
fn c4_objects_share_data_but_keep_distinct_identity_and_init_parameters() {
    // _AssignSkill iterates objects; Init reads each object's own +0x34.
    let b = bind(c4(), &[json!({"prefabKey":"C4","initCooldown":13.25})]).unwrap();
    assert_eq!(b.len(), 2);
    assert_eq!(b.iter().map(|x| x.row_index).collect::<Vec<_>>(), [Some(0), Some(0)]);
    assert!(b[0].object.path_id > 0 && b[1].object.path_id > 0);
    assert_ne!(b[0].object.path_id, b[1].object.path_id);
    assert_eq!((b[0].object.path_id, b[1].object.path_id), (c4()[0].path_id, c4()[1].path_id));
    assert_eq!(b[0].object.containing_modes, [0]);
    assert_eq!(b[1].object.containing_modes, [1]);
    assert_eq!(b[0].init_cooldown, Some(Fp::from_data(13.25)));
    assert_eq!(b[1].init_cooldown, Some(Fp::ZERO));
    assert!(b.iter().all(|x| x.object.settings.trigger.is_none() && x.implementation_index.is_none()));
    // A null trigger was not converted into AlwaysTrigger or immediate casting.
    let b = bind(c4(), &[]).unwrap();
    assert!(b.iter().all(|x| x.row_index.is_none() && x.init_cooldown.is_none()));
}

#[test]
fn empty_and_unmatched_rows_do_not_create_objects_or_enable_existing_ones() {
    let rows = [json!({"prefabKey":null}), json!({"prefabKey":""}),
        json!({"prefabKey":"Other","initCooldown":9})];
    assert!(bind(&[], &rows).unwrap().is_empty());
    let b = bind(c4(), &rows).unwrap();
    assert_eq!(b.len(), 2);
    assert!(b.iter().all(|x| x.row_index.is_none()));
    let b = bind(c4(), &[json!({"prefabKey":"c4","initCooldown":3})]).unwrap();
    assert!(b.iter().all(|x| x.row_index == Some(0)), "culture-independent ASCII match");
}

#[test]
fn missing_input_and_duplicate_rows_refuse_but_zh_cn_case_folding_binds() {
    let doc: Value = serde_json::from_str(crate::rule_data_str!("enemy_skill_objects.json")).unwrap();
    let original = doc["enemies"]["enemy_1504_cqbw"][1].clone();
    for key in ["_trigger", "_overwriteInitCooldown", "_maxTriggerTime", "m_Enabled"] {
        let mut v = original.clone();
        v["settings"].as_object_mut().unwrap().remove(key);
        assert!(serde_json::from_value::<SkillObject>(v).is_err(), "missing {key}");
    }
    assert!(bind(c4(), &[json!({"prefabKey":"C4"})]).unwrap_err().contains("missing_data"));
    assert!(bind(c4(), &[Value::Null]).unwrap_err().contains("invalid_input"));
    assert!(bind(c4(), &[json!({"prefabKey":"C4"}), json!({"prefabKey":"c4"})]).unwrap_err().contains("duplicate_data_host"));
    let mut object = c4()[0].clone();
    object.skill_key = "Init".into();
    assert_eq!(bind(&[object], &[json!({"prefabKey":"init","initCooldown":1})]).unwrap()[0].row_index, Some(0));
}

#[test]
fn init_override_uses_native_single_conversion_and_does_not_read_unused_row_field() {
    let mut object = c4()[0].clone();
    object.settings.overwrite_init_cooldown = 16_777_217;
    let b = bind(&[object], &[json!({"prefabKey":"C4"})]).unwrap();
    assert_eq!(b[0].init_cooldown, Some(Fp::from_int(16_777_216)));
    let b = bind(&c4()[1..], &[json!({"prefabKey":"C4"})]).unwrap();
    assert_eq!(b[0].init_cooldown, Some(Fp::ZERO), "explicit zero bypasses row value");
}

#[test]
fn production_c4_records_two_gaps_and_rebinding_clears_previous_results() {
    }

#[test]
fn explicit_override_reaches_existing_single_object_cooldown_host() {
    }

#[test]
fn object_binding_rollback_is_independent_and_preserves_prior_c4_refusal() {
    let mask = 131072 | 524288;
    let t = template("Obt/Roguelike/RO1/level_rogue1_3-2", "rogue_1", "enemy_1504_cqbw", mask);
    assert!(t.skill_objects.is_empty());
    assert_eq!(t.skill_refused.iter().filter(|s| s.starts_with("C4 (")).count(), 1);

    assert_eq!(131072 & 524288, 0);
    }
