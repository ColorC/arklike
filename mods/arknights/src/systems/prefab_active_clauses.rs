//! [STUB ActiveBuffAbility] Compound prose uses ordinary Buff lifetimes,
//! attack settlement, skill end and death callbacks.
use crate::attributes::{Attr, FormulaItem};
use crate::{
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::DamageType,
    event::Sink,
    fp::Fp,
    prefab_active_clauses::{Kind, Plan},
    world::Uid,
};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
pub(crate) struct Runtime {
    states: BTreeMap<Uid, State>,
    bleeds: Vec<Bleed>,
}
struct Bleed {
    owner: Uid,
    left: Fp,
    previous: Fp,
    next: Fp,
    end: Fp,
    interval: Fp,
}
#[derive(Default)]
struct State {
    held: Vec<u32>,
    dynamic: BTreeMap<(Uid, Attr), (Fp, u32)>,
    count: u32,
    marks: BTreeSet<Uid>,
    next: Fp,
    debt: Fp,
    boost: Fp,
    drones: Vec<(Option<Uid>, u32)>,
    windup: Option<(Uid, Fp)>,
    original_range: crate::grid_range::GridRange,
}
impl<S: Sink> Battle<S> {
    pub(super) fn active_clause_plan(&self, owner: Uid) -> Option<Plan> {
        self.active_buff_text_plan(owner)?.clauses.clone()
    }
    pub(super) fn active_clause_cast(&mut self, owner: Uid, p: &Plan) {
        let mut s = State {
            next: self.play_time + Fp::ONE,
            boost: Fp::ONE,
            ..Default::default()
        };
        if matches!(p.kind, Kind::Camouflage | Kind::InvisSteal) {
            let mut spec =
                BuffSpec::simple("literal_active_camouflage", SourceKind::Skill, None, vec![]);
            spec.abnormal = if p.kind == Kind::InvisSteal {
                crate::buff::ABN_INVISIBLE
            } else {
                crate::buff::ABN_CAMOUFLAGE
            };
            // [STUB ActiveBuffAbility] Text distinguishes invisibility from camouflage.
            spec.native_abnormal_flags = Ok(1i64 << if p.kind == Kind::InvisSteal { 9 } else { 17 });
            let spec = self.buffs.register(spec);
            if let Some(b) = self.add_buff(spec, owner, Some(owner)) {
                s.held.push(b);
            }
        }
        if p.kind == Kind::Barrier {
            let amount = self.world.stats[owner as usize].max_hp.mul(p.v("hp_ratio"));
            // Prose gives no independent barrier duration: hold it for this skill.
            self.grant_healing_shield(owner, owner, amount, amount, p.v("skill_duration"), None);
        }
        if p.kind == Kind::GlobalRange {
            s.original_range = self.world.op[owner as usize]
                .as_ref()
                .unwrap()
                .range_bits
                .clone();
            self.world.op[owner as usize]
                .as_mut()
                .unwrap()
                .range_bits
                .cover_map();
        }
        if p.kind == Kind::ColdDrones {
            s.drones = vec![(None, 0); 1 + p.v("attack@cnt").floor_int() as usize];
        }
        self.active_clause_runtime.states.insert(owner, s);
        self.tick_active_clauses();
    }
    pub(crate) fn active_clause_evade(&mut self, target: Uid, dtype: DamageType) -> bool {
        if !self.active_clause_runtime.states.contains_key(&target) {
            return false;
        }
        let Some(p) = self
            .active_clause_plan(target)
            .filter(|p| matches!(p.kind, Kind::Dodge | Kind::LinkedDef))
        else {
            return false;
        };
        if dtype != DamageType::Physical && !(p.magical_dodge && dtype == DamageType::Magical) {
            return false;
        }
        self.active_extra_roll(p.v("prob"))
    }
    pub(crate) fn active_clause_lethal(&self, target: Uid, hp: Fp) -> Fp {
        if self.active_clause_runtime.states.contains_key(&target)
            && self
                .active_clause_plan(target)
                .is_some_and(|p| matches!(p.kind, Kind::Undead | Kind::UndeadRetreat))
        {
            hp.max(Fp::ONE)
        } else {
            hp
        }
    }
    pub(super) fn active_clause_finish(&mut self, owner: Uid, why: &str) {
        let Some(s) = self.active_clause_runtime.states.remove(&owner) else {
            return;
        };
        for b in s.held {
            self.remove_buff(b, "active_clause_end");
        }
        for (_, (_, b)) in s.dynamic {
            self.remove_buff(b, "active_clause_end");
        }
        let Some(p) = self.active_clause_plan(owner) else {
            return;
        };
        if p.kind == Kind::Barrier {
            self.clear_healing_shield(owner);
        }
        if p.kind == Kind::GlobalRange {
            self.rebuild_range(owner);
        }
        if p.kind == Kind::DelayDamage
            && s.debt > Fp::ZERO
            && !matches!(why, "owner_dead" | "retreat" | "fake_death")
        {
            self.active_clause_runtime.bleeds.push(Bleed {
                owner,
                left: s.debt,
                previous: self.play_time,
                next: self.play_time + p.v("interval"),
                end: self.play_time + p.v("final_duration"),
                interval: p.v("interval"),
            });
        }
        if matches!(why, "owner_dead" | "retreat" | "fake_death") {
            return;
        }
        match p.kind {
            Kind::Undead => {
                let spec = self.stun_spec(p.v("stun"));
                self.add_buff(spec, owner, Some(owner));
            }
            Kind::UndeadRetreat => {
                self.world.hp[owner as usize] = Fp::ZERO;
                self.kill(owner, None);
            }
            _ => {}
        }
    }
    pub(super) fn active_clause_cc(&self, owner: Uid) -> Option<Fp> {
        let p = self.active_clause_plan(owner)?;
        (p.kind == Kind::SlowTalent).then(|| p.t("sluggish").mul(p.v("talent_scale")))
    }

