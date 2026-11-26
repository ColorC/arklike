//! [STUB ContinuousRangeWithConditions/FeverCommonBehaviour/HunterBulletTrigger]
//! Shared skill, attack, status, HP and motion hosts for literal O09 attacks.
use crate::{
    attributes::{Attr, FormulaItem as F},
    battle::Battle,
    buff::{self, BuffSpec, SourceKind},
    damage_context::SourceAttackType,
    data::{Cell, DamageType},
    event::Sink,
    fp::Fp,
    hunter_reload::Magazine,
    prefab_other_lz_attacks::{Kind, Plan},
    world::{Uid, World},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
#[derive(Default)]
pub(crate) struct Runtime {
    states: BTreeMap<Uid, State>,
    trait_deltas: BTreeMap<Uid, TraitDelta>,
    magazines: BTreeMap<Uid, Magazine>,
    queue: Vec<Shot>,
    autocasts: BTreeSet<Uid>,
    fever_members: BTreeSet<Uid>,
    fever_saved: BTreeSet<Uid>,
    pending_starts: BTreeSet<Uid>,
    dolls: BTreeMap<Uid, Fp>,
    parry_talents: BTreeMap<Uid, (i64, Option<u32>)>,
}
#[derive(Default)]
struct State {
    held: Vec<u32>,
    start: Fp,
    next: Fp,
    steps: i64,
    parry: bool,
    parry_target: Option<Uid>,
    kills: i64,
    buff: Option<u32>,
    grid: Vec<(i32, i32)>,
    hidden: BTreeMap<Uid, u32>,
    erosion: BTreeMap<Uid, u32>,
}
#[derive(Default)]
struct TraitDelta { buff: Option<u32> }
struct Shot {
    owner: Uid,
    target: Uid,
    at: Fp,
    scale: Fp,
    dtype: DamageType,
    cold: Fp,
}
impl<S: Sink> Battle<S> {
    fn lz_attack_plan(&self, o: Uid) -> Option<Arc<Plan>> {
        let op = self.world.op.get(o as usize)?.as_ref()?;
        op.skill.as_ref()?;
        self.ops[op.template as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .other_lz_attacks
            .clone()
    }
    fn lz_attack_active(&self, o: Uid) -> bool {
        self.world.alive[o as usize]
            && self
                .skill_state(o)
                .and_then(|s| s.active)
                .is_some_and(|b| !self.buffs.insts[b as usize].finished)
    }
    fn lz_attack_mod(
        &mut self,
        o: Uid,
        t: Uid,
        key: &str,
        mods: Vec<(Attr, F, Fp)>,
        abn: u32,
    ) -> Option<u32> {
        let mut b = BuffSpec::simple(key, SourceKind::Skill, None, mods);
        b.abnormal = abn;
        // [STUB AttackSkill] Channel/flight/team attacks and dolls explicitly stop normal attacks.
        b.native_abnormal_flags = match abn {
            0 => Ok(0), buff::ABN_DISARMED => Ok(1i64 << 11),
            _ => Err(format!("attack skill {key}: unauthored native abnormal input {abn:#x}")),
        };
        b.independent_source = true;
        let b = self.buffs.register(b);
        self.add_buff(b, t, Some(o))
    }
    fn lz_attack_targets(&self, o: Uid) -> Vec<Uid> {
        let reveal = self
            .lz_attack_plan(o)
            .is_some_and(|p| p.kind == Kind::PalsyField)
            && self.lz_attack_active(o);
        self.live_hostiles().iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.target_side_matches(o, t, 2)
                    && self.world.abnormal[t as usize] & buff::ABN_TARGET_FREE_SET == 0
                    && (reveal || self.world.abnormal[t as usize] & buff::ABN_HIDDEN == 0)
                    && self.multi_target_in_range(o, t)
            })
            .collect()
    }
    fn lz_attack_member(&self, o: Uid, p: &Plan) -> bool {
        self.world
            .op
            .get(o as usize)
            .and_then(|x| x.as_ref())
            .is_some_and(|op| p.members.contains(&self.ops[op.template as usize].char_id))
    }
    fn lz_attack_grid(&self, o: Uid, ground: bool) -> Vec<(i32, i32)> {
        let op = self.world.op[o as usize].as_ref().unwrap();
        self.level
            .tiles
            .iter()
            .enumerate()
            .filter(|(i, t)| {
                op.range_bits
                    .get(i / 64)
                    .is_some_and(|b| b & (1 << (*i % 64)) != 0)
                    && (!ground || t.walkable() && t.height_type == 0)
            })
            .map(|(i, _)| {
                (
                    i as i32 / self.level.width - op.tile.row,
                    i as i32 % self.level.width - op.tile.col,
                )
            })
            .collect()
    }
    pub(super) fn lz_attack_rounds(&self,o:Uid)->Option<u32>{self.lz_attack_plan(o).filter(|p|p.kind==Kind::HunterNext).map(|p|self.other_lz_attacks_runtime.magazines.get(&o).map_or(p.s("value").floor_int()as u32,|m|m.count))}
    pub(crate) fn lz_attacks_deploy(&mut self, o: Uid) {
        let Some(p) = self.lz_attack_plan(o) else {
            return;
        };
        if p.kind == Kind::FlightVolley {
            self.other_lz_attacks_runtime.autocasts.insert(o);
        }
        if matches!(p.kind,Kind::Liberator|Kind::Thunder){self.other_lz_attacks_runtime.trait_deltas.entry(o).or_default();}
        if p.kind == Kind::HunterNext {
            self.other_lz_attacks_runtime.magazines.insert(
                o,
                Magazine::with_empty_bonus(p.s("value").floor_int() as u32, self.play_time,p.selected.get("extra_add").map_or(0,|v|v.floor_int()as u32)),
            );
        }
    }
    pub(crate) fn cast_lz_attacks(&mut self, o: Uid, spec: u32) -> bool {
        let Some(p) = self.lz_attack_plan(o) else {
            return false;
        };
        let b = self.add_buff(spec, o, Some(o));
        if let Some(mut s) = self.skill_state(o) {
            s.active = b;
            self.set_skill_state(o, s);
        }
        self.skill_active_since.insert(o, self.frame);
        let mut state = State {
            start: self.play_time,
            next: self.play_time + Fp::ONE,
            parry: p.kind == Kind::Parry,
            buff: b,
            ..Default::default()
        };
        if let Some(b) = self.lz_attack_mod(
            o,
            o,
            "lz_attack_attributes",
            p.mods.clone(),
            if matches!(p.kind, Kind::Parry | Kind::FlightVolley | Kind::TeamBurst) {
                buff::ABN_DISARMED
            } else {
                0
            },
        ) {
            state.held.push(b);
        }
        if p.kind == Kind::HunterNext {
            if let Some(b) = b {
                self.buffs.insts[b as usize].remaining = None;
            }
        }
        if p.kind == Kind::Thunder {
            state.grid = self.lz_thunder_range(o);
            self.set_range_grid(o, &state.grid);
        }
        self.other_lz_attacks_runtime.states.insert(o, state);
        self.rebuild_range(o);
        if p.kind == Kind::Thunder {
            let grid = self.other_lz_attacks_runtime.states[&o].grid.clone();
            self.set_range_grid(o, &grid);
            // The opening thunder belongs to the second talent; an
            // unpromoted operator has no active candidate for that talent.
            if p.selected.contains_key("talent1@atk_scale_t2") {
                for tile in grid {
                    self.lz_thunder(o, &p, tile, true);
                }
            }
        }
        if p.kind == Kind::FlightVolley {
            self.change_motion_mode(o, 1, false);
            let s = self.other_lz_attacks_runtime.states.get_mut(&o).unwrap();
            s.next = self.play_time + p.v("attack@fly_duration");
            s.steps = 0;
        }
        if p.kind == Kind::TeamBurst {
            self.lz_team_burst(o, &p);
        }
        self.lz_attacks_skill_started(o);
        true
    }
    pub(crate) fn lz_attacks_skill_started(&mut self, actor: Uid) {
        self.other_lz_attacks_runtime.pending_starts.insert(actor);
    }
    fn lz_process_skill_started(&mut self, actor: Uid) {
        let owners = self.live_ops.clone();
        for o in owners {
            let Some(p) = self.lz_attack_plan(o) else {
                continue;
            };
            let member = self.lz_attack_member(actor, &p);
            if member && self.aura_fever_active() {
                self.other_lz_attacks_runtime.fever_members.insert(actor);
            }
            if p.kind == Kind::PalsyField
                && self.lz_attack_active(o)
                && self.target_side_matches(o, actor, 1)
                && self.multi_target_in_range(o, actor)
            {
                let st = self.other_lz_attacks_runtime.states.get_mut(&o);
                if let Some(s) = st {
                    if s.steps < p.v("max_trigger_cnt").floor_int() {
                        s.steps += 1;
                        let ts = self.lz_attack_targets(o);
                        for t in ts {
                            let n = u16::from(self.world.element[t as usize].palsy)
                                + p.v("per_active").floor_int() as u16;
                            self.lz_palsy_cap(o, t, n, &p);
                        }
                    }
                }
            }
            if p.kind == Kind::TeamBurst && actor != o && member && self.world.alive[o as usize] {
                self.lz_team_burst(o, &p);
            }
        }
    }
    fn lz_team_burst(&mut self, o: Uid, p: &Plan) {
        let targets = self.lz_attack_targets(o);
        for t in targets {
            if self.world.enemy[t as usize].is_some() && self.changeable_motion_mode(t) != 1 {
                for n in 0..p.v("times").floor_int() {
                    // Prose gives a burst but no cadence: spread the hits over its table duration.
                    self.other_lz_attacks_runtime.queue.push(Shot {
                        owner: o,
                        target: t,
                        at: self.play_time + p.duration.mul(Fp::from_int(n)).div(p.v("times")),
                        scale: p.v("atk_scale"),
                        dtype: DamageType::Magical,
                        cold: Fp::ZERO,
                    });
                }
            }
        }
    }
    fn lz_palsy_cap(&mut self, o: Uid, t: Uid, n: u16, p: &Plan) {
        let extra = n.saturating_sub(2);
        self.world.element[t as usize].palsy = n.min(2) as u8;
        for layer in 0..extra {
            let mut ts = self.lz_attack_targets(o);
            ts.retain(|&e| e != t);
            ts.truncate(p.v("chain_times").floor_int() as usize);
            ts.insert(0, t);
            for (i, e) in ts.into_iter().enumerate() {
                self.other_lz_attacks_runtime.queue.push(Shot {
                    owner: o,
                    target: e,
                    at: self.play_time
                        + p.v("interval_projectile_trigger")
                            .mul(Fp::from_int((i + layer as usize) as i64)),
                    scale: p.v("atk_scale"),
                    dtype: DamageType::Elemental,
                    cold: Fp::ZERO,
                });
            }
        }
    }
    fn lz_thunder_range(&self, o: Uid) -> Vec<(i32, i32)> {
        let origin = self.world.op[o as usize].as_ref().unwrap().tile;
        let mut todo = std::collections::VecDeque::from([(origin, 0)]);
        let mut seen = BTreeSet::new();
        let mut out = vec![];
        while let Some((c, d)) = todo.pop_front() {
            if d > 3 || !seen.insert((c.row, c.col)) {
                continue;
            }
            if !self
                .level
                .tile(c)
                .is_some_and(|t| t.walkable() && t.height_type == 0)
            {
                continue;
            }
            out.push((c.row - origin.row, c.col - origin.col));
            for (r, k) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                todo.push_back((
                    Cell {
                        row: c.row + r,
                        col: c.col + k,
                    },
                    d + 1,
                ));
            }
        } // set_range_grid rotates authored grids; these are already world coordinates.
        let dir = self.world.op[o as usize].as_ref().unwrap().range_dir;
        out.into_iter()
            .map(|(r, c)| match dir {
                crate::snapshot::Direction::Right => (r, c),
                crate::snapshot::Direction::Up => (-c, r),
                crate::snapshot::Direction::Left => (-r, -c),
                crate::snapshot::Direction::Down => (c, -r),
            })
            .collect()
    }
    fn lz_thunder(&mut self, o: Uid, p: &Plan, grid: (i32, i32), opening: bool) {
        let op = self.world.op[o as usize].as_ref().unwrap();
        let (r, c) = super::deploy::rotate(grid.0, grid.1, op.range_dir);
        let cell = Cell {
            row: op.tile.row + r,
            col: op.tile.col + c,
        };
        let scale = if opening {
            p.s("talent1@atk_scale_t2")
        } else {
            p.s("talent0@atk_scale_t")
        };
        let ts: Vec<_> = self.live_hostiles().iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize] && self.target_side_matches(o, t, 2) && {
                    let c = World::cell_of(self.world.pos[t as usize]);
                    c.row == cell.row && c.col == cell.col
                }
            })
            .collect();
        for t in ts {
            self.deal_damage(
                o,
                t,
                self.world.stats[o as usize].atk.mul(scale),
                DamageType::Magical,
                Fp::ZERO,
                Fp::ZERO,
            );
            if opening {
                self.literal_cc_status(o, t, "disarmed_combat", p.s("talent1@not_combat"));
            }
        }
        if let Some(s) = self.other_lz_attacks_runtime.states.get_mut(&o) {
            s.steps = (s.steps + 1).min(p.v("thunder_max_stack_cnt").floor_int());
        }
        self.lz_refresh_trait(o, p);
    }
    fn lz_refresh_trait(&mut self, o: Uid, p: &Plan) {
        let Some(mut r) = self.other_lz_attacks_runtime.trait_deltas.remove(&o) else {
            return;
        };
        let active = self.lz_attack_active(o);
        let base=self.support_liberator_value(o);
        let mut value=base;
        if active && p.kind == Kind::Liberator {
            let kills = self
                .other_lz_attacks_runtime
                .states
                .get(&o)
                .map_or(0, |s| s.kills);
            value = value.mul(
                (p.v("trait_up") + p.v("per_kill_reduce").mul(Fp::from_int(kills))).max(Fp::ZERO),
            );
        }
        if active && p.kind == Kind::Thunder {
            value += p.v("thunder_atk").mul(Fp::from_int(
                self.other_lz_attacks_runtime
                    .states
                    .get(&o)
                    .map_or(0, |s| s.steps),
            ));
        }
        value-=base; // Skill-only multiplier/stack delta; the trait owns its base.
        if r.buff.is_none_or(|b| {
            self.buffs.insts[b as usize].finished || self.buffs.spec_of(b).mods[0].2 != value
        }) {
            if let Some(b) = r.buff.take() {
                self.remove_buff(b, "lz_trait_refresh");
            }
            r.buff = self.lz_attack_mod(
                o,
                o,
                "lz_liberator_ramp",
                vec![(Attr::Atk, F::Multiplier, value)],
                0,
            );
        }
        self.other_lz_attacks_runtime.trait_deltas.insert(o, r);
    }
    pub(crate) fn tick_lz_attacks(&mut self) {
        for actor in std::mem::take(&mut self.other_lz_attacks_runtime.pending_starts) {
            self.lz_process_skill_started(actor);
        }
        for o in self.live_ops.clone() {
            let Some(p) = self.lz_attack_plan(o) else {
                continue;
            };
            if matches!(p.kind,Kind::Liberator|Kind::Thunder){
                self.other_lz_attacks_runtime.trait_deltas.entry(o).or_default();
                self.lz_refresh_trait(o,&p);
            }
            if self.other_lz_attacks_runtime.autocasts.contains(&o)
                && self.world.op_born_left[o as usize] <= Fp::ZERO
            {
                self.other_lz_attacks_runtime.autocasts.remove(&o);
                if let Some(before) = self.skill_state(o) {
                    let mut st = before;
                    st.sp = self.ops[st.def as usize].skill.as_ref().unwrap().sp_cost;
                    self.set_skill_state(o, st);
                    self.cast_skill(o, "auto");
                    if let Some(mut st) = self.skill_state(o) {
                        st.sp = before.sp;
                        st.charges = before.charges;
                        self.set_skill_state(o, st);
                    }
                }
            }
        }
        for o in self
            .other_lz_attacks_runtime
            .states
            .keys()
            .copied()
            .collect::<Vec<_>>()
        {
            let Some(p) = self.lz_attack_plan(o) else {
                continue;
            };
            if !self.lz_attack_active(o) {
                continue;
            }
            let mut s = self.other_lz_attacks_runtime.states.remove(&o).unwrap();
            if p.kind == Kind::Thunder {
                self.set_range_grid(o, &s.grid);
                while s.next <= self.play_time {
                    s.next += p.s("talent0@interval");
                    for tile in s.grid.clone() {
                        self.rng_rolls += 1;
                        if self.rng.next_f64() < 0.1 {
                            self.other_lz_attacks_runtime.states.insert(o, s);
                            self.lz_thunder(o, &p, tile, false);
                            s = self.other_lz_attacks_runtime.states.remove(&o).unwrap();
                        }
                    }
                }
            }
            if p.kind == Kind::PalsyField {
                let ts = self.lz_attack_targets(o);
                let stale: Vec<_> = s
                    .hidden
                    .keys()
                    .copied()
                    .filter(|t| !ts.contains(t))
                    .collect();
                for t in stale {
                    self.remove_buff(s.hidden.remove(&t).unwrap(), "palsy_field_left");
                }
                for t in ts {
                    if s.hidden
                        .get(&t)
                        .is_none_or(|&b| self.buffs.insts[b as usize].finished)
                    {
                        let mut b =
                            BuffSpec::simple("lz_hidden_invalid", SourceKind::Skill, None, vec![]);
                        b.abnormal_immune = buff::ABN_HIDDEN;
                        b.native_abnormal_immune = Ok(1i64 << 4);
                        let b = self.buffs.register(b);
                        if let Some(b) = self.add_buff(b, t, Some(o)) {
                            s.hidden.insert(t, b);
                        }
                    }
                    let n = self.world.element[t as usize].palsy as u16;
                    if n > 2 {
                        self.lz_palsy_cap(o, t, n, &p);
                    }
                }
            }
            if p.kind == Kind::Conveyor {
                self.lz_conveyor_tick(o, &p, &mut s);
            }
            if p.kind == Kind::FlightVolley && self.play_time >= s.next {
                if s.steps < 3 {
                    let count = 3 + s.steps;
                    for t in self.lz_attack_targets(o) {
                        for n in 0..count {
                            self.other_lz_attacks_runtime.queue.push(Shot {
                                owner: o,
                                target: t,
                                at: self.play_time + Fp::from_data(0.05 * n as f64),
                                scale: p.v("attack@atk_scale_loop"),
                                dtype: DamageType::Physical,
                                cold: Fp::ZERO,
                            });
                        }
                    }
                    s.steps += 1;
                    s.next = s.start + p.duration.mul(Fp::from_int(s.steps)).div(Fp::from_int(3));
                } else if s.steps == 3 {
                    self.lz_flight_landing(o, &p);
                    s.steps = 4;
                }
            }
            self.other_lz_attacks_runtime.states.insert(o, s);
        }
        let shots = std::mem::take(&mut self.other_lz_attacks_runtime.queue);
        for q in shots {
            if !self.world.alive[q.owner as usize] || !self.world.alive[q.target as usize] {
                continue;
            }
            if self.play_time < q.at {
                self.other_lz_attacks_runtime.queue.push(q);
                continue;
            }
            let Some(p) = self.lz_attack_plan(q.owner) else {
                continue;
            };
            if !self.lz_attack_active(q.owner) && !matches!(p.kind, Kind::TeamBurst) {
                continue;
            }
            self.active_attack_deliver(q.owner, q.target, 1, q.scale, q.dtype, true);
            if q.cold > Fp::ZERO {
                self.literal_cc_status(q.owner, q.target, "cold", q.cold);
            }
        }
        for o in self
            .other_lz_attacks_runtime
            .dolls
            .keys()
            .copied()
            .collect::<Vec<_>>()
        {
            if self.play_time >= self.other_lz_attacks_runtime.dolls[&o] {
                self.other_lz_attacks_runtime.dolls.remove(&o);
                if self.world.alive[o as usize] {
                    if let Some(b) = self.skill_state(o).and_then(|s| s.active) {
                        self.remove_buff(b, "lz_substitute_return");
                    }
                    self.world.hp[o as usize] = self.world.stats[o as usize].max_hp;
                }
            }
        }
        if !self.aura_fever_active(){self.other_lz_attacks_runtime.fever_members.clear();}
        self.other_lz_attacks_runtime.fever_members.retain(|o| {
            self.world.alive[*o as usize]
                && self.world.op[*o as usize]
                    .as_ref()
                    .and_then(|o| o.skill)
                    .is_some_and(|s| s.active.is_some())
        });
        if !self.aura_fever_active() {
            for t in std::mem::take(&mut self.other_lz_attacks_runtime.fever_saved) {
                if self.world.alive[t as usize] {
                    self.finish_unit(t, None, "fever_end");
                }
            }
        }
    }
    fn lz_conveyor_tick(&mut self, o: Uid, p: &Plan, s: &mut State) {
        let op = self.world.op[o as usize].as_ref().unwrap();
        let origin = op.tile;
        let dir = op.range_dir;
        let mut on = vec![];
        for t in self.live_hostiles() {
            let c = World::cell_of(self.world.pos[t as usize]);
            if self.world.alive[t as usize]
                && self.world.enemy[t as usize].is_some()
                && self.changeable_motion_mode(t) != 1
                && (1..=4).any(|n| {
                    let (r, k) = super::deploy::rotate(0, n, dir);
                    c.row == origin.row + r && c.col == origin.col + k
                })
            {
                on.push(t);
            }
        }
        for &t in &on {
            let mass = self.effective_enemy_mass(t);
            if mass <= p.v("mass_level").floor_int() && self.world.blocked_by[t as usize].is_none()
            {
                let a = self.world.pos[t as usize];
                let b = self.world.pos[o as usize];
                let distance = crate::route::distance(a, b);
                if distance > Fp::ZERO {
                    let k = p
                        .v("conveyor_speed")
                        .mul(self.dt)
                        .min(distance)
                        .div(distance);
                    self.world.pos[t as usize] =
                        (a.0 + (b.0 - a.0).mul(k), a.1 + (b.1 - a.1).mul(k));
                }
            }
            if self.world.element[t as usize].until[2] > self.play_time
                && s.erosion
                    .get(&t)
                    .is_none_or(|&b| self.buffs.insts[b as usize].finished)
            {
                if let Some(b) = self.lz_attack_mod(
                    o,
                    t,
                    "lz_conveyor_erosion",
                    vec![(Attr::Def, F::Addition, p.v("thumpy[ep_break_water].def"))],
                    0,
                ) {
                    s.erosion.insert(t, b);
                }
            }
        }
        let stale: Vec<_> = s
            .erosion
            .keys()
            .copied()
            .filter(|t| {
                !on.contains(t) || self.world.element[*t as usize].until[2] <= self.play_time
            })
            .collect();
        for t in stale {
            self.remove_buff(s.erosion.remove(&t).unwrap(), "conveyor_erosion_end");
        }
        while s.next <= self.play_time {
            s.next += p.v("interval");
            for &t in &on {
                self.deal_damage(
                    o,
                    t,
                    self.world.stats[o as usize].atk.mul(p.v("atk_scale")),
                    DamageType::Physical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
        }
    }
    pub(crate) fn lz_attacks_attack(&mut self, o: Uid) -> bool {
        let Some(p) = self.lz_attack_plan(o) else {
            return false;
        };
        let active = self.lz_attack_active(o);
        if matches!(p.kind, Kind::Liberator | Kind::Thunder) && !active {
            return true;
        }
        if !active && p.kind != Kind::HunterNext {
            return false;
        }
        if matches!(p.kind, Kind::Parry | Kind::TeamBurst | Kind::FlightVolley)
            || self.other_lz_attacks_runtime.dolls.contains_key(&o)
        {
            return true;
        }
        if !self.normal_attack_ready(o, false, false) {
            return true;
        }
        let mut ts = self.lz_attack_targets(o);
        if p.kind == Kind::IceTiles {
            let grid = self.lz_attack_grid(o, false);
            if grid.is_empty() {
                return true;
            }
            let (r, c) = grid[self.roll_index(grid.len())];
            let op = self.world.op[o as usize].as_ref().unwrap();
            let pos = (
                Fp::from_int((op.tile.col + c) as i64),
                Fp::from_int((op.tile.row + r) as i64),
            );
            ts = self.live_hostiles().iter()
                .copied()
                .filter(|&t| {
                    self.world.alive[t as usize]
                        && self.target_side_matches(o, t, 2)
                        && crate::route::distance(pos, self.world.pos[t as usize]) <= Fp::ONE
                })
                .collect();
            for t in ts {
                self.active_attack_deliver(
                    o,
                    t,
                    1,
                    p.v("attack@atk_scale"),
                    DamageType::Magical,
                    true,
                );
                self.literal_cc_status(o, t, "cold", p.v("attack@cold"));
            }
            self.world.attack[o as usize].as_mut().unwrap().timer.next();
            return true;
        }
        if p.kind == Kind::Conveyor {
            ts.retain(|&t| self.world.blocked_by[t as usize] == Some(o));
        }
        if ts.is_empty() {
            if p.kind == Kind::HunterNext {
                if let Some(m) = self.other_lz_attacks_runtime.magazines.get_mut(&o) {
                    m.tick(self.play_time, p.reload, true);
                }
            }
            return true;
        }
        if p.kind == Kind::HunterNext {
            let m = self
                .other_lz_attacks_runtime
                .magazines
                .entry(o)
                .or_insert_with(|| Magazine::with_empty_bonus(p.s("value").floor_int() as u32, self.play_time,p.selected.get("extra_add").map_or(0,|v|v.floor_int()as u32)));
            m.tick(self.play_time, p.reload, m.count == 0);
            if !m.spend(self.play_time) {
                return true;
            }
            if !active && self.skill_ready(o) {
                self.cast_skill(o, "auto");
            }
            let scale = p.s("atk_scale").mul(if self.lz_attack_active(o) {
                p.v("atk_scale")
            } else {
                Fp::ONE
            });
            self.active_attack_deliver(o, ts[0], 1, scale, DamageType::Physical, true);
            if self.lz_attack_active(o) {
                if let Some(b) = self.skill_state(o).and_then(|s| s.active) {
                    self.remove_buff(b, "lz_next_attack_used");
                }
            }
        } else if p.kind == Kind::Notes {
            let mut magic = ts.clone();
            magic.sort_by_key(|&t| std::cmp::Reverse(self.world.stats[t as usize].def));
            ts.sort_by_key(|&t| std::cmp::Reverse(self.world.stats[t as usize].res));
            for (d, t) in [
                (DamageType::Physical, ts[0]),
                (DamageType::Magical, magic[0]),
            ] {
                for _ in 0..2 {
                    self.active_attack_deliver(o, t, 1, p.v("attack@atk_scale"), d, true);
                }
            }
        } else if p.kind == Kind::NeuralChain {
            let first = ts[0];
            self.active_attack_deliver(
                o,
                first,
                1,
                p.v("attack@atk_scale"),
                DamageType::Magical,
                true,
            );
            ts.retain(|&t| t != first);
            ts.truncate(p.v("chain_times").floor_int() as usize);
            for (i, t) in ts.into_iter().enumerate() {
                self.other_lz_attacks_runtime.queue.push(Shot {
                    owner: o,
                    target: t,
                    at: self.play_time + Fp::from_data(0.1 * (i + 1) as f64),
                    scale: p.v("attack@chain.atk_scale"),
                    dtype: DamageType::Magical,
                    cold: Fp::ZERO,
                });
            }
        } else {
            ts.truncate(match p.kind {
                Kind::Thunder => p.v("attack@max_target_s2").floor_int() as usize,
                Kind::Liberator | Kind::PalsyField => p.v("attack@max_target").floor_int() as usize,
                Kind::Conveyor => ts.len(),
                _ => 1,
            });
            for t in ts {
                let (scale, dtype) = match p.kind {
                    Kind::Thunder => (p.v("attack@atk_scale_s2"), DamageType::Physical),
                    Kind::Liberator => (p.v("attack@atk_scale"), DamageType::Physical),
                    _ => (Fp::ONE, self.world.attack[o as usize].unwrap().damage_type),
                };
                self.active_attack_deliver(o, t, 1, scale, dtype, true);
            }
        }
        self.world.op_cast[o as usize] = None;
        self.world.op_state[o as usize] = super::combat::OP_IDLE;
        self.world.attack[o as usize].as_mut().unwrap().timer.next();
        true
    }
    fn lz_flight_landing(&mut self, o: Uid, p: &Plan) {
        self.change_motion_mode(o, 0, true);
        let op = self.world.op[o as usize].as_ref().unwrap();
        let ts = self.live_hostiles().iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize] && self.target_side_matches(o, t, 2) && {
                    let c = World::cell_of(self.world.pos[t as usize]);
                    p.landing_range.iter().any(|&(r, k)| {
                        let (r, k) = super::deploy::rotate(r, k, op.range_dir);
                        c.row == op.tile.row + r && c.col == op.tile.col + k
                    })
                }
            })
            .collect::<Vec<_>>();
        for t in ts {
            self.deal_damage(
                o,
                t,
                self.world.stats[o as usize]
                    .atk
                    .mul(p.v("attack@atk_scale_end")),
                DamageType::Physical,
                Fp::ZERO,
                Fp::ZERO,
            );
        }
    }
    pub(crate) fn finish_lz_attacks(&mut self, o: Uid, why: &str) {
        self.other_lz_attacks_runtime.fever_members.remove(&o);
        if let Some(s) = self.other_lz_attacks_runtime.states.remove(&o) {
            if why == "time_up"
                && self
                    .lz_attack_plan(o)
                    .is_some_and(|p| p.kind == Kind::FlightVolley)
                && s.steps < 4
            {
                let p = self.lz_attack_plan(o).unwrap();
                self.lz_flight_landing(o, &p);
            }
            for b in s
                .held
                .into_iter()
                .chain(s.hidden.into_values())
                .chain(s.erosion.into_values())
            {
                self.remove_buff(b, "lz_attack_end");
            }
        }
        if let Some(p) = self.lz_attack_plan(o) {
            if matches!(p.kind, Kind::Thunder | Kind::Liberator) {
                if let Some(mut r) = self.other_lz_attacks_runtime.trait_deltas.remove(&o) {
                    if let Some(b) = r.buff.take() {
                        self.remove_buff(b, "lz_liberator_reset");
                    }
                    self.other_lz_attacks_runtime.trait_deltas.insert(o, r);
                }
            }
            if p.kind == Kind::FlightVolley {
                self.change_motion_mode(o, 0, true);
            }
        }
        if matches!(why, "owner_dead" | "retreat" | "withdraw" | "fake_death") {
            self.other_lz_attacks_runtime.dolls.remove(&o);
            self.other_lz_attacks_runtime.queue.retain(|q| q.owner != o);
        }
        self.rebuild_range(o);
    }
    pub(crate) fn lz_attacks_guard(
        &mut self,
        src: Option<Uid>,
        t: Uid,
        amount: Fp,
        attack: Option<SourceAttackType>,
    ) -> Fp {
        if amount <= Fp::ZERO
            || src.is_none_or(|s| !self.target_side_matches(t, s, 2))
            || !attack.is_some_and(|a| a.bits() & 3 != 0)
        {
            return amount;
        }
        let Some(p) = self
            .lz_attack_plan(t)
            .filter(|p| p.kind == Kind::Parry && self.lz_attack_active(t))
        else {
            return amount;
        };
        if !self
            .other_lz_attacks_runtime
            .states
            .get(&t)
            .is_some_and(|s| s.parry)
        {
            return amount;
        }
        let targets = self.lz_attack_targets(t);
        let Some(&target) = targets.first() else {
            return amount;
        };
        let s = self.other_lz_attacks_runtime.states.get_mut(&t).unwrap();
        s.parry = false;
        s.parry_target = Some(target);
        for n in 0..p.v("multi_times").floor_int() {
            self.other_lz_attacks_runtime.queue.push(Shot {
                owner: t,
                target,
                at: self.play_time + p.v("multi_hit_interval").mul(Fp::from_int(n)),
                scale: p.v("multi_atk_scale"),
                dtype: DamageType::Physical,
                cold: Fp::ZERO,
            });
        }
        // No second-talent candidate before its promotion unlock.
        if let Some(&talent) = p.selected.get("talent1@atk") {
            let (n, old) = self
                .other_lz_attacks_runtime
                .parry_talents
                .remove(&t)
                .unwrap_or((0, None));
            if let Some(b) = old {
                self.remove_buff(b, "lz_parry_talent_stack");
            }
            let n = (n + 1).min(3);
            let b = self.lz_attack_mod(
                t,
                t,
                "lz_parry_talent",
                vec![(Attr::Atk, F::Multiplier, talent.mul(Fp::from_int(n)))],
                0,
            );
            self.other_lz_attacks_runtime
                .parry_talents
                .insert(t, (n, b));
        }
        Fp::ZERO
    }
    pub(crate) fn lz_attacks_lethal(&mut self, t: Uid, next: Fp) -> Fp {
        if next > Fp::ZERO {
            return next;
        }
        if let Some(p) = self
            .lz_attack_plan(t)
            .filter(|p| p.kind == Kind::DollGuard && self.lz_attack_active(t))
        {
            if !self.other_lz_attacks_runtime.dolls.contains_key(&t) {
                self.other_lz_attacks_runtime
                    .dolls
                    .insert(t, self.play_time + p.s("duration"));
                if let Some(b) = self.skill_state(t).and_then(|s| s.active) {
                    self.buffs.insts[b as usize].remaining = None;
                }
                let b = self.lz_attack_mod(t, t, "lz_doll_disarmed", vec![], buff::ABN_DISARMED);
                if let Some(b) = b {
                    self.other_lz_attacks_runtime
                        .states
                        .get_mut(&t)
                        .unwrap()
                        .held
                        .push(b);
                }
                return self.world.stats[t as usize].max_hp;
            }
        }
        for o in self.live_ops.clone() {
            let Some(p) = self
                .lz_attack_plan(o)
                .filter(|p| p.kind == Kind::Notes && self.world.alive[o as usize])
            else {
                continue;
            };
            if self.aura_fever_active()
                && self.lz_attack_member(t, &p)
            {
                self.other_lz_attacks_runtime.fever_saved.insert(t);
                return Fp::ONE;
            }
        }
        next
    }
    pub(crate) fn lz_attacks_after_damage(
        &mut self,
        src: Option<Uid>,
        t: Uid,
        d: DamageType,
        amount: Fp,
        attack: Option<SourceAttackType>,
    ) {
        if amount <= Fp::ZERO {
            return;
        }
        if let Some(o) = src {
            if let Some(p) = self.lz_attack_plan(o).filter(|p| {
                p.kind == Kind::NeuralChain && self.lz_attack_active(o) && d == DamageType::Magical
            }) {
                self.element_add(
                    o,
                    t,
                    1,
                    amount.mul(p.v("attack@ep_damage_ratio")),
                    p.v("attack@ep_damage_ratio"),
                );
                if self.world.element[t as usize].until[1] > self.play_time {
                    self.deal_damage(
                        o,
                        t,
                        self.world.stats[o as usize]
                            .atk
                            .mul(p.v("attack@element_atk_scale")),
                        DamageType::Elemental,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                }
            }
            if attack.is_some_and(|a| a.bits() & 3 != 0) {
                for owner in self.live_ops.clone() {
                    let Some(p) = self.lz_attack_plan(owner).filter(|p| {
                        p.kind == Kind::Liberator
                            && self.lz_attack_active(owner)
                            && self.multi_target_in_range(owner, t)
                    }) else {
                        continue;
                    };
                    let kaz = self.world.op[o as usize].as_ref().is_some_and(|op| {
                        p.kazimierz
                            .contains(&self.ops[op.template as usize].char_id)
                    });
                    if kaz && self.target_side_matches(owner, t, 2) {
                        self.deal_damage(
                            owner,
                            t,
                            self.world.stats[owner as usize].atk.mul(p.v("atk_scale")),
                            DamageType::True,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                    }
                }
            }
        }
    }
    pub(crate) fn lz_attacks_killed(&mut self, by: Option<Uid>, _victim: Uid) {
        let Some(o) = by else {
            return;
        };
        let Some(p) = self.lz_attack_plan(o).filter(|_| self.lz_attack_active(o)) else {
            return;
        };
        if p.kind == Kind::Liberator {
            if let Some(s) = self.other_lz_attacks_runtime.states.get_mut(&o) {
                s.kills += 1;
            }
            self.lz_refresh_trait(o, &p);
        }
        if p.kind == Kind::Parry {
            if let Some(s) = self.other_lz_attacks_runtime.states.get_mut(&o) {
                s.parry = true;
            }
        }
    }
    pub(crate) fn lz_attacks_element_burst(&mut self, _src: Uid, t: Uid, e: u8) {
        if e == 1 {
            for o in self.live_ops.clone() {
                let Some(p) = self.lz_attack_plan(o).filter(|p| {
                    p.kind == Kind::PalsyField
                        && self.lz_attack_active(o)
                        && self.multi_target_in_range(o, t)
                }) else {
                    continue;
                };
                self.lz_palsy_cap(o, t, self.world.element[t as usize].palsy as u16, &p);
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod native_input_tests {
    #[test]
    fn authored_flags_and_unknown_input_follow_ordinary_buff_queries() {
        let (mut b, o) = crate::c21_tests::battle_with_enemy().unwrap();
        for (flags, mask) in [(0, 0),
            (crate::buff::ABN_DISARMED, 1i64<<11)] {
            let id = b.lz_attack_mod(o, o, "native_input", vec![], flags).unwrap();
            assert_eq!(b.buffs.spec_of(id).native_abnormal_flags, Ok(mask));
            for bit in 0..46 {
                if mask & (1i64 << bit) != 0 {
                    assert!(b.native_buff_any_flag(o, &[bit]).unwrap());
                }
            }
            b.remove_buff(id, "native_input_end");
        }
        let flags = u32::MAX;
        let id = b.lz_attack_mod(o, o, "native_input", vec![], flags).unwrap();
        assert!(b.buffs.spec_of(id).native_abnormal_flags.is_err());
        assert!(b.native_buff_any_flag(o, &[0]).unwrap_err().contains("unauthored native abnormal input"));
    }
}
