//! Review round 3: relic MInsertTokenCard (`misc_insert_token_card`) -- the
//! token card a relic puts into `battlePlayerData.tokens` (relic.rs
//! `Effect::TokenCard`, systems/relics.rs `Prep::token_cards`). The
//! expectations come from the relic usage text ("每次战斗中携带N个<token>").

use crate::battle::{Battle, BattleOpts};
use crate::event::NullSink;
use crate::relic::{self, Bb, Effect, Resolution, Row, TokenCard};
use crate::buff::SourceKind;
use serde_json::{json, Value};

fn row(bb: Value) -> Row {
    Row { source: SourceKind::Relic, owner: "t".into(), key: "misc_insert_token_card".into(), bb: Bb::parse(&bb).unwrap(), layer: 1 }
}

fn card_bb(key: &str, cnt: f64) -> Value {
    json!([{"key": "token_key", "value": 0.0, "valueStr": key}, {"key": "level", "value": 1.0}, {"key": "skill", "value": 0.0}, {"key": "cnt", "value": cnt}])
}

#[test]
fn a_token_card_row_compiles_to_its_card() {
    assert_eq!(
        relic::compile(&row(card_bb("trap_012_mine", 3.0))),
        Resolution::Applied(Effect::TokenCard(TokenCard { key: Some("trap_012_mine".into()), level: Some(1), skill: Some(0), cnt: 3 }))
    );
    // `cnt` absent: GetIntOrDefault("cnt", 1).
    let r = relic::compile(&row(json!([{"key": "token_key", "value": 0.0, "valueStr": "trap_009_battery"}])));
    assert_eq!(r, Resolution::Applied(Effect::TokenCard(TokenCard { key: Some("trap_009_battery".into()), level: None, skill: None, cnt: 1 })));
    // No token_key: _TryAddCntIfAlreadyExist returns true, nothing inserted.
    assert_eq!(relic::compile(&row(json!([{"key": "cnt", "value": 2.0}]))), Resolution::Applied(Effect::TokenCard(TokenCard { key: None, level: None, skill: None, cnt: 2 })));
    // An unknown key is not evaluated.
    assert!(matches!(relic::compile(&row(json!([{"key": "token_key", "valueStr": "x"}, {"key": "extra", "value": 1.0}]))), Resolution::Refused(_)));
}

fn battle_with(outer: Vec<Value>) -> Option<Battle<NullSink>> {
    let d = crate::c10e_tests::data()?;
    let mut s = crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_b-1", "rogue_1");
    s.roguelike_input.outer_buffs = outer;
    Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).ok()
}

#[test]
fn every_table_token_relic_carries_the_cards_its_usage_names() {
    let Some(d) = crate::c10e_tests::data() else { return };
    let table = d.roguelike_topic_table().unwrap();
    let mut seen = 0;
    for (_, topic) in table["details"].as_object().unwrap() {
        for (rid, r) in topic["relics"].as_object().into_iter().flatten() {
            for b in r["buffs"].as_array().into_iter().flatten().filter(|b| b["key"] == "misc_insert_token_card") {
                let bb = Bb::parse(&b["blackboard"]).unwrap();
                if bb.text("trig_type").is_some() {
                    // rogue_5 copper (投出时): a triggered relic, outside the
                    // MInsertTokenCard key set -- stays refused.
                    assert!(matches!(relic::compile(&row(b["blackboard"].clone())), Resolution::Refused(_)), "{rid}");
                    continue;
                }
                let key = bb.text("token_key").unwrap().to_string();
                let cnt = bb.num("cnt").unwrap() as i64;
                let item = &topic["items"][rid.as_str()];
                let usage = item["usage"].as_str().unwrap_or("");
                let item_name = item["name"].as_str().unwrap_or("");
                let name = d.character_table[key.as_str()]["name"].as_str().unwrap_or("");
                // 每次战斗中携带N个<token>; a die says 这是一枚<die>.
                let carried = usage.split_once(&format!("携带{cnt}个")).map(|(_, n)| n);
                assert!(carried.is_some() || (cnt == 1 && usage.contains("一枚")), "{rid}: {usage} vs x{cnt}");
                // The token is named by its character name or by the item name
                // (rogue_N_active_tool_5: trap_083_bunker 掩体, item 支援防暴桩,
                // usage 防暴桩; 8面骰子 / item 八面骰子).
                let named = usage.contains(name) || (!item_name.is_empty() && usage.contains(item_name))
                    || carried.is_some_and(|n| !n.is_empty() && item_name.ends_with(n));
                assert!(named, "{rid}: {usage} vs {key} {name} / {item_name}");
                let Some(b) = battle_with(vec![json!({"key": "misc_insert_token_card", "blackboard": b["blackboard"].clone()})]) else { return };
                assert_eq!(b.token_cards.len(), 1, "{rid}");
                assert_eq!((b.token_cards[0].key.as_deref(), b.token_cards[0].cnt), (Some(key.as_str()), cnt), "{rid}");
                seen += 1;
            }
        }
    }
    assert!(seen > 0);
}

