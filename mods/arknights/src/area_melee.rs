//! Review round 4: operator MeleeAttack normal attacks that pick an area
//! (`data/area_melee_attacks.json`, `tools/extract_area_melee.py`).
//!
//! A MeleeAttack whose `_selectTargetSource` is 3 (AbilityStandard
//! SelectTargetSource INPUT_POINT; enum NONE 0, FROM_OWNER 1, INPUT_TARGET 2,
//! INPUT_POINT 3, INPUT_GRID_POS 4) hits what its own `_selector` finds
//! around the input point (rule-spec loaded-c AbilityStandard.UpdateTargets
//! ):
//!
//! * L56-69: with the refresh argument and a valid input target the input
//!   point (+0xe0/+0xe4) is that target's `VisualObject.mapPosition`;
//! * case 3 (L259-): `TargetSelector.FindTargets(point, selector)` and every
//!   result goes into the target list (+0xd8);
//! * after the switch (vslot +0x5a0, `_alwaysIncludeTarget`): a valid input
//!   target (vslot +0x3c0) missing from the list replaces its last entry
//!   (List.RemoveAt(count - 1) when count >= 1), then is appended.
//!
//! The selector object is a PhysicsRange (or CircleRange) with one
//! CircleCollider2D (`data/prefab_range_colliders.json` `operator_entities`,
//! scripts/m1_extract_prefab_range_colliders.py): PhysicsRange.CheckTargetIn
//!  tests the target's world position against MathUtil.CheckDistance
//! with the collider's world radius (range_area.rs), as the projectile hit
//! plans and ActionToTarget already do (`distance <= radius`).
//!
//! `_selectTargetSource` 2 (INPUT_TARGET) with an area selector object
//! (PC rule-spec AbilityStandard.UpdateTargets case 2) runs the same
//! `TargetSelector.FindTargets`, but around the input target itself and only
//! while that target is valid; with no valid input target the list stays
//! empty. P3 c10-sntlla (20261118-082220).
//!
//! `_selectTargetSource` 1 (FROM_OWNER) with an AutoLoadBoxRange selector
//! object (blastcasters, char_134_ifrit): `TargetSelector.FindTargets` from
//! the owner over the same AutoLoadBoxRange boxes as its SelectorTrigger --
//! the owner's attack range -- so every enemy the attack search would see
//! in range (`_limitTargetNum` 0) is hit (`own_range`; combat.rs
//! area_melee_targets). P3 c10-ifrit (20261118-075711): search 714, hit 725.
//! akkord / aroma carry their SelectorTrigger on the selector object itself
//! (bind: it is the attack trigger, not part of FindTargets).
//!
//! What M1 does not host refuses the plan (`default_attack` Err): the attack
//! keeps its single target and data.rs records the refusal.

use crate::component::TargetFilter;
use crate::fp::Fp;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::OnceLock;

fn table() -> &'static BTreeMap<String, Vec<Value>> {
    static D: OnceLock<BTreeMap<String, Vec<Value>>> = OnceLock::new();
    D.get_or_init(|| {
        let v: Value = serde_json::from_str(crate::rule_data_str!("area_melee_attacks.json")).expect("data/area_melee_attacks.json");
        assert_eq!(v["schema"], "ak_game.area-melee.v1");
        v["operators"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_array().cloned().unwrap_or_default())).collect()).unwrap_or_default()
    })
}

/// One area normal attack, bound.
#[derive(Clone, Debug, PartialEq)]
pub struct AreaMelee {
    /// CircleCollider2D world radius (tiles).
    pub radius: Fp,
    pub filter: TargetFilter,
    /// `_alwaysIncludeTarget`.
    pub include_input: bool,
    /// `_selectTargetSource` 2: no area without a valid input target.
    pub needs_input: bool,
    /// `_selectTargetSource` 1 over AutoLoadBoxRange: the owner's attack
    /// range instead of a circle (`radius` unused).
    pub own_range: bool,
}

