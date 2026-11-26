//! A6 g9c: two buff-template action nodes, class-wide (rule-spec
//! spec, rule spec):
//!
//! * `Nodes.AOEElementDamage` -- Execute 10f4480, _GetTargets 10f4b60
//!   (+ lambdas 1108100 / 11081b0), _DealEpDamage 10f4910,.ctor 10f4f50;
//!   BattleFormula.CalculateElementDamage 686700 / 686530.
//! * `Nodes.AssignCurrentBlockVolumnToBB` -- Execute 109a960;
//!   Character.get_blockedTotalVolumn aaf330.
//!
//! Compile side only; `systems/enemy_element_block_nodes.rs` runs them.
//! Everything the original reads at Execute time (blackboard numbers) stays
//! an operand (`BbRef`): a key the buff's run-time family writes is read
//! from its live slot, any other key binds its value here.
//!
//! The original template bodies of the enemy prefab templates whose body
//! the extractor withheld only because of these two classes are served by
//! [`template_info`] (`data/enemy_element_block_templates.json`).
use crate::{component::TargetFilter, fp::Fp, nodes::{BbRef, Role}};
use serde_json::Value;

pub(crate) const NODE_KINDS: &[&str] = &["AOEElementDamage", "AssignCurrentBlockVolumnToBB"];

/// `_GetTargets` 10f4b60: `_useRadius` -> LitePhysicsUtil.FindTargetsInCircle
/// (radius = bb.GetFloatOrDefault("range_radius", 0f), L108-109); else
/// FindTargetsInBox(bb.GetStringOrDefault("range_id", `_rangeId`), L59-60).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Area {
    Circle(BbRef),
    /// None / empty: FindTargetsInBox a00d60 logs an error and returns an
    /// empty list (no exception).
    Box(Option<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Plan {
    /// Nodes.AOEElementDamage.Execute 10f4480 (fields, rule-symbols
    /// fields.jsonl: `_elementDamageType` +0x10, `_sourceType` +0x14,
    /// `_targetType` +0x18, `_isFixedEpDamage` +0x1c, `_fixedEpDamageKey`
    /// +0x20, `_fixedEpDamage` +0x28, `_useRadius` +0x2c, `_rangeId` +0x30,
    /// `_excludeTarget` +0x38, `_targetOptions` +0x40).
    AoeElement {
        /// GetActionTarget(`_sourceType`) (L66): the element source.
        source: Role,
        /// GetActionTarget(`_targetType`) (L68): the area centre and the
        /// `mainTarget` `_excludeTarget` skips.
        centre: Role,
        /// ElementType SANITY 1 / WATER 2 / FIRE 3 / DARK 4.
        element: u8,
        /// `_isFixedEpDamage`: (bb key `_fixedEpDamageKey`, `_fixedEpDamage`)
        /// -> max(bb.GetFpOrDefault(key, FP(_fixedEpDamage)), 0) (L118-125).
        fixed: Option<(Option<BbRef>, Fp)>,
        /// bb.GetFpOrDefault("ep_damage_ratio", 0) (L114-117).
        ratio: BbRef,
        area: Area,
        /// `_targetOptions` (TargetOptions.Init with the snapshot SOURCE's
        /// side, L105-110).
        filter: TargetFilter,
        exclude: bool,
    },
    /// Nodes.AssignCurrentBlockVolumnToBB.Execute 109a960 (`_targetType`
    /// +0x10, `_blackboardKey` +0x18). None: empty key (Execute -> false).
    BlockVolume { at: Role, out: Option<u8> },
}

impl Plan {
    /// Range ids resolved against range_table at battle construction
    /// (`Graph::range_ids`).
    pub(crate) fn range_ids(&self) -> Vec<String> {
        match self {
            Plan::AoeElement { area: Area::Box(Some(id)), .. } if !id.is_empty() => vec![id.clone()],
            _ => Vec::new(),
        }
    }
}

const AOE_FIELDS: &[&str] = &[
    "$type", "_elementDamageType", "_sourceType", "_targetType", "_isFixedEpDamage", "_fixedEpDamageKey",
    "_fixedEpDamage", "_useRadius", "_rangeId", "_excludeTarget", "_targetOptions",
];
const BLOCK_FIELDS: &[&str] = &["$type", "_targetType", "_blackboardKey"];

fn nonempty(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| !s.is_empty())
}

/// Graph compile hook (`nodes::compile_op`); None = not one of these classes.
pub(crate) fn compile(
    class: &str,
    a: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    bb_str: &dyn Fn(&str) -> Option<String>,
) -> Option<Result<crate::nodes::Op, String>> {
    if !NODE_KINDS.contains(&class) {
        return None;
    }
    Some(compile_plan(class, a, bb, bb_str).map(|p| crate::nodes::Op::ElementBlock(Box::new(p))))
}

