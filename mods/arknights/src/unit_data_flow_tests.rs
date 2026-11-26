//! G4: UnitDataFlowConfig (`_preprocessData`) kernel and predefined adapter.
use super::*;
use serde_json::json;

fn num(key: &str, value: f64) -> Value {
    json!({"key": key, "value": value, "valueStr": null})
}
fn text(key: &str, s: &str) -> Value {
    json!({"key": key, "value": 0.0, "valueStr": s})
}
fn board(rows: Value) -> Board {
    Board::read(&rows).unwrap().unwrap()
}
fn src(rows: Value) -> Source {
    Source { board: Some(board(rows)), range: None }
}
/// A formula-0 COPY row: source `source`/`key` -> target `target`/`key`.
fn row(source: i64, target: i64, key: &str) -> Value {
    json!({"_formulaType": 0, "_acceptEmptyBB": 0, "_validateSkillIndices": 0, "_skillIndices": [],
        "_source": source, "_sourceTalentKey": "1", "_sourceKey": key,
        "_source2": 0, "_sourceTalentKey2": "2", "_sourceKey2": key,
        "_target": target, "_targetTalentKey": "1", "_targetKey": key, "_overrideRangeId": 0, "_type": 0})
}
fn cfg(v: Value) -> ModifierConfig {
    ModifierConfig::parse(&v).unwrap()
}
fn flow(rows: &[Value], input: &Inputs<'_>) -> Flow {
    Flow::init(&rows.iter().map(|r| cfg(r.clone())).collect::<Vec<_>>(), input).unwrap()
}

#[test]
fn talent_delta_goes_only_to_the_named_talent_and_replaces_the_first_pair() {
    let skill = src(json!([num("damage", 120.), num("Element_Damage", 20.)]));
    let talents: Vec<(String, Source)> = Vec::new();
    let input = Inputs { skill_index: 0, skill: Some(&skill), trait_data: None, talents: &talents };
    let mut a = row(SKILL, TALENT, "damage");
    a["_targetTalentKey"] = json!("1");
    let mut b = row(SKILL, TALENT, "element_damage");
    b["_targetTalentKey"] = json!("2");
    b["_targetKey"] = json!("ELEMENT_DAMAGE");
    let f = flow(&[a, b], &input);
    assert_eq!(f.modifiers.len(), 2);
    let original = board(json!([num("damage", 1.), num("keep", 9.)]));
    let one = f.get_delta(Some(&original), TALENT, Some("1")).unwrap();
    assert_eq!(one.board.0, vec![Pair { key: "damage".into(), value: 120., text: None }]);
    let two = f.get_delta(None, TALENT, Some("2")).unwrap();
    // Assign lowers the stored key; the lookup is ignore-case.
    assert_eq!(two.board.0, vec![Pair { key: "element_damage".into(), value: 20., text: None }]);
    assert!(f.get_delta(None, TALENT, Some("3")).unwrap().is_null());
    // TALENT requires a non-empty targetTalentKey.
    let mut empty = row(SKILL, TALENT, "damage");
    empty["_targetTalentKey"] = json!("");
    assert!(flow(&[empty], &input).get_delta(None, TALENT, Some("1")).unwrap().is_null());
    // The original board is not modified (Delta is separate).
    assert_eq!(original.number("damage"), Some(1.));
}

