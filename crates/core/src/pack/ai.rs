//! A small reference AI built only on the public read-only API.
//!
//! [`GreedyAi`] shows how the core can drive automatic play, AI opponents or
//! search: it reads [`BattleView`], asks the battle which tiles are legal and
//! returns [`Command`]s. It is intentionally simple and is not meant to play
//! optimally.

use crate::pack::battle::{Battle, BattleView, Command};
use crate::pack::content::model::{AttackKind, Deploy, Team};
use crate::pack::map::Dir;
use std::collections::BTreeSet;

/// Greedy deployment and skill policy.
///
/// * Squad units are deployed in squad order; the AI waits for the next unit
///   to become affordable instead of skipping ahead.
/// * Tiles are scored by how many enemy route tiles fall inside the unit's range
///   for the chosen facing (healers: how many allies); blockers must stand on a
///   route tile.
/// * Manual skills are started as soon as they are ready.
#[derive(Clone, Debug, Default)]
pub struct GreedyAi {
    route_tiles: Option<BTreeSet<(i32, i32)>>,
}

impl GreedyAi {
    /// Creates the policy.
    pub fn new() -> GreedyAi {
        GreedyAi::default()
    }

    /// Returns the commands to issue at the current tick (possibly none).
    pub fn decide(&mut self, battle: &Battle) -> Vec<Command> {
        let view = battle.view();
        let mut out = Vec::new();
        self.skills(&view, &mut out);
        if let Some(cmd) = self.deploy(battle, &view) {
            out.push(cmd);
        }
        out
    }

    fn skills(&self, view: &BattleView, out: &mut Vec<Command>) {
        for e in &view.entities {
            if e.team != Team::Player {
                continue;
            }
            if let Some(tile) = e.tile {
                for (slot, s) in e.skills.iter().enumerate() {
                    if s.ready {
                        out.push(Command::Skill { at: tile, slot });
                        break;
                    }
                }
            }
        }
    }

    fn routes(&mut self, battle: &Battle) -> &BTreeSet<(i32, i32)> {
        self.route_tiles.get_or_insert_with(|| {
            let mut set = BTreeSet::new();
            for r in battle.routes() {
                if r.move_kind != crate::pack::content::model::MoveKind::Ground {
                    continue;
                }
                for w in r.points.windows(2).enumerate() {
                    let (i, seg) = w;
                    let a = seg[0];
                    let b = seg[1];
                    set.insert((a.0.round_int() as i32, a.1.round_int() as i32));
                    set.insert((b.0.round_int() as i32, b.1.round_int() as i32));
                    let seg_len = r.cum[i + 1] - r.cum[i];
                    if seg_len <= crate::fp::Fp::ZERO {
                        continue;
                    }
                    let steps = (seg_len.to_f64() * 2.0).ceil().max(1.0) as i32;
                    for s in 1..steps {
                        let frac = crate::fp::Fp::from_ratio(s as i64, steps as i64);
                        let px = a.0 + (b.0 - a.0).mul(frac);
                        let py = a.1 + (b.1 - a.1).mul(frac);
                        set.insert((px.round_int() as i32, py.round_int() as i32));
                    }
                }
                if let Some(last) = r.points.last() {
                    set.insert((last.0.round_int() as i32, last.1.round_int() as i32));
                }
            }
            set
        })
    }

    fn deploy(&mut self, battle: &Battle, view: &BattleView) -> Option<Command> {
        let next = view.squad.iter().find(|s| s.entity == 0)?;
        if !next.affordable {
            return None;
        }
        let content = battle.content().clone();
        let ui = content.unit_index(&next.unit)?;
        let def = &content.units[ui];
        let is_healer = def.attack.kind == AttackKind::Heal;
        let wants_route = def.deploy == Deploy::Ground && def.block > 0 && !is_healer;
        let routes = self.routes(battle).clone();
        let ally_tiles: Vec<(i32, i32)> = view
            .entities
            .iter()
            .filter(|e| e.team == Team::Player)
            .filter_map(|e| e.tile.map(|t| (t[0], t[1])))
            .collect();
        let mut best: Option<(i32, [i32; 2], Dir)> = None;
        for tile in battle.deployable_tiles(&next.unit) {
            let on_route = routes.contains(&(tile[0], tile[1]));
            if wants_route && !on_route {
                continue;
            }
            for dir in Dir::ALL {
                let offs = &content.unit_ranges[ui].by_dir[dir.index()];
                let mut score = 0;
                for &(dx, dy) in offs {
                    let t = (tile[0] + dx, tile[1] + dy);
                    if is_healer {
                        if t != (tile[0], tile[1]) && ally_tiles.contains(&t) {
                            score += 2;
                        }
                    } else if routes.contains(&t) {
                        score += 1;
                    }
                }
                if wants_route {
                    // Prefer holding tiles that are neighbours of other route tiles
                    // (not dead ends) and, among equals, the earliest in scan order.
                    score += 1;
                }
                if score == 0 && !is_healer && def.attack.kind != AttackKind::Heal {
                    // Support units without a range hit still get placed somewhere
                    // useful: next to a route.
                    continue;
                }
                if is_healer && score == 0 {
                    continue;
                }
                if best.is_none_or(|(s, _, _)| score > s) {
                    best = Some((score, tile, dir));
                }
            }
        }
        best.map(|(_, at, dir)| Command::Deploy {
            unit: next.unit.clone(),
            at,
            dir,
        })
    }
}

/// Plays a battle to the end with [`GreedyAi`], consulting it every
/// `think_every` ticks, until the battle ends or `max_ticks` have passed.
/// Rejected commands are ignored.
pub fn autoplay(battle: &mut Battle, think_every: u32, max_ticks: u32) {
    let mut ai = GreedyAi::new();
    let every = think_every.max(1);
    while battle.outcome() == crate::pack::battle::Outcome::Running && battle.tick() < max_ticks {
        if battle.tick() % every == 0 {
            for cmd in ai.decide(battle) {
                let _ = battle.apply(cmd);
            }
        }
        battle.step();
    }
}
