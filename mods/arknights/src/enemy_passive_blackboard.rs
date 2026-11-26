//! [STUB PassiveBuffAbility] Event-time operands for ordinary passive graphs.
//! The Buff instance owns mutable values; plans only retain slot references.
use crate::{
    fp::Fp,
    nodes::{BbRef, Op},
};

thread_local! {static INITIAL_READS:std::cell::RefCell<Vec<String>>=const{std::cell::RefCell::new(Vec::new())};}
pub(crate) fn initial_read(key: &str) -> bool {
    INITIAL_READS.with(|v| v.borrow().iter().any(|k| k.eq_ignore_ascii_case(key)))
}

/// Bind the ordinary BuffData, allowing only initialization reads whose
/// live consumer is installed below. Other compile-time reads still refuse.
pub fn bind_buff(
    b: &crate::prefab::PrefabBuff,
    bb: &dyn Fn(&str) -> Option<f64>,
    enemy: bool,
    known: bool,
) -> Result<Option<crate::component::CBuff>, String> {
    if let Some(result)=crate::enemy_passive_event_hosts::bind_literal(b,bb,enemy,known){return result;}
    crate::nodes::with_rt_family(b, || {
        let mut allowed = Vec::new();
        if b.trigger.is_some() {
            allowed.extend([
                "interval".into(),
                "first_trigger_interval".into(),
                "trig_cnt".into(),
            ]);
        }
        if let Some(body) = crate::prefab::template_info(&b.template).and_then(|t| t.body.as_ref())
        {
            for node in body["eventToActions"]["ON_BUFF_START"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if node["$type"]
                    .as_str()
                    .is_some_and(|s| s.contains("+UpdateBuffAttributeModifier,"))
                {
                    if let Some(attr) = node["_attributeType"]
                        .as_str()
                        .and_then(|s| crate::attributes::Attr::from_bb_key(&s.to_ascii_lowercase()))
                    {
                        allowed.push(attr.bb_key().into());
                    }
                }
            }
        }
        let previous = INITIAL_READS.with(|v| std::mem::replace(&mut *v.borrow_mut(), allowed));
        let mut result = crate::component::bind_buff(b, bb, enemy, known);
        INITIAL_READS.with(|v| *v.borrow_mut() = previous);
        if let Ok(Some(bound)) = &mut result {
            crate::enemy_passive_attachment_appearance_hosts::finish_owned_state(b,bound);
            if let Some(graph) = &mut bound.graph {
                if graph.ops(crate::nodes::Ev::BuffTrigger).is_some() {
                    let resolved = |key: &str| {
                        b.bb.iter()
                            .find(|(k, _, _)| k.eq_ignore_ascii_case(key))
                            .map(|(_, v, _)| *v)
                            .or_else(|| {
                                bb(&if b.strip_bb {
                                    format!("{}.{key}", b.key)
                                } else {
                                    key.into()
                                })
                            })
                    };
                    bind_timing(std::sync::Arc::make_mut(graph), b, &resolved)?;
                }
            }
        }
        result
    })
}