pub(crate) fn compile_plan(
    class: &str,
    a: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    bb_str: &dyn Fn(&str) -> Option<String>,
) -> Result<Plan, String> {
    let fields = if class == "AOEElementDamage" { AOE_FIELDS } else { BLOCK_FIELDS };
    if let Some(k) = a.as_object().and_then(|o| o.keys().find(|k| !fields.contains(&k.as_str()))) {
        return Err(format!("{class} unknown field {k}"));
    }
    match class {
        "AOEElementDamage" => {
            // ElementType (rule-symbols): SANITY 1 WATER 2 FIRE 3 DARK 4;
            // other values (ANGER, NONE) have no element-bar Host here.
            let element = match a["_elementDamageType"].as_str() {
                Some("SANITY") => 1,
                Some("WATER") => 2,
                Some("FIRE") => 3,
                Some("DARK") => 4,
                other => return Err(format!("AOEElementDamage _elementDamageType {other:?}")),
            };
            let source = crate::nodes::role(&a["_sourceType"], "AOEElementDamage _sourceType")?;
            let centre = crate::nodes::role(&a["_targetType"], "AOEElementDamage _targetType")?;
            let filter = crate::nodes::target_options(&a["_targetOptions"]).map_err(|e| format!("AOEElementDamage {e}"))?;
            // Execute L118-125 reads the fixed amount on every call; only
            // _DealEpDamage L73-85 consumes it, and only with `_isFixedEpDamage`.
            let fixed = if a["_isFixedEpDamage"] == true {
                let base = a["_fixedEpDamage"].as_f64().ok_or("AOEElementDamage _fixedEpDamage")?;
                Some((nonempty(&a["_fixedEpDamageKey"]).map(|k| crate::nodes::bbref(k, bb)), Fp::from_data(base)))
            } else {
                None
            };
            // L116: literal _DAT_188ba4a08 -- the same literal the
            // ApplyElementDamage.ctor 10f84e0 stores as `_epDamageScale`
            // and UpdateAttackElementDamageScale.ctor 1108940 as
            // `_epDamageRatioKey`; 100 serialized `_epDamageScale` defaults
            // in buff_template_data read "ep_damage_ratio".
            let ratio = crate::nodes::bbref("ep_damage_ratio", bb);
            let area = if a["_useRadius"] == true {
                // _GetTargets L108: _DAT_188b5e290, the AOEDamage
                // _TryGetEntities 10f3cb0 L134 radius literal ("range_radius",
                // nodes.rs AOEDamage C9 resolution); default 0f (this class
                // has no `_radius` field).
                Area::Circle(crate::nodes::bbref("range_radius", bb))
            } else {
                // _GetTargets L59-60: _DAT_188b5de00, the AOEDamage range-id
                // literal ("range_id"), default `_rangeId`.
                Area::Box(bb_str("range_id").or_else(|| a["_rangeId"].as_str().map(str::to_string)))
            };
            Ok(Plan::AoeElement { source, centre, element, fixed, ratio, area, filter, exclude: a["_excludeTarget"] == true })
        }
        "AssignCurrentBlockVolumnToBB" => {
            // Blackboard.Assign on the action list's blackboard: the context
            // Buff's run-time blackboard.
            if !crate::nodes::current_cx().buff {
                return Err("AssignCurrentBlockVolumnToBB outside a buff blackboard".into());
            }
            let at = crate::nodes::role(&a["_targetType"], "AssignCurrentBlockVolumnToBB _targetType")?;
            let out = match nonempty(&a["_blackboardKey"]) {
                None => None,
                Some(k) => Some(
                    crate::nodes::rt_index(k)
                        .ok_or_else(|| format!("AssignCurrentBlockVolumnToBB {k}: not a run-time blackboard key"))?,
                ),
            };
            Ok(Plan::BlockVolume { at, out })
        }
        other => Err(format!("element/block node {other}")),
    }
}

/// Original buff_template_data bodies (zh_CN battle/buff_template_data.json)
/// of the enemy prefab templates whose body `prefab::extract` withheld only
/// because of the two classes above (enemy_shdfb_damage, enemy_duchns_boom),
/// plus enemy_shdfb_value: the `_passiveBuffs` template of the same
/// enemy_2154_shdfb DamageAura AuraAbility, withheld only because
/// AddBuffBlackboard (an interpreter kind, enemy_casting_bridge.rs) is not
/// in `component::EXECUTABLE_NODES`. enemy_ftsjc[aoe] and
/// flmlod_m4_enhance[shield] are already served by earlier hosts.
pub(crate) fn template_info(key: &str) -> Option<&'static crate::prefab::TemplateInfo> {
    static TABLE: std::sync::OnceLock<std::collections::BTreeMap<String, crate::prefab::TemplateInfo>> = std::sync::OnceLock::new();
    TABLE
        .get_or_init(|| {
            let raw: std::collections::BTreeMap<String, Value> =
                serde_json::from_str(crate::rule_data_str!("enemy_element_block_templates.json")).expect("element/block template bodies");
            raw.into_iter()
                .map(|(key, t)| {
                    let mut kinds = Vec::new();
                    crate::prefab::node_kinds(&t["eventToActions"], &mut kinds);
                    let info = crate::prefab::TemplateInfo {
                        kinds,
                        body: Some(serde_json::json!({ "eventToActions": t["eventToActions"] })),
                        on_event_priority: t.get("onEventPriority").cloned(),
                    };
                    (key, info)
                })
                .collect()
        })
        .get(key)
}
