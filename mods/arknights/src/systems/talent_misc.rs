//! [STUB DeckBuffTalent/BlockedToggleChecker] Ordinary block-event consumer.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::DamageType,
    event::Sink,
    fp::Fp,
    talent_misc::{
        Attachment, AttachmentKind as A, EmptyKind as E, EmptyTalent, MapKind as M, MapTalent,
        Plan, TokenEffect,
    },
    world::Uid,
};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
pub(crate) struct Runtime {
    first_block: BTreeSet<Uid>,
    poison: BTreeMap<(Uid, Uid), Vec<Pulse>>,
    healing: BTreeMap<(Uid, Uid), Vec<Pulse>>,
    boosts: BTreeMap<(Uid, Uid), (Fp, Fp)>,
    charges: BTreeMap<Uid, (u32, u32)>,
    tokens: BTreeMap<Uid, (Uid, Fp, Fp, Fp)>,
    last_spell: BTreeMap<Uid, Fp>,
    mine_seen: BTreeMap<Uid, BTreeSet<Uid>>,
    mines: BTreeMap<(Uid, Uid), Mine>,
    resistance: BTreeMap<(Uid, Uid), u32>,
    chess: BTreeMap<Uid, (Fp, Fp)>,
}
struct Mine {
    plan: EmptyTalent,
    end: Fp,
    buff: Option<u32>,
    dtype: DamageType,
}
#[derive(Clone, Copy)]
enum EnergyTarget {
    Sarkaz,
    Elite,
}
struct Energy {
    cap: u32,
    extra: u32,
    scale: Fp,
    target: EnergyTarget,
}
struct Pulse {
    end: Fp,
    next: Fp,
    value: Fp,
    element: Fp,
}
impl<S: Sink> Battle<S> {
    fn misc_empty_plans(&self, o: Uid) -> Vec<EmptyTalent> {
        self.world
            .op
            .get(o as usize)
            .and_then(Option::as_ref)
            .map_or_else(Vec::new, |c| {
                self.ops[c.template as usize]
                    .misc_talents
                    .iter()
                    .filter_map(|p| {
                        if let Plan::Empty(p) = p {
                            Some(p.clone())
                        } else {
                            None
                        }
                    })
                    .collect()
            })
    }
    /// [STUB EmptyAbility] Sample a complete attack once, before
    /// projectile creation, so evasion and flight time do not alter its roll/gap.
    pub(crate) fn misc_before_spell(&mut self, o: Uid, heal: bool) -> (u32, Fp) {
        let mut times = 1;
        let mut scale = Fp::ONE;
        if !heal {
            for p in self.misc_empty_plans(o) {
                match p.kind {
                    E::DoubleAttack => {
                        // The skill's raised probability is the same talent
                        // roll, sampled by the passive skill host instead.
                        if !self.passive_overrides_first_talent_prob(o) && self.roll(p.v("attack@prob")) {
                            times *= 2;
                        }
                    }
                    E::AttackRamp => {
                        let previous = self
                            .misc_talent_runtime
                            .last_spell
                            .get(&o)
                            .copied()
                            .unwrap_or_else(|| {
                                self.world.op[o as usize].as_ref().unwrap().deployed_at
                            });
                        let gap = self.play_time - previous;
                        let min = p.v("attack@min_delta");
                        let max = p.v("attack@max_delta");
                        let f = (gap - min).div(max - min).clamp(Fp::ZERO, Fp::ONE);
                        scale = scale.mul(
                            p.v("attack@min_atk_scale")
                                + (p.v("attack@max_atk_scale") - p.v("attack@min_atk_scale"))
                                    .mul(f),
                        );
                    }
                    _ => {}
                }
            }
        }
        self.misc_talent_runtime
            .last_spell
            .insert(o, self.play_time);
        (times, scale)
    }
    pub(crate) fn misc_attack_targets(&self, o: Uid, targets: &mut Vec<Uid>) {
        for p in self.misc_empty_plans(o) {
            if p.kind == E::MultiTarget {
                let cap = p.v("attack@max_target").floor_int() as usize;
                for t in self.select_operator_targets(o, cap) {
                    if targets.len() >= cap {
                        break;
                    }
                    if !targets.contains(&t) {
                        targets.push(t);
                    }
                }
            }
        }
    }
    /// [STUB Buddy next attack] The first attack on each of the first N
    /// enemies plants a finite, real Buff instead of a damage packet.
    pub(crate) fn misc_replace_attack(
        &mut self,
        source: Option<Uid>,
        t: Uid,
        normal: bool,
    ) -> bool {
        let Some(o) = source.filter(|_| normal) else {
            return false;
        };
        if !self.target_side_matches(o, t, 2) {
            return false;
        }
        for p in self.misc_empty_plans(o) {
            if p.kind != E::Mine {
                continue;
            }
            let seen = self.misc_talent_runtime.mine_seen.entry(o).or_default();
            if seen.contains(&t) || seen.len() >= p.v("max_cnt").floor_int() as usize {
                continue;
            }
            seen.insert(t);
            let life = p.v("attack@boom_duration");
            let buff = self.misc_buff(o, t, "misc_buddy_mine", life, vec![]);
            let dtype =
                self.ops[self.world.op[o as usize].as_ref().unwrap().template as usize].damage_type;
            self.misc_talent_runtime.mines.insert(
                (o, t),
                Mine {
                    plan: p,
                    end: self.play_time + life,
                    buff,
                    dtype,
                },
            );
            return true;
        }
        false
    }
    fn misc_detonate(&mut self, source: Option<Uid>, t: Uid) {
        let Some(s) = source else { return };
        let keys: Vec<_> = self
            .misc_talent_runtime
            .mines
            .keys()
            .copied()
            .filter(|&(o, target)| {
                target == t && o != s && self.world.side[o as usize] == self.world.side[s as usize]
            })
            .collect();
        for key in keys {
            let mine = self.misc_talent_runtime.mines.remove(&key).unwrap();
            if let Some(b) = mine.buff {
                self.remove_buff(b, "misc_buddy_detonated");
            }
            if mine.end <= self.play_time {
                continue;
            }
            let o = key.0;
            self.literal_cc_status(o, t, "stun", mine.plan.v("attack@stun_duration"));
            self.cost =
                (self.cost + mine.plan.v("attack@cost").floor_int()).min(self.max_cost_ceil);
            self.deal_damage(
                o,
                t,
                self.world.stats[o as usize]
                    .atk
                    .mul(mine.plan.v("attack@atk_scale_boom")),
                mine.dtype,
                Fp::ZERO,
                Fp::ZERO,
            );
        }
    }
    fn misc_resistance_refresh(&mut self, force: Option<Uid>) {
        let mut wanted = BTreeMap::new();
        for o in self.live_ops.clone() {
            if !self.world.alive[o as usize]
                || (force != Some(o) && !self.skill_state(o).is_some_and(|s| s.active.is_some()))
            {
                continue;
            }
            for p in self.misc_empty_plans(o) {
                if p.kind != E::SkillResistance {
                    continue;
                }
                for &t in &self.live_ops {
                    if !self.world.alive[t as usize] || !self.target_side_matches(o, t, 1) {
                        continue;
                    }
                    let Some(c) = self.world.op[t as usize].as_ref() else {
                        continue;
                    };
                    let profession = self.ops[c.template as usize].profession.as_str();
                    if profession == "MEDIC" || (p.resistance_support && profession == "SUPPORT") {
                        wanted.insert((o, t), p.v("one_minus_status_resistance"));
                    }
                }
            }
        }
        let old: Vec<_> = self
            .misc_talent_runtime
            .resistance
            .keys()
            .copied()
            .filter(|k| !wanted.contains_key(k))
            .collect();
        for k in old {
            let b = self.misc_talent_runtime.resistance.remove(&k).unwrap();
            self.remove_buff(b, "misc_skill_resistance_end");
        }
        for ((o, t), v) in wanted {
            if self.misc_talent_runtime.resistance.contains_key(&(o, t)) {
                continue;
            }
            let spec = self.buffs.register(BuffSpec::simple(
                "misc_skill_resistance",
                SourceKind::Talent,
                None,
                vec![(Attr::OneMinusStatusResistance, FormulaItem::Addition, v)],
            ));
            if let Some(b) = self.add_buff(spec, t, Some(o)) {
                self.misc_talent_runtime.resistance.insert((o, t), b);
            }
        }
    }
    pub(crate) fn misc_talent_finish(&mut self, o: Uid) {
        let keys: Vec<_> = self
            .misc_talent_runtime
            .resistance
            .keys()
            .copied()
            .filter(|(owner, _)| *owner == o)
            .collect();
        for k in keys {
            let b = self.misc_talent_runtime.resistance.remove(&k).unwrap();
            self.remove_buff(b, "misc_skill_resistance_end");
        }
    }
    /// [STUB GdglowHitBehaviour] Return/reacquire is represented by the
    /// existing floating-unit controller clearing its target and hit ramp.
    pub(crate) fn misc_funnel_burst(&mut self, o: Uid, t: Uid) -> bool {
        if !self.skill_state(o).is_some_and(|s| s.active.is_some()) {
            return false;
        }
        for p in self.misc_empty_plans(o) {
            if p.kind != E::DroneExplosion {
                continue;
            }
            let (prob, radius) = p.explosion.expect("bound explosion probability/radius");
            if !self.roll(prob) {
                return false;
            }
            let center = self.world.pos[t as usize];
            for e in self.live_hostiles() {
                if self.world.alive[e as usize]
                    && self.target_side_matches(o, e, 2)
                    && crate::route::distance(center, self.world.pos[e as usize]) <= radius
                {
                    self.deal_damage(
                        o,
                        e,
                        self.world.stats[o as usize]
                            .atk
                            .mul(p.v("attack@atk_scale_2")),
                        DamageType::Magical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                }
            }
            return true;
        }
        false
    }
    fn misc_chess_activate(&mut self, o: Uid, t: Uid, p: &EmptyTalent) {
        let mut cells = BTreeMap::new();
        for pawn in self.live_ops.iter().copied().chain(std::iter::once(t)) {
            if self.world.alive[pawn as usize]
                && self.world.unit_meta[pawn as usize].token_host == Some(o)
            {
                let c = crate::world::World::cell_of(self.world.pos[pawn as usize]);
                cells.insert((c.row, c.col), pawn);
            }
        }
        let c = crate::world::World::cell_of(self.world.pos[t as usize]);
        // Assumption for a crossing: each continuous row/column contributes
        // its strongest activation count; the crossing pawn is not counted twice.
        for (dr, dc) in [(1, 0), (0, 1)] {
            let mut line = vec![t];
            for sign in [-1, 1] {
                let mut n = 1;
                while let Some(&pawn) = cells.get(&(c.row + dr * sign * n, c.col + dc * sign * n)) {
                    line.push(pawn);
                    n += 1;
                }
            }
            // The first talent explicitly requires connected stones to activate.
            if line.len() < 2 {
                continue;
            }
            let n =
                Fp::from_int((line.len() as i64).min(p.v("attack@max_trigger_cnt").floor_int()));
            let damage = p.v("attack@per_atk_scale").mul(n);
            let pen = p.v("attack@per_magic_resist_penetrate_fixed").mul(n);
            for pawn in line {
                let state = self
                    .misc_talent_runtime
                    .chess
                    .entry(pawn)
                    .or_insert((Fp::ZERO, Fp::ZERO));
                state.0 = state.0.max(damage);
                state.1 = state.1.max(pen);
            }
        }
    }
    pub(crate) fn misc_magic_penetration(&self, source: Option<Uid>, dtype: DamageType) -> Fp {
        if dtype != DamageType::Magical {
            return Fp::ZERO;
        }
        source
            .and_then(|s| self.misc_talent_runtime.chess.get(&s))
            .map_or(Fp::ZERO, |(_, p)| *p)
    }
    /// [STUB BasicTalent] All actual token creation paths use their host's
    /// selected text candidate, independently of the selected skill's token id.
    pub(crate) fn misc_token_created(&mut self, host: Uid, token: Uid) {
        let Some(o) = self.world.op[host as usize].as_ref() else {
            return;
        };
        let plans = self.ops[o.template as usize].misc_talents.clone();
        for p in plans {
            match p {
                Plan::Token(TokenEffect::Conceal(life)) => {
                    let mut spec = BuffSpec::simple(
                        "misc_token_conceal",
                        SourceKind::Talent,
                        Some(life),
                        vec![],
                    );
                    spec.abnormal = crate::buff::ABN_INVISIBLE;
                    spec.native_abnormal_flags = Ok(1 << 9);
                    let id = self.buffs.register(spec);
                    self.add_buff(id, token, Some(host));
                }
                Plan::Token(TokenEffect::Cannon {
                    force,
                    interval,
                    sp,
                }) => {
                    let id = self.buffs.register(BuffSpec::simple(
                        "misc_token_push_force",
                        SourceKind::Talent,
                        None,
                        vec![(Attr::BaseForceLevel, FormulaItem::Addition, force)],
                    ));
                    self.add_buff(id, token, Some(host));
                    self.misc_talent_runtime
                        .tokens
                        .insert(token, (host, self.play_time + interval, interval, sp));
                }
                Plan::Empty(p) if p.kind == E::Chess => self.misc_chess_activate(host, token, &p),
                _ => {}
            }
        }
    }
    fn misc_map_plans(&self, o: Uid) -> Vec<MapTalent> {
        self.world
            .op
            .get(o as usize)
            .and_then(Option::as_ref)
            .map_or_else(Vec::new, |c| {
                self.ops[c.template as usize]
                    .misc_talents
                    .iter()
                    .filter_map(|p| {
                        if let Plan::Map(p) = p {
                            Some(p.clone())
                        } else {
                            None
                        }
                    })
                    .collect()
            })
    }
    fn misc_map_on(&self, p: &MapTalent) -> bool {
        self.level
            .rune_map_data
            .as_ref()
            .and_then(|m| m["tags"].as_array())
            .is_some_and(|tags| {
                tags.iter().any(|t| {
                    t.as_str()
                        .is_some_and(|tag| p.tags.iter().any(|s| s == tag))
                })
            })
    }
    /// [STUB MapTagToggleChecker] MapData.tags gates the literal talent;
    /// deployment attaches its ordinary attribute Buff only on matching maps.
    pub(crate) fn misc_talent_deploy(&mut self, o: Uid) {
        for p in self.misc_map_plans(o) {
            if !self.misc_map_on(&p) {
                continue;
            }
            let mut mods = vec![];
            for (key, a, f) in [
                ("atk", Attr::Atk, FormulaItem::Multiplier),
                ("max_hp", Attr::MaxHp, FormulaItem::Multiplier),
                ("attack_speed", Attr::AttackSpeed, FormulaItem::Addition),
                ("block_cnt", Attr::BlockCnt, FormulaItem::Addition),
            ] {
                if let Some(&v) = p.bb.get(key) {
                    mods.push((a, f, v));
                }
            }
            if !mods.is_empty() {
                let id = self.buffs.register(BuffSpec::simple(
                    "misc_map_attributes",
                    SourceKind::Talent,
                    None,
                    mods,
                ));
                self.add_buff(id, o, Some(o));
            }
        }
    }
    pub(crate) fn misc_talent_start(&mut self, o: Uid) {
        self.misc_resistance_refresh(Some(o));
        for p in self.misc_map_plans(o) {
            if p.kind == M::ResourceDeposit && self.misc_map_on(&p) {
                self.misc_resources.deposit();
            }
        }
    }
    fn misc_sarkaz(&self, t: Uid) -> bool {
        self.world.unit_meta[t as usize]
            .filter_tags
            .iter()
            .any(|s| s.eq_ignore_ascii_case("sarkaz"))
    }
    fn misc_elite(&self, t: Uid) -> bool {
        self.world.enemy[t as usize]
            .is_some_and(|e| self.level.enemies[e.template as usize].level_type >= 1)
    }
    fn misc_energy(&self, o: Uid) -> Option<Energy> {
        if let Some(p) = self
            .misc_map_plans(o)
            .into_iter()
            .find(|p| p.kind == M::StoredSarkaz && self.misc_map_on(p))
        {
            return Some(Energy {
                cap: p.charge_cap,
                extra: p.v("times_2").floor_int() as u32,
                scale: p.v("atk_scale"),
                target: EnergyTarget::Sarkaz,
            });
        }
        let p = self
            .misc_empty_plans(o)
            .into_iter()
            .find(|p| p.kind == E::EliteEnergy)?;
        Some(Energy {
            cap: p.charge_cap,
            extra: p.v("times_2").floor_int() as u32,
            scale: p.v("atk_scale"),
            target: EnergyTarget::Elite,
        })
    }
    /// [STUB ChargeableMagicAttack] Shared resource consumers read the same
    /// normal/special energy pair that this ordinary talent spends on a hit.
    pub(crate) fn misc_stored_attack_energy(&self, o: Uid) -> Option<u32> {
        self.misc_energy(o)?;
        Some(self.misc_talent_runtime.charges.get(&o).map_or(0, |&(normal, special)| normal + special))
    }
    fn misc_energy_hit(&mut self, o: Uid, t: Uid) {
        let Some(p) = self.misc_energy(o) else { return };
        let eligible = match p.target {
            EnergyTarget::Sarkaz => self.misc_sarkaz(t),
            EnergyTarget::Elite => self.misc_elite(t),
        };
        let count = if let Some(st) = self.misc_talent_runtime.charges.get_mut(&o) {
            let n = st.0 + if eligible { st.1 } else { 0 };
            st.0 = 0;
            if eligible {
                st.1 = 0;
            }
            n
        } else {
            0
        };
        let mut scale = match p.target {
            EnergyTarget::Sarkaz if !eligible => Fp::ONE,
            _ => p.scale,
        };
        if let Some(skill) = self
            .skill_state(o)
            .filter(|s| s.active.is_some())
            .and_then(|s| self.ops[s.def as usize].skill.as_ref())
            .and_then(|s| s.prefab.as_ref())
            .and_then(|s| s.active_buff_text.as_ref())
            .and_then(|s| s.talent.as_ref())
            .filter(|s| s.kind == crate::prefab_active_talent::Kind::EliteCharge)
        {
            scale = scale.mul(skill.v("talent_scale_multiplier"));
        }
        let atk = self.world.stats[o as usize].atk.mul(scale);
        for _ in 0..count {
            if !self.world.alive[t as usize] {
                break;
            }
            self.deal_damage(o, t, atk, DamageType::Magical, Fp::ZERO, Fp::ZERO);
        }
    }
    /// [STUB ChargeableMagicAttack] The trait's selected board supplies the
    /// ordinary capacity. Special energy survives a shot at an ineligible target.
    pub(crate) fn misc_charge_idle(&mut self, o: Uid) -> bool {
        let Some(p) = self.misc_energy(o) else {
            return false;
        };
        if !self.normal_attack_ready(o, false, false) {
            return false;
        }
        let elite_only = matches!(p.target, EnergyTarget::Elite)
            && self
                .skill_state(o)
                .filter(|s| s.active.is_some())
                .and_then(|s| self.ops[s.def as usize].skill.as_ref())
                .and_then(|s| s.prefab.as_ref())
                .and_then(|s| s.active_buff_text.as_ref())
                .and_then(|s| s.talent.as_ref())
                .is_some_and(|s| s.kind == crate::prefab_active_talent::Kind::EliteCharge);
        if self
            .select_operator_targets(o, usize::MAX)
            .into_iter()
            .any(|t| !elite_only || self.misc_elite(t))
        {
            return false;
        }
        let st = self.misc_talent_runtime.charges.entry(o).or_default();
        if st.0 < p.cap {
            st.0 += 1;
        } else {
            st.1 = (st.1 + 1).min(p.extra);
        }
        self.world.attack[o as usize].as_mut().unwrap().timer.next();
        true
    }
    fn misc_map_hit(&mut self, o: Uid, t: Uid, dealt: Fp) {
        for p in self.misc_map_plans(o) {
            if !self.misc_map_on(&p) {
                continue;
            }
            match p.kind {
                M::Lifesteal => self.heal_from(Some(o), o, dealt.mul(p.v("heal_scale"))),
                M::Element => self.element_damage(o, t, 4, p.v("ep_damage_ratio")),
                _ => {}
            }
        }
    }
    fn misc_attachments(&self, owner: Uid) -> Vec<Attachment> {
        self.world
            .op
            .get(owner as usize)
            .and_then(Option::as_ref)
            .map_or_else(Vec::new, |o| {
                self.ops[o.template as usize]
                    .misc_talents
                    .iter()
                    .filter_map(|p| {
                        if let Plan::Attachment(a) = p {
                            Some(a.clone())
                        } else {
                            None
                        }
                    })
                    .collect()
            })
    }
    fn misc_buff(
        &mut self,
        source: Uid,
        target: Uid,
        key: &str,
        life: Fp,
        mods: Vec<(Attr, FormulaItem, Fp)>,
    ) -> Option<u32> {
        let mut spec = BuffSpec::simple(key, SourceKind::Talent, Some(life), mods);
        spec.refresh_when_stack_max = true;
        spec.independent_source = true;
        let id = self.buffs.register(spec);
        self.add_buff(id, target, Some(source))
    }
    fn misc_program(
        &mut self,
        source: Uid,
        target: Uid,
        key: &str,
        life: Fp,
        node: crate::template::Node,
    ) {
        let program = self.programs.len() as u32;
        self.programs
            .push(vec![(crate::template::Trigger::TakeDamage, node)]);
        self.has_programs = true;
        let mut spec = BuffSpec::simple(key, SourceKind::Talent, Some(life), vec![]);
        spec.effect = crate::buff::Effect::Template(program);
        spec.refresh_when_stack_max = true;
        let id = self.buffs.register(spec);
        self.add_buff(id, target, Some(source));
    }
    /// [STUB PassiveAttachmentAbility] Attack-only callbacks use the ordinary
    /// packet's NORMAL identity; periodic/extra damage cannot retrigger them.
    pub(crate) fn misc_talent_hit(
        &mut self,
        source: Option<Uid>,
        target: Uid,
        normal: bool,
        hp_before: Fp,
        dealt: Fp,
    ) {
        self.misc_detonate(source, target);
        let Some(o) = source.filter(|_| normal) else {
            return;
        };
        self.misc_map_hit(o, target, dealt);
        self.misc_energy_hit(o, target);
        if !self.world.alive[target as usize] {
            return;
        }
        for p in self.misc_empty_plans(o) {
            if p.kind == E::ProcSlow && self.roll(p.v("attack@prob")) {
                self.literal_cc_status(o, target, "sluggish", p.v("attack@sluggish"));
            }
        }
        for p in self.misc_attachments(o) {
            match p.kind {
                A::Root => {
                    // [STUB PassiveAttachmentAbility] The active Root skill
                    // already rolls the multiplied talent probability once.
                    let skill_owned = self
                        .skill_state(o)
                        .filter(|s| s.active.is_some())
                        .and_then(|s| self.ops[s.def as usize].skill.as_ref())
                        .and_then(|s| s.prefab.as_ref())
                        .and_then(|p| p.active_buff_text.as_ref())
                        .and_then(|p| p.talent.as_ref())
                        .is_some_and(|p| p.kind == crate::prefab_active_talent::Kind::Root);
                    if skill_owned {
                        continue;
                    }
                    if self.roll(p.v("prob")) {
                        self.literal_cc_status(o, target, "root", p.v("frozen_duration"));
                    }
                }
                A::Slow => {
                    self.literal_cc_status(o, target, "sluggish", p.v("sluggish"));
                }
                A::ResistDown => {
                    if self.roll(p.v("prob")) {
                        self.misc_buff(
                            o,
                            target,
                            "misc_resist_down",
                            p.v("duration"),
                            vec![(
                                Attr::MagicResistance,
                                FormulaItem::Multiplier,
                                p.v("magic_resistance"),
                            )],
                        );
                    }
                }
                A::Poison | A::RangedPoison => {
                    let value = if p.kind == A::Poison {
                        p.v("poison_damage")
                    } else if self.world.enemy[target as usize].is_some_and(|e| crate::talent_misc::checks_ranged_apply_way(e.apply_way)) {
                        p.v("damage[ranged]")
                    } else {
                        p.v("damage[normal]")
                    };
                    // The displayed poison lasts three seconds; the 3.1 asset
                    // sentinel must not create a fourth one-second pulse.
                    let end = self.play_time + Fp::from_int(p.v("duration").floor_int());
                    // [STUB PassiveAttachmentAbility/poison] max_cnt is the
                    // selected text's stack cap. Assume each stack retains
                    // its own one-second cadence and lifetime; refreshing a
                    // nonstacking poison preserves its previous tick phase.
                    let cap=p.bb.get("max_cnt").map_or(1,|v|v.floor_int()as usize);
                    let list=self.misc_talent_runtime.poison.entry((o,target)).or_default();
                    list.retain(|d|d.end>self.play_time);
                    let next=if cap==1{list.first().map_or(self.play_time+Fp::ONE,|d|d.next)}else{self.play_time+Fp::ONE};
                    if list.len()>=cap{list.remove(0);}
                    list.push(Pulse{end,next,value,element:Fp::ZERO});
                }
                A::MagicFragile => self.misc_program(
                    o,
                    target,
                    "misc_magic_fragile",
                    p.v("weak[magic][limit]"),
                    crate::template::Node::DamageScale {
                        mask: crate::template::DamageMask(2),
                        scale: p.v("damage_scale"),
                    },
                ),
                A::DefenseMagic => self.deal_damage(
                    o,
                    target,
                    self.world.stats[target as usize].def.mul(p.v("atk_scale")),
                    DamageType::Magical,
                    Fp::ZERO,
                    Fp::ZERO,
                ),
                A::AirSilence => {
                    if self.world.enemy[target as usize].is_some()
                        && self.changeable_motion_mode(target) == 1
                    {
                        self.literal_cc_status(o, target, "silence", p.v("silence"));
                    }
                }
                A::HighHpDamage => {
                    if hp_before
                        > self.world.stats[target as usize]
                            .max_hp
                            .mul(p.v("hp_ratio"))
                    {
                        self.misc_talent_runtime.boosts.insert(
                            (o, target),
                            (
                                self.play_time + p.v("pasngr_t_1[enhance].duration"),
                                p.v("pasngr_t_1[enhance].damage_scale"),
                            ),
                        );
                    }
                }
                A::IsolatedMagic => {
                    if !self.live_hostiles().iter().any(|&e| {
                        e != target
                            && self.world.alive[e as usize]
                            && crate::route::distance(
                                self.world.pos[e as usize],
                                self.world.pos[target as usize],
                            ) <= p.v("range_radius")
                    }) {
                        self.deal_damage(
                            o,
                            target,
                            self.world.stats[o as usize].atk.mul(p.v("atk_scale")),
                            DamageType::Magical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                    }
                }
                A::ColdFragile => {
                    self.literal_cc_status(o, target, "cold", p.v("cold"));
                }
                A::NeuralSplash => {
                    self.element_damage(o, target, 1, p.v("attack@ep_damage_ratio"));
                    for e in self.live_hostiles() {
                        if e != target
                            && self.world.alive[e as usize]
                            && crate::route::distance(
                                self.world.pos[e as usize],
                                self.world.pos[target as usize],
                            ) <= p.v("range_radius")
                        {
                            self.element_damage(o, e, 1, p.v("ep_damage_ratio"));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    /// [STUB PassiveAttachmentAbility] Healing clauses inspect the health
    /// before the heal; extra healing goes through heal_from without recursion.
    pub(crate) fn misc_talent_heal(&mut self, o: Uid, t: Uid, pre: Fp) {
        for p in self.misc_attachments(o) {
            match p.kind {
                A::HealEvade => self.misc_program(
                    o,
                    t,
                    "misc_heal_evade",
                    p.v("duration"),
                    crate::template::Node::Evade {
                        mask: crate::template::DamageMask(1),
                        prob: p.v("prob"),
                    },
                ),
                A::HealResistance => {
                    self.misc_buff(
                        o,
                        t,
                        "misc_heal_resistance",
                        p.v("status_resistance[limit]"),
                        vec![(
                            Attr::OneMinusStatusResistance,
                            FormulaItem::Addition,
                            p.v("one_minus_status_resistance"),
                        )],
                    );
                }
                A::ExtraHeal => {
                    if pre < self.world.stats[t as usize].max_hp.mul(p.v("hp_ratio")) {
                        self.heal_from(Some(o), t, p.v("value"));
                    }
                }
                _ => {}
            }
        }
    }
    pub(crate) fn misc_talent_normal_heal(&mut self, o: Uid, t: Uid, amount: Fp) {
        self.equipment_mode_remaining_normal_heal(o,t,amount);
        for p in self.misc_empty_plans(o) {
            if p.kind == E::ExtraHealTarget && self.roll(p.v("attack@prob")) {
                let extra = self
                    .live_ops
                    .iter()
                    .copied()
                    .filter(|&e| {
                        e != t
                            && self.world.alive[e as usize]
                            && self.target_side_matches(o, e, 1)
                            && self.world.abnormal[e as usize]
                                & (crate::buff::ABN_HEAL_FREE | crate::buff::ABN_ALLY_TARGET_FREE)
                                == 0
                            && self.world.hp[e as usize] < self.world.stats[e as usize].max_hp
                            && self.multi_target_in_range(o, e)
                    })
                    .min_by_key(|&e| {
                        (
                            self.world.hp[e as usize].div(self.world.stats[e as usize].max_hp),
                            e,
                        )
                    });
                if let Some(e) = extra {
                    self.heal_from(Some(o), e, amount);
                }
            }
        }

        for p in self.misc_attachments(o) {
            if p.kind == A::HealingOverTime {
                // [STUB ExtraHeal/ElementHeal] HP and elemental recovery have
                // separate normal-heal budgets; snapshot both for every pulse.
                let elemental=self.world.op[o as usize].as_ref().and_then(|op|self.ops[op.template as usize].support_trait.as_ref()).filter(|t|t.kind==crate::trait_support::Kind::ElementHeal)
                    .map_or(amount,|t|self.world.stats[o as usize].atk.mul(t.value));
                let list = self.misc_talent_runtime.healing.entry((o, t)).or_default();
                list.retain(|d| d.end > self.play_time);
                if list.len() >= p.v("max_stack_cnt").floor_int() as usize {
                    list.remove(0);
                }
                list.push(Pulse {
                    value: amount.mul(p.v("heal_scale")),
                    element: elemental.mul(p.v("heal_scale")),
                    end: self.play_time + p.v("duration"),
                    next: self.play_time + Fp::ONE,
                });
            }
        }
    }
    pub(crate) fn misc_talent_atk(
        &self,
        source: Option<Uid>,
        target: Uid,
        atk: Fp,
        normal: bool,
    ) -> Fp {
        let Some(o) = source else { return atk };
        let mut value = atk;
        if normal {
            for p in self.misc_empty_plans(o) {
                if p.kind == E::AttackDefinition {
                    if let Some(v) = p.bb.get("attack@atk_scale") {
                        value = value.mul(*v);
                    }
                }
            }
            for p in self.misc_map_plans(o) {
                if p.kind == M::StoredSarkaz && self.misc_map_on(&p) && self.misc_sarkaz(target) {
                    value = value.mul(p.v("atk_scale"));
                }
            }
            for p in self.misc_attachments(o) {
                if p.kind == A::AirSilence
                    && self.world.enemy[target as usize].is_some()
                    && self.changeable_motion_mode(target) == 1
                {
                    value = value.mul(p.v("atk_scale"));
                }
            }
        }
        value
    }
    pub(crate) fn misc_talent_scale(
        &self,
        source: Option<Uid>,
        target: Uid,
        dtype: DamageType,
        normal: bool,
    ) -> Fp {
        let mut value = source
            .and_then(|s| self.misc_talent_runtime.chess.get(&s))
            .map_or(Fp::ONE, |(v, _)| Fp::ONE + *v);
        if normal {
            if let Some(o) = source {
                for p in self.misc_empty_plans(o) {
                    if p.kind == E::AttackDefinition {
                        if let Some(v) = p.bb.get("attack@damage_scale") {
                            value = value.mul(*v);
                        }
                    }
                }
            }
        }
        if let Some(o) = source {
            for p in self.misc_attachments(o) {
                if p.kind == A::HighHpDamage {
                    let held = self
                        .misc_talent_runtime
                        .boosts
                        .get(&(o, target))
                        .filter(|(end, _)| *end > self.play_time)
                        .map(|(_, v)| *v);
                    if let Some(v) = held {
                        value = value.mul(v)
                    } else if normal
                        && self.world.hp[target as usize]
                            > self.world.stats[target as usize]
                                .max_hp
                                .mul(p.v("hp_ratio"))
                    {
                        value = value.mul(p.v("pasngr_t_1[enhance].damage_scale"));
                    }
                }
            }
        }
        value
    }
    /// [STUB FragileProtect] This receiver effect joins the same family
    /// maximum as aura/token fragile; it is never multiplied a second time.
    pub(crate) fn misc_cold_fragile(&self,target:Uid,dtype:DamageType)->Fp{
        if !matches!(dtype,DamageType::Physical|DamageType::Magical){return Fp::ONE;}
        let mut fragile=Fp::ONE;
        for &o in &self.live_ops{
            if !self.world.alive[o as usize]||self.world.disappeared[o as usize]||self.world.side[o as usize]==self.world.side[target as usize]||!self.multi_target_in_range(o,target){continue;}
            for p in self.misc_attachments(o){if p.kind==A::ColdFragile{
                let flags=self.world.abnormal[target as usize];
                if flags&crate::buff::ABN_FROZEN!=0{fragile=fragile.max(p.v("damage_scale_freeze"));}else if flags&crate::buff::ABN_COLD!=0{fragile=fragile.max(p.v("damage_scale_cold"));}
            }}
        }fragile
    }
    pub(crate) fn tick_misc_talents(&mut self) {
        self.misc_resistance_refresh(None);
        let expired: Vec<_> = self
            .misc_talent_runtime
            .mines
            .iter()
            .filter(|((_, t), m)| m.end <= self.play_time || !self.world.alive[*t as usize])
            .map(|(k, _)| *k)
            .collect();
        for k in expired {
            let m = self.misc_talent_runtime.mines.remove(&k).unwrap();
            if let Some(b) = m.buff {
                self.remove_buff(b, "misc_buddy_expired");
            }
        }
        self.misc_talent_runtime
            .chess
            .retain(|t, _| self.world.alive[*t as usize]);

        // A cannon grants SP to its host only in the four adjacent grid cells.
        let tokens = std::mem::take(&mut self.misc_talent_runtime.tokens);
        for (t, (host, mut next, interval, sp)) in tokens {
            if !self.world.alive[t as usize] || !self.world.alive[host as usize] {
                continue;
            }
            if self.play_time >= next {
                next += interval;
                let a = crate::world::World::cell_of(self.world.pos[t as usize]);
                let b = crate::world::World::cell_of(self.world.pos[host as usize]);
                if (a.row - b.row).abs() + (a.col - b.col).abs() == 1 {
                    self.node_modify_sp(host, sp, false);
                }
            }
            self.misc_talent_runtime
                .tokens
                .insert(t, (host, next, interval, sp));
        }
        let dots = std::mem::take(&mut self.misc_talent_runtime.poison);
        for ((o, t), list) in dots {
            if !self.world.alive[t as usize] {
                continue;
            }
            let mut keep=vec![];
            for mut d in list {
            if self.play_time >= d.next && d.next <= d.end {
                self.deal_buff_damage(o,t,d.value,DamageType::Magical);
                d.next += Fp::ONE;
            }
            if d.next <= d.end {
                keep.push(d);
            }
            }
            if !keep.is_empty(){self.misc_talent_runtime.poison.insert((o,t),keep);}
        }
        let healing = std::mem::take(&mut self.misc_talent_runtime.healing);
        for ((o, t), list) in healing {
            if !self.world.alive[t as usize] {
                continue;
            }
            let mut keep = vec![];
            for mut d in list {
                if self.play_time >= d.next && d.next <= d.end {
                    self.heal_from(Some(o), t, d.value);
                    self.healing_element(o, t, d.element);
                    d.next += Fp::ONE;
                }
                if d.next <= d.end {
                    keep.push(d);
                }
            }
            if !keep.is_empty() {
                self.misc_talent_runtime.healing.insert((o, t), keep);
            }
        }
        self.misc_talent_runtime
            .boosts
            .retain(|_, (end, _)| *end > self.play_time);
    }
    pub(crate) fn misc_talent_block(&mut self, owner: Uid, target: Uid) {
        let Some(o) = self.world.op[owner as usize].as_ref() else {
            return;
        };
        let plans = self.ops[o.template as usize].misc_talents.clone();
        for p in plans {
            if let Plan::BlockSleep { cost, duration } = p {
                if !self.misc_talent_runtime.first_block.insert(owner) {
                    continue;
                }
                self.cost = (self.cost + cost).min(self.max_cost_ceil);
                self.literal_cc_status(owner, target, "sleep", duration);
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        data::GameData,
        event::{JsonlSink, Side},
        snapshot::Snapshot,
    };
    fn fixture(p: Attachment) -> (Battle<JsonlSink<Vec<u8>>>, Uid, Uid) {
        let d = GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let mut snap: Snapshot = serde_json::from_str(include_str!(
            "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
        ))
        .unwrap();
        snap.squad.truncate(1);
        let id = snap.squad[0].char_id.clone();
        snap.deploy_script.retain(|s| s.char_id == id);
        snap.deploy_script[0].tick = 0;
        snap.skill_script.clear();
        let mut b = Battle::new(&d, &snap, JsonlSink::new(vec![]), false).unwrap();
        b.ops[0].misc_talents = vec![Plan::Attachment(p)];
        b.sched.done = true;
        b.cost = 9999;
        for _ in 0..90 {
            b.tick();
            if !b.live_ops.is_empty() {
                break;
            }
        }
        let o = b.live_ops[0];
        b.world.attack[o as usize] = None;
        let mut attrs = b.world.attrs[o as usize];
        attrs.raw[Attr::MaxHp.idx()] = Fp::from_int(100000);
        attrs.raw[Attr::Def.idx()] = Fp::ZERO;
        attrs.recompute(std::iter::empty());
        let t = b
            .world
            .spawn(Side::Enemy, 0, b.world.pos[o as usize], attrs);
        b.buffs.ensure_owner(t);
        b.live_enemies.push(t);
        (b, o, t)
    }
    fn p(kind: A, bb: &[(&str, f64)]) -> Attachment {
        Attachment {
            kind,
            bb: bb
                .iter()
                .map(|(k, v)| (k.to_string(), Fp::from_data(*v)))
                .collect(),
        }
    }
    #[test]
    fn healing_evade_uses_seed_type_and_expires() {
        let (mut b, o, t) = fixture(p(A::HealEvade, &[("prob", 0.4), ("duration", 3.)]));
        b.misc_talent_heal(o, t, Fp::ONE);
        let mut rng = b.rng.clone();
        let dodge = rng.next_f64() < 0.4;
        let hp = b.world.hp[t as usize];
        b.deal_normal_damage_ex(
            o,
            t,
            Fp::from_int(100),
            DamageType::Physical,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        assert_eq!(b.world.hp[t as usize] == hp, dodge);
        let hp = b.world.hp[t as usize];
        b.deal_normal_damage_ex(
            o,
            t,
            Fp::from_int(100),
            DamageType::Magical,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        close(hp - b.world.hp[t as usize], Fp::from_int(100));
        b.dt = Fp::from_int(4);
        b.tick_buffs(t);
        let hp = b.world.hp[t as usize];
        b.deal_normal_damage_ex(
            o,
            t,
            Fp::from_int(100),
            DamageType::Physical,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        close(hp - b.world.hp[t as usize], Fp::from_int(100));
    }
    fn close(a: Fp, b: Fp) {
        assert!((a - b).abs() < Fp::from_data(0.001), "{a:?} {b:?}");
    }
    #[test]
    fn hot_caps_three_layers_and_finishes_after_six_pulses_after_source_leaves() {
        let (mut b, o, t) = fixture(p(
            A::HealingOverTime,
            &[("heal_scale", 0.1), ("duration", 6.), ("max_stack_cnt", 3.)],
        ));
        b.world.side[t as usize] = Side::Ally;
        b.world.hp[t as usize] = Fp::ONE;
        b.world.element[t as usize].bar[1] = Fp::from_int(500);
        for _ in 0..4 {
            b.misc_talent_normal_heal(o, t, Fp::from_int(100));
        }
        assert_eq!(b.misc_talent_runtime.healing[&(o, t)].len(), 3);
        b.world.alive[o as usize] = false;
        let start = b.play_time;
        for i in 1..=7 {
            b.play_time = start + Fp::from_int(i);
            b.tick_misc_talents();
        }
        close(b.world.hp[t as usize], Fp::from_int(181));
        close(b.world.element[t as usize].bar[1], Fp::from_int(320));
        assert!(b.misc_talent_runtime.healing.is_empty());
    }
    #[test]
    fn periodic_damage_does_not_retrigger_attachment_and_poison_survives_departure() {
        let (mut b, o, t) = fixture(p(A::Poison, &[("poison_damage", 85.), ("duration", 3.1)]));
        b.deal_damage(o, t, Fp::ONE, DamageType::Magical, Fp::ZERO, Fp::ZERO);
        assert!(b.misc_talent_runtime.poison.is_empty());
        b.deal_normal_damage_ex(
            o,
            t,
            Fp::ONE,
            DamageType::Physical,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        assert_eq!(b.misc_talent_runtime.poison.len(), 1);
        b.world.alive[o as usize] = false;
        let hp = b.world.hp[t as usize];
        let start = b.play_time;
        for i in 1..=4 {
            b.play_time = start + Fp::from_int(i);
            b.tick_misc_talents();
        }
        close(hp - b.world.hp[t as usize], Fp::from_int(255));
        assert!(b.misc_talent_runtime.poison.is_empty());
    }
    #[test]
    fn lifted_targets_use_the_same_air_talent_as_flyers() {
        let (mut b, o, t) = fixture(p(A::AirSilence, &[("atk_scale", 1.23), ("silence", 3.)]));
        b.world.enemy[t as usize] = Some(crate::world::EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 0,
            range_radius: Fp::ONE,
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.literal_cc_status(o, t, "levitate", Fp::from_int(5));
        let hp = b.world.hp[t as usize];
        b.deal_normal_damage_ex(
            o,
            t,
            Fp::from_int(100),
            DamageType::Physical,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        close(hp - b.world.hp[t as usize], Fp::from_int(123));
        assert_ne!(b.world.abnormal[t as usize] & crate::buff::ABN_SILENCED, 0);
    }
}