    fn active_clause_mod(
        &mut self,
        owner: Uid,
        target: Uid,
        attr: Attr,
        value: Fp,
        formula: FormulaItem,
    ) {
        let key = (target, attr);
        let old = self
            .active_clause_runtime
            .states
            .get_mut(&owner)
            .unwrap()
            .dynamic
            .remove(&key);
        if let Some((v, b)) = old {
            if v == value && !self.buffs.insts[b as usize].finished {
                self.active_clause_runtime
                    .states
                    .get_mut(&owner)
                    .unwrap()
                    .dynamic
                    .insert(key, (v, b));
                return;
            }
            self.remove_buff(b, "active_clause_refresh");
        }
        if value == Fp::ZERO {
            return;
        }
        let spec = self.buffs.register(BuffSpec::simple(
            "literal_active_clause_modifier",
            SourceKind::Skill,
            None,
            vec![(attr, formula, value)],
        ));
        if let Some(b) = self.add_buff(spec, target, Some(owner)) {
            self.active_clause_runtime
                .states
                .get_mut(&owner)
                .unwrap()
                .dynamic
                .insert(key, (value, b));
        }
    }
    pub(crate) fn tick_active_clauses(&mut self) {
        let owners: Vec<_> = self.active_clause_runtime.states.keys().copied().collect();
        for owner in owners {
            let Some(p) = self.active_clause_plan(owner) else {
                continue;
            };
            if !self.world.alive[owner as usize] {
                continue;
            }
            let mut wanted = vec![];
            match p.kind {
                Kind::Peak => {
                    let hp =
                        self.world.hp[owner as usize].div(self.world.stats[owner as usize].max_hp);
                    let bonus = if hp > p.v("peak_hp_1") {
                        p.v("peak_atk_1")
                    } else if hp > p.v("peak_hp_0") {
                        p.v("peak_atk_0")
                    } else {
                        Fp::ZERO
                    };
                    wanted.push((owner, Attr::Atk, bonus, FormulaItem::Multiplier));
                }
                Kind::LinkedDef => {
                    for &t in &self.live_ops {
                        if self.world.alive[t as usize]
                            && self.world.unit_meta[t as usize].token_host == Some(owner)
                        {
                            wanted.push((t, Attr::Def, p.v("attack@def"), FormulaItem::Multiplier));
                        }
                    }
                }
                Kind::WeakAura => {
                    for &t in &self.live_hostiles() {
                        if self.world.alive[t as usize]
                            && self.active_clause_normal(t)
                            && self.active_extra_scope(owner, t)
                        {
                            wanted.push((
                                t,
                                Attr::MoveSpeed,
                                p.v("attack@move_speed"),
                                FormulaItem::Multiplier,
                            ));
                        }
                    }
                }
                _ => {}
            }
            if matches!(p.kind, Kind::Peak | Kind::LinkedDef | Kind::WeakAura) {
                let stale: Vec<_> = self.active_clause_runtime.states[&owner]
                    .dynamic
                    .keys()
                    .copied()
                    .filter(|(t, a)| !wanted.iter().any(|(tt, aa, _, _)| tt == t && aa == a))
                    .collect();
                for k in stale {
                    let (_, b) = self
                        .active_clause_runtime
                        .states
                        .get_mut(&owner)
                        .unwrap()
                        .dynamic
                        .remove(&k)
                        .unwrap();
                    self.remove_buff(b, "active_clause_out_of_scope");
                }
                for (t, a, v, f) in wanted {
                    self.active_clause_mod(owner, t, a, v, f);
                }
            }
            if p.kind == Kind::DuelDot
                && self.play_time >= self.active_clause_runtime.states[&owner].next
            {
                self.active_clause_runtime
                    .states
                    .get_mut(&owner)
                    .unwrap()
                    .next += Fp::ONE;
                self.active_clause_lose_hp(owner, p.v("attack@value"));
                let Some(s) = self.active_clause_runtime.states.get(&owner) else {
                    continue;
                };
                let targets: Vec<_> = s.marks.iter().copied().collect();
                for t in targets {
                    if self.world.alive[t as usize] {
                        self.deal_damage(
                            owner,
                            t,
                            p.v("attack@damage"),
                            DamageType::True,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                    }
                }
            }
        }
        let mut bleeds = std::mem::take(&mut self.active_clause_runtime.bleeds);
        for b in &mut bleeds {
            while self.world.alive[b.owner as usize]
                && b.left > Fp::ZERO
                && self.play_time >= b.next.min(b.end)
            {
                let until = b.next.min(b.end);
                let amount = if until >= b.end {
                    b.left
                } else {
                    b.left.mul(until - b.previous).div(b.end - b.previous)
                };
                b.left -= amount;
                b.previous = until;
                b.next += b.interval;
                self.active_clause_lose_hp(b.owner, amount);
            }
        }
        bleeds.retain(|b| self.world.alive[b.owner as usize] && b.left > Fp::ZERO);
        self.active_clause_runtime.bleeds = bleeds;
    }
    fn active_clause_lose_hp(&mut self, owner: Uid, amount: Fp) {
        let u = owner as usize;
        self.world.hp[u] = (self.world.hp[u] - amount).max(Fp::ZERO);
        if self.world.hp[u] <= Fp::ZERO {
            self.kill(owner, None);
        }
    }
    fn active_clause_normal(&self, t: Uid) -> bool {
        self.world.enemy[t as usize]
            .is_some_and(|e| self.level.enemies[e.template as usize].level_type == 0)
    }
    pub(crate) fn active_clause_taken_scale(&self, target: Uid) -> Fp {
        if !self.active_clause_normal(target) {
            return Fp::ONE;
        }
        self.active_clause_runtime
            .states
            .iter()
            .filter_map(|(&o, s)| {
                let p = self.active_clause_plan(o)?;
                if p.kind != Kind::WeakAura || !self.active_extra_scope(o, target) {
                    return None;
                }
                let base = p.t("damage_scale");
                let full = Fp::ONE + (base - Fp::ONE).mul(s.boost);
                // Compiled native talent aura may already supply its base fragile.
                let has_base = self.buffs.by_owner[target as usize].iter().any(|&b| {
                    let i = &self.buffs.insts[b as usize];
                    !i.finished
                        && i.enabled
                        && i.source == Some(o)
                        && self.buffs.spec_of(b).source_kind == SourceKind::Talent
                });
                Some(if has_base { full.div(base) } else { full })
            })
            .max()
            .unwrap_or(Fp::ONE)
    }
    pub(crate) fn active_clause_damage(&mut self, target: Uid, amount: Fp) -> Fp {
        let Some(p) = self
            .active_clause_plan(target)
            .filter(|p| p.kind == Kind::DelayDamage)
        else {
            return amount;
        };
        let Some(s) = self.active_clause_runtime.states.get_mut(&target) else {
            return amount;
        };
        let immediate = amount.mul(p.v("damage_resistance"));
        s.debt += amount - immediate;
        immediate
    }
    pub(crate) fn active_clause_on_death(&mut self, target: Uid) {
        if !self.active_clause_normal(target) {
            return;
        }
        let owners: Vec<_> = self.active_clause_runtime.states.keys().copied().collect();
        for o in owners {
            let Some(p) = self
                .active_clause_plan(o)
                .filter(|p| p.kind == Kind::WeakAura)
            else {
                continue;
            };
            if self.active_extra_scope(o, target) {
                let s = self.active_clause_runtime.states.get_mut(&o).unwrap();
                s.boost = (s.boost + p.v("attack@talent_up")).min(p.v("attack@max_talent_up"));
            }
        }
    }
    pub(crate) fn active_clause_after_damage(
        &mut self,
        source: Option<Uid>,
        target: Uid,
        dtype: DamageType,
        amount: Fp,
        attack_type: Option<crate::damage_context::SourceAttackType>,
    ) {
        // Known Buff/additional packets are not attacks. Assumption: legacy
        // ordinary delivery without this metadata is an attack packet.
        if attack_type.is_some_and(|t| t.bits() & 3 == 0) {
            return;
        }
        if let Some(src) = source {
            if let Some(p) = self
                .active_clause_plan(target)
                .filter(|_| self.active_clause_runtime.states.contains_key(&target))
            {
                if p.kind == Kind::DuelDot && self.world.enemy[src as usize].is_some() {
                    self.active_clause_runtime
                        .states
                        .get_mut(&target)
                        .unwrap()
                        .marks
                        .insert(src);
                }
                if p.kind == Kind::Reflect
                    && self.world.enemy[src as usize].is_some()
                    && dtype != DamageType::Heal
                {
                    self.deal_damage(
                        target,
                        src,
                        self.world.stats[target as usize].atk.mul(p.v("atk_scale")),
                        DamageType::Magical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                }
            }
            if let Some(p) = self
                .active_clause_plan(src)
                .filter(|_| self.active_clause_runtime.states.contains_key(&src))
            {
                if self.world.enemy[target as usize].is_none() {
                    return;
                }
                match p.kind {
                    Kind::Neural if dtype == DamageType::Physical => {
                        self.element_add(
                            src,
                            target,
                            1,
                            amount.mul(p.v("ep_damage_ratio")),
                            p.v("ep_damage_ratio"),
                        );
                    }
                    Kind::Apoptosis if dtype == DamageType::Magical => {
                        let bursting =
                            self.play_time < self.world.element[target as usize].until[4];
                        if p.v("attack@ep_damage_ratio") > Fp::ZERO {
                            self.element_add(
                                src,
                                target,
                                4,
                                amount.mul(p.v("attack@ep_damage_ratio")),
                                p.v("attack@ep_damage_ratio"),
                            );
                        }
                        if bursting {
                            self.deal_damage(
                                src,
                                target,
                                self.world.stats[src as usize]
                                    .atk
                                    .mul(p.v("attack@extra_ep_damage_scale")),
                                DamageType::Elemental,
                                Fp::ZERO,
                                Fp::ZERO,
                            );
                        }
                    }
                    Kind::Lifesteal => {
                        self.heal(src, src, amount.mul(p.v("heal_scale")));
                    }
                    Kind::DuelDot => {
                        self.active_clause_runtime
                            .states
                            .get_mut(&src)
                            .unwrap()
                            .marks
                            .insert(target);
                    }
                    _ => {}
                }
            }
        }
    }
    pub(crate) fn active_clause_block_radius(&self, target: Uid) -> Fp {
        if self.world.motion[target as usize].mode != 1 && !self.ammo_takeoff_active(target) {
            return Fp::ZERO;
        }
        self.active_clause_runtime
            .states
            .keys()
            .filter(|&&o| {
                o != target && self.world.side[o as usize] == self.world.side[target as usize]
            })
            .filter_map(|&o| {
                self.active_clause_plan(o)
                    .filter(|p| p.kind == Kind::AirborneRadius)
                    .map(|p| p.v("attack@block_radius_scale"))
            })
            .max()
            .unwrap_or(Fp::ZERO)
    }
    fn active_clause_hit(&mut self, owner: Uid, target: Uid, scale: Fp, dtype: DamageType) -> bool {
        let atk = self.world.stats[owner as usize].atk.mul(scale);
        self.node_damage(crate::systems::damage::NodePacket {
            src: Some(owner),
            at: target,
            dst: target,
            atk,
            dtype,
            attack_type: Some(crate::damage_context::SourceAttackType::NORMAL),
            calc: true,
            skip: false,
            unhurtable: true,
            ignore_for_sp: false,
        })
    }
    pub(super) fn active_clause_refresh_peak(&mut self, owner: Uid, p: &Plan) {
        let hp = self.world.hp[owner as usize].div(self.world.stats[owner as usize].max_hp);
        let bonus = if hp > p.v("peak_hp_1") {
            p.v("peak_atk_1")
        } else if hp > p.v("peak_hp_0") {
            p.v("peak_atk_0")
        } else {
            Fp::ZERO
        };
        self.active_clause_mod(owner, owner, Attr::Atk, bonus, FormulaItem::Multiplier);
    }
    pub(super) fn active_clause_attack(
        &mut self,
        owner: Uid,
        base: &crate::prefab_active_buff::Plan,
    ) -> bool {
        let Some(p) = base.clauses.as_ref() else {
            return false;
        };
        if !matches!(
            p.kind,
            Kind::StackAttack
                | Kind::Cycle
                | Kind::WarmVolley
                | Kind::HpCompare
                | Kind::Pull
                | Kind::Chain
                | Kind::GlobalRange
                | Kind::Tornado
                | Kind::ColdDrones
                | Kind::InvisSteal
                | Kind::DuelDot
                | Kind::AttackHeal
                | Kind::MedicSp
                | Kind::ElementMedic
        ) {
            return false;
        }
        let u = owner as usize;
        if matches!(p.kind, Kind::MedicSp | Kind::ElementMedic) {
            return self.active_clause_heal(owner, p);
        }
        let mut targets = self.select_operator_targets(owner, usize::MAX);
        if base.blocked {
            targets.retain(|&t| self.world.blocked_by[t as usize] == Some(owner));
        }
        if p.blocked_first {
            targets.sort_by_key(|&t| self.world.blocked_by[t as usize].is_none());
        }
        if !base.blocked {
            let ti = self.world.op[u].as_ref().unwrap().template as usize;
            let cap = if base.attack.max_target == 1 && self.ops[ti].all_blocked {
                self.world.attrs[u].get(Attr::BlockCnt).floor_int().max(1) as usize
            } else {
                base.attack.max_target as usize
            };
            targets.truncate(cap);
        }
        let dtype = base
            .attack
            .dtype
            .unwrap_or(self.world.attack[u].unwrap().damage_type);
        if p.kind == Kind::GlobalRange {
            if let Some((t, end)) = self.active_clause_runtime.states[&owner].windup {
                if self.play_time < end {
                    return true;
                }
                self.active_clause_runtime
                    .states
                    .get_mut(&owner)
                    .unwrap()
                    .windup = None;
                targets = if self.world.alive[t as usize] {
                    vec![t]
                } else {
                    vec![]
                };
            } else if let Some(&t) = targets.first() {
                let c = crate::world::World::cell_of(self.world.pos[t as usize]);
                let bit = (c.row * self.level.width + c.col) as usize;
                let outside = !self.active_clause_runtime.states[&owner]
                    .original_range
                    .get(bit / 64)
                    .is_some_and(|v| v & (1u64 << (bit % 64)) != 0);
                if outside {
                    // Prose only says longer windup. Assume one ordinary attack
                    // interval before the distant shot; the interval is table data.
                    let delay = self.world.attack[u].unwrap().timer.period;
                    self.active_clause_runtime
                        .states
                        .get_mut(&owner)
                        .unwrap()
                        .windup = Some((t, self.play_time + delay));
                    return true;
                }
            }
        }
        if p.kind == Kind::Tornado {
            targets = self.active_clause_tornado_targets(owner);
        }
        let locked = p.kind == Kind::ColdDrones
            && self.active_clause_runtime.states[&owner]
                .drones
                .iter()
                .any(|(t, _)| t.is_some_and(|t| self.world.alive[t as usize]));
        if targets.is_empty() && !locked {
            return true;
        }
        self.world.op_cast[u] = None;
        self.world.op_state[u] = crate::systems::combat::OP_IDLE;
        self.world.attack[u].as_mut().unwrap().timer.next();
        if p.kind == Kind::Chain {
            let mut current = targets[0];
            let mut path = vec![current];
            // Prose permits revisiting enemies. Assume nearest different enemy,
            // stable UID tie break; never bounce on the same enemy without a hop.
            for _ in 0..p.v("attack@chain.max_target").floor_int() {
                let next = self.live_hostiles().iter()
                    .copied()
                    .filter(|&t| {
                        t != current
                            && self.world.alive[t as usize]
                            && crate::route::distance(
                                self.world.pos[t as usize],
                                self.world.pos[current as usize],
                            ) <= p.v("attack@projectile_range")
                    })
                    .min_by_key(|&t| {
                        (
                            crate::route::distance(
                                self.world.pos[t as usize],
                                self.world.pos[current as usize],
                            ),
                            t,
                        )
                    });
                if let Some(t) = next {
                    path.push(t);
                    current = t;
                } else {
                    break;
                }
            }
            targets = path;
        }
        let times = if p.kind == Kind::WarmVolley {
            if self.active_clause_runtime.states[&owner].count
                >= p.v("attack@max_stack_count").floor_int() as u32
            {
                4
            } else {
                2
            }
        } else {
            base.attack.times
        };
        for &t in &targets {
            let scale = if p.kind == Kind::Tornado {
                let dir = self.world.op[u].as_ref().unwrap().range_dir;
                let (dr, dc) = crate::systems::deploy::rotate(0, 1, dir);
                let d = (self.world.pos[t as usize].0 - self.world.pos[u].0)
                    .mul(Fp::from_int(dc as i64))
                    + (self.world.pos[t as usize].1 - self.world.pos[u].1)
                        .mul(Fp::from_int(dr as i64));
                p.v("attack@min_atk_scale")
                    + (p.v("attack@max_atk_scale") - p.v("attack@min_atk_scale"))
                        .mul(d.div(Fp::from_int(3)).min(Fp::ONE))
            } else {
                base.attack.scale
            };
            let high = self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp)
                >= self.world.hp[u].div(self.world.stats[u].max_hp);
            let mut hits = 0;
            for _ in 0..times {
                if self.active_clause_hit(owner, t, scale, dtype) {
                    hits += 1;
                }
            }
            if hits == 0 {
                continue;
            }
            if p.kind == Kind::WarmVolley {
                self.active_clause_runtime
                    .states
                    .get_mut(&owner)
                    .unwrap()
                    .count += hits;
            }
            if p.kind == Kind::Cycle {
                let i = self.active_clause_runtime.states[&owner].count % 3;
                let (key, d) = match i {
                    0 => ("sluggish", p.v("attack@unmoveable")),
                    1 => ("root", p.v("attack@sluggish")),
                    _ => ("stun", p.v("attack@stun")),
                };
                self.literal_cc_status(owner, t, key, d);
            }
            if p.kind == Kind::HpCompare {
                // Assumption: the unqualified percentage HP loss is relative to current HP.
                if high {
                    self.active_clause_hit(
                        owner,
                        t,
                        p.v("attack@atk_scale_ex"),
                        DamageType::Physical,
                    );
                } else {
                    self.active_clause_lose_hp(owner, self.world.hp[u].mul(p.v("attack@hp_ratio")));
                }
            }
            if p.kind == Kind::Pull
                && (!p.unblocked_only || self.world.blocked_by[t as usize].is_none())
            {
                self.literal_cc_shift(owner, t, p.v("attack@force"), true);
            }
            if p.kind == Kind::Tornado {
                self.literal_cc_status(owner, t, "levitate", p.v("attack@levitate"));
            }
            if p.kind == Kind::InvisSteal {
                let max = p.v("attack@steal_atk_speed_max");
                let old = self.active_clause_runtime.states[&owner]
                    .dynamic
                    .get(&(owner, Attr::AttackSpeed))
                    .map_or(Fp::ZERO, |(v, _)| *v);
                let delta = p.v("attack@steal_atk_speed").min(max - old);
                if delta > Fp::ZERO {
                    let old_target = self.active_clause_runtime.states[&owner]
                        .dynamic
                        .get(&(t, Attr::AttackSpeed))
                        .map_or(Fp::ZERO, |(v, _)| *v);
                    self.active_clause_mod(
                        owner,
                        t,
                        Attr::AttackSpeed,
                        old_target - delta,
                        FormulaItem::Addition,
                    );
                    self.active_clause_mod(
                        owner,
                        owner,
                        Attr::AttackSpeed,
                        old + delta,
                        FormulaItem::Addition,
                    );
                }
            }
        }
        if p.kind == Kind::StackAttack {
            let n = (self.active_clause_runtime.states[&owner].count + 1)
                .min(p.v("max_stack_cnt").floor_int() as u32);
            self.active_clause_runtime
                .states
                .get_mut(&owner)
                .unwrap()
                .count = n;
            self.active_clause_mod(
                owner,
                owner,
                Attr::Atk,
                p.v("atk").mul(Fp::from_int(n as i64)),
                FormulaItem::Multiplier,
            );
        }
        if p.kind == Kind::Cycle {
            self.active_clause_runtime
                .states
                .get_mut(&owner)
                .unwrap()
                .count += 1;
        }
        if p.kind == Kind::InvisSteal {
            let before = self.cost;
            self.cost = (self.cost + p.v("cost").floor_int()).min(self.level.options.max_cost);
            self.emit_cost_change(Some(owner), "active_attack_cost", before, self.cost);
        }
        if matches!(p.kind, Kind::AttackHeal | Kind::DuelDot) {
            self.heal(
                owner,
                owner,
                self.world.stats[u]
                    .max_hp
                    .mul(p.v(if p.kind == Kind::AttackHeal {
                        "hp_ratio"
                    } else {
                        "attack@hp_ratio"
                    })),
            );
        }
        if p.kind == Kind::DuelDot {
            for &t in &targets {
                if self.active_extra_roll(p.v("attack@buff_prob")) {
                    self.literal_cc_status(owner, t, "stun", p.v("attack@stun"));
                }
            }
        }
        if p.kind == Kind::ColdDrones {
            self.active_clause_drones(owner, p, targets.first().copied());
        }
        self.gain_sp(owner, 2);
        true
    }
    fn active_clause_drones(&mut self, owner: Uid, p: &Plan, target: Option<Uid>) {
        let mut drones = std::mem::take(
            &mut self
                .active_clause_runtime
                .states
                .get_mut(&owner)
                .unwrap()
                .drones,
        );
        // Prose does not give a separate drone clock: use the normal attack period.
        for (locked, hits) in &mut drones {
            if locked.is_none_or(|t| !self.world.alive[t as usize]) {
                *locked = target;
                *hits = 0;
            }
            if let Some(t) = *locked {
                let scale = (p.v("drone_init")
                    + p.v("drone_delta").mul(Fp::from_int(*hits as i64)))
                .min(p.v("drone_max"));
                if self.active_clause_hit(owner, t, scale, DamageType::Magical) {
                    *hits += 1;
                    if self.active_extra_roll(p.v("attack@prob")) {
                        self.literal_cc_status(owner, t, "cold", p.v("attack@cold"));
                    }
                }
            }
        }
        if let Some(t) = target {
            if self.active_extra_roll(p.v("attack@prob")) {
                self.literal_cc_status(owner, t, "cold", p.v("attack@cold"));
            }
        }
        self.active_clause_runtime
            .states
            .get_mut(&owner)
            .unwrap()
            .drones = drones;
    }
    fn active_clause_tornado_targets(&self, owner: Uid) -> Vec<Uid> {
        let op = self.world.op[owner as usize].as_ref().unwrap();
        let (dr, dc) = crate::systems::deploy::rotate(0, 1, op.range_dir);
        let (ox, oy) = self.world.pos[owner as usize];
        let mut out = vec![];
        // Three parallel one-tile lanes; the prose omits projectile speed.
        // Resolve the first collision on each ray at the attack event.
        for lane in [-1, 0, 1] {
            if let Some(t) = self.live_hostiles().iter()
                .copied()
                .filter(|&t| self.world.alive[t as usize] && self.active_extra_scope(owner, t))
                .filter_map(|t| {
                    let (x, y) = self.world.pos[t as usize];
                    let dx = x - ox;
                    let dy = y - oy;
                    let forward = dx.mul(Fp::from_int(dc as i64)) + dy.mul(Fp::from_int(dr as i64));
                    let side = dy.mul(Fp::from_int(dc as i64)) - dx.mul(Fp::from_int(dr as i64));
                    (forward >= Fp::ZERO && (side - Fp::from_int(lane)).abs() <= Fp::from_data(0.5))
                        .then_some((forward, t))
                })
                .min()
                .map(|(_, t)| t)
            {
                out.push(t);
            }
        }
        out
    }
    fn active_clause_heal(&mut self, owner: Uid, p: &Plan) -> bool {
        let u = owner as usize;
        let mut targets: Vec<_> = self
            .live_ops
            .iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.world.side[t as usize] == self.world.side[u]
                    && self.active_extra_scope(owner, t)
                    && self.world.abnormal[t as usize] & crate::buff::ABN_HEAL_FREE == 0
            })
            .filter(|&t| {
                self.world.hp[t as usize] < self.world.stats[t as usize].max_hp
                    || p.kind == Kind::ElementMedic
                        && self.world.element[t as usize]
                            .bar
                            .iter()
                            .any(|v| *v > Fp::ZERO)
            })
            .collect();
        // Assumption: severity means total accumulated elemental buildup.
        if p.kind == Kind::ElementMedic {
            targets.sort_by_key(|&t| {
                (
                    -self.world.element[t as usize]
                        .bar
                        .iter()
                        .copied()
                        .fold(Fp::ZERO, |a, b| a + b),
                    t,
                )
            });
        } else {
            targets.sort_by_key(|&t| {
                (
                    self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),
                    t,
                )
            });
        }
        let Some(&target) = targets.first() else {
            return true;
        };
        self.world.op_cast[u] = None;
        self.world.op_state[u] = crate::systems::combat::OP_IDLE;
        self.world.attack[u].as_mut().unwrap().timer.next();
        let atk = self.world.stats[u].atk;
        let severe = self.world.element[target as usize]
            .bar
            .iter()
            .copied()
            .fold(Fp::ZERO, |a, b| a + b)
            > Fp::from_int(500);
        self.heal(owner, target, atk);
        if p.kind == Kind::MedicSp {
            self.node_modify_sp(target, p.v("sp"), false);
        } else {
            self.healing_element(
                owner,
                target,
                atk.mul(p.v("ep_heal_ratio")).mul(if severe {
                    p.v("trait_scale")
                } else {
                    Fp::ONE
                }),
            );
        }
        self.gain_sp(owner, 2);
        true
    }
}
