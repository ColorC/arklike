//! Original level Rune rows and independent attribute/writeback controls.
use crate::attributes::Attr;
use crate::character_runes::{read_attribute, write_attribute, CharacterMeta, RunePlan};
use crate::data::OperatorTemplate;
use crate::fp::Fp;
use crate::snapshot::SquadChar;
use serde_json::{json, Value};

fn data() -> &'static crate::data::GameData {
    crate::c10e_tests::data().expect("real gamedata required")
}

fn template(id: &str) -> OperatorTemplate {
    data()
        .operator(&SquadChar {
            char_id: id.into(),
            evolve_phase: 0,
            level: 1,
            main_skill_lvl: 1,
            skill_index: 0,
            potential_rank: 0,
            favor_point: 0,
            current_equip: None,
            battle_attributes: None,
        })
        .unwrap()
}

fn meta(id: &str) -> CharacterMeta {
    CharacterMeta::from_table(id, &data().character_table[id]).unwrap()
}

fn farm_rows() -> Vec<Value> {
    let raw: Value = serde_json::from_str(
        &std::fs::read_to_string(data().level_path("Obt/Roguelike/RO3/level_rogue3_2-6")).unwrap(),
    )
    .unwrap();
    raw["runes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| {
            r["difficultyMask"].as_u64().unwrap() & 1 != 0
                && r["key"].as_str().unwrap().starts_with("char_")
        })
        .cloned()
        .collect()
}

fn row(scale: f64) -> Value {
    json!({"key":"char_attribute_mul","difficultyMask":15,"professionMask":1023,"buildableMask":3,"blackboard":[{"key":"max_hp","value":scale,"valueStr":null}]})
}

#[test]
fn real_farm_level_rune_multiplies_the_original_table_attributes() {
    let rows = farm_rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["blackboard"][0]["value"], 1.5);
    let original = rows.clone();
    let plan = RunePlan::compile(&rows);
    assert!(plan.refused.is_empty(), "{:?}", plan.refused);
    assert!(plan.is_supported_key("char_attribute_mul"));
    let mut t = template("trap_008_farm");
    assert_eq!((t.max_hp, t.def), (Fp::from_int(5000), Fp::from_int(100)));
    plan.apply_attributes(&meta(&t.char_id), &mut t).unwrap();
    assert_eq!((t.max_hp, t.def), (Fp::from_int(7500), Fp::from_int(150)));
    assert_eq!(rows, original);
}

#[test]
fn exact_native_id_filter_does_not_modify_another_predefined_character() {

    let plan = RunePlan::compile(&farm_rows());
    let mut t = template("trap_251_buftrp");
    let before = (t.max_hp, t.atk, t.def, t.res, t.cost);
    assert!(plan.apply_attributes(&meta(&t.char_id), &mut t).unwrap_err().contains("culture comparison Host unresolved"));
    assert_eq!((t.max_hp, t.atk, t.def, t.res, t.cost), before);
}

#[test]
fn profession_masks_cover_token_and_trap_without_an_id_special_case() {
    let plan = RunePlan::compile(&[row(2.0)]);
    for profession in ["TOKEN", "TRAP"] {
        let m = CharacterMeta::from_table(
            "control",
            &json!({"profession":profession,"position":"NONE"}),
        )
        .unwrap();
        let mut t = template("trap_008_farm");
        plan.apply_attributes(&m, &mut t).unwrap();
        assert_eq!(t.max_hp, Fp::from_int(10000));
    }
}

#[test]
fn zero_profession_mask_rejects_and_none_position_is_a_subset() {
    let mut r = row(2.0);
    r["professionMask"] = json!(0);
    let mut t = template("trap_008_farm");
    RunePlan::compile(&[r.clone()])
        .apply_attributes(&meta(&t.char_id), &mut t)
        .unwrap();
    assert_eq!(t.max_hp, Fp::from_int(5000));
    r["professionMask"] = json!(256);
    r["buildableMask"] = json!(1);
    RunePlan::compile(&[r.clone()])
        .apply_attributes(&meta(&t.char_id), &mut t)
        .unwrap();
    assert_eq!(t.max_hp, Fp::from_int(10000));
    let ranged =
        CharacterMeta::from_table("control", &json!({"profession":"TRAP","position":"RANGED"}))
            .unwrap();
    RunePlan::compile(&[r])
        .apply_attributes(&ranged, &mut t)
        .unwrap();
    assert_eq!(t.max_hp, Fp::from_int(10000));
}