/// [STUB PassiveBuffAbility] Same ordinary attach entries, with the native
/// nearest Talent/common ability board, after successful ordinary bindings
/// have been retained. No alternative combat dispatcher.
pub(crate) fn bind_passives(
    t: &crate::data::EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
    out: &mut crate::component::CompPlan,
) -> std::collections::BTreeSet<String> {
    use crate::component::{CAbility, CKind};
    let mut paths = std::collections::BTreeSet::new();
    for a in p.comps.iter().filter(|a| a.class == "PassiveBuffAbility") {
        if out
            .abilities
            .iter()
            .any(|old| old.path == a.path && old.class == a.class && !matches!(old.kind,CKind::Dormant))
        {
            continue;
        }
        if p.at(&a.path)
            .any(|c| !matches!(c.class.as_str(), "PassiveBuffAbility" | "Talent" | "MeleeAttack")
                && !(c.class=="ExtraAbilities" && crate::enemy_attack_context_hosts::extras_ready(p,c,out))
                && !out.abilities.iter().any(|bound|bound.path==c.path && bound.class==c.class && matches!(bound.kind,crate::component::CKind::CastingComponent{..})))
        {
            continue;
        }
        if a.opt_i64("_ignoreIfOwnerDead") != 0 || a.opt_i64("_forceAsDmgOrHealAbility") != 0 {
            continue;
        }
        let needs_board = p.at(&a.path).any(|c|c.kind=="talent"&&c.opt_i64("_attackBlackboardModeIndex")>=0) || a.buffs.values().flatten().any(|b| {
            !b.mods.is_empty() || b.load_from_db && b.key == "status_resistance[inf]"
                || crate::prefab::template_info(&b.template).is_some_and(|info| {
                    info.kinds.iter().any(|k| {
                        crate::enemy_environment_tile_condition_hosts::NODE_KINDS.contains(&k.as_str()) || matches!(
                            k.as_str(),
                            "AssignSpecificPositionAmongPositionListToBlackboard" | "FilterByBlackboardValue"
                                | "FilterByBuffStackCount"
                                | "SummonEnemiesFollowMyRoute"
                                | "NoSourceDamage"
                                | "AssignBackwardTileToBB"
                                | "UpdateBuffAttributeModifier"
                                | "DamageViaMaxHpRatio"
                                | "DamageScale"
                                | "TriggerAbility"
                        )
                    })
                })
        });
        if !needs_board {
            continue;
        }
        let board = crate::enemy_casting_buff::board(t, &a.path);
        let bb = |key: &str| {
            board
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| *v)
        };
        let _strings = crate::component::AbilityBbStr::set(
            crate::enemy_casting_buff::board_strings(t, &a.path),
        );
        let buffs = a
            .buffs
            .get("_buffs")
            .into_iter()
            .flatten()
            .map(|b| crate::enemy_casting_buff::bind_literal(b, &bb, true, true))
            .filter_map(Result::transpose)
            .collect::<Result<Vec<_>, _>>();
        let Ok(buffs) = buffs else { continue };
        let selector = if a.opts.get("_selector").is_some_and(|v| !v.is_null()) {
            match crate::selector_runtime::compile_selector(p, a, &bb) {
                Ok(s) => Some(std::sync::Arc::new(s)),
                Err(_) => continue,
            }
        } else {
            None
        };
        let mode = p
            .comps
            .iter()
            .find(|c| c.kind == "unit")
            .and_then(|c| c.opts.get("_modes"))
            .and_then(|v| v.as_array())
            .and_then(|modes| {
                modes.iter().position(|m| {
                    m["$ref"]
                        .as_str()
                        .and_then(|s| s.rsplit_once('#'))
                        .is_some_and(|(root, _)| a.path.starts_with(&format!("{root}/")))
                })
            })
            .map(|i| i as u8);
        out.abilities.retain(|old|!(old.path==a.path&&old.class==a.class&&matches!(old.kind,CKind::Dormant)));
        out.abilities.push(CAbility {
            skill_inactive: false,
            toggle_group: None,
            alias: a
                .alias
                .clone()
                .unwrap_or_else(|| a.path.rsplit('/').next().unwrap_or("").into()),
            selector,
            path: a.path.clone(),
            class: a.class.clone(),
            kind: CKind::Passive { buffs },
            talent: true,
            mode,
        });
        if let Some(tc) = p
            .comps
            .iter()
            .filter(|c| {
                c.kind == "talent"
                    && (c.path == a.path || a.path.starts_with(&format!("{}/", c.path)))
            })
            .max_by_key(|c| c.path.len())
        {
            let family = tc.opt_str("_overwriteTalentKey");
            let family = if family.is_empty() {
                tc.path.rsplit('/').next().unwrap_or("")
            } else {
                family
            };
            out.owned_families.insert(family.to_ascii_lowercase());
            let prefix = format!("{}.", family.to_ascii_lowercase());
            out.consumed_keys.extend(
                t.talent_bb
                    .iter()
                    .filter(|(k, _, _)| k.to_ascii_lowercase().starts_with(&prefix))
                    .map(|(k, _, _)| k.clone()),
            );
        }
        paths.insert(a.path.clone());
    }
    paths
}

