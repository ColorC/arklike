//! [STUB MagicCircuitManager] Literal beam topology from registered sources
//! and redirectors. No enemy-ID rules or all-map connectivity.
use crate::{
    data::Cell,
    nodes::{Op, Role},
};
use std::collections::{BTreeMap, BTreeSet};

pub const NODE_KINDS: &[&str] = &[
    "RegisterMagicCircuitRoute",
    "UnregisterMagicCircuitRoute",
    "RegisterMagicCircuitSpAffect",
    "UnregisterMagicCircuitSpAffect",
    "CheckCharacterInMagicCircuit",
];

pub(crate) fn is_devour_skill(p: &crate::prefab::EnemyPrefab, path: &str) -> bool {
    p.at(path)
        .flat_map(|a| a.buffs.get("_activeBuffs").into_iter().flatten())
        .any(|b| matches!(b.template.as_str(),"enemy_common[devour]"|"enemy_common[devour_holder]"|"enemy_nhkodo_t[devour_holder]"|"enemy_dyrnge_devour[holder]"))
}
pub(crate) fn is_devour(plan: &crate::enemy_casting_buff::Plan) -> bool {
    plan.active.iter().any(|b| {
        b.graph.as_ref().is_some_and(|g| {
            g.events
                .iter()
                .flat_map(|(_, ops)| ops)
                .any(|op| matches!(op,Op::PassiveEvent(p)if matches!(**p,Plan::Devour { .. })) || matches!(op,Op::TemplateSummon(p)if matches!(**p,crate::enemy_template_summon_action_hosts::Node::Devour)))
        })
    })
}

fn assets() -> &'static serde_json::Value {
    static DATA: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_passive_event_hosts_fields.json"))
        .expect("event Host assets")
    })
}
pub(crate) fn circuit_projectile(key: &str) -> bool {
    assets()["circuit_projectiles"].get(key).is_some()
}

/// [STUB UberAnimationEffectEmitter] Both authored replacements currently
/// share the source animation's logical hit schedule. Verify that fact from
/// actual clips; do not turn unreadable animation assets into immediate hits.
pub(crate) fn emitter_timing(unit: &str, path: &str) -> Option<Result<(f64, f64), String>> {
    let a = &assets()["animation_emitters"][unit][path.split('#').next()?];
    if a.is_null() {
        return None;
    }
    Some((|| {
        let clip = |key: &str| -> Result<(f64, f64), String> {
            let c = &assets()["animations"][unit][key];
            let duration = c["duration"]
                .as_f64()
                .filter(|v| v.is_finite() && *v > 0.)
                .ok_or_else(|| {
                    format!("UberAnimationEffectEmitter animation asset missing {unit}/{key}")
                })?;
            let hit = c["events"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|e| e["name"] == "OnAttack")
                .and_then(|e| e["t"].as_f64())
                .filter(|v| v.is_finite() && *v >= 0. && *v <= duration)
                .ok_or_else(|| {
                    format!("UberAnimationEffectEmitter OnAttack asset missing {unit}/{key}")
                })?;
            Ok((duration, hit))
        };
        let source = clip(
            a["_sourceAnimKey"]
                .as_str()
                .ok_or("Uber emitter source animation missing")?,
        )?;
        for r in a["_replaceGroup"]
            .as_array()
            .ok_or("Uber emitter replacement list missing")?
        {
            let timing = clip(
                r["anim"]
                    .as_str()
                    .ok_or("Uber replacement animation missing")?,
            )?;
            if timing != source {
                return Err("UberAnimationEffectEmitter replacements have different hit schedules; scheduling Host missing".into());
            }
        }
        Ok(source)
    })())
}

pub(crate) fn bind_attack(
    t: &crate::data::EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
    out: &mut crate::component::CompPlan,
) {
    if !p
        .attack
        .as_ref()
        .and_then(|a| a.projectile.as_deref())
        .is_some_and(circuit_projectile)
    {
        return;
    }
    for key in ["atk_scale_2", "max_target"] {
        if crate::component::mode_attack_bb(t, 0, key).is_some() {
            let suffix = format!("attack@{key}");
            out.consumed_keys.extend(
                t.talent_bb
                    .iter()
                    .filter(|(k, _, _)| k.to_ascii_lowercase().ends_with(&suffix))
                    .map(|(k, _, _)| k.clone()),
            );
        } else {
            for a in p.comps.iter().filter(|a| {
                a.class == "RangedAttack" && circuit_projectile(a.opt_str("_projectileKey"))
            }) {
                let why = format!("magic circuit attack blackboard {key} missing");
                out.refused_attacks.insert(a.path.clone(), why.clone());
                out.refused.push(format!("{}:RangedAttack ({why})", a.path));
            }
        }
    }
}

