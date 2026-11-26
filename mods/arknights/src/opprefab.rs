//! C10-O operator prefab attack modes (`data/operator_modes.json`, made by
//! `m1run --extract-operator-modes <operators.json> <out>`).
//!
//! An operator prefab has one `UnitMode` per mode (`Modes/Default`, skill
//! modes `Modes/S1`.. `Modes/S3`); each mode's `Body/Attack` object is the
//! normal-attack ability and `Body/Attack/Trigger` carries its selector.
//! Per mode we keep the attack class, `_damageType` and the selector
//! target-count fields (AdvancedSelector.SetData, rule-spec:
//! `_limitTargetNum` 0 -> maxTargetNum 0x80, else blackboard
//! `_maxTargetKey` or `_maxNum`; `_limitedMaxTargetNumToBlockedCnt` /
//! `_allowZeroBlockCntLimit` read by name).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModeAttack {
    pub class: String,
    /// `_damageType` (0 none / 1 PHYSICAL / 2 MAGICAL / 3 TRUE...); -1 absent.
    pub damage_type: i64,
    pub selector: String,
    pub limit_target_num: i64,
    pub max_num: i64,
    pub limited_to_block_cnt: i64,
    pub allow_zero_block_cnt_limit: i64,
    /// UnitMode `_combat` ability class ("" none) and its `_damageType`:
    /// the attack used while the owner blocks (lord / agent prefabs).
    pub combat_class: String,
    pub combat_damage_type: i64,
    /// `UpdateAtkScaleByTraitData` on the attack object: `_defaultValue`
    /// (-1 absent); the attack's atk scale comes from the trait blackboard.
    pub trait_atk_scale: f64,
    /// The attack's `_activeBuffs` as opskillcc.rs names them.
    pub active_buffs: Vec<String>,
    /// AbstractBasicAttack `_atkScaleKey`: the attack blackboard key of its
    /// atk scale ("" = not extracted; the serialized default is "atk_scale").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub atk_scale_key: String,
    /// MultiMeleeAttack / MultiRangedAttack spell fields (None for any other
    /// class).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multi: Option<MultiHit>,
    /// The serialized `_activeBuffs` entries (index-aligned with
    /// `active_buffs`), kept only when one of them is a buff M1 does not
    /// name plainly (`!<buffKey>`): its BuffData for prefab::buff_of.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub active_buff_data: Vec<Value>,
}

/// The serialized spell fields of a MultiMeleeAttack / MultiRangedAttack
/// mode attack. MultiMeleeAttack.DoSetData (rule-spec PC):
/// m_additionalTimes = `_additionalTimes`, replaced by blackboard
/// "times" - 1 (floored at 0) when the blackboard has it; m_triggerDelta =
/// blackboard float or `_triggerDelta`. OnCastStart re-reads
/// "times" when `_refreshTimesOnCastStart`, starts the splitter when
/// `_splitDamage`, and binds the MultiEventListener to event 0x13 when
/// `_waitAttackEventForAllAttacks`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MultiHit {
    pub additional_times: i64,
    pub trigger_delta: f64,
    pub wait_all_attack_events: i64,
    pub split_damage: i64,
    pub refresh_times_on_cast_start: i64,
    pub min_post_delay: f64,
}

impl MultiHit {
    fn read(class: &str, f: &Value) -> Option<Self> {
        matches!(class, "MultiMeleeAttack" | "MultiRangedAttack").then(|| MultiHit {
            additional_times: f["_additionalTimes"].as_i64().unwrap_or(-1),
            trigger_delta: f["_triggerDelta"].as_f64().unwrap_or(0.0),
            wait_all_attack_events: f["_waitAttackEventForAllAttacks"].as_i64().unwrap_or(0),
            split_damage: f["_splitDamage"].as_i64().unwrap_or(0),
            refresh_times_on_cast_start: f["_refreshTimesOnCastStart"].as_i64().unwrap_or(0),
            min_post_delay: f["_minPostDelay"].as_f64().unwrap_or(0.0),
        })
    }
}

impl ModeAttack {
    /// The attack blackboard key its atk scale is read from (the asset
    /// default "atk_scale" when not extracted).
    pub fn scale_key(&self) -> &str {
        if self.atk_scale_key.is_empty() { "atk_scale" } else { &self.atk_scale_key }
    }

