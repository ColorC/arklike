//! [STUB ProjectileLife/PeriodicAttack] Areas settle through ordinary HP/Buff paths.
use crate::{
    area_lifetime::Plan,
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::DamageType,
    event::{Kind, Payload, Sink},
    evidence::{EffectBinding, EffectTarget, EffectWindow, WindowPhase},
    fp::Fp,
    world::Uid,
};
use std::{collections::BTreeMap, sync::Arc};
#[derive(Default)]
pub(crate) struct Runtime {
    next_instance: u64,
    areas: Vec<Area>,
    dots: Vec<Dot>,
    lights: Vec<Light>,
}
struct Light {
    source: Uid,
    origin: (Fp, Fp),
    radius: Fp,
    end: Fp,
}
struct Dot {
    source: Uid,
    target: Uid,
    buff: u32,
    atk: Fp,
    scale: Fp,
    dtype: DamageType,
    until_element: Option<u8>,
    next: Fp,
    end: Fp,
}
struct Area {
    receipt: Option<(EffectBinding, EffectWindow)>,
    source: Uid,
    anchor: Option<Uid>,
    origin: (Fp, Fp),
    start: Fp,
    next: Fp,
    end: Fp,
    atk: Fp,
    plan: Arc<Plan>,
    held: BTreeMap<Uid, (u32, i64)>,
}
impl<S: Sink> Battle<S> {
    /// [STUB ProjectileAuraAbility] Query the existing real alchemy carriers.
    pub(crate) fn area_has_friendly_alchemy(&self,o:Uid)->bool{
        self.area_runtime.areas.iter().any(|a|self.world.side[a.source as usize]==self.world.side[o as usize]&&self.play_time<=a.end&&(matches!(a.plan.as_ref(),Plan::Alchemy{..}) || matches!(a.plan.as_ref(),Plan::Zone{..})&&self.world.op[a.source as usize].as_ref().is_some_and(|op|self.ops[op.template as usize].summon_trait.as_ref().is_some_and(|p|p.kind==crate::trait_summon::Kind::Alchemy))))
    }

