//! [STUB Talent.GenerateAttackBlackboard/AbstractAnimatedAbility.NewElementDamageNode]
//! Literal attack injury uses the authored element and attack@ blackboard.
//! A mode-local Talent contributes only while that mode is attached.
use crate::{
    component::CompPlan,
    data::EnemyTemplate,
    fp::Fp,
    prefab::{Comp, EnemyPrefab},
};

#[derive(Clone, Debug)]
pub struct Plan {
    pub element: u8,
    pub ratio: Fp,
    pub alias: String,
    pub cached: bool,
    pub silenceable: bool,
    pub default_ratio: Fp,
}

/// Captured at the spell: mode changes and subsequent ratio updates cannot
/// rewrite an already flying projectile. ATK stays live unless the asset caches it.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub element: u8,
    pub ratio: Fp,
    pub cached_atk: Option<Fp>,
}

pub(crate) fn merge_fields(fields: &mut crate::enemy_casting_buff::FieldFile) {
    let mut incoming: crate::enemy_casting_buff::FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_element_attack_payload_hosts_fields.json"))
    .expect("element attack fields");
    // Complete the class census, including attacks whose handbook describes
    // the injury under a passive rather than a plain attack sentence. Retain
    // already captured payload fields when the older binding also has them.
    let all: crate::enemy_casting_buff::FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_element_mode_inputs.json")).expect("ordinary element mode inputs");
    for (key, inputs) in all.enemies {
        let current = incoming.enemies.entry(key).or_default();
        for field in inputs {
            if let Some(old) = current.iter_mut().find(|c| c.component_index == field.component_index) {
                assert_eq!((&old.path, &old.class), (&field.path, &field.class));
                for (key, value) in field.opts { old.opts.entry(key).or_insert(value); }
            } else { current.push(field); }
        }
    }
    for (key, incoming) in incoming.enemies {
        let current = fields.enemies.entry(key).or_default();
        for field in incoming {
            if let Some(old) = current
                .iter_mut()
                .find(|old| old.component_index == field.component_index)
            {
                assert_eq!((&old.path, &old.class), (&field.path, &field.class));
                old.opts.extend(field.opts);
                if field.actions.is_some() {
                    old.actions = field.actions;
                }
            } else {
                current.push(field);
            }
        }
    }
}

fn mode_paths(p: &EnemyPrefab) -> Vec<&str> {
    p.comps
        .iter()
        .find(|c| c.kind == "unit")
        .and_then(|c| c.opts.get("_modes"))
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v["$ref"].as_str()?.rsplit_once('#').map(|v| v.0))
        .collect()
}

pub(crate) fn talent_in_mode(p: &EnemyPrefab, talent: &Comp, mode: usize) -> bool {
    if !crate::enemy_owner_buff_hosts::talent_in_mode(talent, mode) {
        return false;
    }
    // A child of a detached UnitMode has no attached Talent instance, even
    // with the serialized -1 (all attack boards) projection setting.
    mode_paths(p)
        .iter()
        .position(|path| talent.path.starts_with(&format!("{path}/")))
        .is_none_or(|attached| attached == mode)
}

fn family(c: &Comp) -> &str {
    let key = c.opt_str("_overwriteTalentKey");
    if key.is_empty() {
        c.path.rsplit('/').next().unwrap_or("")
    } else {
        key
    }
}

fn attack_leaves<'a>(
    p: &'a EnemyPrefab,
    path: &'a str,
    class: &'a str,
    stack: &mut Vec<String>,
) -> Result<Vec<&'a Comp>, String> {
    let identity = format!("{path}#{class}");
    if stack.iter().any(|v| v == &identity) {
        return Err(format!("native attack group reference cycle: {path}"));
    }
    let abilities = p
        .at(path)
        .filter(|c| c.class == class && matches!(c.kind.as_str(), "ability" | "attack"))
        .collect::<Vec<_>>();
    if abilities.len() != 1 {
        return Err(format!(
            "native attack group ability identity ambiguous: {identity}"
        ));
    }
    let a = abilities[0];
    if matches!(
        a.class.as_str(),
        "MeleeAttack" | "RangedAttack" | "MultiMeleeAttack" | "MultiRangedAttack"
    ) {
        return Ok(vec![a]);
    }
    if !matches!(
        a.class.as_str(),
        "AbilitySequenceGroup"
            | "AbilityParallelGroup"
            | "AbilityRandomGroup"
            | "AbilityFirstSucceedGroup"
    ) {
        return Ok(vec![]);
    }
    let refs = a
        .opts
        .get("_abilities")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| format!("{} native child list missing", a.class))?;
    stack.push(identity);
    let mut leaves = Vec::new();
    for reference in refs {
        let (child, class) = reference["$ref"]
            .as_str()
            .and_then(|r| r.rsplit_once('#'))
            .ok_or("native attack child typed reference missing")?;
        if !p.at(child).any(|c| c.class == class) {
            return Err(format!(
                "native attack child source absent: {child}#{class}"
            ));
        }
        leaves.extend(attack_leaves(p, child, class, stack)?);
    }
    stack.pop();
    Ok(leaves)
}

