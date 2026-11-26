//! Global-buff prefabs and the buff-template node subset (C3).
//!
//! A roguelike `global_buff_*` relic row names a *global buff prefab* by its
//! blackboard `key` (`GBuffNormal.Preprocess` builds a
//! `LevelData.GlobalBuffData{key, blackboard}` from it). The prefab
//! (`[uc]globalbuffs.ab`, component `Battle.GlobalBuff`) says who the
//! buff lands on (`_options.targetSide`, `professionMask`) and what the buff
//! is (`_buffs` / `_deckBuffs.buff`: attribute modifiers that load their
//! value from the blackboard, override settings, and a `templateKey` into
//! `buff_template_data.json`, an event -> action-node graph).
//!
//! `data/global_buffs.json` is a compact copy of those two sources, made by
//! `m1run --extract-global-buffs <bindings/globalbuffs.json>
//! <buff_template_data.json> <out>` (bindings: rule-spec APK prefabs,
//! `scripts/arknights_extract_bindings.py`). It is embedded at compile time
//! so a run never depends on local artifacts.
//!
//! Executed node classes (backend `BuffTemplateNodes`), everything else
//! refuses the row:
//!
//! | event | node | effect |
//! |---|---|---|
//! | ON_TAKE_DAMAGE | DamageScale (filterDamageType, not oneMinus / stackable / applyWay / modifierKey) | packet x bb `damage_scale` when the type matches |
//! | ON_OUTPUT_DAMAGE | DamageScale (same) | outgoing packet x bb `damage_scale` |
//! | ON_TAKE_DAMAGE | Evade (applyWayFilter ALL) | dodge the packet with bb `prob` (one roll) |
//! | ON_OWNER_BORN | ModifySp (TARGET, not by ratio, spMask ALL) | SP + bb[spString] on deploy |
//! | ON_TAKE_DAMAGE / ON_OUTPUT_DAMAGE | ModifySp (same) | SP + bb[spString] per packet taken / dealt |

use crate::attributes::{Attr, FormulaItem};
use crate::data::DamageType;
use crate::fp::Fp;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::OnceLock;


/// Damage-type filter of a node (`_damageMask`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamageMask(pub u8);

impl DamageMask {
    pub const ALL: DamageMask = DamageMask(0b1111);

    pub fn parse(filter: bool, s: &str) -> Option<DamageMask> {
        if !filter {
            return Some(DamageMask::ALL);
        }
        Some(DamageMask(match s {
            "PHYSICAL" => 0b001,
            "MAGICAL" => 0b010,
            "PURE" => 0b100,
            "ELEMENT" => 0b1000,
            "ANY_ATTACK" => 0b1111,
            "PHYSICAL_AND_MAGICAL" => 0b011,
            "ANY_ATTACK_EXCEPT_ELEMENT" => 0b111,
            _ => return None,
        }))
    }

