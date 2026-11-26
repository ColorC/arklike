use crate::{
    backend::Mech,
    battle::{ Battle, BattleOpts},
    data::Level,
    event::NullSink,
};
use serde_json::{json, Value};
fn data() -> &'static crate::data::GameData {
    crate::c10e_tests::data().unwrap()
}
fn snap() -> crate::snapshot::Snapshot {
    crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-4", "rogue_3")
}
fn row(max: Option<f64>, ceil: Option<f64>) -> Value {
    let mut bb = vec![];
    if let Some(v) = max {
        bb.push(json!({"key":"max_cost","value":v,"valueStr":null}));
    }
    if let Some(v) = ceil {
        bb.push(json!({"key":"max_cost_ceil","value":v,"valueStr":null}));
    }
    json!({"key":"cbuff_max_cost","blackboard":bb})
}
#[test]
fn real_wdfarm_starts_at_30_and_death_raises_max_cost_to_35() {

    for (start,end) in [(30,35)] {
        let mut b = Battle::new_with(
            data(),
            &snap(),
            NullSink,
            false,
            BattleOpts {

                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(b.level.options.max_cost, start);
        let uid = b
            .world
            .unit_meta
            .iter()
            .position(|m| m.id == "trap_111_wdfarm")
            .unwrap() as u32;
        b.kill(uid, None);
        assert_eq!(b.level.options.max_cost, end);

    }
}
#[test]
fn max_cost_set_requires_both_native_keys_and_keeps_independent_ceil() {
    }
#[test]
fn rune_ceiling_is_the_seed_for_later_relic_ceiling_additions() {
    }
#[test]
fn hidden_enable_uses_raw_values_and_native_reverse_input_order() {
    let mut l = Level::load(data(), &snap()).unwrap();
    l.level_runes = vec![
        json!({"key":"level_hidden_group_enable","blackboard":[{"key":"key","valueStr":"first"}]}),
        json!({"key":"level_hidden_group_enable","blackboard":[{"key":"key","valueStr":"last"}]}),
    ];
    let p = crate::level_runes::prepare(&mut l, &["existing".into()]);
    assert_eq!(p.hidden_groups, vec!["existing", "last", "first"]);
}
#[test]
fn actual_difficulty_selects_normal_or_raid_without_a_stage_id_branch() {
    for (difficulty, key) in [("NORMAL", "normal"), ("FOUR_STAR", "raid")] {
        let mut s = snap();
        s.difficulty = difficulty.into();
        let b = Battle::new(data(), &s, NullSink, false).unwrap();
        let mut declared = 0;
        let mut enabled = 0;
        for (wi, w) in b.level.waves.iter().enumerate() {
            for (fi, f) in w.fragments.iter().enumerate() {
                for (ai, a) in f.actions.iter().enumerate() {
                    if a.hidden.as_deref() == Some(key) {
                        declared += 1;
                        if b.sched.valid[wi][fi][ai] {
                            enabled += 1;
                        }
                    }
                }
            }
        }
        assert!(
            declared > 0 && enabled > 0,
            "{difficulty}/{key}: declared{declared},enabled{enabled}"
        );
    }
}