#[test]
fn character_id_matching_refuses_an_unhosted_native_ignore_case_branch() {

    let mut r = row(2.0);
    r["blackboard"]
        .as_array_mut()
        .unwrap()
        .push(json!({"key":"char","value":0.0,"valueStr":"TRAP_008_FARM"}));
    let mut t = template("trap_008_farm");
    assert!(RunePlan::compile(&[r]).apply_attributes(&meta(&t.char_id), &mut t)
        .unwrap_err().contains("culture comparison Host unresolved"));
    assert_eq!(t.max_hp, Fp::from_int(5000));
}

#[test]
fn captured_battle_character_data_is_not_multiplied_again() {
    let mut t = template("trap_008_farm");
    t.battle_attrs = true;
    t.max_hp = Fp::from_int(7500);
    t.def = Fp::from_int(150);
    RunePlan::compile(&farm_rows())
        .apply_attributes(&meta(&t.char_id), &mut t)
        .unwrap();
    assert_eq!((t.max_hp, t.def), (Fp::from_int(7500), Fp::from_int(150)));
}

#[test]
fn every_same_key_row_must_be_supported_before_removing_its_load_refusal() {
    let mut unsupported = row(1.5);
    unsupported["blackboard"]
        .as_array_mut()
        .unwrap()
        .push(json!({"key":"group","value":0.0,"valueStr":"control"}));
    let plan = RunePlan::compile(&[row(2.0), unsupported]);
    assert!(!plan.is_supported_key("char_attribute_mul"));
    assert!(
        plan.refused
            .iter()
            .any(|e| e.contains("group") && e.contains("row 1")),
        "{:?}",
        plan.refused
    );
    let mut t = template("trap_008_farm");
    assert!(plan.apply_attributes(&meta(&t.char_id), &mut t).is_err());
    assert_eq!(
        t.max_hp,
        Fp::from_int(5000),
        "unsupported later row must not leave a partial attribute update"
    );
}

#[test]
fn unknown_native_attribute_storage_refuses_without_changing_the_template() {
    let mut r = row(2.0);
    r["blackboard"]
        .as_array_mut()
        .unwrap()
        .push(json!({"key":"move_speed","value":2.0,"valueStr":null}));
    let plan = RunePlan::compile(&[r]);
    assert!(plan.refused.iter().any(|e| e.contains("move_speed")));
    let mut t = template("trap_008_farm");
    assert!(plan.apply_attributes(&meta(&t.char_id), &mut t).is_err());
    assert_eq!(t.max_hp, Fp::from_int(5000));
    assert!(read_attribute(&t, Attr::MoveSpeed).is_err());
}

#[test]
fn skill_runes_remain_explicitly_refused_and_do_not_rewrite_skill_input() {
    for key in ["char_skill_cd_add", "char_skill_range_assign"] {
        let mut r = row(1.3);
        r["key"] = json!(key);
        let plan = RunePlan::compile(&[r]);
        assert!(!plan.is_supported_key(key));
        assert!(plan.refused.iter().any(|e| e.contains(key)));
        let mut skill = json!({"spData":{"spCost":10},"blackboard":[{"key":"cost","value":1.0}]});
        let original = skill.clone();
        let error = plan
            .preprocess_skill_level(&meta("trap_008_farm"), &mut skill)
            .unwrap_err();
        assert!(error.contains(key), "{error}");
        assert_eq!(skill, original);
    }
}

#[test]
fn sequential_integer_writeback_preserves_each_rune_boundary() {
    let mut forward = template("trap_008_farm");
    forward.max_hp = Fp::from_int(2);
    let m = meta(&forward.char_id);
    RunePlan::compile(&[row(1.25), row(1.5)])
        .apply_attributes(&m, &mut forward)
        .unwrap();
    assert_eq!(forward.max_hp, Fp::from_int(4));
    let mut reverse = template("trap_008_farm");
    reverse.max_hp = Fp::from_int(2);
    RunePlan::compile(&[row(1.5), row(1.25)])
        .apply_attributes(&m, &mut reverse)
        .unwrap();
    assert_eq!(reverse.max_hp, Fp::from_int(3));
}

