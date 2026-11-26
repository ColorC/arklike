//! [STUB ManaSkill/TrackingNote] Skills keep ordinary Buff, SP, damage/heal paths.
use crate::{
    attributes::{Attr, FormulaItem as F},
    battle::Battle,
    data::DamageType,
    event::Sink,
    fp::Fp,
    skill_other_modes::{Kind, Plan},
    world::Uid,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
#[derive(Default)]
pub(crate) struct Runtime {
    mana: BTreeMap<usize, (Fp, Fp)>,
    states: BTreeMap<Uid, State>,
    organ: BTreeMap<Uid, bool>,
    held: BTreeMap<Uid, u32>,
    notes: Vec<Note>,
}
struct State {
    holder: u32,
    ready: Fp,
    buff: Option<u32>,
}
struct Note {
    source: Uid,
    target: Uid,
    pos: (Fp, Fp),
    speed: Fp,
    dtype: DamageType,
    scale: Fp,
    outside: Option<Fp>,
    hit: bool,
    end: Option<Fp>,
    dir: (Fp, Fp),
    visited: BTreeSet<Uid>,
}
impl<S: Sink> Battle<S> {
    fn remaining_mode_plan(&self, o: Uid) -> Option<Arc<Plan>> {
        let op = self.world.op.get(o as usize)?.as_ref()?;
        self.ops[op.template as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .other_modes_remaining
            .clone()
    }
    pub(crate) fn remaining_mode_ready(&self, o: Uid) -> Option<bool> {
        let p = self.remaining_mode_plan(o)?;
        if p.kind != Kind::Mana {
            return None;
        }
        let s = self.skill_state(o)?;
        Some(s.active.is_none() && s.sp >= p.v("skill_cost_min_sp"))
    }
    pub(crate) fn remaining_mode_sp_cost(&self, o: Uid) -> Option<Fp> {
        self.remaining_mode_plan(o)
            .filter(|p| p.kind == Kind::Mana)
            .map(|_| Fp::ZERO)
    }
    fn remaining_timbre_buff(&mut self, o: Uid, p: &Plan) {
        if let Some(b) = self.mode_remaining_runtime.held.remove(&o) {
            self.remove_buff(b, "timbre_switch");
        }
        let organ = self
            .mode_remaining_runtime
            .organ
            .get(&o)
            .copied()
            .unwrap_or(false);
        let mods = if organ {
            vec![(Attr::AttackSpeed, F::Addition, p.v("attack@attack_speed"))]
        } else {
            vec![(Attr::Atk, F::Multiplier, p.v("attack@atk"))]
        };
        if let Some(b) = self.literal_cc_modifier(o, o, "literal_timbre", None, mods) {
            self.mode_remaining_runtime.held.insert(o, b);
        }
    }
    pub(crate) fn remaining_mode_deploy(&mut self, o: Uid) {
        let Some(p) = self.remaining_mode_plan(o) else {
            return;
        };
        if p.kind == Kind::Timbre {
            self.mode_remaining_runtime.organ.insert(o, false);
            self.remaining_timbre_buff(o, &p);
        } else {
            let ti = self.world.op[o as usize].as_ref().unwrap().template as usize;
            let saved = self.mode_remaining_runtime.mana.get(&ti).copied();
            let mana = saved.map_or(p.initial, |(m, at)| {
                (m + self.play_time - at).min(p.v("mana_max"))
            });
            if let Some(mut s) = self.skill_state(o) {
                s.sp = mana;
                s.charges = 0;
                self.set_skill_state(o, s);
            }
        }
    }
    pub(crate) fn cast_remaining_mode(&mut self, o: Uid, spec: u32) -> bool {
        let Some(p) = self.remaining_mode_plan(o) else {
            return false;
        };
        let Some(b) = self.add_buff(spec, o, Some(o)) else {
            return true;
        };
        let mut s = self.skill_state(o).unwrap();
        s.active = Some(b);
        self.set_skill_state(o, s);
        self.skill_active_since.insert(o, self.frame);
        if p.kind == Kind::Timbre {
            let mode = self.mode_remaining_runtime.organ.entry(o).or_default();
            *mode = !*mode;
            self.remaining_timbre_buff(o, &p);
            self.remove_buff(b, "mode_switched");
        } else {
            self.mode_remaining_runtime.states.insert(
                o,
                State {
                    holder: b,
                    ready: self.play_time + p.v("chant_duration"),
                    buff: None,
                },
            );
            self.world.op_cast[o as usize] = None;
        }
        true
    }
    pub(crate) fn finish_remaining_mode(&mut self, o: Uid) {
        if let Some(s) = self.mode_remaining_runtime.states.remove(&o) {
            if let Some(b) = s.buff {
                if !self.buffs.insts[b as usize].finished {
                    self.remove_buff(b, "mana_skill_end");
                }
            }
        }
        if !self.world.alive[o as usize] {
            if let Some(p) = self.remaining_mode_plan(o).filter(|p| p.kind == Kind::Mana) {
                let ti = self.world.op[o as usize].as_ref().unwrap().template as usize;
                let mana = self.skill_state(o).map_or(p.v("mana_init"), |s| s.sp);
                self.mode_remaining_runtime
                    .mana
                    .insert(ti, (mana, self.play_time));
            }
        }
    }
    fn remaining_fever(&self, _p: &Plan) -> bool {
        self.aura_fever_active()
    }
    pub(crate) fn remaining_mode_attack(&mut self, o: Uid) -> bool {
        let Some(p) = self.remaining_mode_plan(o) else {
            return false;
        };
        if p.kind == Kind::Mana {
            let Some(s) = self.mode_remaining_runtime.states.get(&o) else {
                return false;
            };
            if self.play_time < s.ready {
                return true;
            }
            if self.skill_state(o).unwrap().sp < p.v("sp_cost") {
                let b = s.holder;
                self.remove_buff(b, "mana_empty");
                return true;
            }
        }
        if !self.normal_attack_ready(o, false, false) {
            return true;
        }
        let ts = self.select_operator_targets(o, 1);
        if p.kind == Kind::Mana {
            if let Some(&t) = ts.first() {
                self.active_attack_deliver(o, t, 1, Fp::ONE, DamageType::Magical, true);
            } else {
                let mut friends: Vec<_> = self
                    .live_ops
                    .iter()
                    .copied()
                    .filter(|&t| {
                        self.world.alive[t as usize]
                            && self.world.unit_meta[t as usize].actual_character
                            && self.world.unit_meta[t as usize].token_host.is_none()
                            && self.target_side_matches(o, t, 1)
                            && self.multi_target_in_range(o, t)
                            && self.world.hp[t as usize] < self.world.stats[t as usize].max_hp
                            && self.world.abnormal[t as usize] & crate::buff::ABN_HEAL_FREE == 0
                    })
                    .collect();
                friends.sort_by_key(|&t| {
                    (
                        self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),
                        t,
                    )
                });
                let Some(&t) = friends.first() else {
                    return true;
                };
                self.heal(o, t, self.world.stats[o as usize].atk);
            }
            let mut s = self.skill_state(o).unwrap();
            s.sp = (s.sp - p.v("sp_cost")).max(Fp::ZERO);
            self.set_skill_state(o, s);
        } else {
            let Some(&target) = ts.first() else {
                return true;
            };
            let organ = self.mode_remaining_runtime.organ[&o];
            let count = if self.remaining_fever(&p) { 2 } else { 1 };
            // Prose gives only faster/slower flight; use 2/1 tiles per second.
            // Notes remain real tracking objects and damage at contact.
            for _ in 0..count {
                self.mode_remaining_runtime.notes.push(Note {
                    source: o,
                    target,
                    pos: self.world.pos[o as usize],
                    speed: Fp::from_int(if organ { 1 } else { 2 }),
                    dtype: if organ {
                        DamageType::Magical
                    } else {
                        DamageType::Physical
                    },
                    scale: Fp::ONE,
                    outside: None,
                    hit: false,
                    end: None,
                    dir: (Fp::ONE, Fp::ZERO),
                    visited: BTreeSet::new(),
                });
            }
        }
        self.world.op_cast[o as usize] = None;
        self.world.op_state[o as usize] = crate::systems::combat::OP_IDLE;
        self.world.attack[o as usize].as_mut().unwrap().timer.next();
        self.gain_sp(o, 2);
        true
    }
    pub(crate) fn remaining_tracking_note_count(&self,o:Uid)->usize{self.mode_remaining_runtime.notes.iter().filter(|n|n.source==o).count()}
    fn remaining_note_in_range(&self, o: Uid, pos: (Fp, Fp)) -> bool {
        let c = crate::world::World::cell_of(pos);
        if c.row < 0 || c.col < 0 || c.row >= self.level.height || c.col >= self.level.width {
            return false;
        }
        let bit = (c.row * self.level.width + c.col) as usize;
        self.world.op[o as usize]
            .as_ref()
            .unwrap()
            .range_bits
            .get(bit / 64)
            .is_some_and(|b| b & (1u64 << (bit % 64)) != 0)
    }
    pub(crate) fn tick_remaining_modes(&mut self) {
        let owners: Vec<_> = self.mode_remaining_runtime.states.keys().copied().collect();
        for o in owners {
            let s = &self.mode_remaining_runtime.states[&o];
            if !self.world.alive[o as usize] || self.buffs.insts[s.holder as usize].finished {
                self.finish_remaining_mode(o);
                continue;
            }
            if s.ready <= self.play_time && s.buff.is_none() {
                let p = self.remaining_mode_plan(o).unwrap();
                let b = self.literal_cc_modifier(
                    o,
                    o,
                    "literal_mana_attack",
                    None,
                    vec![(Attr::Atk, F::Multiplier, p.v("atk"))],
                );
                self.mode_remaining_runtime.states.get_mut(&o).unwrap().buff = b;
            }
        }
        let notes = std::mem::take(&mut self.mode_remaining_runtime.notes);
        for mut n in notes {
            if !self.world.alive[n.source as usize]
                || !n.hit && !self.world.alive[n.target as usize]
            {
                continue;
            }
            let p = self.remaining_mode_plan(n.source).unwrap();
            let step = n.speed.mul(self.dt);
            if n.hit {
                if n.end.is_some_and(|e| e <= self.play_time) {
                    n.pos = (n.pos.0 + n.dir.0.mul(step), n.pos.1 + n.dir.1.mul(step));
                    let hits: Vec<_> = self.live_hostiles().iter()
                        .copied()
                        .filter(|&t| {
                            self.world.alive[t as usize]
                                && !n.visited.contains(&t)
                                && self.target_side_matches(n.source, t, 2)
                                && crate::route::distance(n.pos, self.world.pos[t as usize])
                                    <= Fp::from_data(0.3)
                        })
                        .collect();
                    for t in hits {
                        n.visited.insert(t);
                        self.deal_normal_damage_ex(
                            n.source,
                            t,
                            self.world.stats[n.source as usize].atk.mul(n.scale),
                            n.dtype,
                            Fp::ZERO,
                            Fp::ZERO,
                            false,
                        );
                    }
                }
            } else {
                let target = self.world.pos[n.target as usize];
                let dist = crate::route::distance(n.pos, target);
                if dist > Fp::ZERO {
                    n.dir = (
                        (target.0 - n.pos.0).div(dist),
                        (target.1 - n.pos.1).div(dist),
                    );
                }
                if dist <= step {
                    n.pos = target;
                    self.deal_normal_damage_ex(
                        n.source,
                        n.target,
                        self.world.stats[n.source as usize].atk.mul(n.scale),
                        n.dtype,
                        Fp::ZERO,
                        Fp::ZERO,
                        false,
                    );
                    if n.dtype == DamageType::Magical {
                        continue;
                    }
                    n.hit = true;
                    n.visited.insert(n.target);
                    n.end = Some(self.play_time + p.v("attack@passby_delay"));
                } else {
                    n.pos = (n.pos.0 + n.dir.0.mul(step), n.pos.1 + n.dir.1.mul(step));
                }
            }
            if !self.remaining_note_in_range(n.source, n.pos) {
                if n.outside.is_none() {
                    n.outside = Some(self.play_time);
                }
                if self.play_time - n.outside.unwrap() > Fp::ONE {
                    continue;
                }
            } else {
                n.outside = None;
            }
            self.mode_remaining_runtime.notes.push(n);
        }
    }
}
