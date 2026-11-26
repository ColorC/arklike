//! [STUB BasicSkill/ReplacementSkill] Special casts, short sequences and normal-attack clauses.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    data::{Cell, DamageType},
    event::{Kind, Payload, Sink},
    fp::Fp,
    instant_damage::{Plan, Trigger},
    instant_damage_special::Special,
    world::{Uid, World},
};
use std::sync::Arc;

struct Sequence {
    kind: SequenceKind,
    source: Uid,
    centre: (Fp, Fp),
    remaining: u32,
    next: Fp,
    interval: Fp,
    scale: Fp,
    dtype: DamageType,
    radius: Fp,
    root: Fp,
}
enum SequenceKind {
    Blast,
    Hammer { step: Fp, bonus: Fp },
    Zuole { targets: usize, last_bonus: Fp, stun: Fp },
}
#[derive(Default)]
pub struct Runtime {
    cast_counts: std::collections::BTreeMap<Uid, u32>,
    uses: std::collections::BTreeMap<Uid, u32>,
    narant: std::collections::BTreeSet<Uid>,
    zuole: std::collections::BTreeSet<Uid>,
    sequences: Vec<Sequence>,
}

impl<S: Sink> Battle<S> {
    fn special_plan(&self, owner: Uid) -> Option<(Arc<Plan>, Special)> {
        let plan = self.ops[self.skill_state(owner)?.def as usize]
            .skill.as_ref()?.prefab.as_ref()?.instant_damage.clone()?;
        let special = plan.special.clone()?;
        Some((plan, special))
    }

    fn fuze_centre(&self, owner: Uid) -> Option<(Fp, Fp)> {
        let op = self.world.op[owner as usize].as_ref()?;
        let (dr, dc) = super::deploy::rotate(0, 1, op.range_dir);
        let front = Cell { row: op.tile.row + dr, col: op.tile.col + dc };
        let behind = Cell { row: op.tile.row + dr * 2, col: op.tile.col + dc * 2 };
        if self.level.tile(front)?.height_type != 1 || !self.level.tile(behind)?.walkable() {
            return None;
        }
        Some((Fp::from_int(i64::from(behind.col)), Fp::from_int(i64::from(behind.row))))
    }

    pub(crate) fn instant_special_ready(&self, owner: Uid, plan: &Plan) -> bool {
        let Some(special) = plan.special.clone() else { return true };
        match special {
            Special::Narant { .. } => true,
            Special::Fuze { max_uses, .. } => {
                self.instant_special_runtime.uses.get(&owner).copied().unwrap_or(0) < max_uses
                    && self.fuze_centre(owner).is_some()
            }
            _ => !self.select_operator_targets(owner, 1).is_empty(),
        }
    }

    fn push_blast(&mut self, source: Uid, centre: (Fp, Fp), count: u32, delay: Fp, interval: Fp, scale: Fp, dtype: DamageType, radius: Fp) {
        self.instant_special_runtime.sequences.push(Sequence {
            kind: SequenceKind::Blast,
            source,
            centre,
            remaining: count,
            next: self.play_time + delay,
            interval,
            scale,
            dtype,
            radius,
            root: Fp::ZERO,
        });
    }

