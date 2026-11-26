//! Preserve actual predefined compilation refusals until alias activation.
use crate::backend::Mech;
use crate::battle::{Battle, BattleOpts};
use crate::data::{Cell, Level};
use crate::event::NullSink;
use crate::fp::Fp;
use crate::systems::scheduler::Entry;

const LEVEL: &str = "Obt/Roguelike/RO4/level_rogue4_1-3";
const ALIAS: &str = "trap_760_skztzs#3";

fn battle(level: &str, topic: &str, opts: BattleOpts) -> Battle<NullSink> {
    let d = crate::c10e_tests::data().expect("real gamedata required");
    Battle::new_with(
        d,
        &crate::c13_tests::level_snap(level, topic),
        NullSink,
        false,
        opts,
    )
    .unwrap()
}

fn refused_battle() -> Battle<NullSink> {
    battle(LEVEL, "rogue_4", BattleOpts::default())
}

fn hidden_hub() -> (Battle<NullSink>, String) {
    let mut b = battle(
        "Obt/Roguelike/RO5/level_rogue5_1-1",
        "rogue_5",
        BattleOpts::default(),
    );
    let mut s = b
        .predefined_spawns
        .iter()
        .find(|s| s.inst.key == "trap_251_buftrp")
        .expect("source-compiled hub")
        .clone();
    s.inst.alias = "g3b_hidden_hub_control".into();
    s.inst.hidden = true;
    s.inst.executed = false;
    let alias = s.inst.alias.clone();
    b.level.predefined.push(s.inst.clone());
    b.predefined_spawns.push(s);
    (b, alias)
}

#[test]
fn actual_hidden_compile_refusal_survives_without_an_opening_entity() {
    let d = crate::c10e_tests::data().expect("real gamedata required");
    let original = Level::load(d, &crate::c13_tests::level_snap(LEVEL, "rogue_4")).unwrap();
    let original = original
        .predefined
        .iter()
        .find(|p| p.alias == ALIAS)
        .expect("exact native alias");
    assert!(original.hidden && original.creation_refusal.is_none());
    let mut b = refused_battle();
    let inst = b
        .level
        .predefined
        .iter()
        .find(|p| p.alias == ALIAS)
        .unwrap();
    assert_eq!(inst.raw, original.raw);
    assert_eq!(inst.key, "trap_760_skztzs");
    assert!(inst.hidden && !inst.executed);
    let cause = inst
        .creation_refusal
        .clone()
        .expect("actual source compilation must refuse this prefab");
    assert!(!cause.is_empty());
    assert!(!b.predefined_spawns.iter().any(|s| s.inst.alias == ALIAS));
    let before = b.world.len();
    let refusals = b.refused.clone();
    let error = b.try_activate_predefined(ALIAS).unwrap_err();
    assert!(
        error.contains("unsupported creation dependency") && error.contains(&cause),
        "{error}"
    );
    assert!(!error.contains("missing declaration"), "{error}");
    assert_eq!(b.world.len(), before);
    assert_eq!(
        b.refused, refusals,
        "the Result API leaves refusal emission to its caller"
    );
}

#[test]
fn scheduler_activation_keeps_the_exact_alias_and_original_compile_cause() {
    let mut b = refused_battle();
    let cause = b
        .level
        .predefined
        .iter()
        .find(|p| p.alias == ALIAS)
        .unwrap()
        .creation_refusal
        .clone()
        .unwrap();
    let (wave, frag, action) = b
        .level
        .waves
        .iter()
        .enumerate()
        .flat_map(|(w, wave)| {
            wave.fragments
                .iter()
                .enumerate()
                .flat_map(move |(f, frag)| {
                    frag.actions
                        .iter()
                        .enumerate()
                        .filter(|(_, a)| a.ty == 6 && a.key == ALIAS)
                        .map(move |(a, _)| (w, f, a))
                })
        })
        .next()
        .expect("real ACTIVATE_PREDEFINED action");
    let before = (
        b.world.len(),
        b.killed,
        b.sched.wave_live,
        b.frame,
        b.play_time,
    );
    b.execute_action(Entry {
        wave_start: None,
        time: Fp::ZERO,
        frag_start: Fp::ZERO,
        wave,
        frag,
        action,
        k: 0,
    });
    assert!(
        b.refused
            .iter()
            .any(|(m, detail)| *m == Mech::ActionActivatePredefined
                && detail.contains(ALIAS)
                && detail.contains(&cause)
                && !detail.contains("missing declaration")),
        "{:?}",
        b.refused
    );
    assert_eq!(
        (
            b.world.len(),
            b.killed,
            b.sched.wave_live,
            b.frame,
            b.play_time
        ),
        before
    );
}