/// [STUB TriggerAbility/MeleeAttack] The periodic scream owns its real
/// selector even though its instant attack shares a GameObject with the
/// listener. Retire only the obsolete unowned-range diagnostic.
pub(crate) fn bind_event_selectors(
    t: &crate::data::EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
    out: &mut crate::component::CompPlan,
) {
    for a in p.comps.iter().filter(|a| {
        a.class == "MeleeAttack"
            && a.opts
                .get("_metadata")
                .is_some_and(|m| m["namedAsAlias"] == "ScreamAttack")
    }) {
        if !out.abilities.iter().any(|b|b.path==a.path&&matches!(&b.kind,crate::component::CKind::Passive{buffs}if buffs.iter().any(|cb|cb.key=="dslntc_trigger_scream"))){continue;}
        let board = crate::enemy_casting_buff::board(t, &a.path);
        if let Ok(selector) = crate::selector_runtime::compile_selector(p, a, &|k| {
            board
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(k))
                .map(|(_, v)| *v)
        }) {
            let old = format!(
                "{}:PhysicsRange (outside an AuraAbility or a melee normal attack)",
                selector.range_path
            );
            out.refused.retain(|r| *r != old);
            for b in out
                .abilities
                .iter_mut()
                .filter(|b| b.path == a.path && b.class == "PassiveBuffAbility")
            {
                b.selector = Some(std::sync::Arc::new(selector.clone()));
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    Source { at: Role, add: bool },
    Turn { at: Role, add: bool },
    Contains { at: Role },
    Devour { deck_key: String },
    ReleaseDevour,
    Scream { ratio: f32 },
    DirectionHack,
}

/// [STUB enemy_nhkodo_t[devour_holder]] This native template is specific to
/// swallowing a blocker. Keep ordinary active-Buff delivery and real cards.
pub(crate) fn bind_literal(
    b: &crate::prefab::PrefabBuff,
    bb: &dyn Fn(&str) -> Option<f64>,
    enemy: bool,
    known: bool,
) -> Option<Result<Option<crate::component::CBuff>, String>> {
    if b.template == "trap_skzthx_passive" {
        return Some((|| {
            let mut base = b.clone();
            base.template = "empty".into();
            base.life_type = 2;
            let mut bound = crate::component::bind_buff(&base, bb, enemy, known)?
                .ok_or("direction passive data missing")?;
            bound.graph = Some(std::sync::Arc::new(crate::nodes::Graph {
                // The authored passive is ON_BUFF_LATE_ENABLE. This runs
                // after the owning unit has completed its born setup, which
                // is when the direction marker becomes visible to the four
                // child selectors.
                events: vec![(crate::nodes::Ev::BuffLateEnable, vec![Op::PassiveEvent(Box::new(Plan::DirectionHack))])],
                ..Default::default()
            }));
            Ok(Some(bound))
        })());
    }
    if !matches!(
        b.template.as_str(),
        "enemy_common[devour]" | "enemy_common[devour_holder]" | "enemy_nhkodo_t[devour_holder]" | "enemy_dyrnge_devour[holder]" | "dslntc_trigger_scream"
    ) {
        return None;
    }
    Some((|| {
        let resolved = |key: &str| {
            b.bb.iter()
                .find(|(k, _, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v, _)| *v)
                .or_else(|| {
                    if b.strip_bb {
                        bb(&format!("{}.{key}", b.key))
                    } else {
                        bb(key)
                    }
                })
        };
        let mut base = b.clone();
        base.template = "empty".into();
        base.life_type = 2;
        let mut bound = crate::component::bind_buff(&base, bb, enemy, known)?
            .ok_or("devour holder data missing")?;
        let (event, plan) = if b.template == "dslntc_trigger_scream" {
            bound.trigger_actions_known_empty = false;
            // [STUB dslntc_trigger_scream/MeleeAttack] "对周围我方单位持续造成神经损伤".
            let ratio = resolved("ep_damage_ratio").ok_or("scream ep_damage_ratio missing")?;
            if !ratio.is_finite() {
                return Err("scream ep_damage_ratio invalid".into());
            }
            (
                crate::nodes::Ev::BuffTrigger,
                Plan::Scream {
                    ratio: ratio as f32,
                },
            )
        } else {
            bound.life = Some(crate::fp::Fp::ZERO);
            let deck_key = match b.template.as_str() {
                "enemy_common[devour]" | "enemy_common[devour_holder]" => "deck_common_devour",
                "enemy_nhkodo_t[devour_holder]" => "enemy_nhkodo_t_devour",
                "enemy_dyrnge_devour[holder]" => "enemy_dyrnge_devour",
                _ => unreachable!(),
            };
            (crate::nodes::Ev::BuffStart, Plan::Devour { deck_key: deck_key.into() })
        };
        let mut events = vec![(event, vec![Op::PassiveEvent(Box::new(plan))])];
        if b.template != "dslntc_trigger_scream" {
            events.push((crate::nodes::Ev::BuffFinish, vec![Op::PassiveEvent(Box::new(Plan::ReleaseDevour))]));
        }
        bound.graph = Some(std::sync::Arc::new(crate::nodes::Graph {
            events,
            trigger: crate::component::trigger_timing(b, &resolved)?,
            ..Default::default()
        }));
        Ok(Some(bound))
    })())
}

pub(crate) fn compile(class: &str, v: &serde_json::Value) -> Option<Result<Op, String>> {
    if !NODE_KINDS.contains(&class) {
        return None;
    }
    Some((|| {
        let at = crate::nodes::role(&v["_targetType"], class)?;
        let p = match class {
            "RegisterMagicCircuitRoute" => Plan::Source { at, add: true },
            "UnregisterMagicCircuitRoute" => Plan::Source { at, add: false },
            "RegisterMagicCircuitSpAffect" => Plan::Turn { at, add: true },
            "UnregisterMagicCircuitSpAffect" => Plan::Turn { at, add: false },
            _ => Plan::Contains { at },
        };
        Ok(Op::PassiveEvent(Box::new(p)))
    })())
}

#[derive(Default, Debug)]
pub(crate) struct State {
    pub sources: BTreeSet<u32>,
    pub turns: BTreeSet<u32>,
    pub routes: Vec<Vec<Cell>>,
    pub inside: BTreeSet<u32>,
    pub devoured: BTreeSet<u32>,
    pub cards: BTreeMap<u32, usize>,
    pub attack_selectors: BTreeMap<
        (usize, usize),
        Result<Option<std::sync::Arc<crate::selector_runtime::SelectorSpec>>, String>,
    >,
}

/// [STUB MagicCircuitRoute] Walk a beam until its boundary or a repeated
/// directed cell. A redirector's actual facing chooses its output port.
/// A redirector changes the incoming beam to its placement direction.
pub fn route(
    start: Cell,
    direction: u8,
    turns: &BTreeMap<(i32, i32), u8>,
    passable: impl Fn(Cell) -> bool,
) -> Vec<Cell> {
    let mut cells = Vec::new();
    let mut visited = BTreeSet::new();
    let (mut cell, mut dir) = (start, direction);
    loop {
        if !visited.insert((cell.row, cell.col, dir)) {
            break;
        }
        if !cells.contains(&cell) {
            cells.push(cell);
        }
        let (dr, dc) = match dir {
            0 => (1, 0),
            1 => (0, 1),
            2 => (-1, 0),
            _ => (0, -1),
        };
        cell = Cell {
            row: cell.row + dr,
            col: cell.col + dc,
        };
        if let Some(&next) = turns.get(&(cell.row, cell.col)) {
            dir = next;
        } else if !passable(cell) {
            break;
        }
    }
    cells
}

pub fn connected(routes: &[Vec<Cell>], a: Cell, b: Cell) -> bool {
    let mut reached = vec![a];
    loop {
        let before = reached.len();
        for route in routes {
            if route.iter().any(|c| reached.contains(c)) {
                for c in route {
                    if !reached.contains(c) {
                        reached.push(*c);
                    }
                }
            }
        }
        if before == reached.len() {
            break;
        }
    }
    a != b && reached.contains(&b) || routes.iter().any(|r| r.contains(&a) && r.contains(&b))
}