#[test]
fn init_freezes_sources_and_fp_arithmetic_reads_the_consumers_original_board() {
    let skill = src(json!([num("add", 5.), num("factor", 2.), num("rebase", 0.5)]));
    let talents: Vec<(String, Source)> = Vec::new();
    let input = Inputs { skill_index: 0, skill: Some(&skill), trait_data: None, talents: &talents };
    let mut add = row(SKILL, TALENT, "add");
    add["_type"] = json!(1);
    add["_targetKey"] = json!("x");
    let mut mul = row(SKILL, TALENT, "factor");
    mul["_type"] = json!(2);
    mul["_targetKey"] = json!("y");
    let mut reb = row(SKILL, TALENT, "rebase");
    reb["_type"] = json!(3);
    reb["_targetKey"] = json!("z");
    let f = flow(&[add.clone(), mul, reb], &input);
    let original = board(json!([num("x", 10.), num("y", 10.), num("z", 3.)]));
    let d = f.get_delta(Some(&original), TALENT, Some("1")).unwrap();
    // x = 10 + 5, y = 10 * 2, z = 0.5 * (3 - 1) + 1 = 2 (FP.AsFloat).
    assert_eq!((d.board.number("x"), d.board.number("y"), d.board.number("z")), (Some(15.), Some(20.), Some(2.)));
    // A missing key in the original board writes nothing; a null board raises.
    assert!(f.get_delta(Some(&Board::default()), TALENT, Some("1")).unwrap().board.0.is_empty());
    assert!(f.get_delta(None, TALENT, Some("1")).unwrap_err().contains("null"));
    // Two arithmetic rows on one key: each reads the ORIGINAL value.
    let mut add2 = add.clone();
    add2["_type"] = json!(2);
    add2["_sourceKey"] = json!("factor");
    let d = flow(&[add, add2], &input).get_delta(Some(&original), TALENT, Some("1")).unwrap();
    assert_eq!(d.board.number("x"), Some(20.));
}

#[test]
fn number_and_string_lookups_follow_try_get_number_and_try_get_string() {
    let b = board(json!([text("k", "branch_1"), num("K", 8.), num("n", 3.)]));
    assert_eq!(b.number("k"), Some(8.), "a pair with valueStr is skipped by _TryGetNumber");
    assert_eq!(b.text("K"), Some("branch_1"));
    assert_eq!(b.text("n"), None);
    assert_eq!(b.number(""), None);
    let skill = Source { board: Some(b), range: None };
    let talents: Vec<(String, Source)> = Vec::new();
    let input = Inputs { skill_index: 0, skill: Some(&skill), trait_data: None, talents: &talents };
    let mut s = row(SKILL, TALENT, "k");
    s["_type"] = json!(4);
    s["_targetKey"] = json!("out");
    let mut n = row(SKILL, TALENT, "k");
    n["_targetKey"] = json!("OUT");
    let d = flow(&[s.clone()], &input).get_delta(None, TALENT, Some("1")).unwrap();
    assert_eq!(d.board.0, vec![Pair { key: "out".into(), value: 0., text: Some("branch_1".into()) }]);
    // A later numeric Assign replaces the whole pair (valueStr cleared).
    let d = flow(&[s, n], &input).get_delta(None, TALENT, Some("1")).unwrap();
    assert_eq!(d.board.0, vec![Pair { key: "out".into(), value: 8., text: None }]);
}

#[test]
fn formula_one_uses_float_ops_and_accept_empty_only_replaces_a_null_board() {
    let talents = vec![("1".to_string(), src(json!([num("x", 3.)]))), ("2".to_string(), src(json!([num("x", 5.)])))];
    let input = Inputs { skill_index: 0, skill: None, trait_data: None, talents: &talents };
    let mut rows = Vec::new();
    for (kind, key) in [(1, "sum"), (2, "product"), (3, "rebase")] {
        let mut c = row(TALENT, TALENT, "x");
        c["_formulaType"] = json!(1);
        c["_type"] = json!(kind);
        c["_targetKey"] = json!(key);
        rows.push(c);
    }
    let d = flow(&rows, &input).get_delta(None, TALENT, Some("1")).unwrap();
    // sum = 5 + 3, product = 5 * 3, rebase = (3 - 1) * 5 + 1.
    assert_eq!((d.board.number("sum"), d.board.number("product"), d.board.number("rebase")), (Some(8.), Some(15.), Some(11.)));
    let mut c = row(TALENT, TALENT, "x");
    c["_formulaType"] = json!(1);
    c["_type"] = json!(1);
    c["_acceptEmptyBB"] = json!(1);
    c["_sourceTalentKey"] = json!("missing");
    // Talent "missing" is absent -> null board -> {x: 0}: 0 + 5.
    assert_eq!(flow(&[c.clone()], &input).get_delta(None, TALENT, Some("1")).unwrap().board.number("x"), Some(5.));
    // An existing board without the key is NOT filled: EMPTY modifier.
    let empty = vec![("missing".to_string(), src(json!([]))), ("2".to_string(), src(json!([num("x", 5.)])))];
    let input = Inputs { skill_index: 0, skill: None, trait_data: None, talents: &empty };
    assert!(flow(&[c], &input).modifiers.is_empty());
}