#[test]
fn branch_activation_propagates_the_same_original_compile_cause() {
    let mut b = refused_battle();
    let cause = b
        .level
        .predefined
        .iter()
        .find(|p| p.alias == ALIAS)
        .unwrap()
        .creation_refusal
        .clone()
        .unwrap();
    let d = crate::c10e_tests::data().unwrap();
    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(d.level_path(LEVEL)).unwrap()).unwrap();
    let action = raw["waves"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|w| w["fragments"].as_array().unwrap())
        .flat_map(|f| f["actions"].as_array().unwrap())
        .find(|a| a["actionType"] == 6 && a["key"] == ALIAS)
        .unwrap()
        .clone();
    let groups: Vec<String> = action["hiddenGroup"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .into_iter()
        .collect();
    let branches = serde_json::json!({"hidden_refusal_control": {"phases": [{"preDelay": 0.0, "actions": [action]}]}});
    b.branch_runtime =
        crate::branch_runtime::BranchRuntime::new(&branches, &serde_json::Value::Null, &groups)
            .unwrap();
    let before = (b.world.len(), b.killed, b.sched.wave_live);
    assert!(b.move_next_level_branch(&crate::branch_runtime::BranchOp {
        id: "hidden_refusal_control".into(),
        is_loop: false,
        max_valid_enemy_count: -1
    }));
    b.phase_branches();
    assert!(
        b.refused
            .iter()
            .any(|(m, detail)| *m == Mech::ActionActivatePredefined
                && detail.contains("hidden_refusal_control")
                && detail.contains(ALIAS)
                && detail.contains(&cause)),
        "{:?}",
        b.refused
    );
    assert_eq!((b.world.len(), b.killed, b.sched.wave_live), before);
}

#[test]
fn nonexistent_alias_is_distinct_from_an_unsupported_declaration() {
    let mut b = refused_battle();
    let before = (b.world.len(), b.refused.clone());
    let error = b
        .try_activate_predefined("trap_760_skztzs#nonexistent")
        .unwrap_err();
    assert!(
        error.contains("missing declaration") && !error.contains("unsupported creation dependency"),
        "{error}"
    );
    assert!(!b.activate_predefined("trap_760_skztzs#nonexistent"));
    assert_eq!((b.world.len(), b.refused), before);
}

#[test]
fn lifecycle_rollback_is_explicit_even_for_a_real_declared_alias() {
    let mut b = battle(
        LEVEL,
        "rogue_4",
        BattleOpts {

            ..Default::default()
        },
    );
    assert!(b.level.predefined.iter().any(|p| p.alias == ALIAS));
    let before = b.world.len();
    let error = b.try_activate_predefined(ALIAS).unwrap_err();
    assert!(
        error.contains("lifecycle disabled") && !error.contains("missing declaration"),
        "{error}"
    );
    assert!(!b.activate_predefined(ALIAS));
    assert_eq!(b.world.len(), before);
}

#[test]
fn an_existing_declaration_without_a_compiled_spawn_is_not_success() {
    let (mut b, alias) = hidden_hub();
    b.predefined_spawns.retain(|s| s.inst.alias != alias);
    let before = b.world.len();
    let error = b.try_activate_predefined(&alias).unwrap_err();
    assert!(
        error.contains("compiled creation plan missing") && !error.contains("missing declaration"),
        "{error}"
    );
    assert_eq!(b.world.len(), before);
}

#[test]
fn source_compiled_hidden_hub_activates_through_result_and_legacy_bool_apis() {
    let (mut b, alias) = hidden_hub();
    let before = (b.world.len(), b.killed, b.sched.wave_live);
    b.try_activate_predefined(&alias).unwrap();
    assert_eq!(b.world.len(), before.0 + 1);
    assert_eq!((b.killed, b.sched.wave_live), (before.1, before.2));
    assert!(b.activate_predefined(&alias));
    assert_eq!(b.world.len(), before.0 + 2);
    assert_eq!((b.killed, b.sched.wave_live), (before.1, before.2));
}

#[test]
fn out_of_map_rows_and_columns_refuse_before_flat_indexing() {
    let (mut b, alias) = hidden_hub();
    let before = (b.world.len(), b.world.alive.clone());
    // col == width previously aliases the next row despite a valid flat index.
    for cell in [
        Cell { row: -1, col: 0 },
        Cell { row: 0, col: -1 },
        Cell {
            row: b.level.height,
            col: 0,
        },
        Cell {
            row: 0,
            col: b.level.width,
        },
    ] {
        b.level
            .predefined
            .iter_mut()
            .find(|p| p.alias == alias)
            .unwrap()
            .cell = cell;
        b.predefined_spawns
            .iter_mut()
            .find(|s| s.inst.alias == alias)
            .unwrap()
            .inst
            .cell = cell;
        let error = b.try_activate_predefined(&alias).unwrap_err();
        assert!(
            error.contains("outside map")
                && error.contains(&format!("row {} col {}", cell.row, cell.col)),
            "{error}"
        );
        assert_eq!((b.world.len(), &b.world.alive), (before.0, &before.1));
    }
}

#[test]
fn a_spawn_that_creates_no_unit_cannot_report_success() {
    let (mut b, alias) = hidden_hub();
    b.op_at_cell.clear();
    let before = b.world.len();
    let error = b.try_activate_predefined(&alias).unwrap_err();
    assert!(error.contains("construction created no unit"), "{error}");
    assert_eq!(b.world.len(), before);
}

#[test]
fn replanning_a_supported_declaration_clears_an_old_runtime_refusal() {
    let d = crate::c10e_tests::data().expect("real gamedata required");
    let mut level = Level::load(
        d,
        &crate::c13_tests::level_snap("Obt/Roguelike/RO5/level_rogue5_1-1", "rogue_5"),
    )
    .unwrap();
    let inst = level
        .predefined
        .iter_mut()
        .find(|p| p.key == "trap_251_buftrp")
        .unwrap();
    inst.creation_refusal = Some("stale runtime refusal control".into());
    let alias = inst.alias.clone();
    let mut ops = Vec::new();
    let spawns = crate::predefined::plan(d, &mut level, &mut ops);
    assert!(level
        .predefined
        .iter()
        .find(|p| p.alias == alias)
        .unwrap()
        .creation_refusal
        .is_none());
    assert!(spawns.iter().any(|s| s.inst.alias == alias));
}
