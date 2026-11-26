//! [STUB AbilitySequenceGroup/AbilityParallelGroup] Shared duration, recipient,
//! pulse and end lifecycle for authored compound children.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{self, BuffSpec, SourceKind},
    data::DamageType,
    event::Sink,
    fp::Fp,
    prefab_ability_group::{Child, Kind, Plan},
    world::{Uid, World},
};
use std::{collections::BTreeMap, sync::Arc};
#[derive(Default)]
pub(crate) struct Runtime {
    states: BTreeMap<Uid, State>,
    crossed: BTreeMap<u32, Vec<(Uid, Fp)>>,
    projectile_context: Vec<(Option<Uid>, Uid)>,
}
struct State {
    plan: Arc<Plan>,
    targets: Vec<Uid>,
    held: Vec<u32>,
    next: Fp,
    end: Fp,
    given: i64,
    wall: (Fp, Fp),
    horizontal: bool,
    aura: BTreeMap<Uid, u32>,
}
impl<S: Sink> Battle<S> {
    fn ability_group_plan(&self, o: Uid) -> Option<Arc<Plan>> {
        let op = self.world.op.get(o as usize)?.as_ref()?;
        op.skill?;
        self.ops[op.template as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .ability_group
            .clone()
    }
    fn ability_group_targets(&self, o: Uid, p: &Plan) -> Vec<Uid> {
        let ally = matches!(
            p.kind,
            Kind::PhysicalRings | Kind::MagicRings | Kind::RiskSupport | Kind::CounterHeal
        );
        let pool = if ally {
            &self.live_ops
        } else {
            &self.live_hostiles()
        };
        let mut ts: Vec<_> = pool
            .iter()
            .copied()
            .filter(|&t| {
                let u = t as usize;
                if !self.world.alive[u] {
                    return false;
                }
                if p.kind == Kind::EnemyMark
                    && self.world.abnormal[u] & buff::ABN_TARGET_FREE_SET != 0
                {
                    return false;
                }
                if matches!(p.kind, Kind::MagicRings | Kind::RiskSupport)
                    && self.world.abnormal[u] & buff::ABN_ALLY_TARGET_FREE != 0
                {
                    return false;
                }
                match p.kind {
                    Kind::SleepRegen => {
                        World::cell_of(self.world.pos[u])
                            == World::cell_of(self.world.pos[o as usize])
                            && !self.world.enemy[u].is_some_and(|e| e.flying)
                    }
                    Kind::PhysicalRings => {
                        t != o
                            && self.world.op[u]
                                .as_ref()
                                .and_then(|op| self.level.tile(op.tile))
                                .is_some_and(|tile| tile.height_type == 0)
                    }
                    Kind::RiskSupport => {
                        t != o
                            && self.world.op[u].as_ref().is_some_and(|op| {
                                self.ops[op.template as usize].profession == "SNIPER"
                            })
                            && self.multi_target_in_range(o, t)
                    }
                    Kind::MagicRings => t != o && self.multi_target_in_range(o, t),
                    Kind::CounterHeal => {
                        self.world.unit_meta[u].actual_character && self.multi_target_in_range(o, t)
                    }
                    _ => {
                        self.multi_target_in_range(o, t)
                            && self.world.abnormal[u] & buff::ABN_INVINCIBLE == 0
                    }
                }
            })
            .collect();
        // Assumption when prose has no tie breaker: stable unit registration order.
        ts.sort_by_key(|&t| t);
        match p.kind {
            Kind::MagicRings => ts.sort_by_key(|&t| (-self.world.hp[t as usize], t)),
            Kind::CounterHeal => ts.sort_by_key(|&t| (-self.world.stats[t as usize].max_hp, t)),
            Kind::RiskSupport => {
                let d = self.ability_group_facing(o);
                let origin = self.world.pos[o as usize];
                ts.retain(|&t| {
                    let v = self.world.pos[t as usize];
                    (v.0 - origin.0).mul(d.0) + (v.1 - origin.1).mul(d.1) > Fp::ZERO
                });
                ts.sort_by_key(|&t| {
                    let v = self.world.pos[t as usize];
                    let x = v.0 - origin.0;
                    let y = v.1 - origin.1;
                    (
                        (x.mul(d.1) - y.mul(d.0)).abs() > Fp::from_data(0.5),
                        crate::route::distance(origin, v),
                        t,
                    )
                });
            }
            Kind::EnemyMark => ts.sort_by_key(|&t| {
                let e = self.world.enemy[t as usize];
                let sarkaz = self.world.unit_meta[t as usize]
                    .filter_tags
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case("sarkaz"));
                (
                    !sarkaz,
                    -self.effective_enemy_mass(t),
                    t,
                )
            }),
            Kind::LockCost => ts.sort_by_key(|&t| {
                (
                    crate::route::distance(self.world.pos[o as usize], self.world.pos[t as usize]),
                    t,
                )
            }),
            _ => {}
        }
        let max = match p.kind {
            Kind::SleepRegen => usize::MAX,
            Kind::LockCost => p.v("max_target").floor_int() as usize,
            _ => 1,
        };
        ts.truncate(max);
        ts
    }
    fn ability_group_facing(&self, o: Uid) -> (Fp, Fp) {
        use crate::snapshot::Direction;
        match self.world.op[o as usize].as_ref().unwrap().range_dir {
            Direction::Right => (Fp::ONE, Fp::ZERO),
            Direction::Left => (-Fp::ONE, Fp::ZERO),
            Direction::Up => (Fp::ZERO, Fp::ONE),
            Direction::Down => (Fp::ZERO, -Fp::ONE),
        }
    }
    pub(crate) fn ability_group_ready(&self, o: Uid) -> bool {
        self.ability_group_plan(o)
            .is_none_or(|p| p.allow_no_target || !self.ability_group_targets(o, &p).is_empty())
    }
    fn ability_group_buff(
        &mut self,
        o: Uid,
        t: Uid,
        key: &str,
        mods: Vec<(Attr, FormulaItem, Fp)>,
        abn: u32,
        immune: u32,
    ) -> Option<u32> {
        let mut b = BuffSpec::simple(
            format!("ability_group:{key}:{o}"),
            SourceKind::Skill,
            None,
            mods,
        );
        b.abnormal = abn;
        b.abnormal_immune = immune;
        // [STUB AbilitySequenceGroup] Owner channel/rings stop attacks; LockCost reveals targets.
        b.native_abnormal_flags = match abn {
            0 => Ok(0), buff::ABN_FORCE_DISARMED => Ok(1i64 << 18),
            _ => Err(format!("ability group {key}: unauthored native abnormal input {abn:#x}")),
        };
        b.native_abnormal_immune = match immune {
            0 => Ok(0), buff::ABN_INVISIBLE => Ok(1i64 << 9),
            _ => Err(format!("ability group {key}: unauthored native immunity input {immune:#x}")),
        };
        let id = self.buffs.register(b);
        self.add_buff(id, t, Some(o))
    }
    pub(crate) fn cast_ability_group(&mut self, o: Uid, spec: u32) -> bool {
        let Some(p) = self.ability_group_plan(o) else {
            return false;
        };
        self.finish_ability_group(o, false);
        let targets = self.ability_group_targets(o, &p);
        let interval = if matches!(
            p.kind,
            Kind::LockCost | Kind::PhysicalRings | Kind::MagicRings
        ) {
            p.v("interval")
        } else {
            Fp::ONE
        };
        let dir = self.ability_group_facing(o);
        let mut s = State {
            plan: p.clone(),
            targets,
            held: Vec::new(),
            next: self.play_time + interval,
            end: self.play_time + p.duration,
            given: 0,
            wall: self.world.pos[o as usize],
            horizontal: dir.1 == Fp::ZERO,
            aura: BTreeMap::new(),
        };
        let active = self.add_buff(spec, o, Some(o));
        if let Some(mut state) = self.skill_state(o) {
            state.active = active;
            self.set_skill_state(o, state);
            self.skill_active_since.insert(o, self.frame);
        }
        // All immediate children execute in serialized order. Parallel children share
        // this spell time; sequence target setup precedes owner duration effects.
        for child in &p.children {
            let owner =
                *child == Child::Owner || (*child == Child::Aura && p.kind == Kind::Firewall);
            let recipients = if owner {
                vec![o]
            } else if *child == Child::Target {
                s.targets.clone()
            } else {
                vec![]
            };
            for t in recipients {
                let mut mods = Vec::new();
                let mut abn = 0;
                let mut immune = 0;
                match p.kind {
                    Kind::SleepRegen if owner => {
                        mods.push((Attr::Atk, FormulaItem::Multiplier, p.v("atk")));
                    }
                    Kind::SleepRegen => {
                        if let Some(id) = self.literal_cc_status(o, t, "sleep", p.duration) {
                            s.held.push(id);
                        }
                        continue;
                    }
                    Kind::LockCost if owner => {
                        abn = buff::ABN_FORCE_DISARMED;
                        mods.push((Attr::BlockCnt, FormulaItem::FinalScaler, Fp::ZERO));
                    }
                    Kind::LockCost => {
                        mods.push((Attr::Def, FormulaItem::FinalScaler, Fp::ONE + p.v("def")));
                        mods.push((
                            Attr::MoveSpeed,
                            FormulaItem::FinalScaler,
                            Fp::ONE + p.v("move_speed"),
                        ));
                        immune = buff::ABN_INVISIBLE;
                    }
                    Kind::PhysicalRings | Kind::MagicRings => {
                        if owner {
                            abn = buff::ABN_FORCE_DISARMED;
                        }
                    }
                    Kind::RiskSupport => {
                        mods.push((Attr::Atk, FormulaItem::Multiplier, p.v("atk")));
                        mods.push((
                            Attr::AttackSpeed,
                            FormulaItem::Addition,
                            p.v("attack_speed"),
                        ));
                    }
                    Kind::EnemyMark if owner => {}
                    Kind::EnemyMark => {
                        mods.push((Attr::Def, FormulaItem::FinalScaler, Fp::ONE + p.v("def")));
                        mods.push((Attr::TauntLevel, FormulaItem::Addition, p.v("taunt_level")));
                    }
                    Kind::CounterHeal if owner => {
                        mods.push((Attr::Atk, FormulaItem::Multiplier, p.v("atk")))
                    }
                    Kind::CounterHeal => {
                        mods.push((Attr::TauntLevel, FormulaItem::Addition, p.v("taunt_level")))
                    }
                    Kind::Firewall => {
                        for (a, k) in [
                            (Attr::Atk, "atk"),
                            (Attr::Def, "def"),
                            (Attr::MaxHp, "max_hp"),
                        ] {
                            mods.push((a, FormulaItem::Multiplier, p.v(k)));
                        }
                    }
                }
                if let Some(id) = self.ability_group_buff(
                    o,
                    t,
                    if owner { "owner" } else { "target" },
                    mods,
                    abn,
                    immune,
                ) {
                    s.held.push(id);
                }
            }
        }
        self.ability_group_refresh_aura(o, &mut s);
        self.ability_group_runtime.states.insert(o, s);
        true
    }
    pub(crate) fn finish_ability_group(&mut self, o: Uid, settle_end: bool) {
        // [STUB ProjectileAuraAbility] The granted wall effect belongs to
        // the skill lifetime, including carriers already in flight.
        for tags in self.ability_group_runtime.crossed.values_mut() {
            tags.retain(|(owner, _)| *owner != o);
        }
        self.ability_group_runtime
            .crossed
            .retain(|_, tags| !tags.is_empty());
        if let Some(mut s) = self.ability_group_runtime.states.remove(&o) {
            if settle_end && self.world.alive[o as usize] {
                let end = s.end;
                self.ability_group_due(o, &mut s, end);
            }
            for id in s.held.into_iter().chain(s.aura.into_values()) {
                if !self.buffs.insts[id as usize].finished {
                    self.remove_buff(id, "ability_group_end");
                }
            }
        }
    }
    fn ability_group_ring_contains(&self, p: &Plan, centre: Uid, t: Uid) -> bool {
        let a = World::cell_of(self.world.pos[centre as usize]);
        let b = World::cell_of(self.world.pos[t as usize]);
        p.ring_grid
            .iter()
            .any(|&(r, c)| b.row == a.row + r && b.col == a.col + c)
    }
    pub(crate) fn tick_ability_groups(&mut self) {
        let owners: Vec<_> = self.ability_group_runtime.states.keys().copied().collect();
        for o in owners {
            if !self.world.alive[o as usize]
                || !self.skill_state(o).is_some_and(|s| s.active.is_some())
            {
                self.finish_ability_group(o, false);
                continue;
            }
            let mut s = self.ability_group_runtime.states.remove(&o).unwrap();
            self.ability_group_refresh_aura(o, &mut s);
            self.ability_group_due(o, &mut s, self.play_time);
            self.ability_group_runtime.states.insert(o, s);
        }
    }
    fn ability_group_refresh_aura(&mut self, o: Uid, s: &mut State) {
        if s.plan.kind != Kind::LockCost {
            return;
        }
        let Some(&speed) = s.plan.talent.get("attack_speed") else {
            return;
        };
        let targets: Vec<_> = self
            .live_ops
            .iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.world.op[t as usize]
                        .as_ref()
                        .is_some_and(|op| self.ops[op.template as usize].profession == "SNIPER")
            })
            .collect();
        for t in s
            .aura
            .keys()
            .copied()
            .filter(|t| !targets.contains(t))
            .collect::<Vec<_>>()
        {
            let id = s.aura.remove(&t).unwrap();
            if !self.buffs.insts[id as usize].finished {
                self.remove_buff(id, "group_aura_exit");
            }
        }
        for t in targets {
            if !s.aura.contains_key(&t) {
                if let Some(id) = self.ability_group_buff(
                    o,
                    t,
                    "sniper_speed",
                    vec![(Attr::AttackSpeed, FormulaItem::Addition, speed)],
                    0,
                    0,
                ) {
                    s.aura.insert(t, id);
                }
            }
        }
    }
    fn ability_group_due(&mut self, o: Uid, s: &mut State, through: Fp) {
        let p = s.plan.clone();
        while through >= s.next && s.next <= s.end {
            match p.kind {
                Kind::LockCost => {
                    let max = p.v("value").floor_int();
                    let n = p.v("cost").floor_int().min(max - s.given);
                    if n > 0 {
                        self.duration_gain(o, n);
                        s.given += n;
                    }
                }
                Kind::SleepRegen if !self.support_kind(o,crate::trait_support::Kind::Bard) => {
                    for t in self.live_ops.clone() {
                        if self.world.alive[t as usize]
                            && self.ability_group_ring_contains(&p, o, t)
                        {
                            // [STUB AuraAbility] Regeneration restores even
                            // allies that cannot be targets of healing skills.
                            self.heal_from(
                                Some(o),
                                t,
                                self.world.stats[o as usize]
                                    .atk
                                    .mul(p.v("attack@atk_to_hp_recovery_ratio")),
                            );
                        }
                    }
                }
                Kind::PhysicalRings | Kind::MagicRings => {
                    for centre in std::iter::once(o).chain(s.targets.iter().copied()) {
                        if !self.world.alive[centre as usize] {
                            continue;
                        }
                        for t in self.live_hostiles() {
                            if self.world.alive[t as usize]
                                && self.ability_group_ring_contains(&p, centre, t)
                            {
                                self.deal_damage(
                                    o,
                                    t,
                                    self.world.stats[o as usize].atk.mul(p.v("atk_scale")),
                                    if p.kind == Kind::MagicRings {
                                        DamageType::Magical
                                    } else {
                                        DamageType::Physical
                                    },
                                    Fp::ZERO,
                                    Fp::ZERO,
                                );
                            }
                        }
                    }
                }
                Kind::Firewall => {
                    let count = self
                        .live_ops
                        .iter()
                        .filter(|&&t| {
                            self.world.alive[t as usize]
                                && self.world.unit_meta[t as usize].actual_character
                        })
                        .count();
                    if let (Some(&cnt), Some(&hp), Some(&ep)) = (
                        p.talent.get("cnt"),
                        p.talent.get("hp_recovery_per_sec_by_max_hp_ratio"),
                        p.talent.get("ep_heal_ratio"),
                    ) {
                        if count >= cnt.floor_int() as usize {
                            for t in self.live_ops.clone() {
                                if self.world.alive[t as usize]
                                    && self.world.unit_meta[t as usize].actual_character
                                {
                                    self.heal_from(
                                        Some(o),
                                        t,
                                        self.world.stats[t as usize].max_hp.mul(hp),
                                    );
                                    self.healing_element(
                                        o,
                                        t,
                                        self.world.stats[t as usize].max_hp.mul(ep),
                                    );
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
            s.next += if matches!(
                p.kind,
                Kind::LockCost | Kind::PhysicalRings | Kind::MagicRings
            ) {
                p.v("interval")
            } else {
                Fp::ONE
            };
        }
    }
    pub(crate) fn ability_group_attack_started(&mut self, t: Uid) {
        let risks: Vec<_> = self
            .ability_group_runtime
            .states
            .iter()
            .filter(|(&o, s)| {
                s.plan.kind == Kind::RiskSupport && (o == t || s.targets.contains(&t))
            })
            .map(|(&o, s)| (o, s.plan.clone()))
            .collect();
        for (o, p) in risks {
            self.rng_rolls += 1;
            if self.rng.next_f64() < p.v("prob").to_f64() {
                self.literal_cc_status(o, t, "stun", p.v("stun_time"));
            }
        }
    }
    pub(crate) fn ability_group_can_hit_sleep(&self, source: Option<Uid>, target: Uid) -> bool {
        self.world.abnormal[target as usize] & buff::ABN_SLEEP != 0
            && source.is_some_and(|o| {
                self.ability_group_runtime.states.get(&o).is_some_and(|s| {
                    s.plan.kind == Kind::SleepRegen && s.plan.talent.contains_key("atk_scale")
                })
            })
    }
    pub(crate) fn ability_group_sleep_targets(&self, o: Uid) -> Vec<Uid> {
        if !self.ability_group_runtime.states.get(&o).is_some_and(|s| {
            s.plan.kind == Kind::SleepRegen && s.plan.talent.contains_key("atk_scale")
        }) {
            return Vec::new();
        }
        let mut ts: Vec<_> = self.live_hostiles().iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.ability_group_can_hit_sleep(Some(o), t)
                    && {
                        let op = self.world.op[o as usize].as_ref().unwrap();
                        let c = World::cell_of(self.world.pos[t as usize]);
                        c.row >= 0
                            && c.col >= 0
                            && c.row < self.level.height
                            && c.col < self.level.width
                            && op
                                .range_bits
                                .get(((c.row * self.level.width + c.col) as usize) / 64)
                                .is_some_and(|v| {
                                    v & (1u64 << ((c.row * self.level.width + c.col) as usize % 64))
                                        != 0
                                })
                    }
                    && !self.world.enemy[t as usize].is_some_and(|e| e.flying)
            })
            .collect();
        ts.sort_by_key(|&t| {
            (
                self.world.blocked_by[t as usize] != Some(o),
                -self.world.attrs[t as usize].get(Attr::TauntLevel),
                t,
            )
        });
        ts
    }
    pub(crate) fn ability_group_sleep_scale(&self, o: Uid, t: Uid) -> Fp {
        if self.ability_group_can_hit_sleep(Some(o), t) {
            self.ability_group_runtime.states[&o].plan.talent["atk_scale"]
        } else {
            Fp::ONE
        }
    }
    pub(crate) fn ability_group_attack_scale(&self, o: Uid) -> Fp {
        self.ability_group_runtime
            .states
            .get(&o)
            .filter(|s| s.plan.kind == Kind::EnemyMark)
            .map_or(Fp::ONE, |s| s.plan.v("attack@atk_scale"))
    }
    pub(crate) fn ability_group_after_damage(
        &mut self,
        src: Option<Uid>,
        target: Uid,
        d: DamageType,
        amount: Fp,
        attack: bool,
    ) {
        if amount <= Fp::ZERO {
            return;
        }
        if attack {
            self.ability_group_normal_hit(src, target, amount);
        }
        if d == DamageType::Magical
            && self
                .ability_group_runtime
                .projectile_context
                .last()
                .copied()
                != Some((src, target))
        {
            if let Some(src) = src {
                let walls: Vec<_> = self
                    .ability_group_runtime
                    .states
                    .iter()
                    .filter(|(&o, s)| {
                        o != src
                            && s.plan.kind == Kind::Firewall
                            && self.world.side[src as usize] == self.world.side[o as usize]
                            && crosses(
                                s.wall,
                                s.horizontal,
                                self.world.pos[src as usize],
                                self.world.pos[target as usize],
                            )
                    })
                    .map(|(&o, s)| (o, s.plan.v("ep_damage_ratio")))
                    .collect();
                for (o, ratio) in walls {
                    self.element_damage(o, target, 3, ratio);
                }
            }
        }
    }
    pub(crate) fn ability_group_normal_hit(&mut self, src: Option<Uid>, target: Uid, amount: Fp) {
        if amount <= Fp::ZERO {
            return;
        }
        let Some(src) = src else { return };
        if let Some(s) = self
            .ability_group_runtime
            .states
            .get(&src)
            .filter(|s| s.plan.kind == Kind::CounterHeal && !self.support_kind(src,crate::trait_support::Kind::Incantation))
        {
            let recipients = s.targets.clone();
            let ratio = *s
                .plan
                .talent
                .get("trait_scale")
                .expect("bound incantation trait scale");
            for t in recipients {
                if self.world.alive[t as usize] {
                    self.heal(src, t, amount.mul(ratio));
                }
            }
        }
        let counters: Vec<_> = self
            .ability_group_runtime
            .states
            .iter()
            .filter(|(_, s)| s.plan.kind == Kind::CounterHeal && s.targets.contains(&target))
            .map(|(&o, s)| (o, s.plan.clone()))
            .collect();
        for (o, p) in counters {
            if !self.world.alive[o as usize]
                || self.world.side[src as usize] == self.world.side[o as usize]
            {
                continue;
            }
            let before = self.world.hp[src as usize];
            self.deal_damage(
                o,
                src,
                self.world.stats[o as usize].atk.mul(p.v("atk_scale")),
                DamageType::Magical,
                Fp::ZERO,
                Fp::ZERO,
            );
            let dealt = (before - self.world.hp[src as usize]).max(Fp::ZERO);
            self.heal(
                o,
                target,
                dealt.mul(
                    *p.talent
                        .get("trait_scale")
                        .expect("bound incantation trait scale"),
                ),
            );
        }
    }
    pub(crate) fn ability_group_projectile_crossing(
        &mut self,
        id: u32,
        source: Option<Uid>,
        a: (Fp, Fp),
        b: (Fp, Fp),
    ) -> bool {
        let Some(source) = source else { return false };
        let walls: Vec<_> = self
            .ability_group_runtime
            .states
            .iter()
            .filter(|(_, s)| s.plan.kind == Kind::Firewall && crosses(s.wall, s.horizontal, a, b))
            .map(|(&o, s)| (o, s.plan.v("prob"), s.plan.v("ep_damage_ratio")))
            .collect();
        for (o, prob, ratio) in walls {
            if self.world.side[source as usize] == self.world.side[o as usize] {
                if o != source {
                    let tags = self.ability_group_runtime.crossed.entry(id).or_default();
                    if !tags.iter().any(|(owner, _)| *owner == o) {
                        tags.push((o, ratio));
                    }
                }
            } else {
                self.rng_rolls += 1;
                if self.rng.next_f64() < prob.to_f64() {
                    self.ability_group_runtime.crossed.remove(&id);
                    return true;
                }
            }
        }
        false
    }
    pub(crate) fn ability_group_projectile_begin_hit(&mut self, source: Option<Uid>, target: Uid) {
        self.ability_group_runtime
            .projectile_context
            .push((source, target));
    }
    pub(crate) fn ability_group_projectile_end_hit(
        &mut self,
        id: u32,
        target: Uid,
        d: DamageType,
        damage: Fp,
    ) {
        self.ability_group_runtime.projectile_context.pop();
        if d == DamageType::Magical && damage > Fp::ZERO {
            for (o, ratio) in self
                .ability_group_runtime
                .crossed
                .get(&id)
                .cloned()
                .unwrap_or_default()
            {
                self.element_damage(o, target, 3, ratio);
            }
        }
    }
    pub(crate) fn ability_group_projectile_finished(&mut self, id: u32) {
        self.ability_group_runtime.crossed.remove(&id);
    }
}
// [STUB ProjectileAuraAbility] Assumption for unspecified wall placement: a
// full-map line through the caster, parallel to its facing (native tile range).
// Half-open crossing prevents drawing again on the next segment at the wall.
fn crosses(origin: (Fp, Fp), horizontal: bool, a: (Fp, Fp), b: (Fp, Fp)) -> bool {
    let (a, b, c) = if horizontal {
        (a.1, b.1, origin.1)
    } else {
        (a.0, b.0, origin.0)
    };
    (a < c && b >= c) || (a > c && b <= c)
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn firewall_segment_crosses_once() {
        let p = |x| (Fp::ZERO, Fp::from_int(x));
        assert!(crosses(p(0), true, p(-1), p(0)));
        assert!(!crosses(p(0), true, p(0), p(1)));
        assert!(!crosses(p(0), true, p(1), p(2)));
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod native_input_tests {
    #[test]
    fn authored_flags_and_unknown_input_follow_ordinary_buff_queries() {
        let (mut b, o) = crate::c21_tests::battle_with_enemy().unwrap();
        for (flags, mask) in [(0, 0),
            (crate::buff::ABN_FORCE_DISARMED, 1i64<<18)] {
            let id = b.ability_group_buff(o, o, "native_input", vec![], flags, 0).unwrap();
            assert_eq!(b.buffs.spec_of(id).native_abnormal_flags, Ok(mask));
            for bit in 0..46 {
                if mask & (1i64 << bit) != 0 {
                    assert!(b.native_buff_any_flag(o, &[bit]).unwrap());
                }
            }
            b.remove_buff(id, "native_input_end");
        }
        let id = b.ability_group_buff(o, o, "native_reveal", vec![], 0, crate::buff::ABN_INVISIBLE).unwrap();
        assert_eq!(b.buffs.spec_of(id).native_abnormal_immune, Ok(1i64 << 9));
        assert!(b.native_buff_immune(o, 9).unwrap());
        b.remove_buff(id, "native_input_end");
        assert!(!b.native_buff_immune(o, 9).unwrap());
        let id = b.ability_group_buff(o, o, "unknown_reveal", vec![], 0, u32::MAX).unwrap();
        assert!(b.native_buff_immune(o, 9).unwrap_err().contains("unauthored native immunity input"));
        b.remove_buff(id, "native_input_end");
        let flags = u32::MAX;
        let id = b.ability_group_buff(o, o, "native_input", vec![], flags, 0).unwrap();
        assert!(b.buffs.spec_of(id).native_abnormal_flags.is_err());
        assert!(b.native_buff_any_flag(o, &[0]).unwrap_err().contains("unauthored native abnormal input"));
    }
}
