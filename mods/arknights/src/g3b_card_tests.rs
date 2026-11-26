//! Native character-card relic preprocessing, with real templates and rows.
use crate::attributes::Attr;
use crate::buff::SourceKind;
use crate::character_runes::{read_attribute, write_attribute};
use crate::data::OperatorTemplate;
use crate::fp::Fp;
use crate::relic::{self, Bb, Resolution, Row};
use crate::snapshot::SquadChar;
use crate::systems::relics::{prepare_predefined_cards, Entry, Prep};
use serde_json::Value;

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

fn card(id: &str) -> OperatorTemplate {
    let mut t = template(id);
    t.predefined = true;
    t
}

fn original_row(id: &str) -> Row {
    let raw: Value = serde_json::from_str(
        &std::fs::read_to_string(
            crate::default_gamedata(&crate::repo_root()).join("excel/roguelike_topic_table.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let buff = &raw["details"]["rogue_1"]["relics"][id]["buffs"][0];
    Row {
        source: SourceKind::Relic,
        owner: id.into(),
        key: buff["key"].as_str().unwrap().into(),
        bb: Bb::parse(&buff["blackboard"]).unwrap(),
        layer: 1,
    }
}

// Controlled selector variants retain the original effect fields. They do
// not alter the input files or add production ID branches.
fn profession_control(mut row: Row, profession: Option<&str>) -> Row {
    row.bb.items.retain(|(k, _, _)| k != "selector.profession");
    if let Some(p) = profession {
        row.bb
            .items
            .push(("selector.profession".into(), 0.0, Some(p.into())));
    }
    row
}

fn target_control(mut row: Row, id: &str) -> Row {
    row.bb
        .items
        .push(("selector.char".into(), 0.0, Some(id.into())));
    row
}

fn prep(rows: &[Row]) -> Prep {
    Prep {
        entries: rows
            .iter()
            .map(|row| {
                let Resolution::Applied(effect) = relic::compile(row) else {
                    panic!("real row did not compile: {:?}", relic::compile(row));
                };
                Entry {
                    source: row.source,
                    owner: row.owner.clone(),
                    key: row.key.clone(),
                    class: relic::native_class(&row.key),
                    result: "applied",
                    detail: String::new(),
                    effect: Some(effect),
                    mech: None,
                    changes: Vec::new(),
                }
            })
            .collect(),
        hidden_groups: Vec::new(),
        life_add: 0,
        max_cost_ceil: None,
        token_cards: Vec::new(),
    }
}

fn apply(rows: &[Row], cards: &mut [OperatorTemplate], squad: &[OperatorTemplate]) -> Prep {
    let mut p = prep(rows);
    prepare_predefined_cards(data(), &mut p, cards, squad);
    p
}

fn assert_applied(p: &Prep) {
    assert!(
        p.entries.iter().all(|e| e.result != "refused"),
        "{:?}",
        p.entries.iter().map(|e| &e.detail).collect::<Vec<_>>()
    );
}

#[test]
fn original_skill_cost_row_rounds_the_real_pioneer_cost_to_even() {
    let row = original_row("rogue_1_relic_p03");
    assert_eq!(row.key, "char_skill_cost_mul");
    assert_eq!(row.bb.num("scale"), Some(0.65));
    assert_eq!(row.bb.text("selector.profession"), Some("pioneer"));
    let mut cards = vec![card("char_123_fang")];
    let original = cards[0].skill.clone().unwrap();
    assert_eq!(original.sp_cost, Fp::from_int(30));
    let p = apply(&[row], &mut cards, &[]);
    assert_applied(&p);
    let skill = cards[0].skill.as_ref().unwrap();
    assert_eq!(skill.sp_cost, Fp::from_int(20)); // Single(30 *.65) = 19.5.
    assert_eq!(
        (skill.init_sp, skill.duration, skill.max_charge),
        (original.init_sp, original.duration, original.max_charge)
    );
}

#[test]
fn real_token_and_trap_cards_have_main_skill_costs_without_a_deck_card_gate() {
    for (id, profession, before, after) in [
        ("trap_079_allydonq", "token", 4, 3),
        ("trap_008_farm", "trap", 120, 78),
    ] {
        let row = target_control(
            profession_control(original_row("rogue_1_relic_p03"), Some(profession)),
            id,
        );
        let mut cards = vec![card(id)];
        assert_eq!(
            cards[0].skill.as_ref().unwrap().sp_cost,
            Fp::from_int(before)
        );
        let p = apply(&[row], &mut cards, &[]);
        assert_applied(&p);
        assert_eq!(
            cards[0].skill.as_ref().unwrap().sp_cost,
            Fp::from_int(after)
        );
    }
}

#[test]
fn skill_rounding_controls_cover_even_ties_and_negative_values_without_clamping() {
    let mut row = profession_control(original_row("rogue_1_relic_p03"), Some("trap"));
    row.bb
        .items
        .iter_mut()
        .find(|(k, _, _)| k == "scale")
        .unwrap()
        .1 = 0.5;
    for (before, after) in [(5, 2), (7, 4), (-5, -2), (-7, -4)] {
        let mut cards = vec![card("trap_008_farm")];
        cards[0].skill.as_mut().unwrap().sp_cost = Fp::from_int(before);
        let p = apply(&[row.clone()], &mut cards, &[]);
        assert_applied(&p);
        assert_eq!(
            cards[0].skill.as_ref().unwrap().sp_cost,
            Fp::from_int(after)
        );
    }
}

#[test]
fn original_squad_multiplier_counts_only_the_original_profession_subset() {
    let row = original_row("rogue_1_relic_n18");
    assert_eq!(row.key, "char_squad_attribute_mul");
    assert_eq!(row.bb.num("atk"), Some(0.08));
    let squad = vec![
        template("char_123_fang"),
        template("char_130_doberm"),
        template("char_212_ansel"),
    ];
    let mut cards = vec![card("char_123_fang")];
    let old = read_attribute(&cards[0], Attr::Atk).unwrap();
    let mut expected = cards[0].clone();
    let delta = Fp::from_f32(0.08_f32 * 2.0_f32);
    write_attribute(&mut expected, Attr::Atk, old.mul(Fp::ONE + delta)).unwrap();
    let p = apply(&[row], &mut cards, &squad);
    assert_applied(&p);
    assert_eq!(cards[0].atk, expected.atk);
}

#[test]
fn target_char_filter_does_not_filter_the_squad_counter() {
    let row = original_row("rogue_1_relic_n23");
    assert_eq!(row.key, "char_squad_attribute_add");
    assert_eq!(row.bb.num("attack_speed"), Some(6.0));
    let row = target_control(profession_control(row, None), "trap_079_allydonq");
    let squad = vec![
        template("char_123_fang"),
        template("char_212_ansel"),
        template("trap_008_farm"),
    ];
    let mut cards = vec![card("trap_079_allydonq")];
    let before = cards[0].attack_speed;
    let p = apply(&[row], &mut cards, &squad);
    assert_applied(&p);
    // Neither counted operator matches selector.char; default excludes TRAP.
    assert_eq!(cards[0].attack_speed, before + Fp::from_int(12));
}

#[test]
fn absent_and_empty_professions_keep_default_token_inclusion_and_trap_exclusion() {
    for profession in [None, Some("")] {
        let row = profession_control(original_row("rogue_1_relic_n23"), profession);
        let squad = vec![template("char_123_fang")];
        let mut cards = vec![card("trap_079_allydonq"), card("trap_008_farm")];
        let before = (cards[0].attack_speed, cards[1].attack_speed);
        let p = apply(&[row], &mut cards, &squad);
        assert_applied(&p);
        assert_eq!(cards[0].attack_speed, before.0 + Fp::from_int(6));
        assert_eq!(cards[1].attack_speed, before.1);
    }
}

#[test]
fn explicit_trap_mask_zero_accepts_targets_but_counts_no_nonzero_profession() {
    let row = profession_control(original_row("rogue_1_relic_n23"), Some("trap"));
    let squad = vec![template("char_123_fang"), template("trap_008_farm")];
    let mut cards = vec![card("trap_079_allydonq"), card("trap_008_farm")];
    let before = (cards[0].attack_speed, cards[1].attack_speed);
    let p = apply(&[row], &mut cards, &squad);
    assert_applied(&p);
    assert_eq!((cards[0].attack_speed, cards[1].attack_speed), before);
}

#[test]
fn unknown_profession_refuses_atomically_instead_of_becoming_mask_zero() {
    let skill = profession_control(original_row("rogue_1_relic_p03"), Some("trap"));
    let unknown = profession_control(
        original_row("rogue_1_relic_n23"),
        Some("unknown_profession"),
    );
    let mut cards = vec![card("trap_008_farm")];
    let before = (
        cards[0].attack_speed,
        cards[0].skill.as_ref().unwrap().sp_cost,
    );
    let p = apply(&[skill, unknown], &mut cards, &[]);
    assert!(p
        .entries
        .iter()
        .any(|e| e.result == "refused" && e.detail.contains("unknown native profession")));
    assert_eq!(
        (
            cards[0].attack_speed,
            cards[0].skill.as_ref().unwrap().sp_cost
        ),
        before
    );
}

#[test]
fn unknown_squad_profession_refuses_and_null_main_skill_returns_legitimately() {
    let mut squad = vec![template("char_123_fang")];
    squad[0].profession = "UNREAD_NATIVE_ENUM".into();
    let mut cards = vec![card("trap_079_allydonq")];
    let row = profession_control(original_row("rogue_1_relic_n23"), None);
    let p = apply(&[row], &mut cards, &squad);
    assert!(p
        .entries
        .iter()
        .any(|e| e.result == "refused" && e.detail.contains("unknown squad profession")));
    cards[0].skill = None;
    let row = profession_control(original_row("rogue_1_relic_p03"), None);
    assert_applied(&apply(&[row], &mut cards, &[]));
    assert!(cards[0].skill.is_none());
}

#[test]
fn ordinary_card_consumer_uses_the_same_native_skill_rounding_and_rollback() {
    let row = original_row("rogue_1_relic_p03");
    for (legacy, rounded) in [(0, true)] {

        let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_1-3", "rogue_3");
        let mut level = crate::data::Level::load(data(), &snap).unwrap();
        let mut ri = snap.roguelike_input.clone();
        ri.outer_buffs = vec![serde_json::json!({"key":row.key,"blackboard":row.bb.to_json()})];
        ri.relic_buffs.clear();
        ri.extra_buffs.clear();
        let mut squad = vec![template("char_123_fang")];
        let p = crate::systems::relics::prepare(&mut level, &mut squad, &ri, &[]);
        assert_applied(&p);
        let expected = if rounded {
            Fp::from_int(20)
        } else {
            Fp::from_int(30).mul(Fp::from_f32(0.65))
        };
        assert_eq!(squad[0].skill.as_ref().unwrap().sp_cost, expected);
    }
}

#[test]
fn final_scaler_native_sign_processing_reaches_card_raw_attributes() {
    let row = Row {
        source: SourceKind::Relic,
        owner: "native_final_scaler_control".into(),
        key: "char_attribute_final_scaler".into(),
        bb: Bb {
            items: vec![
                ("max_hp".into(), -0.2, None),
                ("selector.profession".into(), 0.0, Some("trap".into())),
            ],
        },
        layer: 1,
    };
    let mut cards = vec![card("trap_008_farm")];
    let p = apply(&[row], &mut cards, &[]);
    assert_applied(&p);
    assert_eq!(cards[0].max_hp, Fp::from_int(4000));
}