    pub(crate) fn cast_instant_special(&mut self, owner: Uid, plan: Arc<Plan>) -> bool {
        let special = plan.special.clone().expect("special plan");
        let atk = self.world.stats[owner as usize].atk;
        match special {
            Special::Chyue { required_casts, radius } => {
                let count = self.instant_special_runtime.cast_counts.entry(owner).or_default();
                *count += 1;
                let upgraded = *count >= required_casts;
                if upgraded {
                    if let Some(state) = self.skill_state(owner) {
                        self.ops[state.def as usize].skill.as_mut().unwrap().skill_type = crate::skill::SkillType::Auto;
                    }
                }
                if let Some(&target) = self.select_operator_targets(owner, 1).first() {
                    let centre = self.world.pos[target as usize];
                    let mut targets = vec![target];
                    targets.extend(self.near_instant(centre, radius, false).into_iter().filter(|&other| other != target));
                    for _ in 0..if upgraded { 2 } else { 1 } {
                        for target in targets.iter().copied() {
                            self.deal_skill_damage(owner, target, atk.mul(plan.scale), plan.dtype, Fp::ZERO, Fp::ZERO);
                        }
                    }
                }
            }
            Special::Fuze { count, radius, .. } => {
                *self.instant_special_runtime.uses.entry(owner).or_default() += 1;
                if let Some(centre) = self.fuze_centre(owner) {
                    // Assumption: the five unspecified explosion intervals are half a second.
                    self.push_blast(owner, centre, count, Fp::from_data(0.5), Fp::from_data(0.5), plan.scale, plan.dtype, radius);
                }
            }
            Special::Headb2 { atk_base, atk_step, hits, splash_bonus, root } => {
                if let Some(&target) = self.select_operator_targets(owner, 1).first() {
                    let centre = self.world.pos[target as usize];
                    let interval = Fp::from_data(0.5);
                    self.literal_cc_modifier(owner, owner, "instant_headb2_base", Some(interval.mul(Fp::from_int(i64::from(hits)))), vec![(Attr::Atk, FormulaItem::Multiplier, atk_base)]);
                    self.instant_special_runtime.sequences.push(Sequence {
                        kind: SequenceKind::Hammer { step: atk_step, bonus: splash_bonus },
                        source: owner,
                        centre,
                        remaining: hits,
                        next: self.play_time + interval,
                        interval,
                        scale: plan.scale,
                        dtype: plan.dtype,
                        radius: Fp::from_data(1.1),
                        root,
                    });
                }
            }
            Special::Melnte { minimum_scale } => {
                let op = self.world.op[owner as usize].as_ref().unwrap();
                let (dr, dc) = super::deploy::rotate(0, 1, op.range_dir);
                let direction = (Fp::from_int(i64::from(dc)), Fp::from_int(i64::from(dr)));
                let origin = self.world.pos[owner as usize];
                let mut targets: Vec<_> = self.select_operator_targets(owner, usize::MAX).into_iter().filter_map(|target| {
                    let pos = self.world.pos[target as usize];
                    let delta = (pos.0 - origin.0, pos.1 - origin.1);
                    let along = delta.0.mul(direction.0) + delta.1.mul(direction.1);
                    let across = (delta.0 - direction.0.mul(along)).abs() + (delta.1 - direction.1.mul(along)).abs();
                    (along >= Fp::ZERO && across <= Fp::from_data(0.51)).then_some((target, along))
                }).collect();
                targets.sort_by_key(|&(target, along)| (along, target));
                let maximum = targets.last().map(|(_, along)| *along).unwrap_or(Fp::ONE).max(Fp::ONE);
                for (target, along) in targets {
                    let progress = along.div(maximum).min(Fp::ONE);
                    let scale = plan.scale - (plan.scale - minimum_scale).mul(progress);
                    self.deal_skill_damage(owner, target, atk.mul(scale), plan.dtype, Fp::ZERO, Fp::ZERO);
                }
            }
            Special::Oblvns { scales } => {
                for scale in scales {
                    if let Some(&target) = self.select_operator_targets(owner, 1).first() {
                        self.deal_skill_damage(owner, target, atk.mul(scale), plan.dtype, Fp::ZERO, Fp::ZERO);
                    }
                }
            }
            Special::Phenxi { trail_scale, distance } => {
                let op = self.world.op[owner as usize].as_ref().unwrap();
                let (dr, dc) = super::deploy::rotate(0, 1, op.range_dir);
                let direction = (dc, dr);
                let maximum = self.maximum_forward_range(owner).max(1);
                let origin = self.world.pos[owner as usize];
                let centre = (origin.0 + Fp::from_int(i64::from(direction.0 * maximum)), origin.1 + Fp::from_int(i64::from(direction.1 * maximum)));
                for target in self.near_instant(centre, Fp::from_data(1.1), false) {
                    self.deal_skill_damage(owner, target, atk.mul(plan.scale), plan.dtype, Fp::ZERO, Fp::ZERO);
                }
                if distance > Fp::ZERO {
                    let steps = Fp::from_int(i64::from(maximum)).div(distance).floor_int().max(0);
                    for step in 1..steps {
                        let offset = distance.mul(Fp::from_int(step));
                        let point = (origin.0 + offset.mul(Fp::from_int(i64::from(direction.0))), origin.1 + offset.mul(Fp::from_int(i64::from(direction.1))));
                        self.push_blast(owner, point, 1, Fp::from_data(0.2).mul(Fp::from_int(step)), Fp::from_data(0.2), trail_scale, plan.dtype, Fp::from_data(1.1));
                    }
                }
            }
            Special::Zuole { hits, targets, last_bonus, stun, .. } => {
                self.instant_special_runtime.zuole.insert(owner);
                self.instant_special_runtime.sequences.push(Sequence {
                    kind: SequenceKind::Zuole { targets, last_bonus, stun },
                    source: owner,
                    centre: self.world.pos[owner as usize],
                    remaining: hits,
                    next: self.play_time + Fp::from_data(0.1),
                    interval: Fp::from_data(0.1),
                    scale: plan.scale,
                    dtype: plan.dtype,
                    radius: Fp::ZERO,
                    root: Fp::ZERO,
                });
            }
            Special::Narant { .. } => {
                if !self.instant_special_runtime.narant.insert(owner) {
                    self.instant_special_runtime.narant.remove(&owner);
                }
            }
        }
        self.complete_instant_special(owner, plan.trigger);
        true
    }

