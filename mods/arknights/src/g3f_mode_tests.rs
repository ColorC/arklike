//! native current/default mode contracts, executed on real Battle units.
use crate::battle::{ Battle, BattleOpts};
use crate::event::NullSink;
use crate::nodes::{Op, Role};
use crate::systems::nodes::Ctx;
use serde_json::json;

fn enemy() -> (Battle<NullSink>, u32) {
    let data = crate::c10e_tests::data().expect("mode regressions require canonical gamedata");
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-1", "rogue_3");
    let mut b = Battle::new_with(data, &snap, NullSink, false, BattleOpts::default()).unwrap();
    for _ in 0..36000 {
        b.tick();
        if let Some(&u) = b.live_enemies.first() { return (b, u); }
    }
    panic!("mode regression stage did not spawn an enemy");
}

#[test]
fn g3f_mode_absent_current_is_minus_one_and_invalid_target_is_false() {
    let (mut b, u) = enemy();
    let cx = Ctx { target: Some(u), ..Default::default() };
    let check = |mode| Op::CheckCurMode { at: Role::Target, mode };
    assert!(b.world.comp[u as usize].as_ref().unwrap().mode_present,
        "native _modes must produce current state even without component abilities");
    b.world.comp[u as usize].as_mut().unwrap().mode_present = false;
    assert!(b.run_list(&cx, &[check(-1)]));
    assert!(!b.run_list(&cx, &[check(0)]));
    assert!(!b.run_list(&Ctx::default(), &[check(-1)]));
    b.world.comp[u as usize] = None;
    assert!(!b.run_list(&cx, &[check(-1)]), "unextracted state is unknown, not a known null currentMode");

    assert!(b.run_list(&cx, &[check(0)]));
}

#[test]
fn g3f_mode_real_root_talent_produces_initial_current_mode() {
    let data = crate::c10e_tests::data().expect("canonical data");
    let sc = crate::c10o_tests::top(data, "char_437_mizuki", 1);
    assert_eq!(data.operator(&sc).unwrap().default_mode_index, Some(1));
    let (b, uid) = crate::c10o_tests::field(data, sc, 0);
    assert_eq!(b.node_current_mode_index(uid), Some(1));
}

#[test]
fn g3f_mode_native_candidate_range_and_legacy_compile_are_preserved() {
    let data = crate::c10e_tests::data().expect("mode regressions require canonical gamedata");
    let sc = crate::c10o_tests::top(data, "char_121_lava", 0);
    // This root Talent requests index 1 but the prefab has one mode.
    let mut c = data.character_table[&sc.char_id].clone();
    c["skills"] = json!([]); // controlled native hasSkill=false branch
    assert_eq!(crate::mode_data::operator_default(&c, &sc, &data.skill_table).unwrap(), 0);
    // The whole BasicSkill scalar leaf now includes its authored -1 field,
    // despite this skill not entering the standard CastSkill compiler.
    let operator = data.operator(&sc).unwrap();
    assert_eq!(operator.default_mode_index, Some(0));
    let skill = operator.skill.as_ref().unwrap();
    assert_eq!(skill.prefab_id.as_deref(), Some("skcom_attack_speed_up"), "resource identity is the actual selected level.prefabId");
    assert!(skill.recover_sp_when_affecting().is_some(), "SP scalar uses the same physical prefab identity");
    let original = &data.character_table[&sc.char_id];
    let real_sid = original["skills"][sc.skill_index]["skillId"].as_str().unwrap();
    let mut skills = data.skill_table.clone();
    skills[real_sid]["levels"][sc.main_skill_lvl-1]["prefabId"] = json!("");
    assert_eq!(crate::mode_data::operator_default(original, &sc, &skills).unwrap(), 0, "known invalid prefab creates no native skill provider");
    assert!(crate::skill::compile_for(&skills, real_sid, sc.main_skill_lvl, Some(&sc.char_id)).is_none());
    skills[real_sid]["levels"][sc.main_skill_lvl-1].as_object_mut().unwrap().remove("prefabId");
    assert!(crate::mode_data::operator_default(original, &sc, &skills).is_err(), "unextracted field is not native no-skill");

    // cannot revert its identity while another native consumer is enabled.
    let group = 8 | 512 | 128;
    for enabled in [8, 512, 128] {

        let native = data.operator(&sc).unwrap();
        assert_eq!(native.skill.as_ref().unwrap().prefab_id.as_deref(), Some("skcom_attack_speed_up"));
        assert!(!matches!(native.skill.as_ref().unwrap().family, crate::skill::Family::Unsupported("no_skill_prefab")));
    }
    {

        let old = data.operator(&sc).unwrap();
        assert_eq!(old.skill.as_ref().unwrap().prefab_id.as_deref(), Some("skcom_attack_speed_up"));
        assert!(matches!(old.skill.as_ref().unwrap().family, crate::skill::Family::Unsupported(_)), "only the fully disabled resource group runs the old skillId entry");
    }
    }

#[test]
fn g3f_mode_unknown_host_cannot_pass_null_mode_check() {
    let (mut b, u) = enemy();
    let cx = Ctx { target: Some(u), ..Default::default() };
    let state = b.world.comp[u as usize].as_mut().unwrap();
    state.mode_known = false;
    state.mode_present = false;
    assert_eq!(b.node_current_mode_index(u), None);
    assert!(!b.run_list(&cx, &[Op::CheckCurMode { at: Role::Target, mode: -1 }]));
    assert!(b.refused.iter().any(|(_,why)| why.contains("known current-mode producer")));
}