    /// BlockedOrAdvancedSelector with no target limit capped at the block
    /// count: every enemy the owner blocks (trait / skill 同时攻击阻挡的所有敌人).
    /// BlockedOrAdvancedSelectorWithRestPostSort only overrides OnPostFilter
    ///  (the order of the rest after the blocked list).
    pub fn all_blocked(&self) -> bool {
        matches!(self.selector.as_str(), "BlockedOrAdvancedSelector" | "BlockedOrAdvancedSelectorWithRestPostSort")
            && self.limit_target_num == 0
            && self.limited_to_block_cnt == 1
    }

    /// One target (`_limitTargetNum` 1, `_maxNum` 1), not capped at the
    /// block count (the field is absent on a plain AdvancedSelector).
    pub fn single(&self) -> bool {
        self.limit_target_num == 1 && self.max_num == 1 && self.limited_to_block_cnt != 1
    }

    /// A plain normal attack class (no multi-hit / splash / group wrapper).
    pub fn plain(&self) -> bool {
        matches!(self.class.as_str(), "MeleeAttack" | "RangedAttack")
    }

    /// C10-O lord split: a MeleeAttack `_combat` next to the `_attack`.
    pub fn combat_split(&self) -> bool {
        self.combat_class == "MeleeAttack" && self.plain()
    }

    pub fn dtype(&self) -> Option<crate::data::DamageType> {
        if matches!(self.class.as_str(), "RangedHeal" | "MeleeHeal") { return Some(crate::data::DamageType::Heal); }
        match self.damage_type {
            1 => Some(crate::data::DamageType::Physical),
            2 => Some(crate::data::DamageType::Magical),
            3 => Some(crate::data::DamageType::True),
            _ => None,
        }
    }
}

/// char id -> mode name -> attack.
pub type Modes = BTreeMap<String, BTreeMap<String, ModeAttack>>;

pub fn extract(operators_json: &Value) -> Modes {
    let mut out: Modes = BTreeMap::new();
    for (id, e) in operators_json["entities"].as_object().into_iter().flatten() {
        let comps: Vec<&Value> = e["components"].as_array().into_iter().flatten().collect();
        let mut modes = BTreeMap::new();
        for c in &comps {
            let path = c["go_path"].as_str().unwrap_or("");
            let segs: Vec<&str> = path.split('/').collect();
            if segs.len() != 5 || segs[1] != "Modes" || segs[3] != "Body" || segs[4] != "Attack" || c["kind"].as_str() != Some("ability") {
                continue;
            }
            let f = &c["fields"];
            let mode_path = segs[..3].join("/");
            let unit_mode = comps.iter().find(|m| m["go_path"].as_str() == Some(mode_path.as_str()) && m["class"].as_str() == Some("UnitMode"));
            let conventional_trigger = format!("{path}/Trigger");
            let trigger_path = unit_mode
                .and_then(|m| m["fields"]["_attackTrigger"]["$ref"].as_str())
                .and_then(|reference| reference.split_once('#'))
                .map_or(conventional_trigger.as_str(), |(path, _)| path);
            // P3 (11-19): the selector is the Trigger object's `selector`
            // binding kind; subclasses such as
            // BlockedOrAdvancedSelectorWithRestPostSort (saga S3) or
            // AdvancedSelectorWithinHpRatio do not end in "Selector".
            let sel = comps.iter().find(|s| s["go_path"].as_str() == Some(trigger_path) && s["kind"].as_str() == Some("selector"));
            let g = |k: &str| sel.map(|s| s["fields"][k].as_i64().unwrap_or(-1)).unwrap_or(-1);
            let combat = unit_mode.and_then(|m| m["fields"]["_combat"]["$ref"].as_str()).and_then(|r| r.split_once('#')).and_then(|(p, k)| comps.iter().find(|x| x["go_path"].as_str() == Some(p) && x["class"].as_str() == Some(k)));
            let upd = comps.iter().find(|x| x["go_path"].as_str() == Some(path) && x["class"].as_str() == Some("UpdateAtkScaleByTraitData") && x["fields"]["_overwrite"].as_i64() == Some(0));
            modes.insert(
                segs[2].to_string(),
                ModeAttack {
                    class: c["class"].as_str().unwrap_or("").to_string(),
                    damage_type: f["_damageType"].as_i64().unwrap_or(-1),
                    selector: sel.and_then(|s| s["class"].as_str()).unwrap_or("").to_string(),
                    limit_target_num: g("_limitTargetNum"),
                    max_num: g("_maxNum"),
                    limited_to_block_cnt: g("_limitedMaxTargetNumToBlockedCnt"),
                    allow_zero_block_cnt_limit: g("_allowZeroBlockCntLimit"),
                    combat_class: combat.and_then(|x| x["class"].as_str()).unwrap_or("").to_string(),
                    combat_damage_type: combat.map(|x| x["fields"]["_damageType"].as_i64().unwrap_or(-1)).unwrap_or(-1),
                    trait_atk_scale: upd.and_then(|x| x["fields"]["_defaultValue"].as_f64()).unwrap_or(-1.0),
                    active_buffs: crate::opskillcc::buff_list(&f["_activeBuffs"]),
                    atk_scale_key: f["_atkScaleKey"].as_str().unwrap_or("").to_string(),
                    multi: MultiHit::read(c["class"].as_str().unwrap_or(""), f),
                    active_buff_data: if crate::opskillcc::buff_list(&f["_activeBuffs"]).iter().any(|b| b.starts_with('!')) {
                        f["_activeBuffs"].as_array().cloned().unwrap_or_default()
                    } else {
                        Vec::new()
                    },
                },
            );
        }
        if !modes.is_empty() {
            out.insert(id.clone(), modes);
        }
    }
    out
}