#[test]
fn original_integer_and_obscured_float_fields_have_distinct_writeback() {
    let mut t = template("trap_008_farm");
    write_attribute(&mut t, Attr::MaxHp, Fp::from_data(2.5)).unwrap();
    write_attribute(&mut t, Attr::MagicResistance, Fp::from_data(2.5)).unwrap();
    assert_eq!(t.max_hp, Fp::from_int(2));
    assert_eq!(t.res, Fp::from_data(2.5));
    write_attribute(&mut t, Attr::MaxHp, Fp::from_int(-10)).unwrap();
    assert_eq!(t.max_hp, Fp::ONE);
}

#[test]
fn native_preprocessing_is_connected_to_actual_predefined_creation_and_rollback() {
    use crate::backend::Mech;
    use crate::battle::{Battle, BattleOpts};
    use crate::event::NullSink;
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-6", "rogue_3");
    for (legacy, hp, def) in [(0, 7500, 150)] {
        let b = Battle::new_with(
            data(),
            &snap,
            NullSink,
            false,
            BattleOpts {

                ..Default::default()
            },
        )
        .unwrap();
        let u = b
            .world
            .unit_meta
            .iter()
            .position(|m| m.id == "trap_008_farm")
            .expect("actual original prefab is born");
        assert_eq!(b.world.attrs[u].get(Attr::MaxHp), Fp::from_int(hp));
        assert_eq!(b.world.attrs[u].get(Attr::Def), Fp::from_int(def));
        assert_eq!(b.world.hp[u], Fp::from_int(hp));

    }
}

