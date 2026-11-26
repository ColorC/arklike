//! [STUB AuraAbility/Halo2DamageSharing/Cetsyr/Haruka] Ally and enemy
//! relationships retain ordinary Buff, damage, elemental and skill lifetimes.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{self, BuffSpec, SourceKind},
    data::DamageType,
    event::{Kind as Event, Payload, Sink},
    fp::Fp,
    prefab_other_ak_social::{Kind, Plan},
    world::{Uid, World},
};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Default)]
pub(crate) struct Runtime {
    active: BTreeMap<Uid, Active>,
    passive: BTreeMap<Uid, Passive>,
    bubbles: BTreeMap<Uid, Bubble>,
    dots: BTreeMap<(Uid, Uid), Dot>,
    sharing: bool,
}
struct Active {
    plan: Arc<Plan>,
    held: Vec<u32>,
    partner: Option<Uid>,
    locked: Vec<Uid>,
    next_shot: Fp,
    shots: u32,
    next_pulse: Fp,
    next_share: Fp,
    inspiration: BTreeMap<Uid, u32>,
}
struct Passive {
    plan: Arc<Plan>,
    next: Fp,
    next_bubble: Fp,
    last: Fp,
    orbs: Vec<Orb>,
    boost: BTreeMap<Uid, Fp>,
}
struct Orb {
    angle: f64,
    available: Fp,
    contacts: BTreeMap<Uid, Fp>,
}
struct Bubble {
    owner: Uid,
    break_at: Option<Fp>,
}
struct Dot {
    buff: u32,
    next: Fp,
    end: Fp,
    scale: Fp,
}

fn orb_position(origin: (Fp, Fp), radius: Fp, angle: f64) -> (Fp, Fp) {
    let angle = angle.to_radians();
    (
        origin.0 + radius.mul(Fp::from_data(angle.cos())),
        origin.1 + radius.mul(Fp::from_data(angle.sin())),
    )
}

