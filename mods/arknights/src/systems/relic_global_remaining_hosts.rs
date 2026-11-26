//! [STUB GlobalBuff/CardBuff] Run-wide controllers and ordinary card hooks.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    event::Sink,
    fp::Fp,
    relic::{Bb, Selector},
    world::{Uid, World},
};
use std::collections::BTreeMap;
#[derive(Default)]
pub(crate) struct Runtime {
    pub hosts: Vec<Host>,
    pub first_life_double: bool,
    pub first_life_used: bool,
    pub revive_used: std::collections::BTreeSet<usize>,
    pub last_deploy_buff: Option<u32>,
    pub stack_caps: BTreeMap<Uid, i64>,
    pub respawn_scale: BTreeMap<Uid, Fp>,
}
#[derive(Clone)]
pub(crate) struct Host {
    pub key: String,
    pub bb: Bb,
    pub sel: Selector,
    pub next: Fp,
    pub held: BTreeMap<(Uid, Uid), u32>,
}

impl<S: Sink> Battle<S> {
    pub(crate) fn relic_remaining_modify_cost(&mut self, u: Uid, delta: i64) {
        self.run_list(
            &crate::systems::nodes::Ctx {
                target: Some(u),
                source: Some(u),
                ..Default::default()
            },
            &[crate::nodes::Op::ModifyCost {
                src: crate::nodes::Role::Target,
                delta,
            }],
        );
    }