#[test]
fn same_token_cards_add_their_counts_in_insertion_order() {
    let rows = vec![
        json!({"key": "misc_insert_token_card", "blackboard": card_bb("trap_009_battery", 1.0)}),
        json!({"key": "misc_insert_token_card", "blackboard": card_bb("trap_083_bunker", 1.0)}),
        json!({"key": "misc_insert_token_card", "blackboard": card_bb("trap_009_battery", 2.0)}),
    ];
    let Some(b) = battle_with(rows) else { return };
    let got: Vec<_> = b.token_cards.iter().map(|c| (c.key.clone().unwrap(), c.cnt)).collect();
    assert_eq!(got, vec![("trap_009_battery".to_string(), 3), ("trap_083_bunker".to_string(), 1)]);
    // No refusal of the class any more.
    assert!(!b.refused.iter().any(|(_, r)| r.contains("MInsertTokenCard")), "{:?}", b.refused);
}

#[test]
fn a_marker_global_buff_is_added_not_refused() {
    // rogue_3_relic_legacy_168/169 (国王的圆饼 / 国王的枝条):
    // global_buff_normal rogue_2_relic_mark[king_suit] -- one GlobalBuff
    // part, ally side, buff template `empty`, STACK up to 99: a set marker.
    let r = Row { source: SourceKind::Relic, owner: "t".into(), key: "global_buff_normal".into(),
        bb: Bb::parse(&json!([{"key": "key", "value": 0.0, "valueStr": "rogue_2_relic_mark[king_suit]"}])).unwrap(), layer: 1 };
    match relic::compile(&r) {
        Resolution::Applied(Effect::Global { ally, buffs, .. }) => {
            assert!(ally);
            assert_eq!(buffs.len(), 1);
            assert!(buffs[0].mods.is_empty() && buffs[0].program.is_empty() && buffs[0].graph.is_none());
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_table_global_buff_key_finds_its_prefab() {
    // GBuffNormal rows spell the prefab key in mixed case
    // (rogue_3_rangedATKUp, tokenEvolution); the extracted prefabs are keyed
    // lower-case. No row may fail on the lookup itself any more.
    let Some(d) = crate::c10e_tests::data() else { return };
    let table = d.roguelike_topic_table().unwrap();
    let mut seen = 0;
    let mut missing = std::collections::BTreeSet::<String>::new();
    for (_, topic) in table["details"].as_object().unwrap() {
        for (rid, r) in topic["relics"].as_object().into_iter().flatten() {
            for b in r["buffs"].as_array().into_iter().flatten().filter(|b| b["key"] == "global_buff_normal") {
                let row = Row { source: SourceKind::Relic, owner: rid.clone(), key: "global_buff_normal".into(), bb: Bb::parse(&b["blackboard"]).unwrap(), layer: 1 };
                let got = relic::compile(&row);
                eprintln!("{rid}: {}", match &got { Resolution::Refused(e) => format!("refused {e}"), other => format!("{:.80}", format!("{other:?}")) });
                if let Resolution::Refused(e) = &got {
                    // rule-spec relics whose global-buff prefab is not in the rule-spec/rule-spec
                    // extraction stay explicit refusals until re-extracted (card D1).
                    if e.contains("not found") { missing.insert(rid.clone()); }
                }
                seen += 1;
            }
        }
    }
    assert!(seen > 0);
    assert_eq!(missing, NEW_IN_2791_WITHOUT_GLOBAL_PREFAB.iter().map(|s| s.to_string()).collect());
}

/// Relics added by the rule-spec gamedata whose global-buff prefab the current
/// (rule-spec/rule-spec bundle) extraction does not contain; they compile to an explicit refusal.
const NEW_IN_2791_WITHOUT_GLOBAL_PREFAB: &[&str] = &["rogue_6_relic_cargo_17", "rogue_6_relic_cargo_19"];