    fn complete_instant_special(&mut self, owner: Uid, trigger: Trigger) {
        if matches!(trigger, Trigger::NextAttack | Trigger::NextHeal) {
            if let Some(attack) = self.world.attack[owner as usize].as_mut() { attack.timer.next(); }
        }
        let state = self.skill_state(owner).expect("special skill state");
        let skill_id = self.ops[state.def as usize].skill.as_ref().unwrap().skill_id.clone();
        let source = self.world.uref(owner);
        self.emit(Kind::SkillEnd, Some(source), None, || Payload::SkillEnd {
            skill_id,
            reason: "instant_damage_complete",
        });
        self.env_skill_event(owner, false);
    }

    fn maximum_forward_range(&self, owner: Uid) -> i32 {
        let Some(op) = self.world.op[owner as usize].as_ref() else { return 0 };
        let (dr, dc) = super::deploy::rotate(0, 1, op.range_dir);
        let mut maximum = 0;
        for (index, tile) in self.level.tiles.iter().enumerate() {
            let row = index as i32 / self.level.width;
            let col = index as i32 % self.level.width;
            if op.range_bits.get(index / 64).is_some_and(|bits| bits & (1u64 << (index % 64)) != 0) {
                let distance = (row - op.tile.row) * dr + (col - op.tile.col) * dc;
                maximum = maximum.max(distance);
            }
            let _ = tile;
        }
        maximum
    }

    pub(crate) fn instant_special_auto(&self, owner: Uid) -> bool {
        let Some((_, special)) = self.special_plan(owner) else { return false };
        match special {
            Special::Chyue { required_casts, .. } => self.instant_special_runtime.cast_counts.get(&owner).copied().unwrap_or(0) >= required_casts,
            Special::Oblvns { .. } => {
                let Some(state) = self.skill_state(owner) else { return false };
                let def = self.ops[state.def as usize].skill.as_ref().unwrap();
                state.sp + def.sp_cost.mul(Fp::from_int(i64::from(state.charges))) >= def.sp_cost.mul(Fp::from_int(i64::from(def.max_charge)))
            }
            _ => false,
        }
    }

