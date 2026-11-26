//! Stats, buffs, selectors, effects and damage.

use super::*;
use crate::data::Direction;
use crate::pack::content::model::*;
use crate::pack::content::TICKS_PER_SECOND;
use crate::slots::{RulePolicies, SpTrigger};

/// Context handed to effect execution.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Ctx {
    /// Entity addressed by `target` selectors (0 = none).
    pub target: u32,
    /// Entity addressed by `trigger` selectors (0 = none).
    pub trigger: u32,
}

const MAX_TRIGGER_DEPTH: u32 = 4;

impl Battle {
    // ---- stats -----------------------------------------------------------

    pub(crate) fn base_stats(&self, ix: usize) -> Stats {
        let e = &self.s.entities[ix];
        match e.team {
            Team::Player => self.content.units[e.def as usize].stats,
            Team::Hostile => self.content.enemies[e.def as usize].stats,
        }
    }

    /// Value of a stat after all buff modifiers.
    pub(crate) fn stat(&self, ix: usize, stat: Stat, base: Fp) -> Fp {
        let e = &self.s.entities[ix];
        if e.buffs.is_empty() {
            return base;
        }
        let mut add = Fp::ZERO;
        let mut scale = Fp::ZERO;
        let mut mul = Fp::ONE;
        for b in &e.buffs {
            let st = Fp::from_int(b.stacks as i64);
            for m in &self.content.buffs[b.def as usize].mods {
                if m.stat != stat {
                    continue;
                }
                match m.op {
                    ModOp::Add => add += m.value.mul(st),
                    ModOp::Scale => scale += m.value.mul(st),
                    ModOp::Mul => mul = mul.mul(Fp::ONE + (m.value - Fp::ONE).mul(st)),
                }
            }
        }
        let scale = (Fp::ONE + scale).max(Fp::ZERO);
        (base + add).mul(scale).mul(mul)
    }

    pub(crate) fn max_hp(&self, ix: usize) -> Fp {
        self.stat(ix, Stat::MaxHp, self.base_stats(ix).hp)
            .max(Fp::ONE)
    }

    pub(crate) fn atk(&self, ix: usize) -> Fp {
        self.stat(ix, Stat::Atk, self.base_stats(ix).atk)
            .max(Fp::ZERO)
    }

    pub(crate) fn has_flag(&self, ix: usize, flag: Flag) -> bool {
        self.s.entities[ix]
            .buffs
            .iter()
            .any(|b| self.content.buffs[b.def as usize].flags.contains(&flag))
    }

    pub(crate) fn tile_of(e: &Entity) -> (i32, i32) {
        (e.pos.0.round_int() as i32, e.pos.1.round_int() as i32)
    }

    pub(crate) fn is_flying(&self, e: &Entity) -> bool {
        e.team == Team::Hostile && self.content.enemies[e.def as usize].move_kind == MoveKind::Air
    }

