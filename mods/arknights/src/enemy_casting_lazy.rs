//! [STUB CreateBuff/CreateBuffs] Native graphs may form a cycle across
//! different events. Bind a recursive edge only when that event executes.
use crate::{
    nodes::{BbRef, Role},
    prefab::PrefabBuff,
};
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub struct Plan {
    pub buff: PrefabBuff,
    pub numeric: Vec<(String, Option<f64>)>,
    pub strings: Vec<(String, String)>,
    pub enemy_owner: bool,
    pub owner: Role,
    pub source: Option<Role>,
    pub derived: bool,
    pub finish_if_parent_done: bool,
    pub count: u32,
    pub count_from: Option<BbRef>,
    pub count_default: i64,
    pub peeling: i64,
}

pub(crate) fn template(b: &PrefabBuff) -> String {
    if b.load_from_db {
        crate::prefab::get()
            .db_buffs
            .get(&b.key)
            .map(|b| b.template.clone())
            .unwrap_or_default()
    } else {
        b.template.clone()
    }
}

/// Bind-time fields read a snapshot when the child is created. If the
/// enclosing graph writes any of them, eager binding would freeze old values.
pub(crate) fn needs_runtime_binding(buff: &PrefabBuff) -> bool {
    let row = if buff.load_from_db {
        crate::prefab::get().db_buffs.get(&buff.key).unwrap_or(buff)
    } else {
        buff
    };
    let runtime = |key: &str| {
        crate::nodes::rt_index(key).is_some()
            || (row.strip_bb && crate::nodes::rt_index(&format!("{}.{key}", row.key)).is_some())
    };
    row.mods.iter().any(|&(native, _, _, load)| {
        load && crate::attributes::Attr::from_native(native).is_some_and(|a| runtime(a.bb_key()))
    }) || (row.life_type == 1
        && runtime(if row.duration_key.is_empty() {
            "duration"
        } else {
            &row.duration_key
        }))
        || (row.priority.is_none() && row.priority_bb_keys.iter().any(|k| runtime(k)))
        || (row.trigger.is_some()
            && ["interval", "first_trigger_interval", "trig_cnt"]
                .iter()
                .any(|k| runtime(k)))
}

