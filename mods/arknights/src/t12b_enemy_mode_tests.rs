//! OnAwake parent-reference assignment, separate from runtime activation.
use crate::battle::{ Battle, BattleOpts};
use crate::enemy_skill_modes::{Input, ModeRef, ParentMode, SkillInput, inputs, resolve, resolve_input};
use crate::enemy_skill_objects::{SkillObject, catalog};
use crate::event::NullSink;

fn synthetic() -> (Input, Vec<SkillObject>) {
    let mut object = catalog().enemies["enemy_1504_cqbw"][0].clone();
    // GameObject names/paths are deliberately equal; native references differ.
    object.path = "owner/Same/Skill".into();
    let input = Input {
        root_game_object: 100,
        modes: vec![
            ModeRef { path_id: 10, game_object: 200, path: "owner/Same".into(), class: "UnitMode".into() },
            ModeRef { path_id: 20, game_object: 300, path: "owner/Same".into(), class: "UnitMode".into() },
        ],
        skills: vec![SkillInput { path_id: object.path_id, game_object: 400,
            ancestors: vec![400, 200, 100], path: object.path.clone(), class: object.class.clone() }],
    };
    (input, vec![object])
}

#[test]
fn all_native_skill_identities_bind_without_path_heuristics() {
    assert_eq!(inputs().enemies.len(), 787);
    let (mut roots, mut modes, mut corrected_memberships) = (0, 0, 0);
    for (key, objects) in &catalog().enemies {
        let parents = resolve(key, objects).unwrap();
        assert_eq!(parents.len(), objects.len());
        for (i, parent) in parents.iter().enumerate() {
            match parent { ParentMode::Root => roots += 1, ParentMode::Mode(_) => modes += 1,
                ParentMode::Unresolved => panic!("missing native input for {key}") }
            let input = &inputs().enemies[key];
            let native: Vec<_> = input.modes.iter().enumerate().filter(|(_, mode)|
                input.skills[i].ancestors.contains(&mode.game_object)).map(|(i, _)| i).collect();
            corrected_memberships += usize::from(native != objects[i].containing_modes);
        }
    }
    assert_eq!((roots, modes, corrected_memberships), (582, 872, 4));
}

#[test]
fn real_equal_paths_have_distinct_mode_objects_and_only_one_is_an_ancestor() {
    for key in ["enemy_19018_akshd", "enemy_19020_akdef", "enemy_19038_wlshd", "enemy_19040_wldef"] {
        let input = &inputs().enemies[key];
        assert_eq!(input.modes[0].path, input.modes[1].path);
        assert_ne!(input.modes[0].path_id, input.modes[1].path_id);
        assert_ne!(input.modes[0].game_object, input.modes[1].game_object);
        let objects = &catalog().enemies[key];
        assert_eq!(objects[0].containing_modes, [0, 1], "old path-only ambiguity retained as evidence");
        assert_eq!(resolve(key, objects).unwrap(), [ParentMode::Mode(input.modes[0].clone())]);
    }
}

#[test]
fn native_mode_order_overwrites_and_include_inactive_does_not_read_enabled() {
    let (mut input, mut objects) = synthetic();
    assert_eq!(resolve_input(&input, &objects).unwrap(), [ParentMode::Mode(input.modes[0].clone())]);
    // Two components on the same GameObject: both native subtree searches
    // find the skill, so the later SetParentMode overwrites the first.
    input.modes[1].game_object = 200;
    objects[0].settings.enabled = 0;
    assert_eq!(resolve_input(&input, &objects).unwrap(), [ParentMode::Mode(input.modes[1].clone())]);
    input.modes.reverse();
    assert_eq!(resolve_input(&input, &objects).unwrap(), [ParentMode::Mode(input.modes[1].clone())]);
    // A repeated array reference is still the same native mode object.
    input.modes = vec![input.modes[0].clone(), input.modes[0].clone()];
    assert_eq!(resolve_input(&input, &objects).unwrap(), [ParentMode::Mode(input.modes[0].clone())]);
}

#[test]
fn root_and_nested_modes_follow_actual_ancestry_including_the_skill_gameobject() {
    let (mut input, objects) = synthetic();
    input.modes.clear();
    assert_eq!(resolve_input(&input, &objects).unwrap(), [ParentMode::Root]);
    input.modes = vec![ModeRef { path_id: 10, game_object: 100, path: "owner".into(), class: "UnitMode".into() },
        ModeRef { path_id: 20, game_object: 400, path: objects[0].path.clone(), class: "UnitMode".into() }];
    assert_eq!(resolve_input(&input, &objects).unwrap(), [ParentMode::Mode(input.modes[1].clone())]);
    input.modes.reverse();
    assert_eq!(resolve_input(&input, &objects).unwrap(), [ParentMode::Mode(input.modes[1].clone())],
        "native array order wins; not nearest ancestor or shortest/longest path");
}

#[test]
fn missing_or_contradictory_input_is_an_error_not_a_root_parent() {
    let (input, objects) = synthetic();
    assert!(resolve("unextracted", &objects).is_err());
    for kind in 0..5 {
        let mut bad = input.clone();
        match kind {
            0 => bad.skills[0].path_id += 1,
            1 => bad.skills[0].ancestors.clear(),
            2 => bad.skills[0].ancestors.push(100),
            3 => bad.modes[1].path_id = bad.modes[0].path_id,
            4 => bad.skills.clear(),
            _ => unreachable!(),
        }
        assert!(resolve_input(&bad, &objects).is_err(), "case {kind}");
    }
    assert_eq!(resolve("unextracted", &[]).unwrap(), [], "no objects means no parent assignments");
}

#[test]
fn production_c4_keeps_native_parent_refs_without_admitting_unhosted_casts() {
    let d = crate::c10e_tests::data().expect("production data required");
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_3-2", "rogue_1");
    let load = |mask| {
        let b = Battle::new_with(d, &snap, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
        b.level.enemies.iter().find(|t| t.prefab == "enemy_1504_cqbw").unwrap().clone()
    };
    let t = load(131072);
    let expected: Vec<i64> = inputs().enemies["enemy_1504_cqbw"].modes.iter().map(|m| m.path_id).collect();
    assert_eq!(expected.len(), 2);
    assert!(expected[0] > 0 && expected[1] > 0 && expected[0] != expected[1]);
    for (b, id) in t.skill_objects.iter().zip(expected) {
        let ParentMode::Mode(mode) = &b.parent_mode else { panic!("C4 parent reference"); };
        assert_eq!(mode.path_id, id);
        assert!(b.object.settings.trigger.is_none());
        assert!(b.refusal.as_ref().unwrap().contains("per_instance_mode_cast_host"));
        assert!(b.implementation_index.is_none());
    }
    let legacy = load(131072 | 2097152);

    assert_eq!(131072 & 2097152, 0);
}