    fn tags_of<'a>(&'a self, e: &Entity) -> &'a [String] {
        match e.team {
            Team::Player => &self.content.units[e.def as usize].tags,
            Team::Hostile => &self.content.enemies[e.def as usize].tags,
        }
    }

    // ---- amounts and damage ------------------------------------------------

    pub(crate) fn eval_amount(&self, a: &Amount, owner: u32, target: u32) -> Fp {
        let mut v = a.flat;
        if let Some(oi) = self.idx_of(owner) {
            if a.atk != Fp::ZERO {
                v += a.atk.mul(self.atk(oi));
            }
            if a.max_hp != Fp::ZERO {
                v += a.max_hp.mul(self.max_hp(oi));
            }
            if a.hp != Fp::ZERO {
                v += a.hp.mul(self.s.entities[oi].hp);
            }
        }
        if let Some(ti) = self.idx_of(target) {
            if a.target_max_hp != Fp::ZERO {
                v += a.target_max_hp.mul(self.max_hp(ti));
            }
            if a.target_hp != Fp::ZERO {
                v += a.target_hp.mul(self.s.entities[ti].hp);
            }
        }
        v
    }

    fn dealt_multiplier(&self, src: u32) -> Fp {
        match self.idx_of(src) {
            Some(i) => self.stat(i, Stat::DamageDealt, Fp::ONE).max(Fp::ZERO),
            None => Fp::ONE,
        }
    }

    /// Deals damage from `src` (0 for none) to `target`. `raw` is the amount
    /// before the source's damage-dealt multiplier and the target's defenses.
    /// Returns the hp actually lost.
    pub fn damage(&mut self, src: u32, target: u32, raw: Fp, kind: DamageKind) -> Fp {
        let Some(ix) = self.idx_of(target) else {
            return Fp::ZERO;
        };
        if !self.s.entities[ix].alive {
            return Fp::ZERO;
        }
        if self.has_flag(ix, Flag::Invulnerable) {
            return Fp::ZERO;
        }
        let raw = raw.mul(self.dealt_multiplier(src));
        let floor = Fp::from_raw(raw.raw() / 20);
        let reduced = match kind {
            DamageKind::True => raw,
            DamageKind::Physical => {
                let def = self.stat(ix, Stat::Def, self.base_stats(ix).def);
                (raw - def).max(floor)
            }
            DamageKind::Magical => {
                let res = self
                    .stat(ix, Stat::Res, self.base_stats(ix).res)
                    .clamp(Fp::ZERO, Fp::from_int(100));
                raw.mul(Fp::from_int(100) - res).div(Fp::from_int(100)).max(floor)
            }
        };
        let mut amt = reduced.mul(self.stat(ix, Stat::DamageTaken, Fp::ONE).max(Fp::ZERO));
        {
            let e = &mut self.s.entities[ix];
            let absorbed = amt.min(e.shield);
            e.shield -= absorbed;
            amt -= absorbed;
            e.hp -= amt;
        }
        let killed = self.s.entities[ix].hp <= Fp::ZERO;
        if killed {
            let e = &mut self.s.entities[ix];
            e.hp = Fp::ZERO;
            e.alive = false;
            e.killer = src;
        }
        self.emit(Event::Damage {
            src,
            target,
            amount: amt,
            kind,
            killed,
        });
        self.gain_sp_on(ix, SpGain::Hit);
        if self.depth < MAX_TRIGGER_DEPTH {
            self.depth += 1;
            if src != 0 && self.idx_of(src).is_some() {
                self.fire_buff_event(src, TriggerEvent::Hit, target, None);
                if killed {
                    self.fire_buff_event(src, TriggerEvent::Kill, target, None);
                }
            }
            self.fire_buff_event(target, TriggerEvent::Hurt, src, None);
            self.depth -= 1;
        }
        amt
    }

    /// Restores hp to `target`, capped at its maximum. Returns the amount
    /// restored.
    pub fn heal(&mut self, src: u32, target: u32, amount: Fp) -> Fp {
        let Some(ix) = self.idx_of(target) else {
            return Fp::ZERO;
        };
        if !self.s.entities[ix].alive || amount <= Fp::ZERO {
            return Fp::ZERO;
        }
        let max = self.max_hp(ix);
        let e = &mut self.s.entities[ix];
        let new = (e.hp + amount).min(max);
        let gained = new - e.hp;
        e.hp = new;
        self.emit(Event::Heal {
            src,
            target,
            amount: gained,
        });
        gained
    }

    /// Gives the player deployment cost (capped by the level maximum).
    pub fn add_cost(&mut self, amount: Fp) {
        let max = self.level().def.max_cost;
        self.s.cost = (self.s.cost + amount).clamp(Fp::ZERO, max);
    }

    pub(crate) fn gain_sp_on(&mut self, ix: usize, gain: SpGain) {
        let c = self.content.clone();
        let rate_mul = self.stat(ix, Stat::SpRate, Fp::ONE).max(Fp::ZERO);
        let dt = self.dt();
        let trigger = match gain {
            SpGain::Attack => SpTrigger::OnAttack,
            SpGain::Hit => SpTrigger::OnHit,
            SpGain::Time => SpTrigger::PerSecond,
            SpGain::None => return,
        };
        for slot in 0..self.s.entities[ix].skills.len() {
            let (skill_ix, active_left) = {
                let st = &self.s.entities[ix].skills[slot];
                (st.skill as usize, st.active_left)
            };
            let sk = &c.skills[skill_ix];
            if sk.sp.gain == gain && active_left == 0 {
                let delta = self
                    .rules
                    .sp()
                    .sp_delta(trigger, sk.sp.rate, rate_mul, dt);
                let st = &mut self.s.entities[ix].skills[slot];
                st.sp = (st.sp + delta).min(sk.sp.cost);
            }
        }
    }

    // ---- buffs -------------------------------------------------------------

    /// Applies a buff by definition id. Unknown ids are ignored.
    pub fn add_buff_by_id(&mut self, target: u32, buff_id: &str, duration: Option<Fp>) {
        if let Some(b) = self.content.buff_index(buff_id) {
            self.add_buff(target, b, duration, 1, 0);
        }
    }

    pub(crate) fn add_buff(
        &mut self,
        target: u32,
        buff: usize,
        duration: Option<Fp>,
        stacks: u32,
        source: u32,
    ) {
        let c = self.content.clone();
        let def = &c.buffs[buff];
        let Some(ix) = self.idx_of(target) else {
            return;
        };
        if !self.s.entities[ix].alive {
            return;
        }
        let remaining = match duration {
            Some(d) if d > Fp::ZERO => self.secs_to_ticks(d).max(1) as i32,
            Some(_) => -1,
            None if def.duration > Fp::ZERO => self.secs_to_ticks(def.duration).max(1) as i32,
            None => -1,
        };
        let stacks = stacks.max(1);
        let existing = self.s.entities[ix]
            .buffs
            .iter()
            .position(|b| b.def == buff as u32);
        let mut is_new = false;
        let mut changed = true;
        let shown_stacks;
        match (def.stacking, existing) {
            (Stacking::Ignore, Some(_)) => return,
            (Stacking::Refresh, Some(p)) => {
                let b = &mut self.s.entities[ix].buffs[p];
                b.remaining = remaining;
                b.source = source;
                shown_stacks = b.stacks;
                // A pure refresh is not reported; auras refresh every tick.
                changed = false;
            }
            (Stacking::Stack, Some(p)) => {
                let b = &mut self.s.entities[ix].buffs[p];
                let before = b.stacks;
                b.stacks = (b.stacks + stacks).min(def.max_stacks.max(1));
                b.remaining = remaining;
                b.source = source;
                shown_stacks = b.stacks;
                changed = b.stacks != before;
            }
            _ => {
                let st = if def.stacking == Stacking::Stack {
                    stacks.min(def.max_stacks.max(1))
                } else {
                    stacks
                };
                let timers = def
                    .periodic
                    .iter()
                    .map(|p| self.secs_to_ticks(p.every).max(1) as i32)
                    .collect();
                self.s.entities[ix].buffs.push(BuffInst {
                    def: buff as u32,
                    stacks: st,
                    remaining,
                    source,
                    timers,
                });
                is_new = true;
                shown_stacks = st;
            }
        }
        if changed {
            self.emit(Event::BuffApplied {
                target,
                buff: buff as u32,
                stacks: shown_stacks,
            });
        }
        if is_new {
            // A max-hp buff must not leave hp above the new maximum.
            let max = self.max_hp(ix);
            let e = &mut self.s.entities[ix];
            if e.hp > max {
                e.hp = max;
            }
            if self.depth < MAX_TRIGGER_DEPTH {
                self.depth += 1;
                self.fire_buff_event(target, TriggerEvent::Apply, 0, Some(buff as u32));
                self.depth -= 1;
            }
        }
    }

    pub(crate) fn remove_buff_matching(
        &mut self,
        target: u32,
        id: Option<&str>,
        tag: Option<&str>,
    ) {
        let c = self.content.clone();
        let Some(ix) = self.idx_of(target) else {
            return;
        };
        let mut removed = Vec::new();
        self.s.entities[ix].buffs.retain(|b| {
            let d = &c.buffs[b.def as usize];
            let hit =
                id.is_some_and(|i| d.id == i) || tag.is_some_and(|t| d.tags.iter().any(|x| x == t));
            if hit {
                removed.push(b.def);
            }
            !hit
        });
        for b in removed {
            self.emit(Event::BuffRemoved { target, buff: b });
        }
    }

    pub(crate) fn apply_passives(&mut self, id: u32) {
        let c = self.content.clone();
        let Some(ix) = self.idx_of(id) else {
            return;
        };
        let e = &self.s.entities[ix];
        let passives = match e.team {
            Team::Player => &c.units[e.def as usize].passives,
            Team::Hostile => &c.enemies[e.def as usize].passives,
        };
        for p in passives {
            let bi = c.buff_index(p).expect("validated");
            self.add_buff(id, bi, None, 1, id);
        }
    }

    /// Runs the `on` lists of the holder's buffs that listen to `event`.
    pub(crate) fn fire_buff_event(
        &mut self,
        holder: u32,
        event: TriggerEvent,
        other: u32,
        only: Option<u32>,
    ) {
        let c = self.content.clone();
        let Some(ix) = self.idx_of(holder) else {
            return;
        };
        let defs: Vec<u32> = self.s.entities[ix]
            .buffs
            .iter()
            .map(|b| b.def)
            .filter(|d| only.is_none_or(|o| o == *d))
            .collect();
        for d in defs {
            for on in &c.buffs[d as usize].on {
                if on.event != event {
                    continue;
                }
                if on.chance < Fp::ONE && !self.s.rng.chance(on.chance) {
                    continue;
                }
                let ctx = Ctx {
                    target: other,
                    trigger: other,
                };
                self.run_effects(&on.effects, holder, ctx);
            }
        }
    }

    // ---- selectors -----------------------------------------------------------

    fn matches_filter(&self, owner: u32, e: &Entity, f: &Filter) -> bool {
        if f.not_self && e.id == owner {
            return false;
        }
        if !f.tags.is_empty() {
            let tags = self.tags_of(e);
            if !f.tags.iter().any(|t| tags.contains(t)) {
                return false;
            }
        }
        if let Some(c) = &f.class {
            let class = match e.team {
                Team::Player => self.content.units[e.def as usize].class.as_str(),
                Team::Hostile => "",
            };
            if class != c {
                return false;
            }
        }
        if let Some(fl) = f.flying {
            if self.is_flying(e) != fl {
                return false;
            }
        }
        if let Some(below) = f.hp_below {
            let ix = self.idx_of(e.id).expect("exists");
            if e.hp.div(self.max_hp(ix)) >= below {
                return false;
            }
        }
        true
    }

    /// Resolves a selector to entity ids.
    pub(crate) fn select(&self, owner: u32, ctx: Ctx, sel: &Selector) -> Vec<u32> {
        let owner_ix = self.idx_of(owner);
        let owner_team = owner_ix.map_or(Team::Player, |i| self.s.entities[i].team);
        let single = |id: u32| -> Vec<u32> {
            if id != 0 && self.idx_of(id).is_some() {
                vec![id]
            } else {
                Vec::new()
            }
        };
        let (center, mut out): ((Fp, Fp), Vec<u32>) = match sel.scope {
            Scope::Owner => return single(owner),
            Scope::Target => return single(ctx.target),
            Scope::Trigger => return single(ctx.trigger),
            Scope::AreaSelf | Scope::AreaTarget | Scope::Range | Scope::All => {
                let center_id = if sel.scope == Scope::AreaTarget {
                    ctx.target
                } else {
                    owner
                };
                let center = self
                    .idx_of(center_id)
                    .map_or((Fp::ZERO, Fp::ZERO), |i| self.s.entities[i].pos);
                let r2 = sel.radius.mul(sel.radius);
                let owner_e = owner_ix.map(|i| &self.s.entities[i]);
                let mut v = Vec::new();
                for e in &self.s.entities {
                    if !e.alive {
                        continue;
                    }
                    let side_ok = match sel.side {
                        Side::Enemies => e.team != owner_team,
                        Side::Allies => e.team == owner_team,
                        Side::Any => true,
                    };
                    if !side_ok || !self.matches_filter(owner, e, &sel.filter) {
                        continue;
                    }
                    let inside = match sel.scope {
                        Scope::All => true,
                        Scope::Range => match owner_e {
                            Some(o) => self.in_range_of(o, e),
                            None => false,
                        },
                        _ => {
                            let dx = e.pos.0 - center.0;
                            let dy = e.pos.1 - center.1;
                            dx.mul(dx) + dy.mul(dy) <= r2
                        }
                    };
                    if inside {
                        v.push(e.id);
                    }
                }
                (center, v)
            }
        };
        match sel.order {
            Order::Id => {}
            Order::Nearest => {
                out.sort_by_key(|&id| {
                    let e = &self.s.entities[self.idx_of(id).expect("exists")];
                    let dx = e.pos.0 - center.0;
                    let dy = e.pos.1 - center.1;
                    (dx.mul(dx) + dy.mul(dy), id)
                });
            }
            Order::LowestHpRatio => {
                out.sort_by_key(|&id| {
                    let ix = self.idx_of(id).expect("exists");
                    (self.s.entities[ix].hp.div(self.max_hp(ix)), id)
                });
            }
            Order::HighestHp => {
                out.sort_by_key(|&id| {
                    let ix = self.idx_of(id).expect("exists");
                    (std::cmp::Reverse(self.s.entities[ix].hp), id)
                });
            }
            Order::MostAdvanced => {
                out.sort_by_key(|&id| {
                    let ix = self.idx_of(id).expect("exists");
                    (std::cmp::Reverse(self.s.entities[ix].progress), id)
                });
            }
        }
        if sel.limit > 0 {
            out.truncate(sel.limit as usize);
        }
        out
    }

    /// Whether `other` stands inside the range pattern of `owner`.
    pub(crate) fn in_range_of(&self, owner: &Entity, other: &Entity) -> bool {
        match owner.team {
            Team::Player => {
                let offs = &self.content.unit_ranges[owner.def as usize].by_dir[owner.dir.index()];
                let (tx, ty) = Self::tile_of(other);
                offs.binary_search(&(tx - owner.tile.0, ty - owner.tile.1))
                    .is_ok()
            }
            Team::Hostile => {
                let r = self.content.enemies[owner.def as usize].attack.radius;
                let dx = other.pos.0 - owner.pos.0;
                let dy = other.pos.1 - owner.pos.1;
                dx.mul(dx) + dy.mul(dy) <= r.mul(r)
            }
        }
    }

    // ---- effects -----------------------------------------------------------

    /// Executes a list of effects with `owner` as the acting entity.
    pub(crate) fn run_effects(&mut self, effects: &[Effect], owner: u32, ctx: Ctx) {
        for ef in effects {
            self.run_effect(ef, owner, ctx);
        }
    }

    fn run_effect(&mut self, ef: &Effect, owner: u32, ctx: Ctx) {
        match ef {
            Effect::Damage { amount, kind, to } => {
                for t in self.select(owner, ctx, to) {
                    let raw = self.eval_amount(amount, owner, t);
                    self.damage(owner, t, raw, *kind);
                }
            }
            Effect::Heal { amount, to } => {
                for t in self.select(owner, ctx, to) {
                    let amt = self.eval_amount(amount, owner, t);
                    self.heal(owner, t, amt);
                }
            }
            Effect::Buff {
                id,
                duration,
                stacks,
                to,
            } => {
                let bi = self.content.buff_index(id).expect("validated");
                for t in self.select(owner, ctx, to) {
                    self.add_buff(t, bi, *duration, stacks.unwrap_or(1), owner);
                }
            }
            Effect::RemoveBuff { id, tag, to } => {
                for t in self.select(owner, ctx, to) {
                    self.remove_buff_matching(t, id.as_deref(), tag.as_deref());
                }
            }
            Effect::Shield { amount, to } => {
                for t in self.select(owner, ctx, to) {
                    let amt = self.eval_amount(amount, owner, t).max(Fp::ZERO);
                    if let Some(i) = self.idx_of(t) {
                        self.s.entities[i].shield += amt;
                    }
                }
            }
            Effect::Displace { tiles, to } => {
                for t in self.select(owner, ctx, to) {
                    self.displace(t, *tiles);
                }
            }
            Effect::Summon { unit, count } => {
                let u = self.content.unit_index(unit).expect("validated") as u32;
                for _ in 0..*count {
                    self.summon(owner, u);
                }
            }
            Effect::Spawn { enemy, count } => {
                let e = self.content.enemy_index(enemy).expect("validated") as u32;
                let (route, progress) = match self.idx_of(owner) {
                    Some(i) if self.s.entities[i].team == Team::Hostile => {
                        (self.s.entities[i].route, self.s.entities[i].progress)
                    }
                    _ => return,
                };
                for _ in 0..*count {
                    self.spawn_enemy(e, route, progress);
                }
            }
            Effect::GainCost { amount } => self.add_cost(*amount),
            Effect::GainSp { amount, to } => {
                let c = self.content.clone();
                for t in self.select(owner, ctx, to) {
                    if let Some(i) = self.idx_of(t) {
                        for st in self.s.entities[i].skills.iter_mut() {
                            let cost = c.skills[st.skill as usize].sp.cost;
                            if st.active_left == 0 {
                                st.sp = (st.sp + *amount).clamp(Fp::ZERO, cost);
                            }
                        }
                    }
                }
            }
            Effect::Custom { name, params, to } => {
                let targets = self.select(owner, ctx, to);
                if let Some(h) = self.registry.effects.get(name).cloned() {
                    let call = CustomCall {
                        owner,
                        targets: &targets,
                        params,
                    };
                    h(self, &call);
                }
            }
        }
    }

    fn displace(&mut self, id: u32, tiles: Fp) {
        let Some(ix) = self.idx_of(id) else {
            return;
        };
        let e = &self.s.entities[ix];
        if e.team != Team::Hostile || !e.alive {
            return;
        }
        let route = &self.routes[e.route as usize];
        let new = (e.progress - tiles).clamp(Fp::ZERO, route.total);
        let wait_idx = route.waits.partition_point(|w| w.0 < new) as u32;
        let pos = route.position(new);
        let e = &mut self.s.entities[ix];
        e.progress = new;
        e.pos = pos;
        e.wait_idx = wait_idx;
        e.wait_left = 0;
        // Being moved frees the enemy from whatever was holding it.
        e.blocked_by = 0;
        self.emit(Event::Displaced { id, tiles });
    }

    fn summon(&mut self, owner: u32, unit: u32) {
        let Some(oi) = self.idx_of(owner) else {
            return;
        };
        let o = &self.s.entities[oi];
        let (ox, oy) = Self::tile_of(o);
        let team = o.team;
        let c = self.content.clone();
        let lvl = &c.levels[self.level];
        // Nearest free tile that accepts deployment, searched in a fixed order.
        let mut best: Option<((i32, i32), (i32, i32))> = None;
        for dy in -2i32..=2 {
            for dx in -2i32..=2 {
                let (x, y) = (ox + dx, oy + dy);
                let Some(t) = lvl.grid.get(x, y) else {
                    continue;
                };
                if c.tiles[t as usize].deploy == Deploy::None {
                    continue;
                }
                if self
                    .s
                    .entities
                    .iter()
                    .any(|e| e.alive && e.team == Team::Player && e.tile == (x, y))
                {
                    continue;
                }
                let key = (dx * dx + dy * dy, dy * 100 + dx);
                if best.is_none_or(|(k, _)| (key.0, key.1) < (k.0, k.1)) {
                    best = Some(((key.0, key.1), (x, y)));
                }
            }
        }
        let Some((_, tile)) = best else {
            return;
        };
        let id = self.alloc_id();
        let mut e = self.make_unit(id, unit, tile, Dir::Right);
        e.team = team;
        self.s.entities.push(e);
        self.emit(Event::Summoned {
            id,
            def: unit,
            by: owner,
            at: [tile.0, tile.1],
        });
        self.apply_passives(id);
    }

    pub(crate) fn spawn_enemy(&mut self, enemy: u32, route: u32, progress: Fp) {
        let c = self.content.clone();
        let def = &c.enemies[enemy as usize];
        let (pos, next_wp, wait_idx) = {
            let path = &self.routes[route as usize];
            (
                path.position(progress),
                path.next_waypoint(progress),
                path.waits.partition_point(|w| w.0 < progress) as u32,
            )
        };
        let dx = (next_wp.0 - pos.0).to_f64() as f32;
        let dy = -(next_wp.1 - pos.1).to_f64() as f32;
        let dir = match self.rules.facing().quantize_direction(dx, dy) {
            Some(Direction::Right) => Dir::Right,
            Some(Direction::Down) => Dir::Down,
            Some(Direction::Left) => Dir::Left,
            Some(Direction::Up) => Dir::Up,
            None => Dir::Left,
        };
        let id = self.alloc_id();
        let e = Entity {
            id,
            team: Team::Hostile,
            def: enemy,
            pos,
            tile: (0, 0),
            dir,
            hp: def.stats.hp,
            shield: Fp::ZERO,
            buffs: Vec::new(),
            atk_cd: 0,
            skills: self.initial_skills(&def.skills),
            alive: true,
            leaked: false,
            killer: 0,
            route,
            progress,
            wait_idx,
            wait_left: 0,
            blocked_by: 0,
            life_left: -1,
        };
        self.s.entities.push(e);
        self.emit(Event::Spawned { id, def: enemy });
        self.apply_passives(id);
    }

    /// Ticks per second, exposed for handlers that convert durations.
    pub const TICKS_PER_SECOND: i32 = TICKS_PER_SECOND;
}