/// [STUB Ability.AddPassiveBuffs] Empty action templates can still be data
/// donors. Copy their scoped creator DataPairs into the ordinary Buff's
/// initial numeric/string storage; named writes override these initial values.
pub(crate) fn materialize_passive_boards(
    t: &crate::data::EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
    out: &mut crate::component::CompPlan,
) {
    let mut consumed = std::collections::BTreeSet::new();
    for ability in &mut out.abilities {
        if ability.class != "PassiveBuffAbility" {
            continue;
        }
        let crate::component::CKind::Passive { buffs } = &mut ability.kind else {
            continue;
        };
        let Some(raw) = p
            .at(&ability.path)
            .find(|a| a.class == "PassiveBuffAbility")
        else {
            continue;
        };
        let talent = p
            .comps
            .iter()
            .filter(|c| {
                c.kind == "talent"
                    && (c.path == ability.path || ability.path.starts_with(&format!("{}/", c.path)))
            })
            .max_by_key(|c| c.path.len());
        let prefix = talent.map(|c| {
            let name = c.opt_str("_overwriteTalentKey");
            format!(
                "{}.",
                if name.is_empty() {
                    c.path.rsplit('/').next().unwrap_or("")
                } else {
                    name
                }
            )
        });
        let creator = t
            .talent_bb
            .iter()
            .filter_map(|(key, value, string)| {
                let prefix = prefix.as_ref()?;
                key.to_ascii_lowercase()
                    .starts_with(&prefix.to_ascii_lowercase())
                    .then(|| {
                        (
                            key[prefix.len()..].to_string(),
                            *value,
                            string.clone(),
                            key.clone(),
                        )
                    })
            })
            .collect::<Vec<_>>();
        for buff in buffs {
            let Some(source) = raw
                .buffs
                .get("_buffs")
                .into_iter()
                .flatten()
                .find(|b| b.key == buff.key)
            else {
                continue;
            };
            let mut data = if source.load_from_db {
                crate::prefab::get()
                    .db_buffs
                    .get(&source.key)
                    .cloned()
                    .unwrap_or_else(|| source.clone())
            } else {
                source.clone()
            };
            for pair in &source.bb {
                if let Some(old) = data
                    .bb
                    .iter_mut()
                    .find(|old| old.0.eq_ignore_ascii_case(&pair.0))
                {
                    *old = pair.clone();
                } else {
                    data.bb.push(pair.clone());
                }
            }
            let strip = format!("{}.", data.key);
            let mut entries = Vec::new();
            for (key, value, string, original) in &creator {
                let key = if data.strip_bb {
                    if !key
                        .to_ascii_lowercase()
                        .starts_with(&strip.to_ascii_lowercase())
                    {
                        continue;
                    }
                    key[strip.len()..].to_string()
                } else {
                    key.clone()
                };
                if data
                    .bb
                    .iter()
                    .any(|(own, _, _)| own.eq_ignore_ascii_case(&key))
                {
                    continue;
                }
                entries.push((key, *value, string.clone()));
                // Attack-board parameters still require the attack's own
                // consumer; merely carrying a DataPair cannot cover them.
                if !original.contains("attack@") {consumed.insert(original.clone());}
            }
            entries.extend(data.bb.iter().cloned());
            for (key, value, string) in entries {
                if let Some(old) = buff
                    .peek
                    .iter_mut()
                    .find(|(old, _)| old.eq_ignore_ascii_case(&key))
                {
                    old.1 = Some(value as f32);
                } else {
                    buff.peek.push((key.clone(), Some(value as f32)));
                }
                if let Some(string) = string {
                    let g = std::sync::Arc::make_mut(buff.graph.get_or_insert_with(|| {
                        std::sync::Arc::new(crate::nodes::Graph::default())
                    }));
                    if let Some((_, old)) = g
                        .bound_strings
                        .iter_mut()
                        .find(|(old, _)| old.eq_ignore_ascii_case(&key))
                    {
                        *old = string;
                    } else {
                        g.bound_strings.push((key.to_ascii_lowercase(), string));
                    }
                }
            }
        }
    }
    out.consumed_keys.extend(consumed);
}

#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    RequiredInput(String),
    Timing {
        trigger: Option<(i64, i64, f64, bool, f64)>,
        interval: BbRef,
        first: BbRef,
        count: BbRef,
    },
    Range {
        source: crate::nodes::Role,
        target: crate::nodes::Role,
        radius: BbRef,
        serialized: f32,
    },
    Attribute {
        attr: crate::attributes::Attr,
        formula: usize,
        value: BbRef,
        serialized: f32,
    },
    Summon {
        node: Box<Op>,
        count: BbRef,
        delay: BbRef,
        bound: BbRef,
    },
    Damage {
        node: Box<Op>,
        value: BbRef,
        multiplier: Option<BbRef>,
        scale: BbRef,
        environment: BbRef,
    },
    Backward {
        node: Box<Op>,
        distance: BbRef,
    },
    Switch {
        node: Box<Op>,
        mode: BbRef,
    },
    Stack {
        node: Box<Op>,
        threshold: BbRef,
        peeling: i64,
    },
}