#[cfg(all(test, feature = "repo-tests"))]
mod r1_tests {
    use super::*;
    #[test]
    fn r1_typed_attack_references_preserve_missing_duplicate_and_cycle_rejections() {
        let melee = Comp { path: "u/Combat".into(), class: "MeleeAttack".into(), kind: "ability".into(), ..Default::default() };
        let empty = Comp { class: "EmptyAbility".into(), ..melee.clone() };
        let mut prefab = EnemyPrefab { comps: vec![melee.clone(), empty], ..Default::default() };
        assert!(attack_leaves(&prefab, "u/Combat", "EmptyAbility", &mut vec![]).unwrap().is_empty());
        assert_eq!(attack_leaves(&prefab, "u/Combat", "MeleeAttack", &mut vec![]).unwrap().len(), 1);
        assert!(attack_leaves(&prefab, "u/Combat", "RangedAttack", &mut vec![]).is_err());
        prefab.comps.push(melee);
        assert!(attack_leaves(&prefab, "u/Combat", "MeleeAttack", &mut vec![]).unwrap_err().contains("ambiguous"));
        let mut group = Comp { path: "u/Group".into(), class: "AbilitySequenceGroup".into(), kind: "ability".into(), ..Default::default() };
        group.opts.insert("_abilities".into(), serde_json::json!([{"$ref":"u/Group#AbilitySequenceGroup"}]));
        prefab.comps.push(group);
        assert!(attack_leaves(&prefab, "u/Group", "AbilitySequenceGroup", &mut vec![]).unwrap_err().contains("cycle"));
    }
}

pub(crate) fn prepare(t: &EnemyTemplate, p: &EnemyPrefab, out: &mut CompPlan) {
    for (mode, path) in mode_paths(p).into_iter().enumerate() {
        let Some(m) = p.at(path).find(|c| c.kind == "mode") else {
            continue;
        };
        for key in ["_attack", "_combat"] {
            let Some((path, class)) = m
                .opts
                .get(key)
                .and_then(|v| v["$ref"].as_str())
                .and_then(|v| v.rsplit_once('#'))
            else {
                continue;
            };
            let leaves = match attack_leaves(p, path, class, &mut Vec::new()) {
                Ok(v) => v,
                Err(why) => {
                    out.refused_attacks.insert(path.into(), why.clone());
                    out.refused.push(format!("{path}:ElementAttack ({why})"));
                    continue;
                }
            };
            for a in leaves {
                let path = a.path.as_str();
                let element = a.opt_i64("_elementDamageType");
                if element == 0 {
                    continue;
                }
                let result = (|| -> Result<Plan, String> {
                    let element = u8::try_from(element)
                        .ok()
                        .filter(|v| (1..=5).contains(v))
                        .ok_or("unknown attack element")?;
                    let default = a
                        .opts
                        .get("_epDamageRatio")
                        .and_then(|v| v.as_f64())
                        .ok_or("element ratio asset missing")?;
                    let prefix = a
                        .opts
                        .get("_metadata")
                        .and_then(|v| v["blackboardPrefix"].as_str())
                        .unwrap_or("");
                    let tail = format!("attack@{prefix}ep_damage_ratio");
                    let projected = p
                        .comps
                        .iter()
                        .filter(|c| c.kind == "talent" && talent_in_mode(p, c, mode))
                        .find_map(|c| {
                            let key = format!("{}.{}", family(c), tail);
                            t.talent_bb
                                .iter()
                                .find(|(k, _, _)| k.eq_ignore_ascii_case(&key))
                                .map(|row| (c, row))
                        });
                    let ratio = projected.map_or(default, |(_, row)| row.1);
                    if !ratio.is_finite() || ratio < 0. || !default.is_finite() || default < 0. {
                        return Err("invalid attack element ratio".into());
                    }
                    if let Some((_, row)) = projected {
                        out.consumed_keys.insert(row.0.clone());
                    }
                    let alias = a
                        .opts
                        .get("_metadata")
                        .and_then(|v| v["namedAsAlias"].as_str())
                        .filter(|v| !v.is_empty())
                        .or(a.alias.as_deref())
                        .unwrap_or_else(|| path.rsplit('/').next().unwrap_or(""))
                        .to_string();
                    Ok(Plan {
                        element,
                        ratio: Fp::from_data(ratio),
                        alias,
                        cached: a.opt_i64("_useCachedAtkOnly") != 0,
                        silenceable: projected.is_some_and(|(c, _)| c.class == "SilenceableTalent"),
                        default_ratio: Fp::from_data(default),
                    })
                })();
                match result {
                    Ok(plan) => {
                        out.attack_elements.insert((mode as u8, path.into()), plan);
                    }
                    Err(why) => {
                        out.refused_attacks.insert(path.into(), why.clone());
                        out.refused.push(format!("{path}:ElementAttack ({why})"));
                    }
                }
            }
        }
    }
}