#[test]
fn execute_writes_range_even_for_another_target_and_override_takes_the_first_source_range() {
    let skill = Source { board: Some(board(json!([num("x", 2.)]))), range: Some("R1".into()) };
    let talents: Vec<(String, Source)> = Vec::new();
    let input = Inputs { skill_index: 0, skill: Some(&skill), trait_data: None, talents: &talents };
    let mut a = row(SKILL, TRAIT, "x");
    a["_overrideRangeId"] = json!(1);
    let d = flow(&[a.clone()], &input).get_delta(None, SKILL, None).unwrap();
    assert!(d.board.0.is_empty());
    assert_eq!(d.range.as_deref(), Some("R1"));
    assert!(!d.is_null(), "a range-only Delta is not null");
    // A later row without override clears the range (Execute writes Empty).
    let b = row(SKILL, TRAIT, "x");
    assert_eq!(flow(&[a, b], &input).get_delta(None, SKILL, None).unwrap().range.as_deref(), Some(""));
    // Init keeps a range-only modifier (empty targetKey, non-empty range).
    let mut c = row(SKILL, SKILL, "x");
    c["_targetKey"] = json!("");
    c["_overrideRangeId"] = json!(1);
    assert_eq!(flow(&[c], &input).modifiers.len(), 1);
}

#[test]
fn skill_index_gate_precedes_the_source_and_null_sources_refuse() {
    let talents: Vec<(String, Source)> = Vec::new();
    let input = Inputs { skill_index: 0, skill: None, trait_data: None, talents: &talents };
    let mut c = row(SKILL, TALENT, "x");
    c["_validateSkillIndices"] = json!(1);
    c["_skillIndices"] = json!([1]);
    assert!(Flow::init(&[cfg(c.clone())], &input).unwrap().modifiers.is_empty());
    c["_skillIndices"] = json!([0]);
    assert!(Flow::init(&[cfg(c)], &input).unwrap_err().contains("mainSkill null"));
    assert!(Flow::init(&[cfg(row(TRAIT, TALENT, "x"))], &input).unwrap_err().contains("trait null"));
    // Unknown FormulaType falls through to Modifier.EMPTY.
    let mut f = row(TALENT, TALENT, "x");
    f["_formulaType"] = json!(7);
    assert!(Flow::init(&[cfg(f)], &input).unwrap().modifiers.is_empty());
    // A field the translation does not know refuses.
    let mut extra = row(TALENT, TALENT, "x");
    extra["_newField"] = json!(1);
    assert!(ModifierConfig::parse(&extra).unwrap_err().contains("_newField"));
}

#[test]
fn preprocess_flag_requires_the_root_component() {
    let raw = crate::predefined_assets::entity("trap_061_creep").expect("embedded trap_061_creep");
    let rows = configs(raw).unwrap().expect("_preprocessData on");
    assert_eq!(rows.len(), 3);
    let mut missing = raw.clone();
    missing["components"].as_array_mut().unwrap().retain(|c| c["class"] != "UnitDataFlowConfig");
    assert!(configs(&missing).unwrap_err().contains("component missing"));
    let mut off = raw.clone();
    for c in off["components"].as_array_mut().unwrap().iter_mut().filter(|c| c["kind"] == "unit") {
        c["fields"]["_preprocessData"] = json!(0);
    }
    assert!(configs(&off).unwrap().is_none());
}

fn inst(key: &str) -> crate::data::PredefinedInst {
    crate::data::PredefinedInst {
        alias: format!("{key}#g4"), hidden: false, raw: json!({}), key: key.into(), cell: crate::data::Cell { row: 0, col: 0 },
        direction: 1, level: 1, phase: 0, potential_rank: 0, skill_index: 0, main_skill_lvl: 1, token: true, executed: false, creation_refusal: None,
    }
}