    pub(crate) fn instant_special_attack_mod(&self, owner: Uid, scale: Fp, times: u32) -> (Fp, u32) {
        let Some((_, special)) = self.special_plan(owner) else { return (scale, times) };
        match special {
            Special::Narant { scale: skill_scale, .. } if self.instant_special_runtime.narant.contains(&owner) => (scale.mul(skill_scale), times),
            Special::Chyue { required_casts, .. } if self.instant_special_runtime.cast_counts.get(&owner).copied().unwrap_or(0) >= required_casts => (scale, 2),
            _ => (scale, times),
        }
    }

    pub(crate) fn instant_special_attack_targets(&self, owner: Uid, targets: Vec<Uid>) -> Vec<Uid> {
        let Some((_, Special::Narant { bounces, .. })) = self.special_plan(owner) else { return targets };
        if !self.instant_special_runtime.narant.contains(&owner) || targets.is_empty() {
            return targets;
        }
        // Assumption: “最多弹跳 N 次” counts N targets including the first.
        let mut chain = vec![targets[0]];
        let candidates = self.select_operator_targets(owner, usize::MAX);
        while chain.len() < bounces {
            let previous = self.world.pos[*chain.last().unwrap() as usize];
            let next = candidates.iter().copied().filter(|target| !chain.contains(target)).min_by_key(|&target| {
                (crate::route::distance(previous, self.world.pos[target as usize]), target)
            });
            let Some(next) = next else { break };
            chain.push(next);
        }
        chain
    }

    pub(crate) fn instant_special_range_contains(&self, owner: Uid, cell: Cell) -> Option<bool> {
        let (_, special) = self.special_plan(owner)?;
        let op = self.world.op[owner as usize].as_ref()?;
        let index = (cell.row * self.level.width + cell.col) as usize;
        let base = op.range_bits.get(index / 64).is_some_and(|bits| bits & (1u64 << (index % 64)) != 0);
        match special {
            Special::Chyue { required_casts, .. } if self.instant_special_runtime.cast_counts.get(&owner).copied().unwrap_or(0) >= required_casts => {
                // Assumption: the unstated expansion adds one more forward tile.
                let (dr, dc) = super::deploy::rotate(0, 2, op.range_dir);
                Some(base || cell == Cell { row: op.tile.row + dr, col: op.tile.col + dc })
            }
            Special::Narant { range_delta, .. } if self.instant_special_runtime.narant.contains(&owner) => {
                let mut maximum = 0i32;
                for index in 0..self.level.tiles.len() {
                    if op.range_bits.get(index / 64).is_some_and(|bits| bits & (1u64 << (index % 64)) != 0) {
                        let row = index as i32 / self.level.width;
                        let col = index as i32 % self.level.width;
                        maximum = maximum.max((row - op.tile.row).abs().max((col - op.tile.col).abs()));
                    }
                }
                let distance = (cell.row - op.tile.row).abs().max((cell.col - op.tile.col).abs());
                Some(base && distance <= (maximum + range_delta).max(0))
            }
            _ => None,
        }
    }

    pub(crate) fn instant_special_convert_heal(&mut self, _source: Option<Uid>, target: Uid, amount: Fp) -> bool {
        if !self.instant_special_runtime.zuole.contains(&target) {
            return false;
        }
        let Some((_, Special::Zuole { shield_scale, shield_cap, shield_duration, .. })) = self.special_plan(target) else { return false };
        let cap = self.world.stats[target as usize].max_hp.mul(shield_cap);
        self.stack_healing_shield(target, amount.mul(shield_scale), cap, shield_duration);
        true
    }