#[test]
fn relic_default_excludes_trap_but_an_explicit_zero_mask_is_unrestricted() {
    use crate::data::Level;
    for (selector, expected) in [(None, 5000), (Some("TRAP"), 6000)] {
        let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-6", "rogue_3");
        let mut level = Level::load(data(), &snap).unwrap();
        let mut row = json!({"key":"char_attribute_mul","blackboard":[{"key":"max_hp","value":0.2,"valueStr":null}]});
        if let Some(p) = selector {
            row["blackboard"]
                .as_array_mut()
                .unwrap()
                .push(json!({"key":"selector.profession","value":0.0,"valueStr":p}));
        }
        let mut ri = snap.roguelike_input.clone();
        ri.relic_buffs.clear();
        ri.extra_buffs.clear();
        ri.outer_buffs = vec![row];
        let mut prep = crate::systems::relics::prepare(&mut level, &mut [], &ri, &[]);
        let mut farm = template("trap_008_farm");
        farm.predefined = true;
        let mut ops = vec![farm];
        crate::systems::relics::prepare_predefined_cards(data(), &mut prep, &mut ops, &[]);
        assert_eq!(ops[0].max_hp, Fp::from_int(expected));
        assert!(
            !prep.entries.iter().any(|e| e.mech.is_some()),
            "{:?}",
            prep.entries
                .iter()
                .filter(|e| e.mech.is_some())
                .map(|e| &e.detail)
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn real_token_card_receives_relic_raw_attributes_without_a_live_buff() {
    use crate::data::Level;
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-6", "rogue_3");
    let mut level = Level::load(data(), &snap).unwrap();
    let mut ri = snap.roguelike_input.clone();
    ri.relic_buffs.clear();
    ri.extra_buffs.clear();
    ri.outer_buffs = vec![
        json!({"key":"char_attribute_mul","blackboard":[{"key":"max_hp","value":0.5,"valueStr":null}]}),
    ];
    let mut prep = crate::systems::relics::prepare(&mut level, &mut [], &ri, &[]);
    let mut token = template("trap_079_allydonq");
    assert_eq!(token.profession, "TOKEN");
    token.predefined = true;
    let expected =
        crate::systems::relics::write_integer_attribute(token.max_hp.mul(Fp::from_f32(1.5)));
    let mut ops = vec![token];
    crate::systems::relics::prepare_predefined_cards(data(), &mut prep, &mut ops, &[]);
    assert_eq!(ops[0].max_hp, Fp::from_int(expected));
    assert!(prep
        .entries
        .iter()
        .any(|e| e.key == "predefined_character_attributes" && e.effect.is_none()));
}

#[test]
fn native_cd_mul_rounds_only_main_sp_cost_and_missing_scale_is_a_native_noop() {
    let make = |scale: Option<f64>| {
        let mut v = json!({"key":"char_skill_cd_mul","difficultyMask":15,"professionMask":1023,"buildableMask":3,"blackboard":[]});
        if let Some(scale) = scale {
            v["blackboard"]
                .as_array_mut()
                .unwrap()
                .push(json!({"key":"scale","value":scale,"valueStr":null}));
        }
        v
    };
    for (cost, scale, expected) in [
        (5, Some(0.5), 2),
        (7, Some(0.5), 4),
        (120, Some(1.3), 156),
        (5, None, 5),
    ] {
        let mut skill = json!({"spData":{"spCost":cost,"initSp":2,"maxChargeTime":3},"duration":20,"blackboard":[{"key":"cost","value":20.0,"valueStr":"keep"}]});
        let before = skill.clone();
        let plan = RunePlan::compile(&[make(scale)]);
        assert!(plan.refused.is_empty());
        plan.preprocess_skill_level(&meta("trap_008_farm"), &mut skill)
            .unwrap();
        assert_eq!(skill["spData"]["spCost"], expected);
        assert_eq!(skill["spData"]["initSp"], 2);
        assert_eq!(skill["spData"]["maxChargeTime"], 3);
        assert_eq!(skill["blackboard"], before["blackboard"]);
        assert_eq!(skill["duration"], before["duration"]);
    }
}

#[test]
fn blackboard_mul_preserves_native_numeric_string_and_missing_key_branches() {
    let r = json!({"key":"char_skill_blackb_mul","difficultyMask":15,"professionMask":1023,"buildableMask":3,"blackboard":[
        {"key":"cost","value":3.0,"valueStr":null},{"key":"string","value":9.0,"valueStr":null},{"key":"missing","value":8.0,"valueStr":null}
    ]});
    let plan = RunePlan::compile(&[r]);
    assert!(plan.refused.is_empty(), "{:?}", plan.refused);
    let mut skill = json!({"spData":{"spCost":120},"blackboard":[
        {"key":"cost","value":20.0,"valueStr":""},{"key":"cost","value":2.0,"valueStr":null},
        {"key":"string","value":4.0,"valueStr":"literal"},{"key":"other","value":7.0,"valueStr":null}
    ]});
    plan.preprocess_skill_level(&meta("trap_008_farm"), &mut skill)
        .unwrap();
    assert_eq!(skill["blackboard"].as_array().unwrap().len(), 4);
    assert_eq!(
        skill["blackboard"][0],
        json!({"key":"cost","value":60.0,"valueStr":null})
    );
    assert_eq!(skill["blackboard"][1]["value"], 6.0);
    assert_eq!(
        skill["blackboard"][2],
        json!({"key":"string","value":4.0,"valueStr":"literal"})
    );
    assert_eq!(skill["blackboard"][3]["value"], 7.0);
    assert_eq!(skill["spData"]["spCost"], 120);
}

#[test]
fn four_star_farm_uses_the_actual_level_skill_runes_and_independent_rollback() {
    use crate::backend::Mech;
    use crate::battle::{Battle, BattleOpts};
    use crate::event::NullSink;
    let mut snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-6", "rogue_3");
    snap.difficulty = "FOUR_STAR".into();
    let source = data().skill_table["sktok_farm"].clone();
    for (legacy, hp, cost, sp) in [(0, 7500, 60, 156)] {
        let b = Battle::new_with(
            data(),
            &snap,
            NullSink,
            false,
            BattleOpts {

                ..Default::default()
            },
        )
        .unwrap();
        let u = b
            .world
            .unit_meta
            .iter()
            .position(|m| m.id == "trap_008_farm")
            .expect("four star original farm must be born");
        let ti = b.world.op[u].as_ref().unwrap().template as usize;
        let skill = b.ops[ti].skill.as_ref().unwrap();
        assert_eq!(b.world.hp[u], Fp::from_int(hp));
        assert_eq!(skill.sp_cost, Fp::from_int(sp));
        assert_eq!(skill.prefab.as_ref().unwrap().required_cost, Some(cost));
        assert!(
            !b.refused
                .iter()
                .any(|(m, k)| *m == Mech::PredefinedToken && k.starts_with("trap_008_farm")),
            "{:?}",
            b.refused
        );
    }
    assert_eq!(source, data().skill_table["sktok_farm"]);
}

#[test]
fn the_same_cd_rune_is_consumed_by_real_squad_skill_compilation() {
    let sc = SquadChar {
        char_id: "char_122_beagle".into(),
        evolve_phase: 0,
        level: 1,
        main_skill_lvl: 1,
        skill_index: 0,
        potential_rank: 0,
        favor_point: 0,
        current_equip: None,
        battle_attributes: None,
    };
    let original = data().operator(&sc).unwrap();
    let cost = original.skill.as_ref().expect("real skill").sp_cost;
    let rule = json!({"key":"char_skill_cd_mul","difficultyMask":15,"professionMask":1023,"buildableMask":3,"blackboard":[{"key":"scale","value":2.0,"valueStr":null}]});
    let changed = data().operator_with_character_runes(&sc, &[rule]).unwrap();
    assert_eq!(
        changed.skill.as_ref().unwrap().sp_cost,
        cost.mul(Fp::from_int(2))
    );
    assert_eq!(
        data().operator(&sc).unwrap().skill.unwrap().sp_cost,
        cost,
        "source table is immutable"
    );
}

#[test]
fn g3b_real_ro4_cd_add_changes_only_selected_farm_skill_cost() {

    let raw: Value = serde_json::from_str(&std::fs::read_to_string(data().level_path("Obt/Roguelike/RO4/level_rogue4_b-2")).unwrap()).unwrap();
    let rows: Vec<Value> = raw["runes"].as_array().unwrap().iter().filter(|r|r["key"]=="char_skill_cd_add").cloned().collect();
    assert_eq!(rows.len(),1);
    let plan=RunePlan::compile(&rows);
    assert!(plan.is_supported_key("char_skill_cd_add"),"{:?}",plan.refused);
    let mut skill=json!({"spData":{"spCost":120},"blackboard":[]});
    plan.preprocess_skill_level(&meta("trap_008_farm"),&mut skill).unwrap();
    assert_eq!(skill["spData"]["spCost"],100);
    let mut unselected=json!({"spData":{"spCost":120},"blackboard":[]});
    assert!(plan.preprocess_skill_level(&meta("char_123_fang"),&mut unselected).unwrap_err().contains("culture comparison Host unresolved"));
    assert_eq!(unselected["spData"]["spCost"],120);
}

#[test]
fn g3b_cd_add_base_priority_precedes_mul_and_uses_native_single_ties_even() {
    let add=json!({"key":"char_skill_cd_add","professionMask":1023,"buildableMask":3,"blackboard":[{"key":"value","value":1.5,"valueStr":null}]});
    let mul=json!({"key":"char_skill_cd_mul","professionMask":1023,"buildableMask":3,"blackboard":[{"key":"scale","value":2.0,"valueStr":null}]});
    for rows in [vec![mul.clone(),add.clone()],vec![add,mul]] {
        let mut skill=json!({"spData":{"spCost":10},"blackboard":[]});
        RunePlan::compile(&rows).preprocess_skill_level(&meta("trap_008_farm"),&mut skill).unwrap();
        assert_eq!(skill["spData"]["spCost"],24,"base500 add round(11.5)=12 before mul501");
    }
    let rows=vec![json!({"key":"char_skill_cd_add","professionMask":1023,"buildableMask":3,"blackboard":[{"key":"value","value":-4.5,"valueStr":null}]})];
    let mut skill=json!({"spData":{"spCost":3},"blackboard":[]});
    RunePlan::compile(&rows).preprocess_skill_level(&meta("trap_008_farm"),&mut skill).unwrap();
    assert_eq!(skill["spData"]["spCost"],-2,"no invented zero lower bound");
    }