/// The talent board exactly as `predefined::source_template_with_attacks`
/// builds it, then the flow.
fn talent_board(p: &crate::data::PredefinedInst) -> Result<Vec<(String, f64, Option<String>)>, String> {
    let data = crate::c10e_tests::data().expect("real gamedata");
    let raw = crate::predefined_assets::entity(&p.key).expect("embedded prefab");
    let mut bb = Vec::new();
    let mut talents = Vec::new();
    for (i, t) in data.character_table[&p.key]["talents"].as_array().into_iter().flatten().enumerate() {
        if let Some(c) = crate::optalent::active_candidate(t, p.phase as i64, p.level, p.potential_rank) {
            let explicit = c["prefabKey"].as_str().filter(|s| !s.is_empty());
            let prefix = explicit.map(str::to_owned).unwrap_or_else(|| (i + 1).to_string());
            for e in c["blackboard"].as_array().into_iter().flatten() {
                bb.push((format!("{prefix}.{}", e["key"].as_str().unwrap()), e["value"].as_f64().unwrap(), None));
            }
            talents.push(TalentSource { key: prefix, explicit_key: explicit.is_some(), data: c });
        }
    }
    assert!(apply_predefined(data, p, raw, &talents, &[], None, &mut bb)?);
    Ok(bb)
}
fn value(bb: &[(String, f64, Option<String>)], key: &str) -> Option<f64> {
    bb.iter().find(|(k, _, _)| k.eq_ignore_ascii_case(key)).map(|e| e.1)
}

#[test]
fn shipped_traps_copy_main_skill_level_one_into_their_talent_boards() {
    // sktok_creep level 1: damage 120, element_damage 20, ep_damage_scale 2.
    let bb = talent_board(&inst("trap_061_creep")).unwrap();
    assert_eq!(value(&bb, "1.damage"), Some(120.));
    assert_eq!(value(&bb, "1.element_damage"), Some(20.));
    assert_eq!(value(&bb, "2.ep_damage_scale"), Some(2.));
    assert_eq!(value(&bb, "2.damage"), None, "talent 2 receives only its own row");
    assert_eq!(bb.len(), 3);
    // sktok_lrctrl level 1: damage 50, sp_recover_ratio float32(-0.8).
    let bb = talent_board(&inst("trap_162_lrctrl")).unwrap();
    assert_eq!(value(&bb, "1.damage"), Some(50.));
    assert_eq!(value(&bb, "1.sp_recover_ratio"), Some(f64::from(-0.8f32)));
    assert_eq!(bb.len(), 2);
    // mainSkillLvl 3 (sktok_lrctrl damage 200).
    let mut p = inst("trap_162_lrctrl");
    p.main_skill_lvl = 3;
    assert_eq!(value(&talent_board(&p).unwrap(), "1.damage"), Some(200.));
}

#[test]
fn override_skill_blackboard_is_the_flow_source() {
    let mut p = inst("trap_061_creep");
    p.raw["overrideSkillBlackboard"] = json!([num("damage", 7.)]);
    let bb = talent_board(&p).unwrap();
    assert_eq!(value(&bb, "1.damage"), Some(7.));
    assert_eq!(value(&bb, "1.element_damage"), Some(20.));
}

#[test]
fn a_skill_delta_refuses_until_its_consumer_exists() {
    let data = crate::c10e_tests::data().expect("real gamedata");
    let p = inst("trap_061_creep");
    let mut raw = crate::predefined_assets::entity(&p.key).unwrap().clone();
    let component = raw["components"].as_array_mut().unwrap().iter_mut().find(|c| c["class"] == "UnitDataFlowConfig").unwrap();
    component["fields"]["_config"][0]["_target"] = json!(SKILL);
    let mut bb = Vec::new();
    let err = apply_predefined(data, &p, &raw, &[], &[], None, &mut bb).unwrap_err();
    assert!(err.contains("SKILL Delta"), "{err}");
}