    pub(crate) fn tick_instant_special(&mut self) {
        let sequences = std::mem::take(&mut self.instant_special_runtime.sequences);
        for mut sequence in sequences {
            if !self.world.alive[sequence.source as usize] {
                if matches!(&sequence.kind, SequenceKind::Zuole { .. }) {
                    self.instant_special_runtime.zuole.remove(&sequence.source);
                }
                continue;
            }
            if self.play_time >= sequence.next {
                match &sequence.kind {
                    SequenceKind::Blast => {
                        for target in self.near_instant(sequence.centre, sequence.radius, false) {
                            self.deal_skill_damage(sequence.source, target, self.world.stats[sequence.source as usize].atk.mul(sequence.scale), sequence.dtype, Fp::ZERO, Fp::ZERO);
                        }
                    }
                    SequenceKind::Hammer { step, bonus } => {
                        let targets=self.near_instant(sequence.centre,sequence.radius,false);
                        let atk = self.world.stats[sequence.source as usize].atk.mul(self.equipment_trait_splash_scale(sequence.source,targets.len()));
                        for target in targets {
                            self.deal_skill_damage(sequence.source, target, atk.mul(sequence.scale), sequence.dtype, Fp::ZERO, Fp::ZERO);
                            if self.world.alive[target as usize] && sequence.root > Fp::ZERO {
                                self.literal_cc_status(sequence.source, target, "root", sequence.root);
                            }
                        }
                        let spread = 6 - sequence.remaining;
                        let centre = World::cell_of(sequence.centre);
                        let mut highlands: Vec<_> = self.level.tiles.iter().enumerate().filter(|(index, tile)| {
                            let row = *index as i32 / self.level.width;
                            let col = *index as i32 % self.level.width;
                            tile.height_type > 0 && (row - centre.row).abs() <= 1 && (col - centre.col).abs() <= 1
                        }).map(|(index, _)| Cell { row: index as i32 / self.level.width, col: index as i32 % self.level.width }).collect();
                        highlands.sort_by_key(|cell| (cell.row, cell.col));
                        for cell in highlands.into_iter().take(spread as usize) {
                            let point = (Fp::from_int(i64::from(cell.col)), Fp::from_int(i64::from(cell.row)));
                            for target in self.near_instant(point, sequence.radius, false) {
                                self.deal_skill_damage(sequence.source, target, atk.mul(sequence.scale).mul(*bonus), sequence.dtype, Fp::ZERO, Fp::ZERO);
                                if self.world.alive[target as usize] && sequence.root > Fp::ZERO {
                                    self.literal_cc_status(sequence.source, target, "root", sequence.root);
                                }
                            }
                        }
                        let life = sequence.interval.mul(Fp::from_int(i64::from(sequence.remaining)));
                        let key = format!("instant_headb2_step_{}", sequence.remaining);
                        self.literal_cc_modifier(sequence.source, sequence.source, &key, Some(life), vec![(Attr::Atk, FormulaItem::Multiplier, *step)]);
                    }
                    SequenceKind::Zuole { targets, last_bonus, stun } => {
                        let last = sequence.remaining == 1;
                        let scale = if last { sequence.scale.mul(*last_bonus) } else { sequence.scale };
                        for target in self.select_operator_targets(sequence.source, *targets) {
                            self.deal_skill_damage(sequence.source, target, self.world.stats[sequence.source as usize].atk.mul(scale), sequence.dtype, Fp::ZERO, Fp::ZERO);
                            if last && self.world.alive[target as usize] {
                                self.literal_cc_status(sequence.source, target, "stun", *stun);
                            }
                        }
                    }
                }
                sequence.remaining -= 1;
                sequence.next += sequence.interval;
            }
            if sequence.remaining > 0 {
                self.instant_special_runtime.sequences.push(sequence);
            } else if matches!(&sequence.kind, SequenceKind::Zuole { .. }) {
                self.instant_special_runtime.zuole.remove(&sequence.source);
            }
        }
    }
}