/// [STUB Buff.Reset] Defaults/calculations run before scheduling the first
/// periodic callback. Keep the authored timer data for each new instance.
pub(crate) fn bind_timing(
    g: &mut crate::nodes::Graph,
    b: &crate::prefab::PrefabBuff,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<(), String> {
    g.trigger = crate::nodes::rt_allow(|| crate::component::trigger_timing(b, bb))?;
    if ["interval", "first_trigger_interval", "trig_cnt"]
        .iter()
        .any(|k| crate::nodes::rt_index(k).is_some())
    {
        let op = Op::PassiveBlackboard(Box::new(Plan::Timing {
            trigger: b.trigger,
            interval: crate::nodes::bbref("interval", bb),
            first: crate::nodes::bbref("first_trigger_interval", bb),
            count: crate::nodes::bbref("trig_cnt", bb),
        }));
        if let Some((_, ops)) = g
            .events
            .iter_mut()
            .find(|(e, _)| *e == crate::nodes::Ev::BuffStart)
        {
            ops.push(op);
        } else {
            g.events.push((crate::nodes::Ev::BuffStart, vec![op]));
        }
    }
    Ok(())
}

/// Retain the ordinary node's validated flags, roles and packet configuration.
/// Only the operands that can change between events are resolved by the Host.
pub(crate) fn compile(
    class: &str,
    a: &serde_json::Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Option<Result<Op, String>> {
    let operand = |key: &str| crate::nodes::bbref_live(key, bb);
    let dynamic = |key: &str| crate::nodes::rt_index(key).is_some();
    let bind =
        || crate::nodes::rt_allow(|| crate::nodes::compile_static_op(a, bb, strings)).map(Box::new);
    let result = match class {
        // Optional spawn_2/spawn_3 graphs are also authored on stages without
        // these routes. Their summon_cnt filter ends the Buff; missing route
        // data is an error only if a summon is actually requested.
        "SummonEnemiesFollowBranchRoute"
            if strings("branch_id").filter(|s| !s.is_empty()).is_none()
                && a["_defaultBranchId"].as_str().is_none_or(|s| s.is_empty()) =>
        {
            Ok(Plan::RequiredInput(
                "SummonEnemiesFollowBranchRoute branch_id missing at consumption".into(),
            ))
        }
        "CheckTargetInRange" => {
            return Some((|| {
                if a["_checkRadius"] != true
                    || a["_autoRange"] == true
                    || a["_customDirection"] == true
                    || a["_rangeId"].as_str().is_some_and(|v| !v.is_empty())
                {
                    return Err("CheckTargetInRange non-circular range unsupported".into());
                }
                let source = crate::nodes::role(&a["_soureceType"], "CheckTargetInRange source")?;
                let target = crate::nodes::role(&a["_targetType"], "CheckTargetInRange target")?;
                let serialized = a["_rangeRadius"]
                    .as_f64()
                    .ok_or("CheckTargetInRange radius missing")?
                    as f32;
                Ok(Op::PassiveBlackboard(Box::new(Plan::Range {
                    source,
                    target,
                    radius: operand("range_radius"),
                    serialized,
                })))
            })());
        }
        "UpdateBuffAttributeModifier" => {
            let attr = match a["_attributeType"]
                .as_str()
                .and_then(|s| crate::attributes::Attr::from_bb_key(&s.to_ascii_lowercase()))
            {
                Some(attr) => attr,
                None => {
                    return Some(Err(
                        "UpdateBuffAttributeModifier attribute unsupported".into()
                    ))
                }
            };
            let formula = match a["_formulaType"].as_str() {
                Some("ADDITION") => 0,
                Some("MULTIPLIER") => 1,
                Some("FINAL_ADDITION") => 2,
                Some("FINAL_SCALER") => 3,
                _ => return Some(Err("UpdateBuffAttributeModifier formula unsupported".into())),
            };
            let Some(serialized) = a["_value"].as_f64() else {
                return Some(Err("UpdateBuffAttributeModifier value missing".into()));
            };
            Ok(Plan::Attribute {
                attr,
                formula,
                value: if a["_useBlackboard"] == true {
                    operand(attr.bb_key())
                } else {
                    BbRef::Lit(Some(serialized as f32))
                },
                serialized: serialized as f32,
            })
        }
        "IfConditions" => {
            let parse = |v: &serde_json::Value| crate::nodes::compile_list(v, bb, strings);
            return Some((|| {
                let conditions = a["_conditionsNode"]
                    .as_array()
                    .filter(|v| !v.is_empty())
                    .ok_or("IfConditions conditions missing")?;
                let yes = parse(&a["_succeedNodes"])?;
                let no = parse(&a["_failNodes"])?;
                let all = a["_isAnd"] == true;
                let mut tail = if all { yes.clone() } else { no.clone() };
                for raw in conditions.iter().rev() {
                    let cond = crate::nodes::compile_op(raw, bb, strings)?;
                    tail = vec![Op::IfElse {
                        cond: Box::new(cond),
                        then: if all { tail.clone() } else { yes.clone() },
                        els: if all { no.clone() } else { tail },
                    }];
                }
                Ok(tail.remove(0))
            })());
        }
        "SummonEnemiesFollowMyRoute"
            if ["cnt", "delay", "offset_bound"].iter().any(|k| dynamic(k)) =>
        {
            bind().map(|node| Plan::Summon {
                node,
                count: operand("cnt"),
                delay: operand("delay"),
                bound: operand("offset_bound"),
            })
        }
        "NoSourceDamage"
            if a["_damageKey"].as_str().is_some_and(dynamic)
                || dynamic("atk_scale")
                || dynamic("environment_dmage_flag")
                || a["_multiplierByKey"] == true
                    && a["_multiplierKey"].as_str().is_some_and(dynamic) =>
        {
            bind().map(|node| Plan::Damage {
                node,
                value: operand(a["_damageKey"].as_str().unwrap()),
                multiplier: (a["_multiplierByKey"] == true)
                    .then(|| operand(a["_multiplierKey"].as_str().unwrap())),
                scale: operand("atk_scale"),
                environment: operand("environment_dmage_flag"),
            })
        }
        "AssignBackwardTileToBB"
            if dynamic(
                a["_distanceCustomKey"]
                    .as_str()
                    .filter(|k| !k.is_empty())
                    .unwrap_or("dist"),
            ) =>
        {
            bind().map(|node| Plan::Backward {
                node,
                distance: operand(
                    a["_distanceCustomKey"]
                        .as_str()
                        .filter(|k| !k.is_empty())
                        .unwrap_or("dist"),
                ),
            })
        }
        "SwitchMode"
            if a["_loadModeFromBlackboard"] == true
                && a["_restoreDefault"] != true
                && crate::nodes::rt_live_index("mode").is_some() =>
        {
            bind().map(|node| Plan::Switch {
                node,
                mode: operand("mode"),
            })
        }
        "FilterByBuffStackCount"
            if a["_stackCountKey"]
                .as_str()
                .is_some_and(|key| crate::nodes::rt_live_index(key).is_some()) =>
        {
            let mut literal = a.clone();
            literal["_stackCountKey"] = serde_json::Value::Null;
            crate::nodes::compile_static_op(&literal, bb, strings).map(|node| Plan::Stack {
                node: Box::new(node),
                threshold: operand(a["_stackCountKey"].as_str().unwrap()),
                peeling: a["_stackCountPeeling"].as_i64().unwrap_or(0),
            })
        }
        _ => return None,
    };
    Some(result.map(|p| Op::PassiveBlackboard(Box::new(p))))
}

/// [STUB Blackboard] Missing live operands remain missing. Optional operands
/// use only the default serialized on the original node, never a made-up zero.
pub fn live_value(value: Option<f32>, operand: BbRef, serialized: f32) -> Option<f32> {
    match (value, operand) {
        (Some(v), _) => Some(v),
        (None, BbRef::Lit(None)) => Some(serialized),
        _ => None,
    }
}

pub(crate) fn fp(value: f32) -> Fp {
    Fp::from_f32(value)
}