    /// [STUB PeriodicDamageBuff] Refreshes one DOT, including splash overlaps.
    pub(crate) fn add_literal_area_dot(
        &mut self,
        source: Uid,
        target: Uid,
        scale: Fp,
        duration: Fp,
    ) {
        self.add_literal_dot(source, target, scale, duration, DamageType::Magical, None);
    }
    pub(crate) fn add_literal_talent_dot(
        &mut self,
        source: Uid,
        target: Uid,
        scale: Fp,
        element: u8,
    ) {
        let end = self.world.element[target as usize].until[element as usize];
        if end <= self.play_time {
            return;
        }
        self.add_literal_dot(
            source,
            target,
            scale,
            end - self.play_time,
            DamageType::Elemental,
            Some(element),
        );
    }
    fn add_literal_dot(
        &mut self,
        source: Uid,
        target: Uid,
        scale: Fp,
        duration: Fp,
        dtype: DamageType,
        until_element: Option<u8>,
    ) {
        if let Some(dot) = self.area_runtime.dots.iter_mut().find(|d| {
            d.source == source
                && d.target == target
                && d.dtype == dtype
                && d.until_element == until_element
        }) {
            dot.end = self.play_time + duration;
            dot.atk = self.world.stats[source as usize].atk;
            dot.scale = scale;
            self.buffs.insts[dot.buff as usize].remaining = Some(duration);
            return;
        }
        let spec = self.buffs.register(BuffSpec::simple(
            if until_element.is_some() {
                "literal_talent_damage_over_time"
            } else {
                "literal_area_damage_over_time"
            },
            SourceKind::Skill,
            Some(duration),
            vec![],
        ));
        if let Some(buff) = self.add_buff(spec, target, Some(source)) {
            self.area_runtime.dots.push(Dot {
                source,
                target,
                buff,
                atk: self.world.stats[source as usize].atk,
                scale,
                dtype,
                until_element,
                next: self.play_time + Fp::ONE,
                end: self.play_time + duration,
            });
        }
    }
    pub(crate) fn add_literal_illumination(
        &mut self,
        source: Uid,
        origin: (Fp, Fp),
        radius: Fp,
        duration: Fp,
    ) {
        self.area_runtime.lights.push(Light {
            source,
            origin,
            radius,
            end: self.play_time + duration,
        });
    }
    fn area_lifetime_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        self.ops[self.skill_state(owner)?.def as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .area_lifetime
            .clone()
    }
    pub(crate) fn cast_area_lifetime(&mut self, owner: Uid, spec: u32) -> bool {
        let Some(p) = self.area_lifetime_plan(owner) else {
            return false;
        };
        let now = self.play_time;
        let atk = self.world.stats[owner as usize].atk;
        let mut enemies = self.multi_target_enemies(owner, false);
        let add = |b: &mut Self, anchor: Option<Uid>, origin: (Fp, Fp), next: Fp, end: Fp| {
            if let Plan::Zone{radius,..}|Plan::Alchemy{radius,..}=p.as_ref(){b.small_a_register_zone(owner,origin,*radius,end);}
            // [STUB ProjectileLife/PeriodicAttack] Observe the actual carrier
            // creation. Neither skill completion nor a child Buff's life
            // controls this independent area's deadline or identity.
            let receipt = if b.evidence.is_some() {
                p.duration_clause().and_then(|clause| {
                    let op = b.world.op[owner as usize].as_ref()?;
                    let template = &b.ops[op.template as usize];
                    let skill = template.skill.as_ref()?;
                    let mut binding = EffectBinding::new("skill", &skill.skill_id,
                        format!("{}#{}", template.char_id, skill.skill_id), "ProjectileLife.PersistentArea");
                    if let Some(target) = anchor { binding.target = EffectTarget::Unit(target); }
                    b.area_runtime.next_instance += 1;
                    let window = EffectWindow {instance:b.area_runtime.next_instance,
                        clause:clause.into(),start:now,deadline:end,phase:WindowPhase::Start};
                    b.evidence_window(owner, anchor.unwrap_or(owner), &binding, window.clone());
                    Some((binding, window))
                })
            } else {None};
            b.area_runtime.areas.push(Area {
                receipt,
                source: owner,
                anchor,
                origin,
                start: now,
                next,
                end,
                atk,
                plan: p.clone(),
                held: BTreeMap::new(),
            });
        };
        let mut ongoing = false;
        match p.as_ref() {
            Plan::Bomb { targets, delay, .. } => {
                enemies.sort_by_key(|&e| (-self.world.hp[e as usize], e));
                enemies.truncate(*targets);
                for e in enemies {
                    add(
                        self,
                        Some(e),
                        self.world.pos[e as usize],
                        now + *delay,
                        now + *delay,
                    );
                }
            }
            Plan::Alchemy {
                targets, duration, ..
            } => {
                let duration=*duration+self.aura_alchemy_extend(owner);
                let mut allies: Vec<_> = self
                    .live_ops
                    .iter()
                    .copied()
                    .filter(|&a| {
                        self.world.alive[a as usize] && self.multi_target_in_range(owner, a)
                    })
                    .collect();
                allies.sort_by_key(|&a| (self.world.attrs[a as usize].get(Attr::BlockCnt), a));
                allies.truncate(*targets);
                for a in allies {
                    add(
                        self,
                        Some(a),
                        self.world.pos[a as usize],
                        now + Fp::ONE,
                        now + duration,
                    );
                }
            }
            Plan::Zone {
                duration,
                interval,
                stop_attack,
                thunder,
                ..
            } => {
                if *thunder {
                    enemies.sort_by_key(|&e| (-self.world.hp[e as usize], e));
                }
                let origin = enemies
                    .first()
                    .map_or(self.world.pos[owner as usize], |&e| {
                        self.world.pos[e as usize]
                    });
                add(self, None, origin, now + *interval, now + *duration);
                if *stop_attack {
                    ongoing = true;
                    let active = self.add_buff(spec, owner, Some(owner));
                    if let Some(s) = self.world.op[owner as usize]
                        .as_mut()
                        .and_then(|o| o.skill.as_mut())
                    {
                        s.active = active;
                    }
                    let mut b = BuffSpec::simple(
                        "literal_area_disarm",
                        SourceKind::Skill,
                        Some(*duration),
                        vec![],
                    );
                    b.abnormal = crate::buff::ABN_DISARMED;
                    b.native_abnormal_flags = Ok(1i64 << 11); // [STUB AreaLifetime] 停止攻击。
                    let id = self.buffs.register(b);
                    if let Some(id) = self.add_buff(id, owner, Some(owner)) {
                        self.world.op[owner as usize]
                            .as_mut()
                            .unwrap()
                            .skill_buffs
                            .push(id);
                    }
                    self.world.op_cast[owner as usize] = None;
                }
            }
        }
        if !ongoing {
            let skill_id = self.ops[self.skill_state(owner).unwrap().def as usize]
                .skill
                .as_ref()
                .unwrap()
                .skill_id
                .clone();
            let r = self.world.uref(owner);
            self.emit(Kind::SkillEnd, Some(r), None, || Payload::SkillEnd {
                skill_id,
                reason: "literal_area_created",
            });
            self.env_skill_event(owner, false);
        }
        true
    }
    pub(crate) fn area_modifier(
        &mut self,
        source: Uid,
        target: Uid,
        key: &str,
        life: Option<Fp>,
        mods: Vec<(Attr, FormulaItem, Fp)>,
    ) -> Option<u32> {
        let mut spec = BuffSpec::simple(key, SourceKind::Skill, life, mods);
        if key == "literal_alchemy_debuff" {
            spec.priority =
                (-spec.mods.iter().map(|(_, _, v)| v.to_f64()).sum::<f64>() * 100000.0) as i64;
        }
        let id = self.buffs.register(spec);
        self.add_buff(id, target, Some(source))
    }
    fn area_targets(&self, origin: (Fp, Fp), radius: Fp, ground: bool) -> Vec<Uid> {
        self.live_hostiles().iter()
            .copied()
            .filter(|&e| {
                self.world.alive[e as usize]
                    && self.world.abnormal[e as usize] & crate::buff::ABN_INVINCIBLE == 0
                    && (!ground || !self.world.enemy[e as usize].is_some_and(|e| e.flying))
                    && crate::route::distance(origin, self.world.pos[e as usize]) <= radius
            })
            .collect()
    }
    pub(crate) fn tick_literal_areas(&mut self) {
        let now = self.play_time;
        for light in std::mem::take(&mut self.area_runtime.lights) {
            if now > light.end {
                continue;
            }
            for target in self.live_hostiles() {
                if self.world.alive[target as usize]
                    && crate::route::distance(light.origin, self.world.pos[target as usize])
                        <= light.radius
                {
                    let mut spec = BuffSpec::simple(
                        "literal_illumination",
                        SourceKind::Skill,
                        Some(self.dt.mul(Fp::from_int(2))),
                        vec![],
                    );
                    spec.abnormal_immune = crate::buff::ABN_INVISIBLE;
                    spec.native_abnormal_immune = Ok(1i64 << 9); // [STUB Illumination] 显示隐匿单位。
                    let spec = self.buffs.register(spec);
                    self.add_buff(spec, target, Some(light.source));
                }
            }
            if now < light.end {
                self.area_runtime.lights.push(light);
            }
        }
        for mut dot in std::mem::take(&mut self.area_runtime.dots) {
            if !self.world.alive[dot.target as usize]
                || (self.buffs.insts[dot.buff as usize].finished && now + self.dt < dot.end)
            {
                continue;
            }
            while crate::nodes::Cmp::Ge.test_source(now, dot.next, true) && dot.next <= dot.end {
                self.deal_buff_damage(
                    dot.source,
                    dot.target,
                    dot.atk.mul(dot.scale),
                    dot.dtype,
                );
                dot.next += Fp::ONE;
            }
            if now < dot.end {
                self.area_runtime.dots.push(dot);
            }
        }
        for mut a in std::mem::take(&mut self.area_runtime.areas) {
            if let Some(anchor) = a.anchor {
                if self.world.alive[anchor as usize] {
                    a.origin = self.world.pos[anchor as usize];
                }
            }
            let radius = match a.plan.as_ref() {
                Plan::Zone { radius, .. }
                | Plan::Bomb { radius, .. }
                | Plan::Alchemy { radius, .. } => *radius,
                _ => unreachable!(),
            };
            let ground = matches!(a.plan.as_ref(), Plan::Zone { ground: true, .. });
            let enemies = self.area_targets(a.origin, radius, ground);
            if let Plan::Alchemy { ramp, mods, .. } = a.plan.as_ref() {
                let age = (now - a.start).min(*ramp).floor_int();
                for (&target, &(buff, old_age)) in &a.held.clone() {
                    if !enemies.contains(&target) || age != old_age {
                        self.remove_buff(buff, "alchemy_area_refresh");
                        a.held.remove(&target);
                    }
                }
                if now <= a.end {
                    for &target in &enemies {
                        if !a.held.contains_key(&target) {
                            let mods = mods
                                .iter()
                                .map(|&(attr, start, max, step)| {
                                    (
                                        attr,
                                        FormulaItem::Multiplier,
                                        if Fp::from_int(age) >= *ramp {
                                            max
                                        } else {
                                            (start + step.mul(Fp::from_int(age))).max(max)
                                        },
                                    )
                                })
                                .collect();
                            if let Some(id) = self.area_modifier(
                                a.source,
                                target,
                                "literal_alchemy_debuff",
                                None,
                                mods,
                            ) {
                                a.held.insert(target, (id, age));
                            }
                        }
                    }
                }
            }
            while crate::nodes::Cmp::Ge.test_source(now, a.next, true) && a.next <= a.end {
                match a.plan.as_ref() {
                    Plan::Zone {
                        scale,
                        dtype,
                        heal,
                        slow,
                        neural,
                        thunder,
                        chain_count,
                        chain_slow,
                        ..
                    } => {
                        let mut hit = enemies.clone();
                        if *thunder && !hit.is_empty() {
                            let i = (self.rng.next_f64() * hit.len() as f64) as usize;
                            self.rng_rolls += 1;
                            let first = hit[i];
                            hit = vec![first];
                            for _ in 1..*chain_count {
                                let last = *hit.last().unwrap();
                                let next = self.live_hostiles().iter()
                                    .copied()
                                    .filter(|&e| {
                                        self.world.alive[e as usize]
                                            && !hit.contains(&e)
                                            && crate::route::distance(
                                                self.world.pos[last as usize],
                                                self.world.pos[e as usize],
                                            ) <= Fp::from_data(1.7)
                                    })
                                    .min();
                                let Some(next) = next else { break };
                                hit.push(next);
                            }
                        }
                        for (i, t) in hit.into_iter().enumerate() {
                            let mut damage = a.atk.mul(*scale);
                            if *thunder {
                                for _ in 0..i {
                                    damage = damage.mul(Fp::from_data(0.85));
                                }
                            }
                            self.deal_periodic_damage(a.source, t, damage, *dtype, Fp::ZERO, Fp::ZERO);
                            if *neural > Fp::ZERO && now < self.world.element[t as usize].until[1] {
                                self.deal_periodic_damage(
                                    a.source,
                                    t,
                                    a.atk.mul(*neural),
                                    DamageType::Elemental,
                                    Fp::ZERO,
                                    Fp::ZERO,
                                );
                            }
                            if let Some((slow, duration)) = slow {
                                self.area_modifier(
                                    a.source,
                                    t,
                                    "literal_area_slow",
                                    Some(*duration),
                                    vec![(Attr::MoveSpeed, FormulaItem::Multiplier, *slow)],
                                );
                            }
                            if *thunder {
                                let mut b = BuffSpec::simple(
                                    "literal_chain_sluggish",
                                    SourceKind::Skill,
                                    Some(*chain_slow),
                                    vec![(
                                        Attr::MoveSpeed,
                                        FormulaItem::FinalScaler,
                                        Fp::from_data(0.2),
                                    )],
                                );
                                b.status_resistable = true;
                                let id = self.buffs.register(b);
                                self.add_buff(id, t, Some(a.source));
                            }
                        }
                        if *heal > Fp::ZERO {
                            for ally in self.live_ops.clone() {
                                if self.world.alive[ally as usize]
                                    && crate::route::distance(
                                        a.origin,
                                        self.world.pos[ally as usize],
                                    ) <= radius
                                {
                                    self.heal(a.source, ally, a.atk.mul(*heal));
                                }
                            }
                        }
                    }
                    Plan::Bomb { scale, stun, .. } => {
                        for &target in &enemies {
                            self.deal_damage(
                                a.source,
                                target,
                                a.atk.mul(*scale),
                                DamageType::Physical,
                                Fp::ZERO,
                                Fp::ZERO,
                            );
                            let spec = self.stun_spec(*stun);
                            self.add_buff(spec, target, Some(a.source));
                        }
                    }
                    Plan::Alchemy {
                        scale,
                        max_scale,
                        scale_step,
                        ramp,
                        ..
                    } => {
                        let age = (a.next - a.start).min(*ramp).floor_int();
                        let scale = if Fp::from_int(age) >= *ramp {
                            *max_scale
                        } else {
                            (*scale + scale_step.mul(Fp::from_int(age))).min(*max_scale)
                        };
                        for &e in &enemies {
                            self.deal_periodic_damage(
                                a.source,
                                e,
                                a.atk.mul(scale),
                                DamageType::Magical,
                                Fp::ZERO,
                                Fp::ZERO,
                            );
                        }
                    }
                    _ => {}
                }
                a.next += match a.plan.as_ref() {
                    Plan::Zone { interval, .. } | Plan::Alchemy { interval, .. } => *interval,
                    _ => Fp::ONE,
                };
            }
            if now >= a.end {
                for (_, (id, _)) in a.held {
                    self.remove_buff(id, "literal_area_end");
                }
                if let Some((binding, mut window)) = a.receipt.take() {
                    window.phase = WindowPhase::End;
                    self.evidence_window(a.source, a.anchor.unwrap_or(a.source), &binding, window);
                }
            } else {
                self.area_runtime.areas.push(a);
            }
        }
    }
    /// [STUB ProjectileLife] A real terminal cutoff stops observation of
    /// surviving carriers. It must never look like normal full-duration expiry.
    /// This closes receipts only; it does not alter combat or child Buff timers.
    pub(crate) fn area_lifetime_battle_end(&mut self) {
        if self.evidence.is_none() { return; }
        let receipts: Vec<_> = self.area_runtime.areas.iter_mut().filter_map(|a|
            a.receipt.take().map(|receipt| (a.source, a.anchor.unwrap_or(a.source), receipt))).collect();
        for (source, target, (binding, mut window)) in receipts {
            window.phase = WindowPhase::Cancel;
            self.evidence_window(source, target, &binding, window);
        }
    }
}