/// [STUB AuraAbility/AppearSyncedTalent] The same contact Buff carries arts
/// and elemental damage. Existing attach/detach and range consumers own it.
pub(crate) fn prepare_auras(
    t: &EnemyTemplate,
    p: &EnemyPrefab,
    out: &mut CompPlan,
) -> std::collections::BTreeSet<String> {
    let mut paths = std::collections::BTreeSet::new();
    for a in p.comps.iter().filter(|c| c.class == "AuraAbility") {
        let board = crate::enemy_casting_buff::board(t, &a.path);
        let reads = std::cell::RefCell::new(std::collections::BTreeSet::new());
        let bb = |key: &str| {
            let value = board
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| *v);
            if value.is_some() { reads.borrow_mut().insert(key.to_ascii_lowercase()); }
            value
        };
        if bb("ep_damage_ratio").is_none() {
            continue;
        }
        let Some(tc) = p.at(&a.path).find(|c| c.kind == "talent") else {
            continue;
        };
        match crate::component::bind_physics_aura(p, a, &bb, true, true) {
            Ok(kind) => {
                out.abilities.push(crate::component::CAbility {
                    skill_inactive: false,
                    toggle_group: None,
                    alias: family(tc).into(),
                    selector: None,
                    path: a.path.clone(),
                    class: a.class.clone(),
                    kind,
                    talent: true,
                    mode: mode_paths(p)
                        .iter()
                        .position(|m| a.path.starts_with(&format!("{m}/")))
                        .map(|m| m as u8),
                });
                // [STUB AuraAbility/Buff.TriggerState] “持续对周围造成神经损伤”:
                // bind_physics_aura binds the actual Buff timer as well as its
                // damage/range. Retain those real reads (including interval),
                // rather than a payload-only allowlist after taking ownership.
                for key in reads.into_inner() {
                    let key = format!("{}.{key}", family(tc));
                    if let Some((key, _, _)) = t
                        .talent_bb
                        .iter()
                        .find(|(k, _, _)| k.eq_ignore_ascii_case(&key))
                    {
                        out.consumed_keys.insert(key.clone());
                    }
                }
                paths.insert(a.path.clone());
            }
            Err(why) => out.refused.push(format!("{}:AuraAbility ({why})", a.path)),
        }
    }
    paths
}

/// Count an update operand only when the bound ordinary cast actually
/// contains that UpdateAttackElementDamageScale node and its target ability.
pub(crate) fn finish(t: &EnemyTemplate, out: &mut CompPlan) {
    fn updates(op: &crate::nodes::Op, found: &mut Vec<(String, String, Fp)>) {
        use crate::nodes::Op;
        match op {
            Op::CastingAdjacent(p) => {
                if let crate::enemy_casting_adjacent::Plan::Element {
                    name, key, ratio, ..
                } = &**p
                {
                    found.push((name.clone(), key.clone(), *ratio));
                }
            }
            Op::IfElse { cond, then, els } => {
                updates(cond, found);
                for op in then.iter().chain(els) {
                    updates(op, found);
                }
            }
            _ => {
                for child in op.child_buffs() {
                    if let Some(g) = &child.0.graph {
                        for (_, ops) in &g.events {
                            for op in ops {
                                updates(op, found);
                            }
                        }
                    }
                }
            }
        }
    }
    let mut found = Vec::new();
    // Ordinary FSM attacks hold BuffDuringCastingFixed directly, without a
    // second CastingComponent ability. Inspect that same compiled payload.
    for (_, path) in out.attack_elements.keys() {
        if !crate::prefab::get()
            .enemy(&t.prefab)
            .is_some_and(|p| p.at(path).any(|c| c.class == "BuffDuringCastingFixed"))
        {
            continue;
        }
        if let Ok(plan) = crate::enemy_casting_buff::compile_component(t, path) {
            for b in plan.during.iter().flat_map(|d| &d.buffs) {
                if let Some(g) = &b.graph {
                    for (_, ops) in &g.events {
                        for op in ops {
                            updates(op, &mut found);
                        }
                    }
                }
            }
        }
    }
    for a in &out.abilities {
        let during = match &a.kind {
            crate::component::CKind::CastingComponent { plan } => plan
                .during
                .iter()
                .flat_map(|d| d.buffs.iter())
                .collect::<Vec<_>>(),
            _ => vec![],
        };
        for b in a
            .kind
            .buffs()
            .iter()
            .chain(a.kind.passive_buffs())
            .chain(during)
        {
            if let Some(g) = &b.graph {
                for (_, ops) in &g.events {
                    for op in ops {
                        updates(op, &mut found);
                    }
                }
            }
        }
    }
    for (name, operand, ratio) in found {
        if out
            .attack_elements
            .values()
            .any(|p| p.alias.eq_ignore_ascii_case(&name))
        {
            out.consumed_keys.extend(
                t.talent_bb
                    .iter()
                    .filter(|(key, value, _)| {
                        key.rsplit_once("attack@")
                            .is_some_and(|(_, tail)| tail.eq_ignore_ascii_case(&operand))
                            && Fp::from_data(*value) == ratio
                    })
                    .map(|(key, _, _)| key.clone()),
            );
        }
    }
}
