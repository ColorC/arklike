//! [STUB Buff.OnAppliedModifier/RecordDamageModifier] Literal damage-event
//! adapters shared by Enemy, Character and collectible Buff callers.
use crate::{fp::Fp, nodes::{Cmp, Role}, prefab::TemplateInfo};
use serde_json::Value;
use std::collections::BTreeMap;

pub const NODE_KINDS: &[&str] = &[
    "MarkCurrentHpRatio", "FilterModifierByRealDelta", "FilterAbilityApplyWay",
    "SetAtkScaleZero", "CheckModifierContainsKey", "RecordDamageModifier",
];

pub(crate) fn template_info(key: &str) -> Option<&'static TemplateInfo> {
    static T: std::sync::OnceLock<BTreeMap<String, TemplateInfo>> = std::sync::OnceLock::new();
    T.get_or_init(|| serde_json::from_str(crate::rule_data_str!("enemy_damage_event_hosts.json")).expect("damage event templates")).get(key)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModifierTarget { Hp, Sp, Ep }
#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    MarkHp { at: Role, out: u8 },
    RealDelta { target: ModifierTarget, cmp: Cmp },
    ApplyWay { mask: i64 },
    ZeroScale,
    ContainsKey(String),
    RecordDamage { filter_cancelled: bool },
}

#[derive(Default, Debug)]
pub(crate) struct State {
    pub delta: Option<(u32, ModifierTarget, Fp)>,
    pub pending_key: Option<String>,
    pub active_key: Option<String>,
    pub records: BTreeMap<(u32, u32), Fp>, // (Buff instance, damage source)
}

pub(crate) fn compile(class: &str, a: &Value) -> Result<Plan, String> {
    let cx = crate::nodes::current_cx();
    match class {
        "MarkCurrentHpRatio" => {
            if !cx.buff || a["_markInBlackboard"] != true {
                return Err("MarkCurrentHpRatio reborn-ratio Host not installed".into());
            }
            Ok(Plan::MarkHp { at: crate::nodes::role(&a["_target"], "HP mark target")?,
                out: crate::nodes::rt_index("max_hp_ratio").ok_or("HP mark runtime board missing")? })
        }
        "FilterModifierByRealDelta" => {
            if !cx.applied { return Err("FilterModifierByRealDelta requires settled modifier".into()); }
            let target = match a["_modifierTargetType"].as_str() {
                Some("HP") => ModifierTarget::Hp, Some("SP") => ModifierTarget::Sp,
                Some("EP") => ModifierTarget::Ep,
                _ => return Err("FilterModifierByRealDelta target Host missing".into()),
            };
            let cmp = match a["_condType"].as_str() {
                Some("LT") => Cmp::Lt, Some("LE") => Cmp::Le, Some("GT") => Cmp::Gt,
                Some("GE") => Cmp::Ge, Some("EQUALS" | "EQ") => Cmp::Eq,
                _ => return Err("FilterModifierByRealDelta comparison missing".into()),
            };
            // EP modifiers have no generic applied event producer yet.
            if target == ModifierTarget::Ep { return Err("EP settled modifier Host not installed".into()); }
            Ok(Plan::RealDelta { target, cmp })
        }
        "FilterAbilityApplyWay" => {
            if !cx.calc {return Err("FilterAbilityApplyWay requires AttackInfo".into());}
            let mask=match a["_applyWayFilter"].as_str() {
                Some("NONE")=>0,Some("MELEE")=>1,Some("RANGED")=>2,Some("ALL"|"MELEE, RANGED")=>3,
                _=>return Err("FilterAbilityApplyWay mask missing".into()),
            };
            Ok(Plan::ApplyWay {mask})
        }
        "SetAtkScaleZero" => {
            if !cx.calc || a["_filterApplyWay"] == true {return Err("SetAtkScaleZero filtered AttackInfo Host missing".into());}
            Ok(Plan::ZeroScale)
        }
        "CheckModifierContainsKey" => {
            if !cx.modifier {return Err("CheckModifierContainsKey requires modifier".into());}
            Ok(Plan::ContainsKey(a["_customKey"].as_str().filter(|k|!k.is_empty()).ok_or("modifier key missing")?.into()))
        }
        "RecordDamageModifier" => {
            if !cx.applied {return Err("RecordDamageModifier requires settled modifier".into());}
            Ok(Plan::RecordDamage { filter_cancelled: a["_filterModifierCancelled"] == true })
        }
        _ => Err(format!("unsupported damage event node {class}")),
    }
}