pub fn modes(char_id: &str) -> Option<&'static BTreeMap<String, ModeAttack>> {
    static M: std::sync::OnceLock<Modes> = std::sync::OnceLock::new();
    M.get_or_init(|| {
        let mut modes: Modes = serde_json::from_str(crate::rule_data_str!("operator_modes.json")).expect("data/operator_modes.json");
        // [STUB UnitMode._attack] Mode children need not live at Body/Attack.
        // Read the authored UnitMode reference also for modes such as Disarmed.
        for (id, general) in &crate::opcomp::traits_data().mode_general {
            for (&index, comps) in general {
                let Some(name) = crate::opcomp::data().modes.get(id).and_then(|m|m.get(index as usize)) else {continue;};
                if modes.get(id).is_some_and(|m|m.contains_key(name)) {continue;}
                let Some(path) = comps.iter().find(|c|c.class=="UnitMode").and_then(|c|c.opts.get("_attack"))
                    .and_then(|v|v["$ref"].as_str()).and_then(|s|s.split_once('#')).map(|v|v.0) else {continue;};
                let Some(a) = comps.iter().find(|c|c.path==path && matches!(c.class.as_str(),"RangedAttack"|"MeleeAttack")) else {continue;};
                let Some(sel) = comps.iter().find(|c|c.path==format!("{path}/Trigger") && c.class=="AdvancedSelector") else {continue;};
                if !a.buffs.is_empty() {continue;}
                modes.entry(id.clone()).or_default().insert(name.clone(), ModeAttack {
                    class:a.class.clone(), damage_type:a.opt_i64("_damageType"), selector:sel.class.clone(),
                    limit_target_num:sel.opt_i64("_limitTargetNum"), max_num:sel.opt_i64("_maxNum"),
                    limited_to_block_cnt:-1, allow_zero_block_cnt_limit:-1,
                    combat_damage_type:-1, trait_atk_scale:-1.0,
                    atk_scale_key:a.opt_str("_atkScaleKey").into(), ..Default::default()
                });
            }
        }
        modes
    }).get(char_id)
}