impl<S: Sink> Battle<S> {
    /// Positions of the visible, ordinarily simulated microdust projectiles.
    /// No phase reset is performed when a skill or a viewer observes them.
    pub fn social_orb_positions(&self, o: Uid) -> Option<Vec<(Fp, Fp)>> {
        let state = self.other_ak_social_runtime.passive.get(&o)?;
        if !matches!(state.plan.kind,Kind::BardShare|Kind::BardDust) || !self.world.alive[o as usize] {
            return None;
        }
        let active = self.social_running(o);
        Some(
            state
                .orbs
                .iter()
                .filter(|orb| active && state.plan.kind==Kind::BardShare || orb.available <= self.play_time)
                .map(|orb| {
                    orb_position(
                        self.world.pos[o as usize],
                        state.plan.t(0, "range_radius"),
                        orb.angle,
                    )
                })
                .collect(),
        )
    }
    fn social_plan(&self, o: Uid) -> Option<Arc<Plan>> {
        let op = self.world.op.get(o as usize)?.as_ref()?;
        self.ops[op.template as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .other_ak
            .as_ref()?
            .social
            .clone()
    }
    fn social_running(&self, o: Uid) -> bool {
        self.world.alive[o as usize]
            && self.other_ak_social_runtime.active.contains_key(&o)
            && self
                .skill_state(o)
                .and_then(|s| s.active)
                .is_some_and(|b| !self.buffs.insts[b as usize].finished)
    }
    fn social_friends(&self, o: Uid, characters: bool) -> Vec<Uid> {
        self.live_ops
            .iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.target_side_matches(o, t, 1)
                    && self.world.abnormal[t as usize] & buff::ABN_ALLY_TARGET_FREE == 0
                    && (!characters
                        || self.world.unit_meta[t as usize].actual_character
                            && self.world.unit_meta[t as usize].token_host.is_none())
                    && self.multi_target_in_range(o, t)
            })
            .collect()
    }
    fn social_enemies(&self, o: Uid, ground: bool) -> Vec<Uid> {
        self.literal_cc_enemies(o, false)
            .into_iter()
            .filter(|&t| {
                self.target_side_matches(o, t, 2)
                    && (!ground || self.changeable_motion_mode(t) == 0)
            })
            .collect()
    }
    fn social_ally_target(&self, o: Uid) -> Option<Uid> {
        let op = self.world.op[o as usize].as_ref()?;
        let (dr, dc) = crate::systems::deploy::rotate(0, 1, op.range_dir);
        let a = self.world.pos[o as usize];
        let mut ts: Vec<_> = self
            .social_friends(o, false)
            .into_iter()
            .filter(|&t| {
                t != o && {
                    let p = self.world.pos[t as usize];
                    (p.0 - a.0).mul(Fp::from_int(dc as i64))
                        + (p.1 - a.1).mul(Fp::from_int(dr as i64))
                        > Fp::ZERO
                }
            })
            .collect();
        ts.sort_by_key(|&t| {
            let p = self.world.pos[t as usize];
            let side =
                (p.0 - a.0).mul(Fp::from_int(dr as i64)) - (p.1 - a.1).mul(Fp::from_int(dc as i64));
            (
                side.abs() > Fp::from_data(0.01),
                crate::route::distance(a, p),
                t,
            )
        });
        ts.first().copied()
    }
    pub(crate) fn social_ready(&self, o: Uid) -> bool {
        self.social_plan(o).is_none_or(|p| {
            !matches!(p.kind, Kind::AllyDefense | Kind::AllyAttack)
                || self.social_ally_target(o).is_some()
        })
    }
    fn social_buff(
        &mut self,
        o: Uid,
        t: Uid,
        key: &str,
        mods: Vec<(Attr, FormulaItem, Fp)>,
    ) -> Option<u32> {
        self.literal_cc_modifier(o, t, key, None, mods)
    }
    fn social_pair_buffs(&mut self, o: Uid, p: &Plan, t: Option<Uid>) {
        let mods = match p.kind {
            Kind::AllyDefense => vec![
                (Attr::Def, FormulaItem::Multiplier, p.v("def")),
                (Attr::MaxHp, FormulaItem::Multiplier, p.v("max_hp")),
            ],
            Kind::AllyAttack => vec![
                (Attr::Atk, FormulaItem::Multiplier, p.v("atk")),
                (
                    Attr::AttackSpeed,
                    FormulaItem::Addition,
                    p.v("attack_speed"),
                ),
            ],
            _ => vec![],
        };
        for target in std::iter::once(o).chain(t.filter(|&t| self.world.alive[t as usize])) {
            let key = if p.kind == Kind::AllyDefense {
                "literal_social_pair_defense"
            } else {
                "literal_social_pair_attack"
            };
            if let Some(b) = self.social_buff(o, target, key, mods.clone()) {
                self.other_ak_social_runtime
                    .active
                    .get_mut(&o)
                    .unwrap()
                    .held
                    .push(b);
            }
        }
    }
    fn social_initialize(&mut self, o: Uid, p: Arc<Plan>) {
        if self.other_ak_social_runtime.passive.contains_key(&o) {
            return;
        }
        let orbs = if matches!(p.kind,Kind::BardShare|Kind::BardDust) {
            let count = p.t(0, "cnt").floor_int() as usize;
            (0..count)
                .map(|n| Orb {
                    angle: n as f64 * 360. / count as f64,
                    available: self.play_time,
                    contacts: BTreeMap::new(),
                })
                .collect()
        } else {
            vec![]
        };
        let period = self.world.attack[o as usize]
            .map(|a| a.timer.period)
            .unwrap_or(Fp::ONE);
        self.other_ak_social_runtime.passive.insert(
            o,
            Passive {
                plan: p.clone(),
                next: self.play_time + Fp::ONE,
                next_bubble: self.play_time + period,
                last: self.play_time,
                orbs,
                boost: BTreeMap::new(),
            },
        );
        if p.kind == Kind::Judge {
            let hp = self.world.stats[o as usize].max_hp;
            self.grant_healing_shield(
                o,
                o,
                hp.mul(p.t(0, "born_hp_ratio")),
                hp.mul(p.t(0, "max_hp_ratio")),
                Fp::from_raw(i64::MAX) - self.play_time,
                None,
            );
        }
    }
    pub(crate) fn social_cast(&mut self, o: Uid, p: &Plan) {
        self.social_initialize(o, Arc::new(p.clone()));
        let partner = if matches!(p.kind, Kind::AllyDefense | Kind::AllyAttack) {
            self.social_ally_target(o)
        } else if p.kind == Kind::ElementShare {
            self.social_friends(o, true)
                .into_iter()
                .filter(|&t| t != o)
                .max_by_key(|&t| (self.world.stats[t as usize].atk, std::cmp::Reverse(t)))
        } else {
            None
        };
        let mut held = vec![];
        if !p.mods.is_empty() {
            if let Some(b) = self.social_buff(o, o, "literal_social_self", p.mods.clone()) {
                held.push(b);
            }
        }
        let interval = if p.kind == Kind::BardShare {
            p.v("attack@cetsyr_s_3[cal_hp_ratio].interval")
        } else {
            Fp::ONE
        };
        self.other_ak_social_runtime.active.insert(
            o,
            Active {
                plan: Arc::new(p.clone()),
                held,
                partner,
                locked: vec![],
                next_shot: self.play_time,
                shots: p.shots,
                next_pulse: self.play_time + Fp::ONE,
                next_share: self.play_time + interval,
                inspiration: BTreeMap::new(),
            },
        );
        self.rebuild_range(o);
        if matches!(p.kind, Kind::AllyDefense | Kind::AllyAttack) {
            // MultiRangedAttack's 0.03s separation precedes the timed Buff phase.
            if let Some(b) = self.skill_state(o).and_then(|s| s.active) {
                self.buffs.insts[b as usize].remaining =
                    Some(p.duration + p.shot_interval.mul(Fp::from_int((p.shots - 1) as i64)));
            }
        }
        if p.kind == Kind::Highest {
            let candidates = self.social_friends(o, true);
            let mut chosen = vec![];
            for (a, key) in [
                (Attr::MaxHp, "cello_s_3[max_hp].max_hp"),
                (Attr::Atk, "cello_s_3[atk].atk"),
                (Attr::Def, "cello_s_3[def].def"),
            ] {
                if let Some(t) = candidates
                    .iter()
                    .copied()
                    .filter(|&t| t != o)
                    .max_by_key(|&t| (self.world.attrs[t as usize].get(a), std::cmp::Reverse(t)))
                {
                    chosen.push((t, a, p.v(key)));
                }
            }
            // EmptyAbility's three selectors choose from unmodified stats once;
            // their own bonuses must not feed back into subsequent selection.
            for (t, a, v) in chosen {
                if let Some(b) = self.social_buff(
                    o,
                    t,
                    &format!("literal_social_highest_{}", a.idx()),
                    vec![(a, FormulaItem::Multiplier, v)],
                ) {
                    self.other_ak_social_runtime
                        .active
                        .get_mut(&o)
                        .unwrap()
                        .held
                        .push(b);
                }
            }
        }
        if p.kind == Kind::Bubbles {
            let period = self.world.attack[o as usize].unwrap().timer.period;
            self.other_ak_social_runtime
                .passive
                .get_mut(&o)
                .unwrap()
                .next_bubble = self.play_time + period;
        }
        self.social_update_links(o, p);
        self.social_inspiration(o, p);
    }
    fn social_update_links(&mut self, o: Uid, p: &Plan) {
        if p.kind != Kind::Link {
            return;
        }
        let available = self.social_enemies(o, false);
        let cap = p.v("attack@max_target").floor_int() as usize;
        let a = self.other_ak_social_runtime.active.get_mut(&o).unwrap();
        a.locked.retain(|t| available.contains(t));
        for t in available {
            if a.locked.len() >= cap {
                break;
            }
            if !a.locked.contains(&t) {
                a.locked.push(t);
            }
        }
    }
    fn social_inspiration(&mut self, o: Uid, p: &Plan) {
        if p.kind != Kind::BardShare {
            return;
        }
        let ts: Vec<_> = self
            .social_friends(o, false)
            .into_iter()
            .filter(|&t| {
                t != o
                    && self.world.op[t as usize]
                        .as_ref()
                        .is_none_or(|a| self.ops[a.template as usize].sub_profession != "bard")
            })
            .collect();
        let old: Vec<_> = self.other_ak_social_runtime.active[&o]
            .inspiration
            .keys()
            .copied()
            .filter(|t| !ts.contains(t))
            .collect();
        for t in old {
            let b = self
                .other_ak_social_runtime
                .active
                .get_mut(&o)
                .unwrap()
                .inspiration
                .remove(&t)
                .unwrap();
            self.remove_buff(b, "literal_social_inspire_leave");
        }
        let amount = self.world.stats[o as usize].max_hp.mul(p.v("max_hp"));
        for t in ts {
            let prior = self.other_ak_social_runtime.active[&o]
                .inspiration
                .get(&t)
                .copied();
            if prior.is_some_and(|b| {
                !self.buffs.insts[b as usize].finished
                    && self.buffs.spec_of(b).mods
                        == vec![(Attr::MaxHp, FormulaItem::FinalAddition, amount)]
            }) {
                continue;
            }
            if let Some(b) = prior {
                self.remove_buff(b, "literal_social_inspire_refresh");
            }
            let mut spec = BuffSpec::simple(
                "inspire_hp",
                SourceKind::Skill,
                None,
                vec![(Attr::MaxHp, FormulaItem::FinalAddition, amount)],
            );
            spec.priority = amount.mul(Fp::from_int(1000)).floor_int();
            let spec = self.buffs.register(spec);
            if let Some(b) = self.add_buff(spec, t, Some(o)) {
                self.other_ak_social_runtime
                    .active
                    .get_mut(&o)
                    .unwrap()
                    .inspiration
                    .insert(t, b);
            }
        }
    }
    fn social_redistribute(&mut self, o: Uid) {
        let ts = self.social_friends(o, false);
        let total = ts
            .iter()
            .fold(Fp::ZERO, |v, &t| v + self.world.hp[t as usize]);
        let max = ts
            .iter()
            .fold(Fp::ZERO, |v, &t| v + self.world.stats[t as usize].max_hp);
        if max <= Fp::ZERO {
            return;
        }
        let ratio = total.div(max).clamp(Fp::ZERO, Fp::ONE);
        let mut assigned = Fp::ZERO;
        for (i, &t) in ts.iter().enumerate() {
            let u = t as usize;
            let hp = if i + 1 == ts.len() {
                total - assigned
            } else {
                self.world.stats[u].max_hp.mul(ratio)
            }
            .clamp(Fp::ZERO, self.world.stats[u].max_hp);
            let before = self.world.hp[u];
            self.world.hp[u] = hp;
            assigned += hp;
            let (src, dst) = (self.world.uref(o), self.world.uref(t));
            self.emit(Event::Heal,Some(src),Some(dst),||Payload::Raw{logic:serde_json::json!({"reason":"literal_hp_redistribution","amount":(hp-before).to_f64()}).as_object().unwrap().clone(),pre:serde_json::json!({"hp":before.to_f64()}).as_object().unwrap().clone(),post:serde_json::json!({"hp":hp.to_f64()}).as_object().unwrap().clone()});
        }
    }
    pub(crate) fn tick_other_social(&mut self) {
        for o in self.live_ops.clone() {
            if self.world.alive[o as usize] {
                if let Some(p) = self.social_plan(o) {
                    self.social_initialize(o, p);
                }
            }
        }
        let owners: Vec<_> = self
            .other_ak_social_runtime
            .passive
            .keys()
            .copied()
            .collect();
        for o in owners {
            if !self.world.alive[o as usize] {
                self.social_finish(o);
                self.other_ak_social_runtime.passive.remove(&o);
                self.other_ak_social_runtime
                    .bubbles
                    .retain(|_, b| b.owner != o);
                continue;
            }
            let p = self.other_ak_social_runtime.passive[&o].plan.clone();
            let active = self.social_running(o);
            if active {
                self.social_update_links(o, &p);
                self.social_inspiration(o, &p);
                if matches!(p.kind, Kind::AllyDefense | Kind::AllyAttack) {
                    loop {
                        let a = &self.other_ak_social_runtime.active[&o];
                        if a.shots == 0 || a.next_shot > self.play_time {
                            break;
                        }
                        let target = a.partner;
                        {
                            let a = self.other_ak_social_runtime.active.get_mut(&o).unwrap();
                            a.shots -= 1;
                            a.next_shot += p.shot_interval;
                        }
                        if let Some(t) = target.filter(|&t| self.world.alive[t as usize]) {
                            self.deal_normal_damage_ex(
                                o,
                                t,
                                p.v("damage"),
                                DamageType::Physical,
                                Fp::ZERO,
                                Fp::ZERO,
                                false,
                            );
                        }
                        if self.other_ak_social_runtime.active[&o].shots == 0 {
                            self.social_pair_buffs(o, &p, target);
                        }
                    }
                }
                if p.kind == Kind::Judge
                    && self.play_time >= self.other_ak_social_runtime.active[&o].next_pulse
                {
                    self.other_ak_social_runtime
                        .active
                        .get_mut(&o)
                        .unwrap()
                        .next_pulse += Fp::ONE;
                    for t in self.social_enemies(o, true) {
                        self.deal_damage(
                            o,
                            t,
                            self.world.stats[o as usize].atk.mul(p.v("atk_scale")),
                            DamageType::Magical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                    }
                }
                if p.kind == Kind::BardShare
                    && self.play_time >= self.other_ak_social_runtime.active[&o].next_share
                {
                    self.other_ak_social_runtime
                        .active
                        .get_mut(&o)
                        .unwrap()
                        .next_share += p.v("attack@cetsyr_s_3[cal_hp_ratio].interval");
                    self.social_redistribute(o);
                }
            }
            if matches!(p.kind, Kind::ElementShare | Kind::Highest)
                && self.play_time >= self.other_ak_social_runtime.passive[&o].next
            {
                self.other_ak_social_runtime
                    .passive
                    .get_mut(&o)
                    .unwrap()
                    .next += Fp::ONE;
                for t in self.social_enemies(o, false) {
                    self.element_add(
                        o,
                        t,
                        4,
                        self.world.stats[o as usize]
                            .atk
                            .mul(p.t(0, "ep_damage_ratio")),
                        p.t(0, "ep_damage_ratio"),
                    );
                    self.literal_cc_status(o, t, "sluggish", p.t(0, "sluggish"));
                }
            }
            if matches!(p.kind,Kind::BardShare|Kind::BardDust) {
                self.social_orbs_and_healing(o, &p, active);
            }
            if p.kind == Kind::Bubbles
                && self.play_time >= self.other_ak_social_runtime.passive[&o].next_bubble
            {
                let interval = self.world.attack[o as usize].unwrap().timer.period;
                self.other_ak_social_runtime
                    .passive
                    .get_mut(&o)
                    .unwrap()
                    .next_bubble += interval;
                let mut ts = self.social_friends(o, false);
                ts.sort_by_key(|&t| {
                    (
                        self.other_ak_social_runtime.bubbles.contains_key(&t),
                        self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),
                        t,
                    )
                });
                ts.truncate(p.t(0, "max_target_shield").floor_int() as usize);
                for t in ts {
                    self.other_ak_social_runtime
                        .bubbles
                        .entry(t)
                        .or_insert(Bubble {
                            owner: o,
                            break_at: None,
                        });
                }
            }
        }
        let broken: Vec<_> = self
            .other_ak_social_runtime
            .bubbles
            .iter()
            .filter(|(t, b)| {
                !self.world.alive[**t as usize] || b.break_at.is_some_and(|x| x <= self.play_time)
            })
            .map(|(&t, _)| t)
            .collect();
        for t in broken {
            let b = self.other_ak_social_runtime.bubbles.remove(&t).unwrap();
            if self.world.alive[t as usize] {
                if let Some(p) = self.social_plan(b.owner) {
                    if let Some(talent) = p.talents.get(1).and_then(Option::as_ref) {
                        self.heal(
                            b.owner,
                            t,
                            self.world.stats[b.owner as usize]
                                .atk
                                .mul(talent["heal_scale"]),
                        );
                        self.equipment_wave48_b_bubble_break(b.owner,t);
                    }
                }
            }
        }
        let dots = std::mem::take(&mut self.other_ak_social_runtime.dots);
        for ((o, t), mut d) in dots {
            if !self.world.alive[t as usize]
                || self.play_time >= d.end
                || self.buffs.insts[d.buff as usize].finished
                || self.world.abnormal[t as usize] & buff::ABN_LEVITATE == 0
            {
                continue;
            }
            if self.play_time >= d.next {
                d.next += Fp::ONE;
                self.deal_damage(
                    o,
                    t,
                    self.world.stats[o as usize].atk.mul(d.scale),
                    DamageType::Magical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
            self.other_ak_social_runtime.dots.insert((o, t), d);
        }
    }
    fn social_orbs_and_healing(&mut self, o: Uid, p: &Plan, active: bool) {
        let friends = self.social_friends(o, true);
        let now = self.play_time;
        let mut passive = self.other_ak_social_runtime.passive.remove(&o).unwrap();
        let elapsed = (now - passive.last).to_f64();
        passive.last = now;
        passive
            .boost
            .retain(|t, end| self.world.alive[*t as usize] && *end > now);
        for orb in &mut passive.orbs {
            orb.angle = (orb.angle + p.t(0, "dynamic_spd").to_f64() * elapsed) % 360.;
            if orb.available > now && !(active && p.kind==Kind::BardShare) {
                continue;
            }
            let pos = orb_position(
                self.world.pos[o as usize],
                p.t(0, "range_radius"),
                orb.angle,
            );
            // The prose leaves collider extent/ties unspecified: a quarter
            // tile contact and stable UID order distinguish a real orbit from
            // an unconditional trait multiplier over the whole attack range.
            for &t in &friends {
                if t == o
                    || crate::route::distance(pos, self.world.pos[t as usize]) > Fp::from_data(0.25)
                    || orb.contacts.get(&t).is_some_and(|x| *x > now)
                {
                    continue;
                }
                passive.boost.insert(t, now + p.t(0, "talent_duration"));
                self.equipment_wave48_b_dust_contact(o,t);
                orb.contacts.insert(t, now + p.t(0, "cooldown"));
                if !(active && p.kind==Kind::BardShare) {
                    // [STUB cetsyr_s_1] Skill replaces respawn seconds only.
                    orb.available = now + if active && p.kind==Kind::BardDust {p.v("talent_cool_down")} else {p.t(0, "cooldown")};
                    break;
                }
            }
        }
        if now >= passive.next && !self.support_kind(o,crate::trait_support::Kind::Bard) {
            passive.next += Fp::ONE;
            let ratio = if active {
                p.v("attack@atk_to_hp_recovery_ratio")
            } else {
                p.tr("attack@atk_to_hp_recovery_ratio")
            };
            for t in self.social_friends(o, false) {
                if self.world.abnormal[t as usize] & buff::ABN_HEAL_FREE != 0 {
                    continue;
                }
                let boosted = passive.boost.get(&t).is_some_and(|x| *x > now);
                self.heal(
                    o,
                    t,
                    self.world.stats[o as usize].atk.mul(ratio).mul(if boosted {
                        p.t(0, "attack@trait_mul")
                    } else {
                        Fp::ONE
                    }),
                );
            }
        }
        self.other_ak_social_runtime.passive.insert(o, passive);
    }
    pub(crate) fn social_attack(&mut self, o: Uid, p: &Plan) -> bool {
        if matches!(p.kind, Kind::Highest | Kind::BardShare | Kind::BardDust | Kind::Judge) {
            return true;
        }
        if matches!(p.kind, Kind::AllyDefense | Kind::AllyAttack)
            && self.other_ak_social_runtime.active[&o].shots > 0
        {
            return true;
        }
        if !self.normal_attack_ready(o, false, false) {
            return true;
        }
        if p.kind == Kind::Bubbles {
            let mut friends: Vec<_> = self
                .social_friends(o, false)
                .into_iter()
                .filter(|&t| {
                    self.world.hp[t as usize] < self.world.stats[t as usize].max_hp
                        && (t == o || self.world.abnormal[t as usize] & buff::ABN_HEAL_FREE == 0)
                })
                .collect();
            friends.sort_by_key(|&t| {
                (
                    self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),
                    t,
                )
            });
            if friends.is_empty(){return true;}
            let count=self.support_trait(o).map_or(1,|p|p.targets);
            for t in friends.into_iter().take(count){
                self.heal(o,t,self.world.stats[o as usize].atk.mul(self.support_trait(o).map_or(p.tr("heal_scale"),|t|t.value)));
            }
        } else {
            let mut ts = if p.kind == Kind::Link {
                self.social_update_links(o, p);
                self.other_ak_social_runtime.active[&o].locked.clone()
            } else {
                self.select_operator_targets(o, if p.kind == Kind::ElementShare { 2 } else { 1 })
            };
            if ts.is_empty() {
                return true;
            }
            for t in ts.drain(..) {
                self.active_attack_deliver(
                    o,
                    t,
                    1,
                    Fp::ONE,
                    self.world.attack[o as usize].unwrap().damage_type,
                    true,
                );
            }
        }
        self.world.op_cast[o as usize] = None;
        self.world.op_state[o as usize] = crate::systems::combat::OP_IDLE;
        self.world.attack[o as usize].as_mut().unwrap().timer.next();
        true
    }
    pub(crate) fn social_finish(&mut self, o: Uid) {
        if let Some(s) = self.other_ak_social_runtime.active.remove(&o) {
            for b in s.held.into_iter().chain(s.inspiration.into_values()) {
                if !self.buffs.insts[b as usize].finished {
                    self.remove_buff(b, "literal_social_skill_end");
                }
            }
        }
    }
    /// Call before shield absorption with the already-calculated packet value.
    /// Shared packets use the original attacker's provenance and ordinary
    /// recipient magical mitigation; a reentrancy guard prevents link loops.
    pub(crate) fn social_before_damage(
        &mut self,
        src: Option<Uid>,
        t: Uid,
        dtype: DamageType,
        amount: Fp,
        attack: bool,
    ) {
        if amount <= Fp::ZERO {
            return;
        }
        if attack && self.healing_shield_amount(t).is_some_and(|a| a > Fp::ZERO) {
            if let Some(p) = self.social_plan(t).filter(|p| p.kind == Kind::Judge) {
                if let Some(talent) = p.talents.get(1).and_then(Option::as_ref) {
                    if let Some(s) = src.filter(|&s| {
                        s != t && self.world.alive[s as usize] && self.target_side_matches(t, s, 2)
                    }) {
                        self.deal_damage(
                            t,
                            s,
                            self.world.stats[t as usize].atk.mul(talent["atk_scale"]),
                            DamageType::Magical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                    }
                }
            }
        }
        if dtype != DamageType::Magical || self.other_ak_social_runtime.sharing {
            return;
        }
        let mut deliveries = vec![];
        for (&o, a) in &self.other_ak_social_runtime.active {
            if self.social_running(o) && a.plan.kind == Kind::Link && a.locked.contains(&t) {
                for &e in &a.locked {
                    if e != t && self.world.alive[e as usize] {
                        deliveries.push((
                            src.unwrap_or(o),
                            e,
                            amount.mul(a.plan.v("attack@atk_share")),
                        ));
                    }
                }
            }
        }
        self.other_ak_social_runtime.sharing = true;
        for (s, e, amount) in deliveries {
            self.deal_damage(s, e, amount, DamageType::Magical, Fp::ZERO, Fp::ZERO);
        }
        self.other_ak_social_runtime.sharing = false;
    }
    pub(crate) fn social_after_damage(
        &mut self,
        src: Option<Uid>,
        t: Uid,
        amount: Fp,
        attack: bool,
    ) {
        if amount <= Fp::ZERO {
            return;
        }
        if let Some(s) = src {
            if attack {
                if let Some(p) = self.social_plan(s).filter(|p| p.kind == Kind::Link) {
                    if self.world.alive[t as usize] && self.target_side_matches(s, t, 2) {
                        self.literal_cc_status(s, t, "sluggish", p.tr("sluggish"));
                    }
                }
            }
            let extra: Vec<_> = self
                .other_ak_social_runtime
                .active
                .iter()
                .filter_map(|(&o, a)| {
                    (self.social_running(o)
                        && a.plan.kind == Kind::ElementShare
                        && (s == o || a.partner == Some(s))
                        && self.world.alive[s as usize]
                        && self.target_side_matches(o, t, 2))
                    .then(|| (a.plan.v("ep_damage_ratio"), o))
                })
                .collect();
            for (ratio, _) in extra {
                self.element_add(s, t, 4, self.world.stats[s as usize].atk.mul(ratio), ratio);
            }
            if let Some(owner) = self
                .other_ak_social_runtime
                .bubbles
                .get(&t)
                .map(|b| b.owner)
            {
                if self.target_side_matches(owner, s, 2) {
                    let p = self.social_plan(owner).unwrap();
                    let b = self.other_ak_social_runtime.bubbles.get_mut(&t).unwrap();
                    if b.break_at.is_none() {
                        b.break_at = Some(self.play_time + p.t(0, "interval"));
                    }
                    if self.social_running(owner) {
                        if let Some(b) =
                            self.literal_cc_status(owner, s, "levitate", p.v("levitate_duration"))
                        {
                            self.other_ak_social_runtime.dots.insert(
                                (owner, s),
                                Dot {
                                    buff: b,
                                    // An unspecified first tick is applied with the levitate;
                                    // subsequent pulses use the authored one-second interval.
                                    next: self.play_time,
                                    end: self.play_time + p.v("levitate_duration"),
                                    scale: p.v("atk_scale"),
                                },
                            );
                        }
                    }
                }
            }
        }
    }
    pub(crate) fn social_taken_scale(&self, t: Uid, dtype: DamageType) -> Fp {
        if !matches!(dtype, DamageType::Physical | DamageType::Magical) {
            return Fp::ONE;
        }
        let mut resistance = Fp::ZERO;
        if let Some(b) = self.other_ak_social_runtime.bubbles.get(&t) {
            if let Some(p) = self.social_plan(b.owner) {
                let scale = if self.social_running(b.owner) {
                    p.v("damage_resistance_scale")
                } else {
                    Fp::ONE
                };
                resistance = resistance.max(p.t(0, "damage_resistance").mul(scale));
            }
        }
        if let Some(p) = self
            .social_plan(t)
            .filter(|p| p.kind == Kind::Judge && self.social_running(t))
        {
            resistance = resistance.max(p.v("damage_resistance"));
        }
        Fp::ONE - resistance.clamp(Fp::ZERO, Fp::ONE)
    }
    pub(crate) fn social_element_amount(&self, t: Uid, element: u8, amount: Fp) -> Fp {
        if element != 4 {
            return amount;
        }
        let mut scale = Fp::ONE;
        for &o in &self.live_ops {
            if !self.world.alive[o as usize]
                || !self.target_side_matches(o, t, 2)
                || !self.multi_target_in_range(o, t)
            {
                continue;
            }
            if let Some(p) = self
                .social_plan(o)
                .filter(|p| matches!(p.kind, Kind::ElementShare | Kind::Highest))
            {
                let delta = p.element_scale() - Fp::ONE;
                let factor = if p.kind == Kind::Highest && self.social_running(o) {
                    p.v("scale_delta_to_one")
                } else {
                    Fp::ONE
                };
                scale = scale.max(Fp::ONE + delta.mul(factor));
            }
        }
        amount.mul(scale)
    }
    pub(crate) fn social_killed(&mut self, killer: Option<Uid>, victim: Uid) {
        let Some(o) = killer.filter(|&o| {
            self.world.alive[o as usize]
                && self.world.enemy[victim as usize].is_some()
                && self.target_side_matches(o, victim, 2)
        }) else {
            return;
        };
        let Some(p) = self.social_plan(o).filter(|p| p.kind == Kind::Judge) else {
            return;
        };
        let scale = if self.social_running(o) {
            Fp::ONE + p.v("shield_scale")
        } else {
            Fp::ONE
        };
        let hp = self.world.stats[o as usize].max_hp;
        self.stack_healing_shield(
            o,
            hp.mul(p.t(0, "kill_hp_ratio")).mul(scale),
            hp.mul(p.t(0, "max_hp_ratio")),
            Fp::from_raw(i64::MAX) - self.play_time,
        );
    }
}

impl<S:Sink> Battle<S>{pub(crate) fn social_dust_boost(&self,o:Uid,t:Uid)->Option<Fp>{let p=self.social_plan(o)?;if !matches!(p.kind,Kind::BardShare|Kind::BardDust){return None;}let boost=self.other_ak_social_runtime.passive.get(&o)?.boost.get(&t).is_some_and(|&end|end>self.play_time);Some(if boost{p.t(0,"attack@trait_mul")}else{Fp::ONE})}}