/// AdvancedSelector fields with the values M1 hosts (anything else refuses).
fn selector_ok(k: &str, v: &Value) -> bool {
    let n = v.as_i64().or_else(|| v.as_f64().map(|f| f as i64));
    match k {
        "m_Enabled" => n == Some(1),
        "_targetSide" => matches!(n, Some(1 | 2)),
        "_targetMotion" | "_targetCategory" => true,
        // Read only with `_ignoreTargetFree` / `_excludeSomeAbnormalFlags` /
        // `_limitTargetNum` (all 0 here), as the C8 normal-attack selector.
        "_abnormalFlag" | "_abnormalCombo" | "_excludeAbnormalFlag" | "_maxTargetKey" | "_maxNum" => true,
        "_postFilter" | "_ignoreTargetFree" | "_onlyIgnoreSomeOfTargetFreeCase" | "_ignoreAllyTargetFree" | "_ignoreHealFree"
        | "_ignoreMotionMode" | "_forceIgnoreCamouflage" | "_needProfessionMask" | "_professionMask" | "_excludeSomeAbnormalFlags"
        | "_limitTargetNum" | "_excludeOwner" | "_sortByTauntAtLast" | "_ignoreHitRange" | "_checkUnitType" | "_unitTypeMask"
        | "_abilityInputTargetAsSortSource" => n == Some(0),
        _ => false,
    }
}

fn default_row(char_id: &str) -> Option<&'static Value> {
    table().get(char_id).and_then(|v| v.iter().find(|r| r["mode"] == "Default"))
}

fn source(r: &Value) -> Option<i64> {
    r["attack"]["_selectTargetSource"].as_i64()
}

/// The Default mode's area attack of `char_id`: Ok(None) when its Default
/// `_attack` does not select at the input point / around the input target
/// (a FROM_OWNER area is `default_owner_area`).
pub fn default_attack(char_id: &str) -> Result<Option<AreaMelee>, String> {
    match default_row(char_id) {
        Some(r) if source(r) != Some(1) => bind(r),
        _ => Ok(None),
    }
}

/// The Default mode's FROM_OWNER AutoLoadBoxRange area attack of `char_id`
/// (Ok(None) when its Default `_attack` is not one). Only the blastcaster
/// literal host is replaced by it (data.rs); the other FROM_OWNER area
/// MeleeAttacks keep their current hosts.
pub fn default_owner_area(char_id: &str) -> Result<Option<AreaMelee>, String> {
    match default_row(char_id) {
        Some(r) if source(r) == Some(1) => bind(r),
        _ => Ok(None),
    }
}