#[test]
fn level_declarations_lose_the_preprocess_refusal() {
    let data = crate::c10e_tests::data().expect("real gamedata");
    for (level, topic, key, talent) in [
        ("Obt/Roguelike/RO2/level_rogue2_4-5", "rogue_2", "trap_061_creep", "trap_061_creep/Others/Direction/Talents/1"),
        ("Obt/Roguelike/RO2/level_rogue2_5-7", "rogue_2", "trap_061_creep", "trap_061_creep/Others/Direction/Talents/1"),
        ("Obt/Roguelike/RO4/level_rogue4_5-5", "rogue_4", "trap_162_lrctrl", "trap_162_lrctrl/Others/Direction/Talents/1"),
    ] {
        let s = crate::c13_tests::level_snap(level, topic);
        let b = crate::battle::Battle::new(data, &s, crate::event::NullSink, false).unwrap();
        let decl = b.level.predefined.iter().find(|p| p.key == key).expect("declaration");
        let why = decl.creation_refusal.clone().unwrap_or_default();
        assert!(!why.contains("_preprocessData") && !why.contains("UnitDataFlow"), "{level}: {why}");
        assert!(!b.level.load_refusals.iter().any(|(_, k)| k.contains("_preprocessData") || k.contains("UnitDataFlow")), "{level}: {:?}", b.level.load_refusals);
        if decl.creation_refusal.is_none() {
            // Created: the talent-1 GlobalAuraAbility exists on the template
            // (a refused aura is not silently dropped), and the unit is live.
            let t = b.ops.iter().find(|t| t.char_id == key).expect("template");
            assert!(t.comp_talents.iter().any(|a| a.path == talent && matches!(a.kind, crate::component::CKind::Aura { .. })), "{level}: {key} talent aura missing");
            assert!(b.world.unit_meta.iter().any(|m| m.id == key), "{level}: {key} not on the field");
        }
    }
}

// A6 G4: trap_162_lrctrl on ro4_n_5_5. The data flow copies sktok_lrctrl Lv1
// `damage 50` into talent 1, whose GlobalAuraAbility gives every unit with
// `buff_originum[tile]` (targetSide 3) `tile_originum_t_1[dmg]` (a 1 s
// FixedValueDamage of `damage`, pure) and `level_main14[sp]`. Without the
// flow the talent board is empty and the aura reads no damage.
#[test]
fn lrctrl_originium_aura_deals_the_flowed_50_pure_damage_every_second() {
    use crate::battle::Battle;
    use crate::event::NullSink;
    use crate::fp::Fp;
    let data = crate::c10e_tests::data().unwrap();
    let s = crate::c10e_tests::snap("rogue_4", "ro4_n_5_5", &serde_json::json!("Obt/Roguelike/RO4/level_rogue4_5-5"));
    let mut b = Battle::new(data, &s, NullSink, false).unwrap();
    assert!(b.level.load_refusals.is_empty(), "{:?}", b.level.load_refusals);
    let has = |b: &Battle<NullSink>, u: usize, key: &str| b.buffs.by_owner.get(u).into_iter().flatten()
        .any(|&k| !b.buffs.insts[k as usize].finished && b.buffs.specs[b.buffs.insts[k as usize].spec as usize].key == key);
    let mut target = None;
    for _ in 0..3000 {
        b.tick();
        target = (0..b.world.unit_meta.len()).find(|&u| b.world.alive[u] && b.world.enemy[u].is_some() && has(&b, u, "tile_originum_t_1[dmg]"));
        if target.is_some() { break; }
    }
    let u = target.expect("an enemy on originium receives the lrctrl aura");
    assert!(has(&b, u, "buff_originum[tile]") && has(&b, u, "level_main14[sp]"));
    let per_second = (1.0 / b.dt.to_f64()).round() as usize;
    let mut seen = Vec::new();
    let mut last = b.world.hp[u];
    for _ in 0..4 {
        for _ in 0..per_second { b.tick(); }
        if !has(&b, u, "tile_originum_t_1[dmg]") { break; }
        seen.push(last - b.world.hp[u]);
        last = b.world.hp[u];
    }
    assert!(seen.len() >= 2, "{seen:?}");
    assert!(seen.iter().all(|&d| d == Fp::from_int(50)), "one 50 pure damage tick per second: {seen:?}");
    assert!(b.refused.is_empty(), "{:?}", b.refused);
}
