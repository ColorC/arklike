//! [STUB GBuffNormal/RelicTrigger/RelicValidator] Carry run decisions into
//! battle through RoguelikeInput.meta; absence is different from a false test.
use crate::{
    relic::{Bb, Row},
    snapshot::RoguelikeInput,
};
fn tokens(s: &str) -> Vec<&str> {
    s.split('|')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}
pub fn validate(bb: &Bb) -> Result<(), String> {
    for k in bb.keys() {
        if k == "condition_key" || k == "condition_value" {
            if bb.text("condition_key")!=Some("FULLSTOMACH") || !matches!(bb.text("condition_value"),Some("true"|"false")){return Err(format!("{k} unsupported"));}
        }
        if k == "trig_type" {
            match bb.text(&k).map(str::trim) {
                Some("TAKE_OUT") => {}
                Some(x) => return Err(format!("trig_type {x} unsupported")),
                None => return Err("trig_type text missing".into()),
            }
        } else if k.starts_with("validator.")
            && !matches!(
                k.as_str(),
                "validator.roguelike_event_type" | "validator.roguelike_sky_zone_event_type"
            )
        {
            return Err(format!("{k} unsupported"));
        } else if k.starts_with("validator.") && bb.text(&k).is_none_or(|v| tokens(v).is_empty()) {
            return Err(format!("{k} text missing"));
        }
    }
    Ok(())
}
pub fn matches(row: &Row, ri: &RoguelikeInput) -> Result<bool, String> {
    if crate::relic::native_class(&row.key).is_none() {
        return Ok(true);
    }
    validate(&row.bb)?;
    let meta = &ri.meta.rest;
    if let Some(key)=row.bb.text("condition_key"){
        let actual=meta.get("conditions").and_then(|v|v.get(key)).or_else(||meta.get("fullStomach")).and_then(serde_json::Value::as_bool).ok_or_else(||format!("meta.conditions.{key} required"))?;
        if actual!=(row.bb.text("condition_value")==Some("true")){return Ok(false);}
    }
    if row.bb.text("key").is_some_and(|k|k.starts_with("rogue_5_character_")) && row.key=="global_buff_layer" {
        let chars=meta.get("candleHolderCharList").and_then(serde_json::Value::as_array).ok_or("meta.candleHolderCharList required")?;
        if chars.iter().any(|v|v.as_str().or_else(||v["charId"].as_str()).is_none()){return Err("candle holder character identity required".into());}
    }
    // LLifePointModifyScale is a generic battle effect, also supplied by outer
    // buffs outside phantom chapters. Chapter eligibility belongs to the run
    // effect producer, not to this class; the transported row is already active.
    if let Some(trigger) = row.bb.text("trig_type") {
        // A BattleRoguelikeRelicBuff still contains its authored trigger key;
        // possession alone does not prove the coin was thrown. Transport the
        // actual run's trigger history keyed by relic identity.
        let triggers = meta
            .get("relicTriggers")
            .and_then(|v| v.get(&row.owner))
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| format!("meta.relicTriggers.{} required", row.owner))?;
        if !triggers
            .iter()
            .any(|v| v.as_str().is_some_and(|s| s.trim() == trigger.trim()))
        {
            return Ok(false);
        }
    }
    for (key, field) in [
        ("validator.roguelike_event_type", "eventType"),
        (
            "validator.roguelike_sky_zone_event_type",
            "skyZoneEventType",
        ),
    ] {
        if let Some(allowed) = row.bb.text(key) {
            let value = meta
                .get(field)
                .and_then(serde_json::Value::as_str)
                .or_else(|| {
                    if field != "eventType" {
                        return None;
                    }
                    match meta
                        .get("nodeTypeString")
                        .and_then(serde_json::Value::as_str)?
                    {
                        "NORMAL_BATTLE" => Some("BATTLE"),
                        "ELITE_BATTLE" => Some("BATTLE_ELITE"),
                        "BOSS_BATTLE" => Some("BATTLE_BOSS"),
                        _ => None,
                    }
                })
                .ok_or_else(|| format!("meta.{field} required"))?;
            if !tokens(allowed)
                .iter()
                .any(|a| a.eq_ignore_ascii_case(value.trim()))
            {
                return Ok(false);
            }
        }
    }
    if let Some(reliance) = row.bb.text("reliance_relics") {
        if !ri
            .relic_buffs
            .iter()
            .any(|r| r["id"].as_str().or_else(|| r["relicData"]["id"].as_str()) == Some(reliance))
        {
            return Ok(false);
        }
    }
    match row.bb.text("key").map(str::to_ascii_lowercase).as_deref() {
        Some("rogue_6_relic_inventory_cost") => {
            meta.get("scrapInventoryEmptySlots")
                .and_then(serde_json::Value::as_i64)
                .filter(|n| *n >= 0)
                .ok_or("meta.scrapInventoryEmptySlots required")?;
        }
        Some("rogue_3_blackfog[random_tile]") => {
            // [STUB SharedRandomTileGlobalBuff.OnInit] Selection is produced
            // by the battle map/RNG host. Only an explicitly supplied snapshot
            // selection is input here; absence requests ordinary generation.
            crate::relic_global_remaining_spatial::shared_input(meta.get("sharedRandomTiles"))?;
        }
        _ => {}
    }
    Ok(true)
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{buff::SourceKind, relic::Selector};
    use serde_json::json;
    fn row(bb: serde_json::Value) -> Row {
        Row {
            source: SourceKind::Relic,
            owner: "coin".into(),
            key: "global_buff_normal".into(),
            layer: 1,
            bb: Bb::parse(&bb).unwrap(),
        }
    }
    fn input(meta: serde_json::Value) -> RoguelikeInput {
        serde_json::from_value(json!({"hp":3,"maxHp":10,"meta":meta})).unwrap()
    }
    #[test]
    fn trigger_is_not_possession_and_survives_transport() {
        let r = row(json!({"key":"enemy_atk_down","atk":1.1,"trig_type":"TAKE_OUT"}));
        let yes =
            input(json!({"topicId":"rogue_5","seed":8,"relicTriggers":{"coin":["TAKE_OUT"]}}));
        let transport = serde_json::to_value(&yes).unwrap();
        let again = serde_json::from_value(transport).unwrap();
        assert_eq!(matches(&r, &again), Ok(true));
        assert_eq!(
            matches(&r, &input(json!({"seed":8,"relicTriggers":{"coin":[]}}))),
            Ok(false)
        );
        assert!(matches(&r, &input(json!({"seed":8}))).is_err());
    }
    #[test]
    fn event_or_list_is_trimmed_and_missing_is_not_false() {
        let r = row(
            json!({"key":"enemy_atk_down","atk":1.2,"validator.roguelike_event_type ":" BATTLE_ELITE|BATTLE_BOSS"}),
        );
        assert_eq!(
            matches(&r, &input(json!({"seed":1,"eventType":"BATTLE_BOSS"}))),
            Ok(true)
        );
        assert_eq!(
            matches(&r, &input(json!({"seed":1,"eventType":"BATTLE"}))),
            Ok(false)
        );
        assert!(matches(&r, &input(json!({"seed":1}))).is_err());
    }
    #[test]
    fn sky_events_remain_independent_of_ordinary_events() {
        let r = row(
            json!({"key":"enemy_atk_down","atk":1.2,"validator.roguelike_sky_zone_event_type":"BATTLE_HARD"}),
        );
        assert_eq!(
            matches(
                &r,
                &input(json!({"seed":1,"eventType":"BATTLE_HARD","skyZoneEventType":"BATTLE"}))
            ),
            Ok(false)
        );
        assert_eq!(
            matches(
                &r,
                &input(json!({"seed":1,"skyZoneEventType":"BATTLE_HARD"}))
            ),
            Ok(true)
        );
    }
    #[test]
    fn false_global_does_not_supply_a_stack_destination() {
        let normal = row(json!({"key":"enemy_atk_down","atk":1.5}));
        let mut stack = row(json!({"key":"enemy_atk_down","atk":0.2}));
        stack.key = "global_buff_stack".into();
        let (rows, merged) =
            crate::relic::preprocess_globals_enabled(vec![normal, stack], &[false, true]);
        assert_eq!(merged, vec![None, None]);
        assert_eq!(rows[0].bb.num("atk"), Some(1.5));
        assert_eq!(rows[1].bb.num("atk"), Some(0.2));
    }
    #[test]
    fn missing_inventory_is_an_error_but_shared_selection_has_a_battle_producer() {
        let inventory = row(json!({"key":"rogue_6_relic_inventory_cost","cnt":4,"value":-6}));
        assert!(matches(&inventory, &input(json!({"seed":1}))).is_err());
        assert_eq!(
            matches(
                &inventory,
                &input(json!({"seed":1,"scrapInventoryEmptySlots":0}))
            ),
            Ok(true)
        );
        let fog = row(json!({"key":"rogue_3_blackfog[random_tile]","cnt":0}));
        assert_eq!(matches(&fog, &input(json!({"seed":1}))), Ok(true));
        assert!(matches(&fog, &input(json!({"seed":1,"sharedRandomTiles":null}))).is_err());
        assert!(matches(&fog, &input(json!({"seed":1,"sharedRandomTiles":[{"row":1}]}))).is_err());
        assert_eq!(
            matches(&fog, &input(json!({"seed":1,"sharedRandomTiles":[]}))),
            Ok(true)
        );
    }
    #[test]
    fn tags_and_boss_identity_are_conjunctive() {
        let sel = Selector::parse(
            &Bb::parse(&json!({"selector.boss_option":"boss","selector.tag":"machine|sarkaz"}))
                .unwrap(),
        )
        .unwrap();
        assert!(sel.enemy_ok_tagged("unit", 2, &["machine".into()]));
        assert!(!sel.enemy_ok_tagged("unit", 1, &["machine".into()]));
        assert!(!sel.enemy_ok_tagged("unit", 2, &["animal".into()]));
    }
}
