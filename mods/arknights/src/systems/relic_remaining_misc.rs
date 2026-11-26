//! [STUB RemainingRelicHosts] Side data, environment membership and run-end export.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    event::{Side, Sink},
    fp::Fp,
    relic_remaining::Plan,
    world::{Uid, World},
};
use std::collections::{BTreeMap, BTreeSet};
pub(crate) struct Host {
    p: Plan,
    held: BTreeMap<Uid, u32>,
    storm: BTreeSet<usize>,
}
impl<S: Sink> Battle<S> {
    pub fn remaining_token_cap(&self, id: &str, cap: u32) -> u32 {
        let add: i64 = self
            .relic_rest
            .plans
            .iter()
            .filter(|p| p.key == "char_attribute_add" && p.sel.char_ok(id, "TOKEN", "", true))
            .filter_map(|p| p.bb.num("max_deploy_count"))
            .map(|v| v as i64)
            .sum();
        (cap as i64 + add).max(0) as u32
    }
    pub(crate) fn remaining_mass_delta(&self, u: Uid) -> i64 {
        let Some(e) = self.world.enemy[u as usize] else {
            return 0;
        };
        let t = &self.level.enemies[e.template as usize];
        self.relic_rest
            .plans
            .iter()
            .filter(|p| {
                p.key == "enemy_attribute_add"
                    && p.sel.enemy_ok_tagged(&t.key, t.level_type, &t.filter_tags)
            })
            .filter_map(|p| p.bb.num("mass_level"))
            .map(|v| v as i64)
            .sum()
    }
    pub fn remaining_life_delta(&self, v: i64) -> i64 {
        if v >= 0 {
            return v;
        }
        self.relic_rest
            .plans
            .iter()
            .filter(|p| p.key == "level_life_point_modify_scale")
            .fold(v, |v, p| {
                (v as f64 * p.bb.num("value").unwrap()).round() as i64
            })
    }
    pub fn remaining_departed_char(&self) -> Option<&str> {
        self.relic_rest.departed.as_deref()
    }
    pub fn remaining_battle_end(&mut self) {
        if self.relic_rest.plans.iter().any(|p| {
            p.key == "misc_add_env_system"
                && p.bb.text("key") == Some("env_022_ro4dlc2_log_final_deploy")
        }) {
            if let Some(u) = self
                .world
                .op
                .iter()
                .enumerate()
                .filter(|(_, o)| {
                    o.as_ref().is_some_and(|o| {
                        (o.template as usize) < self.n_squad
                            && !matches!(
                                self.ops[o.template as usize].profession.as_str(),
                                "TOKEN" | "TRAP"
                            )
                    })
                })
                .max_by_key(|(_, o)| o.as_ref().unwrap().deploy_seq)
                .map(|(u, _)| u)
            {
                let id = self.world.unit_meta[u].id.clone();
                self.relic_rest.departed = Some(id.clone());
                self.relic_buff_event_runtime
                    .meta
                    .insert("advanceCharList".into(), serde_json::json!([id]));
            }
        }
    }
    pub(crate) fn remaining_install_misc(&mut self, p: &Plan) {
        if p.key != "misc_add_env_system" {
            return;
        }
        let mut storm = BTreeSet::new();
        if p.bb.text("key") == Some("env_001_storm") {
            // Direction is uniformly random. Text omits shelter geometry: assume a
            // solid wall shelters subsequent tiles on the same row/column ray.
            let dir = self.roll_index(4);
            let vertical = dir % 2 == 1;
            let reverse = dir >= 2;
            let (lines, length) = if vertical {
                (self.level.width, self.level.height)
            } else {
                (self.level.height, self.level.width)
            };
            for line in 0..lines {
                for d in 0..length {
                    let step = if reverse { length - 1 - d } else { d };
                    let idx = if vertical {
                        step * self.level.width + line
                    } else {
                        line * self.level.width + step
                    } as usize;
                    let tile = &self.level.tiles[idx];
                    if tile.buildable == 0 && !tile.walkable() {
                        break;
                    }
                    storm.insert(idx);
                }
            }
        }
        self.relic_rest.misc.push(Host {
            p: p.clone(),
            held: BTreeMap::new(),
            storm,
        });
        self.tick_remaining_misc();
    }
    pub(crate) fn remaining_remove_misc(&mut self, key: &str) {
        let hosts = std::mem::take(&mut self.relic_rest.misc);
        for h in hosts {
            if h.p.key == key {
                for (_, b) in h.held {
                    self.remove_buff(b, "remaining_misc_unloaded");
                }
            } else {
                self.relic_rest.misc.push(h);
            }
        }
    }
    pub fn tick_remaining_misc(&mut self) {
        let mut hosts = std::mem::take(&mut self.relic_rest.misc);
        for h in &mut hosts {
            let k = h.p.bb.text("key").unwrap_or("").to_ascii_lowercase();
            if k != "env_001_storm" {
                continue;
            }
            let mut wanted = BTreeMap::new();
            for u in self.live_ops.clone() {
                if !self.world.alive[u as usize] || self.world.side[u as usize] != Side::Ally {
                    continue;
                }
                let c = World::cell_of(self.world.pos[u as usize]);
                if !h
                    .storm
                    .contains(&((c.row * self.level.width + c.col) as usize))
                {
                    continue;
                }
                if let Some(&b) = h.held.get(&u) {
                    wanted.insert(u, b);
                    continue;
                }
                let spec = BuffSpec::simple(
                    "remaining:storm",
                    SourceKind::Relic,
                    None,
                    vec![(
                        Attr::Atk,
                        FormulaItem::Multiplier,
                        Fp::from_data(h.p.bb.num("atk").unwrap()),
                    )],
                );
                let id = self.buffs.register(spec);
                if let Some(b) = self.add_buff(id, u, None) {
                    wanted.insert(u, b);
                }
            }
            for (&u, &b) in &h.held {
                if !wanted.contains_key(&u) {
                    self.remove_buff(b, "storm_shelter");
                }
            }
            h.held = wanted;
        }
        self.relic_rest.misc = hosts;
    }
}

impl<S: Sink> Battle<S> {
    pub(crate) fn remaining_restore_data(&mut self, key: &str) {
        let undo: Vec<_> = self
            .relic_rest
            .plans
            .iter()
            .rev()
            .filter(|p| p.key == key)
            .flat_map(|p| p.undo.iter().rev().cloned())
            .collect();
        for undo in undo {
            match undo {
                crate::relic_remaining::DataUndo::Cost(v) => self.level.options.initial_cost = v,
                crate::relic_remaining::DataUndo::Limit(v) => {
                    self.level.options.character_limit = v
                }
                crate::relic_remaining::DataUndo::EnemySkills(i, rows) => {
                    self.level.enemies[i].skills_raw = rows;
                    crate::enemy_skill_objects::compile(&mut self.level.enemies[i]);
                }
            }
        }
    }
}