    pub(crate) fn install_relic_remaining_host(&mut self, key: &str, bb: &Bb, sel: &Selector) {
        if key == "rogue_1_encore_first_life_point_reduce" {
            self.relic_remaining.first_life_double = true;
            return;
        }
        if key == "rogue_6_relic_inventory_cost"
            && self
                .relic_buff_event_runtime
                .meta
                .get("scrapInventoryEmptySlots")
                .and_then(serde_json::Value::as_i64)
                .filter(|n| *n >= 0)
                .is_none()
        {
            self.refuse(
                crate::backend::Mech::RelicRowRefused,
                "meta.scrapInventoryEmptySlots required".into(),
            );
            return;
        }
        self.relic_remaining.hosts.push(Host {
            key: key.into(),
            bb: bb.clone(),
            sel: sel.clone(),
            next: self.play_time + Fp::from_data(bb.num("interval").unwrap_or(1.)),
            held: BTreeMap::new(),
        });
    }
    pub(crate) fn relic_remaining_life_delta(&mut self, delta: i64) -> i64 {
        if delta < 0
            && self.relic_remaining.first_life_double
            && !self.relic_remaining.first_life_used
        {
            self.relic_remaining.first_life_used = true;
            delta.saturating_mul(2)
        } else {
            delta
        }
    }
    pub(crate) fn relic_remaining_card_cost_delta(&self, ti: usize) -> i64 {
        let t = &self.ops[ti];
        let mut cost = 0;
        for h in &self.relic_remaining.hosts {
            if !h
                .sel
                .char_ok_template(t)
            {
                continue;
            }
            let active = match h.key.as_str() {
                "rogue_1_encore_life_point_deck_buff" => {
                    self.life <= h.bb.num("life_point").unwrap() as i64
                }
                "rogue_6_relic_inventory_cost" => self
                    .relic_buff_event_runtime
                    .meta
                    .get("scrapInventoryEmptySlots")
                    .and_then(serde_json::Value::as_i64)
                    .is_some_and(|n| n >= h.bb.num("cnt").unwrap() as i64),
                _ => false,
            };
            if active {
                cost += i64::from(crate::g3f::pc_blackboard_int(h.bb.num("value").unwrap() as f32))
            }
        }
        cost
    }
    pub fn relic_run_counter(&self, key: &str) -> i64 {
        self.relic_buff_event_runtime
            .counters
            .get(key)
            .copied()
            .unwrap_or(0)
    }
    pub(crate) fn tick_relic_remaining_hosts(&mut self) {
        let mut hosts = std::mem::take(&mut self.relic_remaining.hosts);
        for h in &mut hosts {
            if h.key == "rogue_6_medic_book_2_mark" {
                let mut wanted = BTreeMap::new();
                for m in self.live_ops.clone() {
                    let Some(op) = self.world.op[m as usize].as_ref() else {
                        continue;
                    };
                    if !self.world.alive[m as usize]
                        || self.ops[op.template as usize].profession != "MEDIC"
                    {
                        continue;
                    }
                    for t in self.live_ops.clone() {
                        if self.world.alive[t as usize]
                            && self.world.motion[t as usize].mode == 0
                            && self
                                .level
                                .tile(World::cell_of(self.world.pos[t as usize]))
                                .is_some_and(|tile| tile.height_type == 0)
                            && self.multi_target_in_range(m, t)
                        {
                            wanted.insert((m, t), ());
                        }
                    }
                }
                let gone: Vec<_> = h
                    .held
                    .keys()
                    .copied()
                    .filter(|p| !wanted.contains_key(p))
                    .collect();
                for p in gone {
                    if let Some(b) = h.held.remove(&p) {
                        self.remove_buff(b, "medic_range_leave")
                    }
                }
                for ((m, t), _) in wanted {
                    if h.held.contains_key(&(m, t)) {
                        continue;
                    }
                    let mut spec = BuffSpec::simple(
                        "relic_medic_block",
                        SourceKind::Relic,
                        None,
                        vec![(Attr::BlockCnt, FormulaItem::Addition, Fp::ONE)],
                    );
                    spec.override_key.clear();
                    let id = self.buffs.register(spec);
                    if let Some(b) = self.add_buff(id, t, Some(m)) {
                        h.held.insert((m, t), b);
                    }
                }
                continue;
            }
            if self.play_time < h.next {
                continue;
            }
            h.next += Fp::from_data(h.bb.num("interval").unwrap_or(1.));
            if h.key == "rogue_5_enemy_speed_random_change[global]" {
                let up = self.rng.next_f64() < h.bb.num("prob").unwrap();
                let k = if up {
                    "rogue_5_enemy_speed_random_change[up].move_speed"
                } else {
                    "rogue_5_enemy_speed_random_change[down].move_speed"
                };
                let val = Fp::from_data(h.bb.num(k).unwrap());
                for (_, b) in std::mem::take(&mut h.held) {
                    self.remove_buff(b, "random_speed_replace")
                }
                for t in self.live_hostiles() {
                    if !self.world.alive[t as usize] {
                        continue;
                    }
                    let mut spec = BuffSpec::simple(
                        "relic_random_enemy_speed",
                        SourceKind::Relic,
                        None,
                        vec![(Attr::MoveSpeed, FormulaItem::Multiplier, val)],
                    );
                    spec.override_key.clear();
                    let id = self.buffs.register(spec);
                    if let Some(b) = self.add_buff(id, t, None) {
                        h.held.insert((t, t), b);
                    }
                }
            }
            if h.key == "rogue_5_character_random_sp_modify[global]" {
                let gain = self.rng.next_f64() < h.bb.num("prob").unwrap();
                let k = if gain {
                    "rogue_5_character_random_sp_modify[gain].sp"
                } else {
                    "rogue_5_character_random_sp_modify[lose].sp"
                };
                let val = Fp::from_data(h.bb.num(k).unwrap());
                for t in self.live_ops.clone() {
                    self.modify_entity_sp(t, val, false, "relic_random_sp");
                }
            }
            if h.key == "rogue_5_trigger_damage[exclude_dygmny_tile]" {
                let targets: Vec<_> = self
                    .live_ops
                    .iter()
                    .chain(self.live_hostiles().iter())
                    .copied()
                    .collect();
                for t in targets {
                    if !self.world.alive[t as usize] {
                        continue;
                    }
                    let excluded = self.world.op[t as usize].is_some()
                        && self
                            .level
                            .tile(World::cell_of(self.world.pos[t as usize]))
                            .is_some_and(|t| t.key.starts_with("tile_dygmny_"));
                    if !excluded {
                        self.deal_periodic_damage(
                            t,
                            t,
                            Fp::from_data(h.bb.num("value").unwrap()),
                            crate::data::DamageType::True,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                    }
                }
            }
        }
        self.relic_remaining.hosts = hosts;
    }
    pub(crate) fn relic_remaining_revive(&mut self, u: Uid) -> bool {
        let Some(op) = self.world.op[u as usize].as_ref() else {
            return false;
        };
        let ti = op.template as usize;
        if self.relic_remaining.revive_used.contains(&ti) {
            return false;
        }
        let eligible = self.buffs.by_owner[u as usize].iter().any(|b| {
            let i = &self.buffs.insts[*b as usize];
            i.enabled
                && !i.finished
                && self
                    .relic_buff_event_runtime
                    .states
                    .get(b)
                    .is_some_and(|s| s.template == "rogue_5_character_respawn_self[when_finished]")
        });
        if !eligible {
            return false;
        }
        let cell = op.tile;
        if let Err(why)=self.squad_deploy_source_check(ti,cell) {self.refuse(crate::backend::Mech::Component,why);return false;}
        self.relic_remaining.revive_used.insert(ti);
        let paid = self.cards[ti].paid;
        let direction = match (self.rng.next_f64() * 4.) as usize {
            0 => crate::snapshot::Direction::Up,
            1 => crate::snapshot::Direction::Right,
            2 => crate::snapshot::Direction::Down,
            _ => crate::snapshot::Direction::Left,
        };
        self.finish_unit(u, None, "hp_zero");
        if let Err(why)=self.try_deploy_squad_unit(ti, cell, direction, 0) {
            self.refuse(crate::backend::Mech::Component,why);return false;
        }
        self.cards[ti].paid = paid;
        true
    }
    pub(crate) fn relic_remaining_refund(&self, u: Uid) -> Option<i64> {
        let c = World::cell_of(self.world.pos[u as usize]);
        if !self
            .level
            .tile(c)
            .is_some_and(|t| t.key.starts_with("tile_dygmny_"))
        {
            return None;
        }
        self.buffs.by_owner[u as usize].iter().find_map(|&b| {
            let i = &self.buffs.insts[b as usize];
            let s = self.relic_buff_event_runtime.states.get(&b)?;
            (i.enabled && !i.finished && s.template == "rogue_5_character_recover_cost_withdraw")
                .then(|| {
                    self.world.op[u as usize]
                        .as_ref()
                        .and_then(|o| self.cards.get(o.template as usize))
                        .map(|c| c.paid)
                        .unwrap_or(0)
                })
        })
    }
    pub(crate) fn relic_remaining_respawn(&self, u: Uid, secs: Fp) -> Fp {
        self.relic_remaining
            .respawn_scale
            .get(&u)
            .map_or(secs, |scale| {
                // RuntimeRespawnTimeModifier.SecondPass keeps the FP result.
                secs.mul(*scale)
            })
    }
}