/// The Default mode attack.
pub fn default_mode(char_id: &str) -> Option<&'static ModeAttack> {
    modes(char_id).and_then(|m| m.get("Default"))
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn healing_mode_uses_its_class_when_damage_enum_is_absent() {
        let mode = &super::modes("char_284_spot").unwrap()["S2"];
        assert_eq!(mode.damage_type,-1);
        assert_eq!(mode.dtype(),Some(crate::data::DamageType::Heal));
        assert_eq!(super::default_mode("char_284_spot").unwrap().dtype(),Some(crate::data::DamageType::Physical));
    }

    #[test]
    fn multi_mode_attacks_carry_their_spell_fields() {
        // bpipe S3 MultiMeleeAttack: 2 additional spells, each on an attack event.
        let m = super::modes("char_222_bpipe").unwrap()["S3"].multi.clone().unwrap();
        assert_eq!((m.additional_times, m.wait_all_attack_events, m.trigger_delta), (2, 1, 0.0));
        // angel S2-3 MultiRangedAttack: the timer branch, 0.05 s trigger delta.
        let m = super::modes("char_103_angel").unwrap()["S2-3"].multi.clone().unwrap();
        assert_eq!((m.additional_times, m.wait_all_attack_events), (0, 0));
        assert!((m.trigger_delta - 0.05).abs() < 1e-6);
        // single-spell classes carry none
        assert!(super::default_mode("char_222_bpipe").unwrap().multi.is_none());
        let n = super::modes("char_222_bpipe").unwrap().values().filter(|a| a.multi.is_some()).count();
        assert_eq!(n, 1);
    }

    #[test]
    fn templated_mode_attack_buffs_keep_their_buff_data() {
        // saga S3 attack `_activeBuffs`: saga_s_3[hit] (template, IMMEDIATELY).
        let m = &super::modes("char_362_saga").unwrap()["S3"];
        assert_eq!(m.active_buffs, ["!saga_s_3[hit]"]);
        let b = crate::prefab::buff_of(&m.active_buff_data[0]);
        assert_eq!((b.key.as_str(), b.template.as_str(), b.life_type), ("saga_s_3[hit]", "saga_s_3[hit]", 0));
        // plainly named buffs carry no data
        assert!(super::modes("char_222_bpipe").unwrap().values().all(|a| a.active_buff_data.is_empty()));
    }
}

/// Skill mode of skill index `i` (0-based): `Modes/S<i+1>` (or `s<i+1>`)
/// 假设：
///.
pub fn skill_mode(char_id: &str, skill_index: usize) -> Option<&'static ModeAttack> {
    let m = modes(char_id)?;
    m.get(&format!("S{}", skill_index + 1)).or_else(|| m.get(&format!("s{}", skill_index + 1)))
}

/// Review round 3b (`data/attack_motion.json`,
/// `tools/extract_attack_motion.py`): the TargetOptions motion mask of the
/// normal-attack selector of mode `mode` (the selector on the UnitMode
/// `_attackTrigger` object, else the `_attack` ability's own `_selector`;
/// bit 1 WALK, bit 2 FLY). None: the mode has no such selector, the
/// selector has no `_targetMotion` (EmptyRangeSelector,
/// ParallelGroupSelector,...), `_ignoreMotionMode` is set, or the two
/// selectors disagree (`attack_motion_conflict`) -- the candidates are then
/// not filtered by motion 假设：.
pub fn attack_motion(char_id: &str, mode: &str) -> Option<i64> {
    attack_motion_leaf().get(char_id)?.get(mode)?["motion"].as_i64()
}

/// Review round 3b: the mode's trigger selector and its attack ability's
/// own `_selector` both carry `_targetMotion` and disagree (which one gates
/// the normal attack is not read): the reason, for a refusal.
pub fn attack_motion_conflict(char_id: &str, mode: &str) -> Option<String> {
    let r = attack_motion_leaf().get(char_id)?.get(mode)?;
    (r["conflict"].as_bool() == Some(true)).then(|| format!("{char_id} mode {mode} normal-attack selector motion: {}", r["none"].as_str().unwrap_or("")))
}

fn attack_motion_leaf() -> &'static BTreeMap<String, BTreeMap<String, Value>> {
    static M: std::sync::OnceLock<BTreeMap<String, BTreeMap<String, Value>>> = std::sync::OnceLock::new();
    M.get_or_init(|| {
        let v: Value = serde_json::from_str(crate::rule_data_str!("attack_motion.json")).expect("data/attack_motion.json");
        assert_eq!(v["schema"], "ak_game.attack-motion.v1");
        serde_json::from_value(v["operators"].clone()).expect("attack_motion operators")
    })
}
