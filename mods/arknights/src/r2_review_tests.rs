//! M1 review round 2 (compare runs, 2026-11-01) regression tests.
use crate::buff::{AddOutcome, BuffStore, SourceKind};
use crate::prefab::PrefabBuff;

fn sbell2_like(key: &str, override_key: &str, mods: Vec<(i64, i64, f64, bool)>, flag: f64) -> PrefabBuff {
    PrefabBuff {
        key: key.into(),
        template: "empty".into(),
        override_on_event_priority: Some(false),
        on_event_priority: Some(serde_json::json!(0)),
        life_type: 2,
        override_key: override_key.into(),
        mods,
        bb: vec![("priority_flag".into(), flag, None)],
        priority_bb_keys: vec!["priority_flag".into()],
        // the serialized defaults (derive(Default) would give 0)
        max_stack: 1,
        max_valid_stack: -1,
        ..Default::default()
    }
}

/// Buff._CalculatePriority: an auto priority with
/// priorityBBKeys is RoundToInt(1000 x sum |bb(k)|), not the modifier sum;
/// a fixed priority (>= 0) is taken as is.
#[test]
fn buff_priority_reads_priority_bb_keys_and_fixed_values() {
    let none = |_: &str| None;
    let trait_ = crate::component::bind_buff(&sbell2_like("sbell2_trait", "sbell2_trait", vec![(2, 1, 1.0, false), (3, 0, 20.0, false)], 0.0), &none, false, true).unwrap().unwrap();
    assert_eq!(trait_.priority, 0);
    let over = crate::component::bind_buff(&sbell2_like("sbell2_trait_override", "sbell2_trait", Vec::new(), 1.0), &none, false, true).unwrap().unwrap();
    assert_eq!(over.priority, 1000);
    let mut neg = sbell2_like("neg", "neg", Vec::new(), -2.5);
    neg.priority_bb_keys.push("missing".into());
    assert_eq!(crate::component::bind_buff(&neg, &none, false, true).unwrap().unwrap().priority, 2500);
    let mut fixed = sbell2_like("fixed", "fixed", Vec::new(), 3.0);
    fixed.priority = Some(7);
    assert_eq!(crate::component::bind_buff(&fixed, &none, false, true).unwrap().unwrap().priority, 7);
    let mut auto = sbell2_like("auto", "auto", vec![(2, 1, 1.0, false)], 3.0);
    auto.priority_bb_keys.clear();
    assert_eq!(crate::component::bind_buff(&auto, &none, false, true).unwrap().unwrap().priority, -1);
    // native projection: priority -1 stays auto, keys kept
    let p = crate::prefab::buff_of(&serde_json::json!({"buffKey":"x","templateKey":"empty","priority":-1,"priorityBBKeys":["priority_flag"]}));
    assert_eq!((p.priority, p.priority_bb_keys.clone()), (None, vec!["priority_flag".to_string()]));
    assert_eq!(crate::prefab::buff_of(&serde_json::json!({"buffKey":"x","priority":0})).priority, Some(0));
}

/// The S2 override (priority_flag 1 -> 1000) takes the sbell2_trait group
/// from the trait (priority_flag 0 -> 0) although the trait's modifier sum
/// is larger, and the trait comes back when the override finishes.
#[test]
fn sbell2_trait_override_wins_the_default_group() {
    let none = |_: &str| None;
    let mut programs = Vec::new();
    let trait_ = crate::component::bind_buff(&sbell2_like("sbell2_trait", "sbell2_trait", vec![(2, 1, 1.0, false), (3, 0, 20.0, false)], 0.0), &none, false, true).unwrap().unwrap();
    let over = crate::component::bind_buff(&sbell2_like("sbell2_trait_override", "sbell2_trait", Vec::new(), 1.0), &none, false, true).unwrap().unwrap();
    let mut st = BuffStore::default();
    let a = st.register(crate::systems::components::spec_of(&trait_, SourceKind::Talent, &mut programs));
    let b = st.register(crate::systems::components::spec_of(&over, SourceKind::Skill, &mut programs));
    let AddOutcome::New { uid: u1, enabled: true, .. } = st.add(a, 0, None) else { panic!("trait first") };
    assert_eq!(st.owner_mods(0).count(), trait_.mods.len());
    let AddOutcome::New { uid: u2, enabled, suppressed, .. } = st.add(b, 0, None) else { panic!("override") };
    assert!(enabled);
    assert_eq!(suppressed, vec![u1]);
    assert_eq!(st.owner_mods(0).count(), 0);
    assert_eq!(st.finish(u2), Some(u1));
    assert!(st.insts[u1 as usize].enabled && !st.insts[u2 as usize].enabled);
    assert_eq!(st.owner_mods(0).count(), trait_.mods.len());
}

/// AbilityParallelGroup (DoAttach ) is a known class now: the
/// sbell2 talent 1 group no longer refuses as an unknown class; the talent
/// still refuses on its tile-listener child (Sbell2AttachListenerToTileAbility,
/// a client-specific class with no M1 tile-listener host).
#[test]
fn sbell2_talent_group_refuses_on_the_tile_listener_child() {
    let cand = serde_json::json!({"prefabKey": "1", "blackboard": [
        {"key": "interval", "value": 7.5}, {"key": "max_cast_cnt", "value": 5.0}, {"key": "move_speed", "value": -0.1},
        {"key": "talent_magic_scale", "value": 0.5}, {"key": "first_snow", "value": 0.0}]});
    let e = crate::opcomp::compile_talent(&cand, "char_1046_sbell2", 0, None).expect("talent object").err().expect("still refused");
    assert!(!e.contains("AbilityParallelGroup AbilityParallelGroup") && !e.contains("(AbilityParallelGroup)"), "{e}");
    assert!(e.contains("Talents/1/SnowAccumulation"), "{e}");
}

