//! [STUB ReplacementSkill/AuraAbility] Ordinary SP, Buff and HP settlement.
use crate::{
    attributes::{Attr, FormulaItem as F},
    battle::Battle,
    buff,
    data::DamageType,
    event::Sink,
    fp::Fp,
    skill_other_remaining::{Kind, Plan},
    world::Uid,
};
use std::{collections::BTreeMap, sync::Arc};
#[derive(Default)]
pub(crate) struct Runtime {
    states: BTreeMap<Uid, State>,
    bombs: Vec<Bomb>,
    marks: BTreeMap<Uid, Mark>,
    previous: BTreeMap<Uid, (Fp, Fp)>,
    passive: BTreeMap<Uid, u32>,
}
struct State {
    holder: u32,
    held: Vec<u32>,
}
struct Bomb {
    owner: Uid,
    target: Uid,
    end: Fp,
    root: Option<u32>,
    scale: Fp,
    atk: Fp,
    radius: Fp,
}
struct Mark {
    target: Uid,
    end: Fp,
    stacks: i64,
    held: Option<u32>,
    pos: (Fp, Fp),
}
impl<S: Sink> Battle<S> {
    fn remaining_plan(&self, o: Uid) -> Option<Arc<Plan>> {
        let op = self.world.op.get(o as usize)?.as_ref()?;
        self.ops[op.template as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .other_remaining
            .clone()
    }
    fn remaining_active(&self, o: Uid) -> bool {
        self.remaining_runtime
            .states
            .get(&o)
            .is_some_and(|s| !self.buffs.insts[s.holder as usize].finished)
            && self.world.alive[o as usize]
    }
    fn remaining_targets(&self, o: Uid) -> Vec<Uid> {
        self.select_operator_targets(o, usize::MAX)
    }
    pub(crate) fn remaining_ready(&self, o: Uid) -> bool {
        self.remaining_plan(o).is_none_or(|p| match p.kind {
            Kind::Mark | Kind::StationaryBurst | Kind::Directions => {
                !self.remaining_targets(o).is_empty()
            }
            Kind::ConditionalHeal => self.remaining_friends(o).iter().any(|&t| {
                self.world.hp[t as usize].mul(Fp::from_int(2)) < self.world.stats[t as usize].max_hp
            }),
            _ => true,
        })
    }
    pub(crate) fn remaining_deploy(&mut self, o: Uid) {
        if let Some(p) = self.remaining_plan(o).filter(|p| p.kind == Kind::Mark) {
            if let Some(b) = self.literal_cc_modifier(
                o,
                o,
                "literal_mark_passive_speed",
                None,
                vec![(Attr::AttackSpeed, F::Addition, p.v("attack_speed"))],
            ) {
                self.remaining_runtime.passive.insert(o, b);
            }
        }
    }
    pub(crate) fn cast_remaining(&mut self, o: Uid, spec: u32) -> bool {
        let Some(p) = self.remaining_plan(o) else {
            return false;
        };
        let Some(b) = self.add_buff(spec, o, Some(o)) else {
            return true;
        };
        let mut state = self.skill_state(o).unwrap();
        state.active = Some(b);
        self.set_skill_state(o, state);
        self.skill_active_since.insert(o, self.frame);
        let mut held = vec![];
        let mut mods = vec![];
        if matches!(p.kind, Kind::Toggle | Kind::Execute | Kind::Lifesteal) {
            for (k, a, f) in [
                ("atk", Attr::Atk, F::Multiplier),
                ("def", Attr::Def, F::Multiplier),
                ("block_cnt", Attr::BlockCnt, F::Addition),
                (
                    "hp_recovery_per_sec_by_max_hp_ratio",
                    Attr::HpRecoveryPerSecByMaxHpRatio,
                    F::Addition,
                ),
            ] {
                if let Some(&v) = p.values.get(k) {
                    mods.push((a, f, v));
                }
            }
        }
        if !mods.is_empty() {
            if let Some(b) = self.literal_cc_modifier(o, o, "literal_remaining_self", None, mods) {
                held.push(b);
            }
        }
        self.remaining_runtime
            .states
            .insert(o, State { holder: b, held });
        self.rebuild_range(o);
        if p.kind == Kind::Lifesteal {
            let grid = self.ops[self.world.op[o as usize].as_ref().unwrap().template as usize]
                .range
                .clone();
            self.set_range_grid(o, &grid);
        }
        match p.kind {
            Kind::StationaryBurst => {
                if let Some(t) = self.remaining_targets(o).first().copied() {
                    let moved = self
                        .remaining_runtime
                        .previous
                        .get(&t)
                        .is_some_and(|pos| *pos != self.world.pos[t as usize]);
                    let scale = p.v(if moved { "atk_scale_1" } else { "atk_scale_2" });
                    self.active_attack_deliver(o, t, 2, scale, DamageType::Physical, true);
                }
                self.remove_buff(b, "consumed");
            }
            Kind::Directions => {
                // Authored expanded grid is oriented by rebuild_range. Only
                // ground targets are eligible, including all three arms.
                for t in self.remaining_targets(o) {
                    if self.changeable_motion_mode(t) != 1 {
                        self.active_attack_deliver(
                            o,
                            t,
                            1,
                            p.v("attack@atk_scale_s1"),
                            DamageType::Physical,
                            true,
                        );
                    }
                }
                self.remove_buff(b, "consumed");
            }
            Kind::Mark => {
                if let Some(t) = self.remaining_targets(o).first().copied() {
                    if self.remaining_runtime.marks.contains_key(&o) {
                        self.remaining_explode_mark(o, &p);
                    }
                    let held = self.literal_cc_modifier(
                        o,
                        t,
                        "literal_paper_taunt",
                        None,
                        vec![(Attr::TauntLevel, F::Addition, p.v("taunt_level"))],
                    );
                    self.remaining_runtime.marks.insert(
                        o,
                        Mark {
                            target: t,
                            end: self.play_time + p.v("paper_duration"),
                            stacks: 0,
                            held,
                            pos: self.world.pos[t as usize],
                        },
                    );
                }
                self.remove_buff(b, "consumed");
            }
            _ => {}
        }
        true
    }
    pub(crate) fn remaining_retrigger(&mut self, o: Uid) -> Option<bool> {
        let p = self.remaining_plan(o)?;
        if p.kind != Kind::Toggle || !self.remaining_active(o) {
            return None;
        }
        let mut s = self.skill_state(o)?;
        let cost = self.ops[s.def as usize].skill.as_ref()?.sp_cost;
        if s.sp < cost {
            return Some(false);
        }
        s.sp -= cost;
        self.set_skill_state(o, s);
        let b = self.remaining_runtime.states[&o].holder;
        self.remove_buff(b, "toggle_off");
        self.flush_finished_buff_native(b);
        self.finish_remaining(o);
        self.rebuild_range(o);
        Some(true)
    }
    pub(crate) fn finish_remaining(&mut self, o: Uid) {
        if let Some(s) = self.remaining_runtime.states.remove(&o) {
            for b in s.held {
                if !self.buffs.insts[b as usize].finished {
                    self.remove_buff(b, "literal_remaining_end");
                }
            }
        }
    }
    fn remaining_friends(&self, o: Uid) -> Vec<Uid> {
        let healing_grid = self
            .remaining_plan(o)
            .filter(|p| p.kind == Kind::Lifesteal)
            .and_then(|_| {
                let op = self.world.op[o as usize].as_ref()?;
                self.ops[op.template as usize].skill_range.as_ref()
            });
        self.live_ops
            .iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.target_side_matches(o, t, 1)
                    && self.world.abnormal[t as usize]
                        & (buff::ABN_HEAL_FREE | buff::ABN_ALLY_TARGET_FREE)
                        == 0
                    && if let Some(grid) = healing_grid {
                        let op = self.world.op[o as usize].as_ref().unwrap();
                        let c = crate::world::World::cell_of(self.world.pos[t as usize]);
                        grid.iter().any(|&(r, k)| {
                            let (r, k) = crate::systems::deploy::rotate(r, k, op.range_dir);
                            c.row == op.tile.row + r && c.col == op.tile.col + k
                        })
                    } else {
                        self.multi_target_in_range(o, t)
                    }
            })
            .collect()
    }

    pub(crate) fn remaining_attack(&mut self, o: Uid) -> bool {
        let Some(p) = self.remaining_plan(o) else {
            return false;
        };
        if !self.remaining_active(o) {
            return p.kind == Kind::Directions;
        }
        if !self.entity_after_fsm(o) || !self.normal_attack_ready(o, false, false) {
            return true;
        }
        if matches!(
            p.kind,
            Kind::Mark | Kind::Execute | Kind::Lifesteal | Kind::StationaryBurst | Kind::Directions
        ) {
            return false;
        }
        if p.kind == Kind::ConditionalHeal {
            let mut ts = self.remaining_friends(o);
            ts.sort_by_key(|&t| {
                (
                    self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),
                    t,
                )
            });
            let Some(t) = ts.first().copied() else {
                return true;
            };
            if self.world.hp[t as usize].mul(Fp::from_int(2)) >= self.world.stats[t as usize].max_hp
            {
                return true;
            }
            self.heal(
                o,
                t,
                self.world.stats[o as usize].atk
                    + self.world.stats[t as usize].max_hp.mul(p.v("hp_ratio")),
            );
        } else {
            let mut ts = self.remaining_targets(o);
            if p.kind == Kind::Toggle && p.blocked {
                ts.retain(|&t| self.world.blocked_by[t as usize] == Some(o));
            } else {
                ts.truncate(1);
            }
            let Some(&first) = ts.first() else {
                return true;
            };
            if p.kind == Kind::Aftershock
                || p.kind == Kind::ExtraMagic && p.values.contains_key("append_atk_scale")
            {
                let centre = self.world.pos[first as usize];
                ts = self.live_hostiles().iter()
                    .copied()
                    .filter(|&t| {
                        self.world.alive[t as usize]
                            && self.target_side_matches(o, t, 2)
                            && self.world.abnormal[t as usize] & buff::ABN_TARGET_FREE_SET == 0
                            && crate::route::distance(centre, self.world.pos[t as usize])
                                <= p.radius
                    })
                    .collect();
            }
            let atk = self.world.stats[o as usize].atk;
            let dtype = self.world.attack[o as usize].unwrap().damage_type;
            for t in ts {
                let scale = if matches!(p.kind, Kind::AttackDown | Kind::Penetrate) {
                    Fp::ONE + p.v("atk")
                } else {
                    Fp::ONE
                };
                self.deal_normal_damage_ex(
                    o,
                    t,
                    atk.mul(scale),
                    dtype,
                    if p.kind == Kind::Penetrate {
                        p.v("def_penetrate")
                    } else {
                        Fp::ZERO
                    },
                    Fp::ZERO,
                    false,
                );
                match p.kind {
                    Kind::ExtraMagic => {
                        self.deal_damage(
                            o,
                            t,
                            atk.mul(p.v(&p.extra_key)),
                            DamageType::Magical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                        if let Some(&scale) = p.values.get("append_atk_scale") {
                            self.deal_damage(o, t, atk.mul(scale), dtype, Fp::ZERO, Fp::ZERO);
                        }
                    }
                    Kind::AttackDown => {
                        self.literal_cc_modifier(
                            o,
                            t,
                            "literal_next_attack_down",
                            Some(p.v("frncat_s_1[debuff].duration")),
                            vec![(Attr::Atk, F::Multiplier, p.v("frncat_s_1[debuff].atk"))],
                        );
                    }
                    Kind::RootBomb => {
                        let root = self.literal_cc_status(o, t, "root", p.v("duration"));
                        if root.is_some() {
                            self.remaining_runtime.bombs.push(Bomb {
                                owner: o,
                                target: t,
                                end: self.play_time + p.v("duration"),
                                root,
                                scale: p.v("aoe_scale"),
                                atk,
                                radius: p.radius,
                            });
                        }
                    }
                    Kind::Aftershock => {
                        // Text: two *extra* aftershocks in addition to the
                        // profession's normal one, each at the chosen rate.
                        for _ in 0..3 {
                            self.deal_damage(
                                o,
                                t,
                                atk.mul(p.v("append_atk_scale")),
                                dtype,
                                Fp::ZERO,
                                Fp::ZERO,
                            );
                        }
                        self.literal_cc_status(o, t, "stun", p.v("stun_duration"));
                    }
                    _ => {}
                }
            }
        }
        self.world.op_cast[o as usize] = None;
        self.world.op_state[o as usize] = crate::systems::combat::OP_IDLE;
        self.world.attack[o as usize].as_mut().unwrap().timer.next();
        self.gain_sp(o, 2);
        if p.kind != Kind::Toggle {
            let b = self.remaining_runtime.states[&o].holder;
            self.remove_buff(b, "consumed");
        }
        true
    }
    fn remaining_explode_mark(&mut self, o: Uid, p: &Plan) {
        let Some(m) = self.remaining_runtime.marks.remove(&o) else {
            return;
        };
        if let Some(b) = m.held {
            if !self.buffs.insts[b as usize].finished {
                self.remove_buff(b, "paper_end");
            }
        }
        let pos = self
            .world
            .pos
            .get(m.target as usize)
            .copied()
            .unwrap_or(m.pos);
        let atk = self.world.stats[o as usize]
            .atk
            .mul(p.v("default_atk_scale") + p.v("factor_atk_scale").mul(Fp::from_int(m.stacks)));
        let ts: Vec<_> = self.live_hostiles().iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.target_side_matches(o, t, 2)
                    && crate::route::distance(pos, self.world.pos[t as usize]) <= p.radius
            })
            .collect();
        for t in ts {
            self.deal_damage(o, t, atk, DamageType::Magical, Fp::ZERO, Fp::ZERO);
        }
    }
    pub(crate) fn remaining_after_damage(
        &mut self,
        src: Option<Uid>,
        t: Uid,
        damage: Fp,
        normal: bool,
    ) {
        if damage <= Fp::ZERO {
            return;
        }
        let marked: Vec<_> = self
            .remaining_runtime
            .marks
            .iter()
            .filter_map(|(&o, m)| {
                (m.target == t && src.is_some_and(|s| self.target_side_matches(o, s, 1)))
                    .then_some(o)
            })
            .collect();
        for o in marked {
            let Some(p) = self.remaining_plan(o) else {
                continue;
            };
            let m = self.remaining_runtime.marks.get_mut(&o).unwrap();
            m.stacks += 1;
            if m.stacks >= p.v("max_stack_cnt").floor_int() || self.world.hp[t as usize] <= Fp::ZERO
            {
                self.remaining_explode_mark(o, &p);
            }
        }
        if let Some(o) = src {
            if let Some(p) = self
                .remaining_plan(o)
                .filter(|p| p.kind == Kind::Lifesteal && normal && self.remaining_active(o))
            {
                let mut ts = self.remaining_friends(o);
                ts.retain(|&a| self.world.hp[a as usize] < self.world.stats[a as usize].max_hp);
                ts.sort_by_key(|&a| {
                    (
                        self.world.hp[a as usize].div(self.world.stats[a as usize].max_hp),
                        a,
                    )
                });
                if let Some(&a) = ts.first() {
                    self.heal(o, a, damage.mul(p.v("scale")));
                }
            }
        }
    }
    pub(crate) fn tick_remaining(&mut self) {
        let owners: Vec<_> = self.remaining_runtime.states.keys().copied().collect();
        for o in owners {
            if !self.remaining_active(o) {
                self.finish_remaining(o);
                continue;
            }
            let Some(p) = self.remaining_plan(o) else {
                continue;
            };
            if p.kind == Kind::Execute {
                for t in self.remaining_targets(o) {
                    if !self.world.alive[t as usize]
                        || self.world.hp[t as usize]
                            >= self.world.stats[o as usize]
                                .atk
                                .mul(p.v("attack@kill_atk_scale"))
                    {
                        continue;
                    }
                    let hp = self.world.hp[t as usize];
                    self.kill(t, Some(o));
                    let ts: Vec<_> = self
                        .remaining_targets(o)
                        .into_iter()
                        .filter(|&a| a != t)
                        .collect();
                    if !ts.is_empty() {
                        self.rng_rolls += 1;
                        let a = ts[(self.rng.next_f64() * ts.len() as f64).floor() as usize];
                        self.deal_damage(o, a, hp, DamageType::Magical, Fp::ZERO, Fp::ZERO);
                    }
                }
            }
        }
        let bombs = std::mem::take(&mut self.remaining_runtime.bombs);
        for b in bombs {
            if self.play_time < b.end
                && b.root
                    .is_none_or(|r| !self.buffs.insts[r as usize].finished)
            {
                self.remaining_runtime.bombs.push(b);
                continue;
            }
            let pos = self.world.pos[b.target as usize];
            let ts: Vec<_> = self.live_hostiles().iter()
                .copied()
                .filter(|&t| {
                    self.world.alive[t as usize]
                        && self.target_side_matches(b.owner, t, 2)
                        && crate::route::distance(pos, self.world.pos[t as usize]) <= b.radius
                })
                .collect();
            for t in ts {
                self.deal_damage(
                    b.owner,
                    t,
                    b.atk.mul(b.scale),
                    DamageType::Magical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
        }
        let owners: Vec<_> = self.remaining_runtime.marks.keys().copied().collect();
        for o in owners {
            if !self.world.alive[o as usize] {
                if let Some(m) = self.remaining_runtime.marks.remove(&o) {
                    if let Some(b) = m.held {
                        self.remove_buff(b, "paper_source_left");
                    }
                }
                continue;
            }
            let m = &self.remaining_runtime.marks[&o];
            if self.play_time >= m.end || !self.world.alive[m.target as usize] {
                if let Some(p) = self.remaining_plan(o) {
                    self.remaining_explode_mark(o, &p);
                }
            }
        }
        self.remaining_runtime.previous = self.live_hostiles().iter()
            .map(|&e| (e, self.world.pos[e as usize]))
            .collect();
    }
}
