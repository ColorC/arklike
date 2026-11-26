//! [STUB ActiveBuffAbility] Literal compound clauses use ordinary Buff,
//! skill orders, attack packets, token inventory, movement and skill ends.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{self, BuffSpec, SourceKind},
    data::{Cell, DamageType},
    event::Sink,
    fp::Fp,
    prefab_active_lp_special::{Kind, Plan},
    world::{Uid, World},
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
const HARMFUL: u32 = buff::ABN_STUNNED
    | buff::ABN_FROZEN
    | buff::ABN_COLD
    | buff::ABN_PALSY
    | buff::ABN_SLEEP
    | buff::ABN_LEVITATE
    | buff::ABN_UNMOVABLE_ANY
    | buff::ABN_DISARMED_ANY
    | buff::ABN_DISARMED_COMBAT
    | buff::ABN_SILENCED
    | buff::ABN_FEARED;
#[derive(Default)]
pub(crate) struct Runtime {
    states: BTreeMap<Uid, State>,
    tokens: BTreeMap<Uid, Token>,
    areas: Vec<Area>,
    recharge: Vec<(Uid, Fp)>,
}
#[derive(Default)]
struct State {
    held: BTreeMap<Uid, u32>,
    next: Fp,
    given: i64,
}
struct Token {
    owner: Uid,
    end: Fp,
    marks: BTreeMap<Uid, u32>,
}
struct Area {
    owner: Uid,
    pos: (Fp, Fp),
    end: Fp,
    next: Fp,
}
impl<S: Sink> Battle<S> {
    fn active_lp_special_plan(&self, o: Uid) -> Option<Plan> {
        // A copied combat template does not give an independent ally the
        // selected operator's skill or its talent override ownership.
        self.world.op.get(o as usize)?.as_ref()?.skill.as_ref()?;
        self.active_buff_text_plan(o)?.lp_special.clone()
    }
    fn active_lp_special_running(&self, o: Uid) -> bool {
        self.skill_state(o).is_some_and(|s| s.active.is_some())
    }
    pub(crate) fn active_lp_special_can_cast_abnormal(&self, o: Uid) -> bool {
        self.active_lp_special_plan(o)
            .is_some_and(|p| p.kind == Kind::Cleanse)
    }
    pub(super) fn active_lp_special_cast(&mut self, o: Uid, p: &Plan) {
        let mut s = State {
            next: self.play_time + p.v("mitm_s_2[cost].interval"),
            ..Default::default()
        };
        if p.kind == Kind::Cleanse {
            let afflicted = self.world.abnormal[o as usize] & HARMFUL != 0;
            let remove: Vec<_> = self.buffs.by_owner[o as usize]
                .iter()
                .copied()
                .filter(|&b| self.buffs.spec_of(b).abnormal & HARMFUL != 0)
                .collect();
            for b in remove {
                self.remove_buff(b, "literal_skill_cleanse");
            }
            self.world.state_abn[o as usize] &= !HARMFUL;
            let mut spec =
                BuffSpec::simple("literal_status_immunity", SourceKind::Skill, None, vec![]);
            spec.abnormal_immune = HARMFUL;
            spec.native_abnormal_immune = Ok((0..48)
                .filter(|&i| {
                    buff::abn_immune_from_native(i).is_some_and(|b| b & HARMFUL != 0)
                        || buff::abn_from_native_c23(i).is_some_and(|b| b & HARMFUL != 0)
                })
                .fold(0i64, |m, i| m | (1i64 << i)));
            spec.combo_immune = Ok(1);
            let spec = self.buffs.register(spec);
            if let Some(b) = self.add_buff(spec, o, Some(o)) {
                s.held.insert(o, b);
            }
            if afflicted {
                self.deal_damage(
                    o,
                    o,
                    p.v("magical_value"),
                    DamageType::Magical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
        }
        if p.kind == Kind::GroupStart {
            // The simultaneous order uses the ordinary readiness/cast route and keeps each ally's own SP and selected skill.
            let allies: Vec<_> = self
                .live_ops
                .iter()
                .copied()
                .filter(|&t| {
                    t != o
                        && self.world.alive[t as usize]
                        && self.world.op[t as usize].as_ref().is_some_and(|op| {
                            p.group.contains(&self.ops[op.template as usize].char_id)
                        })
                        && self.skill_ready(t)
                })
                .collect();
            for t in allies {
                self.cast_skill(t, "literal_group_activation");
            }
        }
        if matches!(p.kind, Kind::Lure | Kind::TokenGuard) {
            self.summon_gain(
                o,
                if p.kind == Kind::Lure {
                    p.v("cnt").floor_int() as u32
                } else {
                    1
                },
            );
        }
        self.active_lp_special_runtime.states.insert(o, s);
        self.tick_active_lp_special();
    }
    fn active_lp_special_mod(
        &mut self,
        o: Uid,
        t: Uid,
        key: &str,
        mods: Vec<(Attr, FormulaItem, Fp)>,
        abn: u32,
    ) -> Option<u32> {
        let mut spec = BuffSpec::simple(key, SourceKind::Skill, None, mods);
        spec.abnormal = abn;
        spec.native_abnormal_flags = Ok((0..48)
            .filter(|&i| {
                buff::abn_from_native(i)
                    .or_else(|| buff::abn_from_native_c23(i))
                    .is_some_and(|b| b & abn != 0)
            })
            .fold(0i64, |m, i| m | (1i64 << i)));
        let spec = self.buffs.register(spec);
        self.add_buff(spec, t, Some(o))
    }

    pub(super) fn active_lp_special_attack(&mut self, o: Uid, p: &Plan) -> bool {
        if !matches!(
            p.kind,
            Kind::Cleanse | Kind::OutsideDodge | Kind::RepelAura | Kind::Lure
        ) {
            return false;
        }
        let u = o as usize;
        let base = self.active_buff_text_plan(o).unwrap();
        let mut targets = self.select_operator_targets(o, usize::MAX);
        if !matches!(p.kind, Kind::RepelAura) {
            targets.truncate(1);
        }
        let Some(&first) = targets.first() else {
            return true;
        };
        self.world.op_cast[u] = None;
        self.world.op_state[u] = super::combat::OP_IDLE;
        self.world.attack[u].as_mut().unwrap().timer.next();
        for (i, t) in targets.iter().copied().enumerate() {
            let scale = if p.kind == Kind::Cleanse && self.world.blocked_by[t as usize].is_some() {
                p.v("lessng_s3[atk_scale].atk_scale")
            } else {
                base.attack.scale
            };
            self.active_attack_deliver(
                o,
                t,
                base.attack.times,
                scale,
                if p.kind == Kind::Cleanse {
                    DamageType::Physical
                } else {
                    base.attack
                        .dtype
                        .unwrap_or(self.world.attack[u].unwrap().damage_type)
                },
                i == 0,
            );
            if p.kind == Kind::RepelAura {
                self.literal_cc_shift(o, t, p.v("attack@force"), false);
            }
            if p.kind == Kind::Lure {
                self.element_add(
                    o,
                    t,
                    1,
                    self.world.stats[u]
                        .atk
                        .mul(p.t(0, "attack@ep_damage_ratio")),
                    p.t(0, "attack@ep_damage_ratio"),
                );
                let centre = self.world.pos[t as usize];
                let others: Vec<_> = self.live_hostiles().iter()
                    .copied()
                    .filter(|&e| {
                        e != t
                            && self.world.alive[e as usize]
                            && self.target_side_matches(o, e, 2)
                            && crate::route::distance(centre, self.world.pos[e as usize])
                                <= p.v("talent@range_radius")
                    })
                    .collect();
                for e in others {
                    self.element_add(
                        o,
                        e,
                        1,
                        self.world.stats[u].atk.mul(p.t(0, "ep_damage_ratio")),
                        p.t(0, "ep_damage_ratio"),
                    );
                }
            }
        }
        if p.kind == Kind::OutsideDodge {
            let others: Vec<_> = self
                .select_operator_targets(o, usize::MAX)
                .into_iter()
                .filter(|&t| t != first)
                .collect();
            for t in others {
                self.literal_cc_shift(o, t, p.v("attack@force"), false);
            }
        }
        true
    }
    pub(crate) fn active_lp_special_evade(
        &mut self,
        source: Option<Uid>,
        target: Uid,
        dtype: DamageType,
    ) -> bool {
        if !matches!(dtype, DamageType::Physical | DamageType::Magical) {
            return false;
        }
        let mut prob = Fp::ZERO;
        for o in self.live_ops.clone() {
            let Some(p) = self.active_lp_special_plan(o) else {
                continue;
            };
            if !self.world.alive[o as usize] {
                continue;
            }
            if p.kind == Kind::OutsideDodge
                && self.active_lp_special_running(o)
                && o == target
                && source.is_some_and(|s| s != target && !self.active_extra_scope(o, s))
            {
                prob = prob.max(p.v("prob"));
            }
            if p.kind == Kind::TalentGuard
                && (o == target
                    || self.target_side_matches(o, target, 1) && {
                        let a = World::cell_of(self.world.pos[o as usize]);
                        let b = World::cell_of(self.world.pos[target as usize]);
                        (a.row - b.row).abs() + (a.col - b.col).abs() <= 1
                    })
            {
                prob = prob.max(
                    p.t(
                        0,
                        if o == target {
                            "moeshd_t_1[self].prob"
                        } else {
                            "moeshd_t_1[aura].prob"
                        },
                    )
                    .mul(if self.active_lp_special_running(o) {
                        p.v("talent_scale")
                    } else {
                        Fp::ONE
                    }),
                );
            }
        }
        prob > Fp::ZERO && self.active_extra_roll(prob)
    }
    pub(crate) fn tick_active_lp_special(&mut self) {
        let owners: Vec<_> = self
            .active_lp_special_runtime
            .states
            .keys()
            .copied()
            .collect();
        for o in owners {
            let Some(p) = self.active_lp_special_plan(o) else {
                continue;
            };
            if !self.world.alive[o as usize] {
                continue;
            }
            if p.kind == Kind::TokenGuard {
                let mut s = self.active_lp_special_runtime.states.remove(&o).unwrap();
                while s.next <= self.play_time
                    && s.given < p.v("mitm_s_2[cost].display").floor_int()
                {
                    let n = p
                        .v("mitm_s_2[cost].cost")
                        .floor_int()
                        .min(p.v("mitm_s_2[cost].display").floor_int() - s.given);
                    let pre = self.cost;
                    self.cost = (self.cost + n).min(self.level.options.max_cost.max(pre));
                    if self.cost != pre {
                        self.emit_cost_change(Some(o), "literal_token_guard_cost", pre, self.cost);
                    }
                    s.given += n;
                    s.next += p.v("mitm_s_2[cost].interval");
                }
                for t in self.live_ops.clone() {
                    if self.world.alive[t as usize]
                        && self.world.unit_meta[t as usize].token_host == Some(o)
                        && !s.held.contains_key(&t)
                    {
                        if let Some(b) = self.active_lp_special_mod(
                            o,
                            t,
                            "literal_token_guard",
                            vec![
                                (
                                    Attr::BlockCnt,
                                    FormulaItem::FinalAddition,
                                    p.v("mitm_s_2[to_token].block_cnt")
                                        - self.world.attrs[t as usize].raw[Attr::BlockCnt.idx()],
                                ),
                                (
                                    Attr::Def,
                                    FormulaItem::Multiplier,
                                    p.v("mitm_s_2[to_token].def"),
                                ),
                            ],
                            buff::ABN_DISARMED,
                        ) {
                            s.held.insert(t, b);
                        }
                    }
                }
                self.active_lp_special_runtime.states.insert(o, s);
            }
            if p.kind == Kind::RepelAura {
                let targets: Vec<_> = self.live_hostiles().iter()
                    .copied()
                    .filter(|&t| self.world.alive[t as usize] && self.active_extra_scope(o, t))
                    .collect();
                let mut s = self.active_lp_special_runtime.states.remove(&o).unwrap();
                let stale: Vec<_> = s
                    .held
                    .keys()
                    .copied()
                    .filter(|t| !targets.contains(t))
                    .collect();
                for t in stale {
                    self.remove_buff(s.held.remove(&t).unwrap(), "literal_wave_aura_leave");
                }
                for t in targets {
                    if !s.held.contains_key(&t) {
                        let has_base = self.buffs.by_owner[t as usize].iter().copied().any(|b| {
                            self.buffs.insts[b as usize].source == Some(o)
                                && self.buffs.spec_of(b).source_kind == SourceKind::Talent
                        });
                        let scale = if has_base {
                            p.v("talent_scale") - Fp::ONE
                        } else {
                            p.v("talent_scale")
                        };
                        if let Some(b) = self.active_lp_special_mod(
                            o,
                            t,
                            "literal_wave_slow",
                            vec![(
                                Attr::MoveSpeed,
                                FormulaItem::Multiplier,
                                p.t(1, "move_speed").mul(scale),
                            )],
                            0,
                        ) {
                            s.held.insert(t, b);
                        }
                    }
                }
                self.active_lp_special_runtime.states.insert(o, s);
            }
            if p.kind == Kind::Lure {
                self.active_lp_special_lure_tick(o, &p);
            }
        }
        let stale: Vec<_> = self
            .active_lp_special_runtime
            .tokens
            .keys()
            .copied()
            .filter(|&t| !self.world.alive[t as usize])
            .collect();
        for t in stale {
            let state = self.active_lp_special_runtime.tokens.remove(&t).unwrap();
            for (_, b) in state.marks {
                self.remove_buff(b, "literal_lure_token_removed");
            }
            if let Some(p) = self.active_lp_special_plan(state.owner) {
                self.active_lp_special_runtime
                    .recharge
                    .push((state.owner, self.play_time + p.v("token_redeploy")));
            }
        }
        // Prose gives no blast radius: assume the common 1.5-tile surrounding area.
        let mut areas = std::mem::take(&mut self.active_lp_special_runtime.areas);
        for area in &mut areas {
            let Some(p) = self.active_lp_special_plan(area.owner) else {
                continue;
            };
            while area.next <= self.play_time && area.next < area.end {
                area.next += p.v("interval_damage");
                let targets: Vec<_> = self.live_hostiles().iter()
                    .copied()
                    .filter(|&t| {
                        self.world.alive[t as usize]
                            && self.target_side_matches(area.owner, t, 2)
                            && crate::route::distance(area.pos, self.world.pos[t as usize])
                                <= Fp::from_data(1.5)
                    })
                    .collect();
                for t in targets {
                    self.literal_cc_status(
                        area.owner,
                        t,
                        "sluggish",
                        p.v("interval_damage") + self.dt,
                    );
                    self.deal_damage(
                        area.owner,
                        t,
                        self.world.stats[area.owner as usize]
                            .atk
                            .mul(p.v("atk_scale")),
                        DamageType::Magical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    self.element_add(
                        area.owner,
                        t,
                        1,
                        self.world.stats[area.owner as usize]
                            .atk
                            .mul(p.v("ep_damage_ratio_token")),
                        p.v("ep_damage_ratio_token"),
                    );
                }
            }
        }
        areas.retain(|a| a.end > self.play_time);
        self.active_lp_special_runtime.areas = areas;
        let recharges = std::mem::take(&mut self.active_lp_special_runtime.recharge);
        for (o, when) in recharges {
            if when <= self.play_time {
                self.summon_gain(o, 1);
            } else {
                self.active_lp_special_runtime.recharge.push((o, when));
            }
        }
    }
    // Prose leaves navigation details open: lure follows a shortest walkable
    // four-neighbour path, at the enemy's current movement speed, then resumes
    // the untouched original route when the ten-second attraction ends.
    fn active_lp_special_path(&self, from: Cell, to: Cell) -> Option<Cell> {
        if self.level.tile(from).is_none_or(|t| !t.walkable())
            || self.level.tile(to).is_none_or(|t| !t.walkable())
        {
            return None;
        }
        if from == to {
            return Some(to);
        }
        let mut q = VecDeque::from([(to, to)]);
        let mut seen = BTreeSet::new();
        while let Some((c, _)) = q.pop_front() {
            if !seen.insert((c.row, c.col)) {
                continue;
            }
            for (dr, dc) in [(0, 1), (1, 0), (0, -1), (-1, 0)] {
                let n = Cell {
                    row: c.row + dr,
                    col: c.col + dc,
                };
                if n == from {
                    return Some(c);
                }
                if self.level.tile(n).is_some_and(|t| t.walkable())
                    && !seen.contains(&(n.row, n.col))
                {
                    q.push_back((n, c));
                }
            }
        }
        None
    }
    fn active_lp_special_lure_tick(&mut self, o: Uid, p: &Plan) {
        let tokens: Vec<_> = self
            .live_ops
            .iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.world.unit_meta[t as usize].token_host == Some(o)
            })
            .collect();
        for token in tokens {
            let mut s = self
                .active_lp_special_runtime
                .tokens
                .remove(&token)
                .unwrap_or_else(|| Token {
                    owner: o,
                    end: self.play_time + Fp::from_int(10),
                    marks: BTreeMap::new(),
                });
            if !self
                .buffs
                .contains_enabled(token, "literal_lure_token", Some(o))
            {
                self.active_lp_special_mod(
                    o,
                    token,
                    "literal_lure_token",
                    vec![],
                    buff::ABN_TARGET_FREE | buff::ABN_DISARMED,
                );
            }
            let dead_marks: Vec<_> = s
                .marks
                .keys()
                .copied()
                .filter(|&t| !self.world.alive[t as usize])
                .collect();
            for t in dead_marks {
                if let Some(b) = s.marks.remove(&t) {
                    self.remove_buff(b, "literal_lure_target_removed");
                }
            }
            let cell = World::cell_of(self.world.pos[token as usize]);
            let mut candidates: Vec<_> = self.live_hostiles().iter()
                .copied()
                .filter(|&t| {
                    self.world.alive[t as usize]
                        && self.target_side_matches(o, t, 2)
                        && self.world.enemy[t as usize].is_some_and(|e| !e.flying)
                        && p.token_range.iter().any(|&(r, c)| {
                            let t = World::cell_of(self.world.pos[t as usize]);
                            t.row == cell.row + r && t.col == cell.col + c
                        })
                        && self
                            .active_lp_special_path(
                                World::cell_of(self.world.pos[t as usize]),
                                cell,
                            )
                            .is_some()
                })
                .collect();
            candidates.sort_by_key(|&t| {
                let elite = self.world.enemy[t as usize]
                    .and_then(|e| self.level.enemies.get(e.template as usize))
                    .is_some_and(|e| e.level_type > 0);
                (!elite, t)
            });
            let cap = p.v("max_target").floor_int() as usize;
            for t in candidates {
                if s.marks.len() >= cap {
                    break;
                }
                if !s.marks.contains_key(&t) {
                    if let Some(b) = self.active_lp_special_mod(
                        o,
                        t,
                        "literal_lure_movement",
                        vec![],
                        buff::ABN_UNMOVABLE | buff::ABN_BLOCK_FREE | buff::ABN_DISABLE_COMBAT,
                    ) {
                        s.marks.insert(t, b);
                    }
                }
            }
            let mut arrived = false;
            if self.play_time < s.end {
                for &t in s.marks.keys() {
                    if !self.world.alive[t as usize] {
                        continue;
                    }
                    let pos = self.world.pos[t as usize];
                    let dest = if World::cell_of(pos) == cell {
                        self.world.pos[token as usize]
                    } else if let Some(next) =
                        self.active_lp_special_path(World::cell_of(pos), cell)
                    {
                        crate::route::centre(next)
                    } else {
                        continue;
                    };
                    let d = crate::route::distance(pos, dest);
                    let step = self.world.attrs[t as usize]
                        .get(Attr::MoveSpeed)
                        .mul(self.dt)
                        .min(d);
                    if d > Fp::ZERO {
                        self.world.pos[t as usize] = (
                            pos.0 + (dest.0 - pos.0).mul(step).div(d),
                            pos.1 + (dest.1 - pos.1).mul(step).div(d),
                        );
                        self.tile_sync_unit(t);
                    }
                    if crate::route::distance(
                        self.world.pos[t as usize],
                        self.world.pos[token as usize],
                    ) <= Fp::from_data(0.1)
                    {
                        arrived = true;
                    }
                }
            }
            if arrived || self.play_time >= s.end {
                for (_, b) in s.marks {
                    self.remove_buff(b, "literal_lure_end");
                }
                if arrived {
                    self.active_lp_special_runtime.areas.push(Area {
                        owner: o,
                        pos: self.world.pos[token as usize],
                        end: self.play_time + p.v("buff_time"),
                        next: self.play_time,
                    });
                }
                self.finish_unit_code(token, None, "withdraw", crate::world::finish::WITHDRAW);
                self.active_lp_special_runtime
                    .recharge
                    .push((o, self.play_time + p.v("token_redeploy")));
            } else {
                self.active_lp_special_runtime.tokens.insert(token, s);
            }
        }
    }
    pub(super) fn finish_active_lp_special(&mut self, o: Uid, why: &str) {
        let Some(s) = self.active_lp_special_runtime.states.remove(&o) else {
            return;
        };
        let Some(p) = self.active_lp_special_plan(o) else {
            return;
        };
        for (_, b) in s.held {
            self.remove_buff(b, "literal_special_end");
        }
        if p.kind == Kind::TokenGuard {
            if why == "time_up" {
                let rest = p.v("mitm_s_2[cost].display").floor_int() - s.given;
                if rest > 0 {
                    let pre = self.cost;
                    self.cost = (self.cost + rest).min(self.level.options.max_cost.max(pre));
                    if self.cost != pre {
                        self.emit_cost_change(Some(o), "literal_token_guard_cost", pre, self.cost);
                    }
                }
            }
            let tokens: Vec<_> = self
                .live_ops
                .iter()
                .copied()
                .filter(|&t| {
                    self.world.alive[t as usize]
                        && self.world.unit_meta[t as usize].token_host == Some(o)
                })
                .collect();
            for t in tokens {
                self.finish_unit_code(t, None, "withdraw", crate::world::finish::WITHDRAW);
            }
            self.active_lp_special_runtime
                .recharge
                .push((o, self.play_time + p.v("token_refresh")));
        }
        if matches!(why, "owner_dead" | "retreat" | "fake_death") {
            let tokens: Vec<_> = self
                .active_lp_special_runtime
                .tokens
                .iter()
                .filter(|(_, t)| t.owner == o)
                .map(|(&t, _)| t)
                .collect();
            for t in tokens {
                if let Some(s) = self.active_lp_special_runtime.tokens.remove(&t) {
                    for (_, b) in s.marks {
                        self.remove_buff(b, "literal_lure_owner_removed");
                    }
                }
                if self.world.alive[t as usize] {
                    self.finish_unit_code(t, None, "withdraw", crate::world::finish::WITHDRAW);
                }
            }
            self.active_lp_special_runtime
                .recharge
                .retain(|(owner, _)| *owner != o);
        }
    }
}