fn sbell2_s2_level() -> serde_json::Value {
    serde_json::json!({
        "prefabId": "skchr_sbell2_2", "skillType": 2, "durationType": 0, "duration": -1.0,
        "spData": {"spType": 1, "spCost": 45, "initSp": 0, "increment": 1.0, "maxChargeTime": 1},
        "description": "",
        "blackboard": [
            {"key": "attack@atk_scale_s2", "value": 3.8}, {"key": "talent@s2_magic_scale", "value": 0.2},
            {"key": "talent@max_cast_tile_count", "value": 20.0}, {"key": "talent@cold", "value": 5.0},
            {"key": "talent@token_key", "value": 0.0, "valueStr": "token_10058_sbell2_icetgt"}]})
}

/// skchr_sbell2_2 (CastSkillWithSuspendable + ActiveBuffAbility +
/// BuffDuringSkill) compiles: the switch into mode 1 (S2), the S2 mode
/// attack's `_atkScaleKey` atk_scale_s2 = 3.8, the BuffDuringSkill buffs with
/// sbell2_trait_override at priority 1000, the discard buffs bound (not run),
/// and the talent@ keys handed on to the talent.
#[test]
fn sbell2_s2_prefab_compiles() {
    let p = crate::opskill::compile(Some("char_1046_sbell2"), "skchr_sbell2_2", &sbell2_s2_level()).expect("prefab shape").expect("compiles");
    assert_eq!(p.mode.as_ref().map(|m| (m.0, m.1.as_str())), Some((1, "S2")));
    assert!(p.infinite);
    let am = p.attack.expect("attack blackboard");
    assert!((am.scale.to_f64() - 3.8).abs() < 1e-6, "{}", am.scale.to_f64());
    let over = p.skill_start.iter().find(|b| b.key == "sbell2_trait_override").expect("override buff");
    assert_eq!((over.priority, over.override_key.as_str()), (1000, "sbell2_trait"));
    assert_eq!(p.discard.as_ref().map(|d| d.len()), Some(1));
    let mut keys = p.talent_keys.clone();
    keys.sort();
    assert_eq!(keys, ["talent@cold", "talent@max_cast_tile_count", "talent@s2_magic_scale", "talent@token_key"]);
    // an attack@ key the S2 attack does not read refuses
    let mut lv = sbell2_s2_level();
    lv["blackboard"][0]["key"] = serde_json::json!("attack@atk_scale");
    let e = crate::opskill::compile(Some("char_1046_sbell2"), "skchr_sbell2_2", &lv).unwrap().unwrap_err();
    assert!(e.contains("attack blackboard key atk_scale"), "{e}");
}

/// T21b restores the shared native flag31 / DEF_PENETRATE execution chain.
#[test]
fn blkkgt_talent2_binds_the_actual_derived_penetration_buff() {
    let cand = serde_json::json!({"prefabKey": "2", "blackboard": [{"key": "def_penetrate", "value": 0.25}]});
    let p = crate::opcomp::compile_talent(&cand, "char_4116_blkkgt", 1, None).expect("talent object").expect("shared penetration Host");
    assert!(!p.abilities.is_empty());
}

/// ansel talent 1: the refusal names the normal-attack reader of attack@prob.
#[test]
fn ansel_talent_refusal_names_the_attack_reader() {
    let cand = serde_json::json!({"prefabKey": "1", "blackboard": [{"key": "attack@prob", "value": 0.07}]});
    let e = crate::opcomp::compile_talent(&cand, "char_212_ansel", 0, None).expect("talent object").err().expect("refused");
    assert!(e.contains("attack@prob") && e.contains("normal attack"), "{e}");
}

/// The skills whose prefab shape the R2 extractor now admits
/// (CastSkillWithSuspendable / BuffDuringSkill): each either compiles or
/// refuses with a named reason (listed with --nocapture).
#[test]
fn r2_admitted_skill_shapes_compile_or_name_a_reason() {
    let root = crate::default_gamedata(&crate::repo_root());
    if !root.join("excel/skill_table.json").is_file() {
        return;
    }
    let data = crate::data::GameData::load(&root).expect("gamedata");
    let ids = [("char_1050_chen3", "skchr_chen3_1"), ("char_4228_closur", "skchr_closur_3"), ("char_4046_ebnhlz", "skchr_ebnhlz_3"), ("char_4064_mlynar", "skchr_mlynar_2"),
        ("char_300_phenxi", "skchr_phenxi_3"), ("char_492_quercu", "skchr_quercu_1"), ("char_1046_sbell2", "skchr_sbell2_2"), ("char_1046_sbell2", "skchr_sbell2_3"),
        ("char_489_serum", "skchr_serum_2"), ("char_486_takila", "skchr_takila_2"), ("char_4081_warmy", "skchr_warmy_2")];
    for (ch, sid) in ids {
        let levels = data.skill_table[sid]["levels"].as_array().map(|a| a.len()).unwrap_or(0);
        let d = crate::skill::compile_for(&data.skill_table, sid, levels, Some(ch)).expect("skill level");
        eprintln!("R2 {ch} {sid}: {} {:?}", d.family.label(), d.refusal);
        assert!(d.family.supported() || d.refusal.as_deref().is_some_and(|r| !r.is_empty()), "{sid}");
        if sid == "skchr_sbell2_2" {
            assert!(d.family.supported(), "{:?}", d.refusal);
        }
    }
}