/// Capture the complete read vocabulary of the reachable source tree. A
/// closure is not enumerable, so collect serialized keys and the interpreter's
/// implicit native keys, including attribute names and stripped prefixes.
pub(crate) fn capture(
    buff: PrefabBuff,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
    enemy_owner: bool,
    owner: Role,
    source: Option<Role>,
    derived: bool,
    finish_if_parent_done: bool,
    count: u32,
) -> Plan {
    fn visit(
        key: &str,
        keys: &mut BTreeSet<String>,
        buffs: &mut BTreeSet<String>,
        seen: &mut BTreeSet<String>,
    ) {
        if key.is_empty() || !seen.insert(key.to_string()) {
            return;
        }
        if let Some(t) = crate::prefab::template_info(key).and_then(|t| t.body.as_ref()) {
            walk(t, keys, buffs, seen);
        }
    }
    fn walk(
        v: &Value,
        keys: &mut BTreeSet<String>,
        buffs: &mut BTreeSet<String>,
        seen: &mut BTreeSet<String>,
    ) {
        match v {
            Value::String(s) => {
                if !s.is_empty() {
                    keys.insert(s.to_ascii_lowercase());
                }
            }
            Value::Array(a) => {
                for v in a {
                    walk(v, keys, buffs, seen);
                }
            }
            Value::Object(m) => {
                if let Some(key) = m.get("buffKey").and_then(Value::as_str) {
                    buffs.insert(key.to_ascii_lowercase());
                }
                if let Some(key) = m.get("templateKey").and_then(Value::as_str) {
                    visit(key, keys, buffs, seen);
                }
                if m.get("loadFromDB") == Some(&Value::Bool(true)) {
                    if let Some(row) = m
                        .get("buffKey")
                        .and_then(Value::as_str)
                        .and_then(|k| crate::prefab::get().db_buffs.get(k))
                    {
                        keys.extend(row.bb.iter().map(|b| b.0.to_ascii_lowercase()));
                        visit(&row.template, keys, buffs, seen);
                    }
                }
                for v in m.values() {
                    walk(v, keys, buffs, seen);
                }
            }
            _ => {}
        }
    }
    let mut keys = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut seen = BTreeSet::new();
    visit(&template(&buff), &mut keys, &mut names, &mut seen);
    keys.extend(crate::nodes::rt_keys());
    keys.extend(
        crate::attributes::ALL_ATTRS
            .iter()
            .map(|a| a.bb_key().to_string()),
    );
    keys.extend(
        [
            "duration",
            "interval",
            "first_trigger_interval",
            "trig_cnt",
            "ability_name",
            "cnt",
            "delay",
            "enemy_key",
            "environment_dmage_flag",
            "force_flag",
            "key",
            "max_stack_cnt",
            "offset_bound",
            "projectile",
            "range_radius",
            "skill",
            "skill_name",
            "sp_ratio",
            "damage_scale",
            "damage_resistance",
            "heal_scale",
            "atk_scale",
            "force",
            "times",
            "min_cnt",
            "max_cnt",
            "prob",
            "probability",
            "range_id",
            "respawn_time",
            "sp",
            "mode",
            "hp_ratio",
            "value",
        ]
        .into_iter()
        .map(str::to_string),
    );
    keys.extend(buff.bb.iter().map(|v| v.0.to_ascii_lowercase()));
    keys.extend(buff.priority_bb_keys.iter().map(|v| v.to_ascii_lowercase()));
    if !buff.duration_key.is_empty() {
        keys.insert(buff.duration_key.to_ascii_lowercase());
    }
    names.insert(buff.key.to_ascii_lowercase());
    let short = keys.iter().cloned().collect::<Vec<_>>();
    for name in names {
        for key in &short {
            keys.insert(format!("{name}.{key}"));
        }
    }
    let numeric = keys
        .iter()
        .map(|k| (k.clone(), crate::nodes::rt_allow(|| bb(k))))
        .collect();
    let strings = keys
        .into_iter()
        .filter_map(|k| Some((k.clone(), strings(&k)?)))
        .collect();
    Plan {
        buff,
        numeric,
        strings,
        enemy_owner,
        owner,
        source,
        derived,
        finish_if_parent_done,
        count,
        count_from: None,
        count_default: count as i64,
        peeling: 0,
    }
}
#[cfg(all(test, feature = "repo-tests"))]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn shield() -> PrefabBuff {
        crate::prefab::get()
            .enemy("enemy_1562_cjtaot")
            .unwrap()
            .comps
            .iter()
            .flat_map(|c| c.buffs.values())
            .flatten()
            .find(|b| b.template == "enemy_cjtaot[damage_resistance]")
            .unwrap()
            .clone()
    }
    #[test]
    // TEXT enemy_1562_cjtaot damage_resistance "周期性获得物理与法术减伤"
    fn cyclic_source_graph_binds_only_the_back_edge_lazily() {
        let bound = crate::component::bind_buff(
            &shield(),
            &|k| match k {
                "damage_resistance" => Some(0.4),
                "interval" => Some(1.),
                _ => None,
            },
            true,
            true,
        )
        .unwrap()
        .unwrap();
        let g = bound.graph.unwrap();
        let listener = g
            .events
            .iter()
            .flat_map(|(_, ops)| ops)
            .find_map(|op| match op {
                crate::nodes::Op::CreateBuff { buff, .. } => Some(buff),
                _ => None,
            })
            .unwrap();
        let plan = listener
            .0
            .graph
            .as_ref()
            .unwrap()
            .events
            .iter()
            .flat_map(|(_, ops)| ops)
            .find_map(|op| match op {
                crate::nodes::Op::DeferredCreateBuff(plan) => Some(plan),
                _ => None,
            })
            .unwrap();
        assert_eq!(plan.buff.template, "enemy_cjtaot[damage_resistance]");
        assert!(!plan.derived);
        assert_eq!(
            plan.numeric
                .iter()
                .find(|(k, _)| k == "damage_resistance")
                .unwrap()
                .1,
            Some(0.4)
        );
        assert_eq!(plan.owner, Role::BuffOwner);
        assert!(plan.source.is_none());
    }
}
impl PartialEq for Plan {
    fn eq(&self, other: &Self) -> bool {
        serde_json::to_value(&self.buff).ok() == serde_json::to_value(&other.buff).ok()
            && self.numeric == other.numeric
            && self.strings == other.strings
            && self.enemy_owner == other.enemy_owner
            && self.owner == other.owner
            && self.source == other.source
            && self.derived == other.derived
            && self.finish_if_parent_done == other.finish_if_parent_done
            && self.count == other.count
            && self.count_from == other.count_from
            && self.count_default == other.count_default
            && self.peeling == other.peeling
    }
}