fn bind(r: &Value) -> Result<Option<AreaMelee>, String> {
    let class = r["attack_class"].as_str().unwrap_or("");
    let a = &r["attack"];
    // MultiMeleeAttack (dusk) with one spell is this MeleeAttack:
    // CheckAnotherSpell f53330 returns spellCnt <= m_additionalTimes, which is
    // `_additionalTimes` unless the blackboard names "times" (DoSetData f53ce0,
    // OnCastStart f53fb0; data.rs checks the key); its input-target refresh
    // only reads the trigger's get_target (slot 8) into m_inputTarget.
    // OnWaitForPreDelay f565f0 adds only the `_waitAttackEventForAllAttacks`
    // listener; DoApplyActionsOnTarget f53660 differs only with
    // `_splitDamage`; get_postDelay f54420 is max(base, `_minPostDelay`).
    let single_multi = class == "MultiMeleeAttack"
        && a["_additionalTimes"].as_i64() == Some(0)
        && a["_waitAttackEventForAllAttacks"].as_i64() == Some(0)
        && a["_splitDamage"].as_i64() == Some(0)
        && a["_minPostDelay"].as_f64() == Some(0.0);
    if class != "MeleeAttack" && !single_multi {
        return Err(format!("{class} `_selectTargetSource` INPUT_POINT not hosted"));
    }
    let needs_input = a["_selectTargetSource"].as_i64() == Some(2);
    let own_range = a["_selectTargetSource"].as_i64() == Some(1);
    if a["_selectTargetTiming"].as_i64() != Some(1) {
        return Err(format!("MeleeAttack INPUT_POINT `_selectTargetTiming` {}", a["_selectTargetTiming"]));
    }
    if a["_activeBuffs"].as_array().is_some_and(|v| !v.is_empty()) {
        return Err("MeleeAttack INPUT_POINT `_activeBuffs`".into());
    }
    if r["selector_class"].as_str() != Some("AdvancedSelector") {
        return Err(format!("INPUT_POINT selector {}", r["selector_class"]));
    }
    for c in r["selector_object_classes"].as_array().into_iter().flatten() {
        let range_ok = if own_range { c.as_str() == Some("AutoLoadBoxRange") } else { matches!(c.as_str(), Some("PhysicsRange" | "CircleRange")) };
        // A SelectorTrigger on the selector object (akkord / aroma: the
        // UnitMode `_attackTrigger` is Selector#SelectorTrigger) is the
        // attack's trigger, not part of the selector: SelectorTrigger.Search
        //  only calls its `m_selector` FindTargets and keeps the
        // first result as `m_lastTarget`; FindTargets (TargetSelector
        // , the selector's vslot) never reads it.
        let trigger = own_range && c.as_str() == Some("SelectorTrigger");
        if !(c.as_str() == Some("AdvancedSelector") || range_ok || trigger) {
            return Err(format!("INPUT_POINT selector object with {c}"));
        }
    }
    for (cls, f) in r["range_fields"].as_object().into_iter().flatten() {
        for (k, v) in f.as_object().into_iter().flatten() {
            let ok = match k.as_str() {
                "m_Enabled" => v.as_i64() == Some(1),
                // CircleRange.InitCollidersIfNot 9df490: an options radius >= 0
                // replaces the collider radius (`_scaleble` 0) or scales it
                // (`_scaleble` 1); a negative one keeps the collider radius.
                // The options radius is UnitMode.OnInit b128c0's: the mode
                // blackboard's "range_scale" (else Unit.GetModeRangeRadius
                // b17200 = -1 for a Character), overridden by its
                // "ability_range_radius" -- negative for an operator whose
                // blackboards name neither key (data.rs checks), so either
                // `_scaleble` keeps the collider radius.
                "_scaleble" => matches!(v.as_i64(), Some(0 | 1)),
                "_useBlackboardRangeId" | "_extendable" => v.as_i64() == Some(0),
                _ => false,
            };
            if !ok {
                return Err(format!("INPUT_POINT {cls} {k} {v}"));
            }
        }
    }
    let radius = if own_range {
        if r["range_fields"].get("AutoLoadBoxRange").is_none() {
            return Err("FROM_OWNER area selector without AutoLoadBoxRange".into());
        }
        0.0
    } else {
        let cols = r["colliders"].as_array().ok_or("INPUT_POINT selector without collider rows")?;
        let [c] = cols.as_slice() else { return Err(format!("INPUT_POINT selector with {} colliders", cols.len())) };
        let circle = c["class"] == "CircleCollider2D" && c["enabled"] == true && c["offset"] == serde_json::json!([0.0, 0.0])
            && c["uniform_scale"].as_f64() == Some(1.0) && c["skew"].as_f64() == Some(0.0);
        if !circle {
            return Err("INPUT_POINT selector collider is not one enabled CircleCollider2D at offset 0, scale 1".into());
        }
        c["radius"].as_f64().ok_or("INPUT_POINT circle radius")?
    };
    let sel = r["selector"].as_object().ok_or("INPUT_POINT selector fields")?;
    // `_postFilter` only orders FindTargets' result; with `_limitTargetNum` 0
    // every target is kept (the list order stays ascending uid, 假设：).
    let unlimited = sel.get("_limitTargetNum").and_then(|v| v.as_i64()) == Some(0);
    if let Some((k, v)) = sel.iter().find(|(k, v)| !(selector_ok(k, v) || (unlimited && k.as_str() == "_postFilter" && v.as_i64() == Some(4)))) {
        return Err(format!("INPUT_POINT selector {k} {v}"));
    }
    let n = |k: &str| sel.get(k).and_then(|v| v.as_i64()).unwrap_or(0);
    let filter = TargetFilter { same_side: n("_targetSide") == 1, side_any: false, motion: n("_targetMotion"), category: n("_targetCategory"), tf: true, atf: false , selective: None };
    Ok(Some(AreaMelee { radius: Fp::from_data(radius), filter, include_input: a["_alwaysIncludeTarget"].as_i64() == Some(1), needs_input, own_range }))
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn blastcasters_hit_their_owner_range() {
        // Bindings: ifrit / serum have a separate Trigger object, akkord /
        // aroma a SelectorTrigger on the selector object with `_postFilter` 4
        // and `_limitTargetNum` 0; all FROM_OWNER over AutoLoadBoxRange.
        for id in ["char_134_ifrit", "char_489_serum", "char_4051_akkord", "char_446_aroma"] {
            let a = super::default_owner_area(id).unwrap_or_else(|e| panic!("{id}: {e}")).unwrap_or_else(|| panic!("{id}: no area"));
            assert!(a.own_range && !a.needs_input && !a.include_input, "{id}");
        }
    }
}