    pub fn has(self, d: DamageType) -> bool {
        let bit = match d {
            DamageType::Physical => 0b001,
            DamageType::Magical => 0b010,
            DamageType::True => 0b100,
            DamageType::Heal => 0,
            DamageType::Elemental => 0b1000,
        };
        self.0 & bit != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Trigger {
    OwnerBorn,
    TakeDamage,
    OutputDamage,
}

/// One executed action node with its blackboard value already bound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Node {
    DamageScale { mask: DamageMask, scale: Fp },
    /// FilterDamageModifer's explicit shared-flag predicate. The flag is
    /// carried by the damage packet, independent of source entity Side.
    CheckSharedFlag { mask: u32 },
    /// C8 Nodes.CheckBlocked (BUFF_OWNER) in an ON_TAKE_DAMAGE list: true
    /// when the owner is blocked (`by_source`: by the damage source =
    /// MODIFIER_SOURCE) 假设：
    ///. Lists holding it run with RunActions semantics.
    CheckBlocked { by_source: bool },
    /// C8 Nodes.IfNot (executeCondition 2: runs only after a false result).
    IfNot,
    Evade { mask: DamageMask, prob: Fp },
    ModifySp { value: Fp },
    /// C5: the owner switches to `Enemy._modes[mode]` (component.rs).
    SwitchMode { mode: u8, restart: bool },
}

pub type Program = Vec<(Trigger, Node)>;

#[derive(Clone, Debug)]
pub struct PrefabBuff {
    pub buff_key: String,
    pub template: String,
    pub mods: Vec<(i64, i64, f64, bool)>,
    pub abnormal: usize,
    pub override_type: i64,
    pub override_key: String,
    pub disable_override: bool,
    pub max_stack: i64,
    pub life_type: i64,
    pub life: f64,
    /// BuffData (triggerLifeType, triggerCnt, triggerInterval, waitFirstTriggerInterval,
    /// firstTriggerInterval); None when triggerLifeType is IMMEDIATELY (0): no periodic clock.
    pub trigger: Option<(i64, i64, f64, bool, f64)>,
}

#[derive(Clone, Debug)]
pub struct PrefabPart {
    /// 1 ally, 2 enemy (`_options.targetSide`).
    pub target_side: i64,
    /// `_options.professionMask` when `enableAdvancedOptions`.
    pub profession_mask: Option<u32>,
    pub buffs: Vec<PrefabBuff>,
}

#[derive(Clone, Debug)]
pub struct GlobalBuffPrefab {
    pub classes: Vec<String>,
    pub parts: Vec<PrefabPart>,
}

pub struct Prefabs {
    pub globals: BTreeMap<String, GlobalBuffPrefab>,
    pub templates: BTreeMap<String, Value>,
    pub source: String,
}

pub fn prefabs() -> &'static Prefabs {
    static P: OnceLock<Prefabs> = OnceLock::new();
    P.get_or_init(|| {
        let v: Value = serde_json::from_str(crate::rule_data_str!("global_buffs.json")).expect("data/global_buffs.json");
        let mut globals = BTreeMap::new();
        for (k, e) in v["globals"].as_object().into_iter().flatten() {
            let parts = e["parts"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|p| PrefabPart {
                    target_side: p["target_side"].as_i64().unwrap_or(0),
                    profession_mask: p["profession_mask"].as_u64().map(|m| m as u32),
                    buffs: p["buffs"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|b| PrefabBuff {
                            buff_key: b["buff_key"].as_str().unwrap_or("").into(),
                            template: b["template"].as_str().unwrap_or("").into(),
                            mods: b["mods"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .map(|m| (m[0].as_i64().unwrap_or(-1), m[1].as_i64().unwrap_or(0), m[2].as_f64().unwrap_or(0.0), m[3].as_bool().unwrap_or(false)))
                                .collect(),
                            abnormal: b["abnormal"].as_u64().unwrap_or(0) as usize,
                            override_type: b["override_type"].as_i64().unwrap_or(0),
                            override_key: b["override_key"].as_str().unwrap_or("").into(),
                            disable_override: b["disable_override"].as_bool().unwrap_or(false),
                            max_stack: b["max_stack"].as_i64().unwrap_or(1),
                            life_type: b["life_type"].as_i64().unwrap_or(2),
                            life: b["life"].as_f64().unwrap_or(0.0),
                            trigger: b["trigger"].as_array().filter(|t| t.len() == 5 && t[0].as_i64().is_some_and(|l| l != 0)).map(|t| {
                                (t[0].as_i64().unwrap_or(0), t[1].as_i64().unwrap_or(0), t[2].as_f64().unwrap_or(-1.0), t[3].as_bool().unwrap_or(true), t[4].as_f64().unwrap_or(-1.0))
                            }),
                        })
                        .collect(),
                })
                .collect();
            let classes = e["classes"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(str::to_string)).collect();
            globals.insert(k.clone(), GlobalBuffPrefab { classes, parts });
        }
        let templates = v["templates"].as_object().cloned().unwrap_or_default().into_iter().collect();
        Prefabs { globals, templates, source: v["source"].as_str().unwrap_or("").into() }
    })
}

/// Bind a template to a blackboard. Err names the first node / event the
/// C3 subset does not execute.
pub fn compile_template(key: &str, bb: &dyn Fn(&str) -> Option<f64>) -> Result<Program, String> {
    if key.is_empty() || key == "empty" {
        return Ok(Vec::new());
    }
    // C5 (`CompTemplateNoEffect`): only pure / inert node kinds -> no
    // battle state change. Enemy-prefab templates come from
    // data/unit_prefabs.json (body embedded only when every kind is
    // executable), global-buff templates from data/global_buffs.json.
    let unit = crate::prefab::template_info(key);
    let global = prefabs().templates.get(key);
    let kinds: Vec<String> = match (global, unit) {
        (Some(g), _) => {
            let mut k = Vec::new();
            crate::prefab::node_kinds(&g["eventToActions"], &mut k);
            k
        }
        (None, Some(u)) => u.kinds.clone(),
        (None, None) => return Err(format!("template {key} not extracted")),
    };
    if kinds.iter().all(|k| crate::component::is_pure_node(k) || crate::component::is_inert_node(k.as_str())) {
        return Ok(Vec::new());
    }
    {}
    // C16 (`1` off): TriggerAbility is not executable, so a
    // body embedded for it is ignored (the K3 refusal text).
    {}
    // L1 (`4` / `l1::NODE_FILTER_BB` off): those kinds are not executable, so a
    // body embedded for them is ignored (the pre-L1 refusal text).
    {}
    // C19 (its bits off): the same for the C19 kinds.
    {}
    // C21 (its bits off): the same for the C21 kinds.
    {}
    // C20 (its bits off): the same for the C20 kinds.
    {}
    // C22 (its bits off): the same for the C22 kinds (the C20 refusal text).
    {}
    // C26 (its bits off): the same for the C26 kinds (the C25 refusal text).
    {}
    // T07a (its `ds2` bits off): the same for the T07a kinds (the C26 text).
    {}
    // T10b (its `ds3` bit off): the same for Nodes.IsMimicEnemy.
    {}
    let t = match (global, unit.and_then(|u| u.body.as_ref())) {
        (Some(g), _) => g,
        (None, Some(b)) => b,
        (None, None) => {
            let missing: Vec<&str> = kinds.iter().map(String::as_str).filter(|k| !crate::component::EXECUTABLE_NODES.contains(k)).collect();
            return Err(format!("template {key}: nodes {}", missing.join(",")));
        }
    };
    let mut prog = Vec::new();
    for (ev, acts) in t["eventToActions"].as_object().into_iter().flatten() {
        let all_inert = acts.as_array().into_iter().flatten().all(|a| {
            let ty = a["$type"].as_str().unwrap_or("");
            let class = ty.rsplit('+').next().unwrap_or("").split(',').next().unwrap_or("");
            crate::component::is_inert_node(class)
        });
        if all_inert {
            continue;
        }
        let trig = match ev.as_str() {
            "ON_OWNER_BORN" => Trigger::OwnerBorn,
            "ON_TAKE_DAMAGE" => Trigger::TakeDamage,
            "ON_OUTPUT_DAMAGE" => Trigger::OutputDamage,
            other => return Err(format!("template {key}: event {other}")),
        };
        // C8: a list with a condition node runs as RunActions in
        // buff_damage_scale only, so its other nodes must be DamageScale.
        let classes: Vec<&str> = acts
            .as_array()
            .into_iter()
            .flatten()
            .map(|a| a["$type"].as_str().unwrap_or("").rsplit('+').next().unwrap_or("").split(',').next().unwrap_or(""))
            .filter(|c| !crate::component::is_inert_node(c))
            .collect();
        if classes.iter().any(|c| matches!(*c, "CheckBlocked" | "IfNot" | "FilterDamageModifer")) && (trig != Trigger::TakeDamage || classes.iter().any(|c| (!matches!(*c, "CheckBlocked" | "IfNot" | "FilterDamageModifer" | "DamageScale") && !(matches!(*c, "Evade" | "ModifySp" | "SwitchMode"))))) {
            // T06a: a TakeDamage list mixing these with interpreter kinds runs
            // on the C8 node graph (`nodes.rs`), not on the C3 subset, so it is
            // not a refusal -- only the C3 program skips it.
            let graph_runs = trig == Trigger::TakeDamage
                && classes.iter().all(|c| crate::component::EXECUTABLE_NODES.contains(c) || crate::component::is_inert_node(c));
            if graph_runs { continue; }
            return Err(format!("template {key}: CheckBlocked / IfNot list at {ev} with {}", classes.join(",")));
        }
        for a in acts.as_array().into_iter().flatten() {
            let ty = a["$type"].as_str().unwrap_or("");
            let class = ty.rsplit('+').next().unwrap_or("").split(',').next().unwrap_or("");
            let need = |k: &str| bb(k).map(Fp::from_data).ok_or_else(|| format!("template {key}: blackboard {k} missing"));
            if crate::component::is_inert_node(class) {
                continue;
            }
            let node = match class {
                "FilterDamageModifer" if trig == Trigger::TakeDamage => {
                    for k in ["_filterAttackType", "_filterDamageType", "_filterModifierSource", "_filterBySourceId", "_checkHasScource", "_filterModifierCancelled", "_filterApplyWay"] {
                        if a[k] == true { return Err(format!("template {key}: FilterDamageModifer {k}")); }
                    }
                    if a["_filterSharedMask"] != true { return Err(format!("template {key}: FilterDamageModifer without shared filter")); }
                    let mask = crate::trap_runtime::shared_flag(a["_sharedFlag"].as_str().unwrap_or("")).ok_or_else(|| format!("template {key}: shared flag {}", a["_sharedFlag"]))?;
                    Node::CheckSharedFlag { mask }
                }
                "DamageScale"
                    if matches!(trig, Trigger::TakeDamage | Trigger::OutputDamage)
                        && a["_isStackable"] == false
                        && a["_filterApplyWay"] == false
                        && a["_filterModifierKey"] == false
                        && a["_customKey"].as_str().unwrap_or("").is_empty()
                        && a["_cachedDeltaValueToBBKey"].as_str().unwrap_or("").is_empty() =>
                {
                    let mask = DamageMask::parse(a["_filterDamageType"] == true, a["_damageMask"].as_str().unwrap_or(""))
                        .ok_or_else(|| format!("template {key}: damageMask {}", a["_damageMask"]))?;
                    // Nodes.DamageScale.Execute (rule-spec loaded-c):
                    // the key is `_customKey` or the literal ELF
                    // "damage_scale" (direct-tag, resolved; was A-0302) and the
                    // damage is multiplied by it; with `_isOneMinus` (+0x30) the
                    // key is the literal ELF "damage_resistance" and
                    // the factor is max(0, 1 - v * 1) (not stackable: count 1).
                    // A missing key (native default 1.0) still refuses here.
                    if a["_isOneMinus"] == true {
                        let v = need("damage_resistance")?;
                        let f = Fp::ONE - v;
                        Node::DamageScale { mask, scale: if f < Fp::ZERO { Fp::ZERO } else { f } }
                    } else {
                        Node::DamageScale { mask, scale: need("damage_scale")? }
                    }
                }
                "IfNot" => Node::IfNot,
                "CheckBlocked"
                    if a["_targetType"] == "BUFF_OWNER"
                        && a["_checkBlockedBySourceToken"] == false
                        && a["_checkBlockedCount"] == false
                        && (a["_checkBlockedBySource"] == false || a["_sourceType"] == "MODIFIER_SOURCE") =>
                {
                    Node::CheckBlocked { by_source: a["_checkBlockedBySource"] == true }
                }
                "Evade" if trig == Trigger::TakeDamage && a["_applyWayFilter"] == "ALL" => {
                    let mask = DamageMask::parse(true, a["_damageMask"].as_str().unwrap_or("")).ok_or_else(|| format!("template {key}: damageMask {}", a["_damageMask"]))?;
                    Node::Evade { mask, prob: need("prob")? }
                }
                "ModifySp"
                    if a["_modifyByRatio"] == false
                        && a["_modifyByRatioBasedOnCurSP"] == false
                        && a["_modifyBySpCost"] == false
                        && a["_forceFlag"] == false
                        && ((a["_dontCheckSpType"] != true && bb("force_flag").is_none()
                                && a["_dontShowSpUI"] != true
                                && a["_customModifierKey"].as_str().unwrap_or("").is_empty()))
                        && a["_isMinis"] == false
                        && a["_spMask"] == "ALL"
                        && a["_targetType"] == "TARGET" =>
                {
                    let key = a["_spString"].as_str().unwrap_or("sp");
                    let value = {
                        Fp::from_int(i64::from(crate::g3f::blackboard_int(bb(key).ok_or_else(|| format!("template {key}: blackboard SP missing"))? as f32)))
                    };
                    Node::ModifySp { value }
                }
                "SwitchMode"
                    if trig == Trigger::TakeDamage
                        && a["_loadModeFromBlackboard"] == false
                        && a["_restoreDefault"] == false
                        && a["_targetType"] == "TARGET"
                        && a["_modeIndex"].as_u64().is_some_and(|m| m < 8) =>
                {
                    Node::SwitchMode { mode: a["_modeIndex"].as_u64().unwrap() as u8, restart: a["_restartFSM"] == true }
                }
                other => return Err(format!("template {key}: node {other} at {ev}")),
            };
            prog.push((trig, node));
        }
    }
    Ok(prog)
}

/// Attribute modifier of a prefab buff bound to a blackboard
/// (`loadFromBlackboard` -> bb[attr key], else the prefab value).
pub fn bind_mods(b: &PrefabBuff, bb: &dyn Fn(&str) -> Option<f64>) -> Result<Vec<(Attr, FormulaItem, Fp)>, String> {
    let mut out = Vec::new();
    for &(at, fi, v, load) in &b.mods {
        let a = Attr::from_native(at).ok_or_else(|| format!("{}: attributeType {at} not executed", b.buff_key))?;
        let v = if load { bb(a.bb_key()).ok_or_else(|| format!("{}: blackboard {} missing", b.buff_key, a.bb_key()))? } else { v };
        if v != 0.0 {
            out.push((a, FormulaItem::from_native(fi), Fp::from_data(v)));
        }
    }
    Ok(out)
}

/// `professionMask` bits as read off the prefabs (modify_sp_recover[caster]
/// 32, [medic] 8, [sniper] 2, [pioneer] 512; "all eight" 639).
pub fn profession_bit(p: &str) -> u32 {
    match p {
        "WARRIOR" => 1,
        "SNIPER" => 2,
        "TANK" => 4,
        "MEDIC" => 8,
        "SUPPORT" => 16,
        "CASTER" => 32,
        "SPECIAL" => 64,
        "TOKEN" => 128,
        "TRAP" => 256,
        "PIONEER" => 512,
        _ => 0,
    }
}

// ------------------------------------------------------------- extractor ---

/// Build the compact `data/global_buffs.json` from the binding dump and
/// `buff_template_data.json`.
pub fn extract(bindings: &Value, templates: &Value) -> Value {
    let mut globals = serde_json::Map::new();
    let mut used = std::collections::BTreeSet::new();
    let buff = |b: &Value, used: &mut std::collections::BTreeSet<String>| {
        let tk = b["templateKey"].as_str().unwrap_or("").to_string();
        if !tk.is_empty() && tk != "empty" {
            used.insert(tk.clone());
        }
        let a = &b["attributes"];
        let abnormal = ["abnormalFlags", "abnormalImmunes", "abnormalAntis", "abnormalCombos", "abnormalComboImmunes"]
            .iter()
            .map(|k| a[*k].as_array().map(|x| x.len()).unwrap_or(0))
            .sum::<usize>();
        json!({
            "buff_key": b["buffKey"], "template": tk,
            "mods": a["attributeModifiers"].as_array().into_iter().flatten()
                .map(|m| json!([m["attributeType"], m["formulaItem"], m["value"], m["loadFromBlackboard"].as_i64() == Some(1)])).collect::<Vec<_>>(),
            "abnormal": abnormal,
            "override_type": b["overrideType"], "override_key": b["overrideKey"],
            "disable_override": b["disableOverride"].as_i64() == Some(1),
            "max_stack": b["maxStackCnt"], "life_type": b["lifeTimeType"], "life": b["lifeTime"],
            "trigger": [b["triggerLifeType"], b["triggerCnt"], b["triggerInterval"], b["waitFirstTriggerInterval"].as_i64() == Some(1), b["firstTriggerInterval"]],
        })
    };
    for (k, e) in bindings["entities"].as_object().into_iter().flatten() {
        let mut classes = std::collections::BTreeSet::new();
        let mut parts = Vec::new();
        for c in e["components"].as_array().into_iter().flatten() {
            let class = c["class"].as_str().unwrap_or("").to_string();
            classes.insert(class.clone());
            let f = &c["fields"];
            if f.get("_options").is_none() {
                continue;
            }
            let o = &f["_options"];
            let mut buffs = Vec::new();
            for b in f["_buffs"].as_array().into_iter().flatten() {
                buffs.push(buff(b, &mut used));
            }
            for d in f["_deckBuffs"].as_array().into_iter().flatten() {
                buffs.push(buff(&d["buff"], &mut used));
            }
            parts.push(json!({
                "class": class,
                "target_side": o["targetSide"],
                "profession_mask": if o["enableAdvancedOptions"].as_i64() == Some(1) { o["professionMask"].clone() } else { Value::Null },
                "buffs": buffs,
            }));
        }
        globals.insert(k.clone(), json!({"classes": classes, "parts": parts}));
    }
    let mut tpl = serde_json::Map::new();
    for k in used {
        if let Some(t) = templates.get(&k) {
            tpl.insert(k, json!({"eventToActions": t["eventToActions"]}));
        }
    }
    json!({
        "schema": "ak_game.global-buffs.v1",
        "source": format!("{} ({}); buff_template_data.json", bindings["apk"].as_str().unwrap_or(""), bindings["generated_at"].as_str().unwrap_or("")),
        "globals": globals,
        "templates": tpl,
    })
}
