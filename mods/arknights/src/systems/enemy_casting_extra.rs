//! [STUB ChannelingMeleeAttack/LrwzrdRangedAttack/RangedAttackWithExtraActions]
//! Timed literal pulses share BuffStore, ordinary damage and real tile cells.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    component::TargetFilter,
    data::{Cell, DamageType},
    enemy_casting_extra::{Cast, Kind, Plan},
    event::Sink,
    fp::Fp,
    systems::nodes::Ctx,
    world::{Uid, World},
};
use std::sync::Arc;
impl<S: Sink> Battle<S> {
    fn extra_alive(&self, u: Uid) -> bool {
        self.world.alive.get(u as usize).copied().unwrap_or(false)
    }
    fn extra_opponents(&self, owner: Uid) -> Vec<Uid> {
        self.world
            .registered_units
            .iter()
            .copied()
            .filter(|&u| {
                self.extra_alive(u)
                    && self.passes(
                        owner,
                        u,
                        TargetFilter {
                            same_side: false,
                            side_any: false,
                            motion: 3,
                            category: 1,
                            tf: false,
                            atf: false,
                         selective: None, },
                    )
            })
            .collect()
    }
    fn extra_specs(&mut self, owner: Uid, p: &Plan) -> Vec<u32> {
        let key = (owner, p.path.clone());
        if let Some(v) = self.enemy_casting_extras.specs.get(&key) {
            return v.clone();
        }
        let mut out = vec![];
        for b in p
            .active
            .iter()
            .chain(p.during.iter().flat_map(|d| d.buffs.iter()))
        {
            let id = self.buffs.register(super::components::spec_of(
                b,
                SourceKind::EnemyTalent,
                &mut self.programs,
            ));
            if !b.peek.is_empty() {
                self.spec_peek.insert(id, b.peek.clone());
            }
            out.push(id);
        }
        self.has_programs = !self.programs.is_empty();
        self.enemy_casting_extras.specs.insert(key, out.clone());
        out
    }
    fn extra_during(&mut self, owner: Uid, cast: &mut Cast, event: i64) -> Result<(), String> {
        let ids = self.extra_specs(owner, &cast.plan);
        let mut offset = cast.plan.active.len();
        let epoch = self.node_refusal_epoch;
        for d in &cast.plan.during {
            if d.start == event {
                for &id in &ids[offset..offset + d.buffs.len()] {
                    if let Some(b) = self.add_buff(id, owner, Some(owner)) {
                        cast.during_held.push((d.end, d.force_end, b));
                    }
                }
            }
            offset += d.buffs.len();
        }
        if epoch != self.node_refusal_epoch {
            Err("extra owner-during payload refused".into())
        } else {
            Ok(())
        }
    }
    fn extra_selection(&self, owner: Uid, cast: &Cast) -> Vec<Uid> {
        self.extra_selection_for(owner, &cast.plan, &cast.inputs, cast.primary)
    }
    fn extra_selection_for(
        &self,
        owner: Uid,
        plan: &Plan,
        inputs: &[Uid],
        primary: Option<Uid>,
    ) -> Vec<Uid> {
        let Some(s) = &plan.select else {
            return inputs
                .iter()
                .copied()
                .filter(|&u| self.extra_alive(u))
                .collect();
        };
        let centre = if plan.global_magic.is_some() || matches!(plan.kind, Kind::Melee { .. }) {
            primary
                .filter(|&u| self.extra_alive(u))
                .map(|u| self.world.pos[u as usize])
                .unwrap_or(self.world.pos[owner as usize])
        } else {
            self.world.pos[owner as usize]
        };
        let root = World::cell_of(centre);
        let mut out = self
            .world
            .registered_units
            .iter()
            .copied()
            .filter(|&u| {
                if !self.extra_alive(u) || !self.passes(owner, u, s.filter) {
                    return false;
                }
                let radius = s.radius.or_else(|| {
                    matches!(plan.kind, Kind::Melee { .. })
                        .then(|| self.world.enemy[owner as usize].map(|e| e.range_radius))
                        .flatten()
                });
                if radius
                    .is_some_and(|r| crate::route::distance(centre, self.world.pos[u as usize]) > r)
                {
                    return false;
                }
                let c = World::cell_of(self.world.pos[u as usize]);
                if s.grid
                    .as_ref()
                    .is_some_and(|g| !g.contains(&(c.row - root.row, c.col - root.col)))
                {
                    return false;
                }
                if !s.buff.is_empty() && self.buffs.contains_enabled(u, &s.buff, None) == s.exclude
                {
                    return false;
                }
                let hp=self.world.hp[u as usize];
                let max=self.world.stats[u as usize].max_hp;
                s.min_hp.is_none_or(|r|hp>=max.mul(r))
                    && s.max_hp.is_none_or(|(r,exclusive)|if exclusive{hp<max.mul(r)}else{hp<=max.mul(r)})
            })
            .collect::<Vec<_>>();
        out.sort_by_key(|&u| -self.native_hatred(u));
        out.truncate(s.max);
        out
    }
    pub(crate) fn enemy_casting_extra_targets(&self, owner: Uid, plan: &Plan) -> Vec<Uid> {
        if !self.extra_alive(owner) {
            return vec![];
        }
        if matches!(plan.kind, Kind::OwnerBuff) {
            return vec![owner];
        }
        let mut candidates = self.extra_opponents(owner);
        candidates.sort_by_key(|&u| -self.native_hatred(u));
        let primary = if plan.global_magic.is_some() {
            candidates
                .iter()
                .copied()
                .max_by_key(|&u| self.world.stats[u as usize].max_hp)
        } else {
            self.world.blocked_by[owner as usize].or_else(|| candidates.first().copied())
        };
        self.extra_selection_for(owner, plan, &candidates, primary)
    }
    pub(crate) fn enemy_casting_extra_start(
        &mut self,
        owner: Uid,
        plan: Arc<Plan>,
        targets: &[Uid],
    ) -> Result<Fp, String> {
        self.enemy_casting_extra_end(owner, Some(&plan.path))?;
        if !self.extra_alive(owner) {
            return Err("extra source not alive".into());
        }
        let mut duration = plan.duration.max(plan.pre + plan.post);
        match plan.kind {
            Kind::Lasso{..}|Kind::LinkDamage{..}|Kind::LinkBuff{..}=>{duration=plan.duration+plan.post;}
            Kind::Column => {
                duration =
                    duration.max(plan.pre + plan.period.mul(Fp::from_int(self.level.height as i64)))
            }
            Kind::SteamBurst { .. } => {
                duration = plan.pre
                    + plan
                        .period
                        .mul(Fp::from_int(self.level.width.saturating_sub(1) as i64))
                    + plan.post
            }
            _ => {}
        }
        let primary = targets.first().copied().or_else(|| {
            self.extra_opponents(owner)
                .into_iter()
                .max_by_key(|&u| if plan.global_magic.is_some(){self.world.stats[u as usize].max_hp}else{self.world.hp[u as usize]})
        });
        self.enemy_casting_extras.next += 1;
        let id = self.enemy_casting_extras.next;
        self.enemy_casting_extras
            .generations
            .insert((owner, plan.path.clone()), id);
        let mut cast = Cast {
            id,
            plan: plan.clone(),
            inputs: targets.to_vec(),
            primary,
            start: self.play_time,
            end: self.play_time + duration,
            next: self.play_time
                + if matches!(plan.kind, Kind::Column | Kind::SteamBurst { .. }) {
                    plan.pre
                } else {
                    plan.first
                },
            step: 0,
            held: vec![],
            during_held: vec![],
            soul_count: 0,
            boost_next: self.play_time + Fp::ONE,
            boost_value: Fp::ZERO,
            boost_id: None,
            axis: primary.is_none_or(|u| {
                (self.world.pos[u as usize].0 - self.world.pos[owner as usize].0).abs()
                    >= (self.world.pos[u as usize].1 - self.world.pos[owner as usize].1).abs()
            }),
            owner_during_started: false,
        };
        if matches!(plan.kind, Kind::Column) {
            cast.step = primary
                .map(|u| World::cell_of(self.world.pos[u as usize]).col)
                .ok_or("column ray target missing")?;
        }
        if let Kind::Lasso { speed, .. }
        | Kind::LinkDamage { speed, .. }
        | Kind::LinkBuff { speed, .. } = plan.kind
        {
            let target = primary.ok_or("lasso input target missing")?;
            cast.next += crate::route::distance(
                self.world.pos[owner as usize],
                self.world.pos[target as usize],
            )
            .div(speed);
        }
        if let Kind::Beam { boost, .. } = &plan.kind {
            let ids = self
                .buffs
                .by_owner
                .get(owner as usize)
                .into_iter()
                .flatten()
                .copied()
                .filter(|&id| {
                    let b = &self.buffs.insts[id as usize];
                    !b.finished && self.buffs.specs[b.spec as usize].key == boost.soul_key
                })
                .collect::<Vec<_>>();
            cast.soul_count = ids
                .first()
                .map(|&id| self.buffs.insts[id as usize].stack as i64)
                .unwrap_or(0);
            for id in ids {
                self.remove_buff(id, "literal_beam_consume_souls");
            }
        }
        self.extra_during(owner, &mut cast, 2)?;
        self.enemy_casting_extras
            .casts
            .insert((owner, plan.path.clone()), cast);
        // A zero-duration ActiveBuff step must really execute before the
        // coordinator naturally finishes it in this same frame.
        self.enemy_casting_extra_tick(owner)?;
        Ok(duration)
    }
    fn extra_damage_and_active(
        &mut self,
        owner: Uid,
        cast: &mut Cast,
        targets: &[Uid],
    ) -> Result<(), String> {
        let p = &cast.plan;
        let specs = self.extra_specs(owner, p);
        let epoch = self.node_refusal_epoch;
        for &u in targets {
            if !self.extra_alive(u) {
                continue;
            }
            if let Some(value) = p.split_fixed {
                self.node_damage(super::damage::NodePacket {
                    src: Some(owner),
                    at: u,
                    dst: u,
                    atk: value.div(Fp::from_int(targets.len().max(1) as i64)),
                    dtype: DamageType::True,
                    attack_type: Some(crate::damage_context::SourceAttackType::NORMAL),
                    calc: false,
                    skip: true,
                    unhurtable: false,
                    ignore_for_sp: false,
                });
            } else if p.scale != Fp::ZERO {
                let scale = if let Kind::Melee { splash, .. } = &p.kind {
                    if cast.primary != Some(u) {
                        p.scale.mul(*splash)
                    } else {
                        p.scale
                    }
                } else {
                    p.scale
                };
                self.deal_normal_damage_ex(
                    owner,
                    u,
                    self.world.stats[owner as usize].atk.mul(scale),
                    p.dtype,
                    Fp::ZERO,
                    Fp::ZERO,
                    false,
                );
            }
            if p.element != 0 && p.ep_ratio != Fp::ZERO && self.extra_alive(u) {
                self.element_damage(owner, u, p.element, p.ep_ratio);
            }
            for (index, &spec) in specs.iter().take(p.active.len()).enumerate() {
                if self.extra_alive(u) {
                    if let Some(id) = self.add_buff(spec, u, Some(owner)) {
                        // [STUB LassoProjectile] Permanent link controls belong
                        // to this link, and release on natural end/interrupt.
                        if matches!(p.kind,Kind::Lasso{..}|Kind::LinkDamage{..}|Kind::LinkBuff{..}) && p.active[index].life.is_none() && !cast.held.contains(&id){cast.held.push(id);}

                        if let Some(h) = &p.hitrate {
                            if p.active[index].key == h.key {
                                self.enemy_casting_extras
                                    .hitrate
                                    .insert(id, (h.physical, h.magical));
                            }
                        }
                    }
                }
            }
            if !matches!(p.kind, Kind::OwnerBuff) {
                self.ability_cast_target_event(owner, u, cast.primary);
            }
            self.run_list(
                &Ctx {
                    source: Some(owner),
                    target: Some(u),
                    main_target: cast.primary,
                    tile: Some(World::cell_of(self.world.pos[u as usize])),
                    ..Default::default()
                },
                &p.actions,
            );
        }
        if epoch != self.node_refusal_epoch {
            Err("extra attack/active payload refused".into())
        } else {
            Ok(())
        }
    }
    fn extra_boost(&mut self, owner: Uid, cast: &mut Cast) -> Result<(), String> {
        let Kind::Beam { boost, .. } = &cast.plan.kind else {
            return Ok(());
        };
        cast.boost_value =
            (cast.boost_value + boost.step).min(boost.ladder.mul(Fp::from_int(cast.soul_count)));
        if let Some(id) = cast.boost_id.take() {
            if !self.buffs.insts[id as usize].finished {
                self.remove_buff(id, "literal_beam_boost_update");
            }
        }
        let spec = BuffSpec::simple(
            boost.key.clone(),
            SourceKind::EnemyTalent,
            None,
            vec![(Attr::Atk, FormulaItem::Multiplier, cast.boost_value)],
        );
        let spec = self.buffs.register(spec);
        cast.boost_id = self.add_buff(spec, owner, Some(owner));
        Ok(())
    }
    fn extra_pulse(&mut self, owner: Uid, cast: &mut Cast) -> Result<(), String> {
        if !cast.owner_during_started {
            self.extra_during(owner, cast, 4)?;
            cast.owner_during_started = true;
        }
        let before = self.refused.clone();
        if !(matches!(
            cast.plan.kind,
            Kind::Lasso { .. } | Kind::LinkDamage { .. } | Kind::LinkBuff { .. }
        ) && cast.step > 0)
            && !self.enemy_casting_payload_event(owner, &cast.plan.path, 4)
        {
            return Err(format!(
                "extra real spell event4 refused: {:?}",
                self.refused.difference(&before).collect::<Vec<_>>()
            ));
        }
        if self
            .enemy_casting_extras
            .generations
            .get(&(owner, cast.plan.path.clone()))
            != Some(&cast.id)
        {
            return Ok(());
        }
        match &cast.plan.kind {
            Kind::Melee { .. } => {
                let targets = self.extra_selection(owner, cast);
                self.extra_damage_and_active(owner, cast, &targets)?;
            }
            Kind::Channel => {
                let targets = if cast.plan.reselect {
                    self.extra_selection(owner, cast)
                } else {
                    cast.inputs
                        .iter()
                        .copied()
                        .filter(|&u| self.extra_alive(u))
                        .collect()
                };
                self.extra_damage_and_active(owner, cast, &targets)?;
                if let Some(scale) = cast.plan.global_magic {
                    for u in self.extra_opponents(owner) {
                        if !targets.contains(&u) {
                            self.deal_normal_damage_ex(
                                owner,
                                u,
                                self.world.stats[owner as usize].atk.mul(scale),
                                DamageType::Magical,
                                Fp::ZERO,
                                Fp::ZERO,
                                false,
                            );
                        }
                    }
                }
            }
            Kind::Lasso { .. } | Kind::LinkDamage { .. } | Kind::LinkBuff { .. } => {
                let targets = cast
                    .primary
                    .filter(|&u| self.extra_alive(u))
                    .into_iter()
                    .collect::<Vec<_>>();
                self.extra_damage_and_active(owner, cast, &targets)?;
            }
            Kind::Beam { .. } => {
                if cast.soul_count <= 0 {
                    return Ok(());
                }
                let pos = self.world.pos[owner as usize];
                let dir = if cast.axis {
                    (Fp::ONE, Fp::ZERO)
                } else {
                    (Fp::ZERO, Fp::ONE)
                };
                // Original LaserHitBehaviour width=0.649999976, HarpoonMovement1000:
                // the chosen authored opposite projectile pair crosses the entire line.
                let length = Fp::from_int((self.level.width + self.level.height) as i64);
                let mut targets = vec![];
                for u in self.extra_opponents(owner) {
                    let p = self.world.pos[u as usize];
                    if super::projectile::segment_hit(
                        pos,
                        dir,
                        length,
                        p,
                        Fp::from_data(0.6499999761581421 / 2.),
                    )
                    .is_some()
                        || super::projectile::segment_hit(
                            pos,
                            (-dir.0, -dir.1),
                            length,
                            p,
                            Fp::from_data(0.6499999761581421 / 2.),
                        )
                        .is_some()
                    {
                        targets.push(u);
                    }
                }
                self.extra_damage_and_active(owner, cast, &targets)?;
            }
            Kind::Column => {
                // start's locked input column survives target withdrawal/movement.
                let col = cast.step;
                let row = self.level.height
                    - 1
                    - ((cast.next - cast.start - cast.plan.pre)
                        .div(cast.plan.period)
                        .floor_int() as i32);
                if row >= 0 {
                    let cell = Cell { row, col };
                    if self.level.tile(cell).is_some() {
                        self.enemy_casting_extra_set_tile_side(cell, true)?;
                        let units = self
                            .extra_opponents(owner)
                            .into_iter()
                            .filter(|&u| World::cell_of(self.world.pos[u as usize]) == cell)
                            .collect::<Vec<_>>();
                        self.extra_damage_and_active(owner, cast, &units)?;
                    }
                }
            }
            Kind::SteamBurst { buff, range_id } => {
                let range = self
                    .range_grids
                    .get(range_id)
                    .cloned()
                    .or_else(|| crate::replacement::fixed_grid(range_id).cloned())
                    .ok_or_else(|| {
                        format!("steam burst original range_table grid not loaded: {range_id}")
                    })?;
                let col = self.level.width - 1 - cast.step;
                let mut cells=Vec::new();
                for row in 0..self.level.height {
                    if self.act27_tile_side(Cell{row,col})?==Some(crate::faction_tiles::TileSide::Enemy){cells.push((row,col));}
                }
                let spec = self.buffs.register(super::components::spec_of(
                    buff,
                    SourceKind::EnemyTalent,
                    &mut self.programs,
                ));
                self.has_programs = !self.programs.is_empty();
                let epoch = self.node_refusal_epoch;
                for (row, col) in cells {
                    self.act27_paint(Cell{row,col},crate::faction_tiles::TileSide::None)?;
                    for u in self.extra_opponents(owner) {
                        let c = World::cell_of(self.world.pos[u as usize]);
                        if range.contains(&(c.row - row, c.col - col)) {
                            self.add_buff(spec, u, Some(owner));
                        }
                    }
                }
                if epoch != self.node_refusal_epoch {
                    return Err("steam burst tile payload refused".into());
                }
            }
            Kind::OwnerBuff => {
                let specs = self.extra_specs(owner, &cast.plan);
                for &spec in specs.iter().take(cast.plan.active.len()) {
                    self.add_buff(spec, owner, Some(owner));
                }
            }
            Kind::AttachedArea(area) => {
                let target = cast
                    .primary
                    .ok_or("attached projectile has no input position")?;
                let centre = World::cell_of(self.world.pos[target as usize]);
                let mut extra=area.extra.clone().map(crate::projectile_stop_buffs::State::new);
                if let Some(state)=&mut extra {self.projectile_controller_event(state,Some(owner),Some(target),crate::projectile_stop_buffs::Event::Reached);}
                // [STUB AttachToTarget] This movement's immediate-reach,
                // keepUpdate=false and followTarget=false retain the launch
                // position even after the original target moves or dies.
                self.enemy_casting_extras.attached.push(
                    crate::enemy_casting_extra::AttachedField {
                        extra,
                        owner,
                        cast: cast.clone(),
                        centre,
                        next: cast.next + area.first,
                        end: area.life.map(|life|cast.next+life),
                        position:self.world.pos[target as usize],
                        hits: Default::default(),
                        count: 0,
                    },
                );
            }
        }
        Ok(())
    }
    pub(crate) fn enemy_casting_extra_tick(&mut self, owner: Uid) -> Result<bool, String> {
        let keys = self
            .enemy_casting_extras
            .casts
            .keys()
            .filter(|(u, _)| *u == owner)
            .cloned()
            .collect::<Vec<_>>();
        for key in keys {
            let Some(mut cast) = self.enemy_casting_extras.casts.remove(&key) else {
                continue;
            };
            if !self.extra_alive(owner) {
                self.extra_clear(&mut cast)?;
                self.enemy_casting_extras.generations.remove(&key);
                continue;
            }
            if let Kind::Lasso { silenceable, .. }
            | Kind::LinkDamage { silenceable, .. }
            | Kind::LinkBuff { silenceable, .. } = cast.plan.kind
            {
                if cast.primary.is_none_or(|u| !self.extra_alive(u))
                    || silenceable
                        && self.world.abnormal[owner as usize] & crate::buff::ABN_SILENCED != 0
                {
                    self.extra_clear(&mut cast)?;
                    self.enemy_casting_extras.generations.remove(&key);
                    self.enemy_casting_interrupt(owner, Some(&cast.plan.path));
                    continue;
                }
            }
            if cast.plan.global_magic.is_some()
                && cast.primary.is_some_and(|u| !self.extra_alive(u))
            {
                cast.primary = self
                    .extra_opponents(owner)
                    .into_iter()
                    .max_by_key(|&u| self.world.stats[u as usize].max_hp);
                self.payload_retarget_managed(owner,cast.primary);
                // The original during template consumes this existing counter before
                // extending. A missing counter is not invented as an available charge.
                let charge = self.buffs.by_owner[owner as usize]
                    .iter()
                    .copied()
                    .find(|&id| {
                        let b = &self.buffs.insts[id as usize];
                        !b.finished
                            && b.stack > 0
                            && self.buffs.specs[b.spec as usize].key == "enemy_shchmr_reborn_time"
                    });
                if let Some(id) = charge {
                    self.dec_stack_or_finish(id, 1, "literal_global_target_lost");
                    cast.end += cast.plan.extension.unwrap() + Fp::ONE;
                }
            }
            let payload_end=if matches!(cast.plan.kind,Kind::Lasso{..}|Kind::LinkDamage{..}|Kind::LinkBuff{..}){cast.start+cast.plan.duration}else{cast.end};
            while cast.next <= self.play_time
                && (cast.next < payload_end
                    || cast.plan.duration == Fp::ZERO && cast.step == 0
                    || matches!(&cast.plan.kind,Kind::AttachedArea(a) if a.reach_only)
                        && cast.next == cast.end
                        && cast.step == 0)
            {
                while matches!(cast.plan.kind, Kind::Beam { .. }) && cast.boost_next <= cast.next {
                    self.extra_boost(owner, &mut cast)?;
                    cast.boost_next += Fp::ONE;
                }
                if let Err(error) = self.extra_pulse(owner, &mut cast) {
                    self.extra_clear(&mut cast)?;
                    if self.enemy_casting_extras.generations.get(&key) == Some(&cast.id) {
                        self.enemy_casting_extras.generations.remove(&key);
                    }
                    return Err(error);
                }
                if self.enemy_casting_extras.generations.get(&key) != Some(&cast.id)
                    || !self.extra_alive(owner)
                {
                    break;
                }
                if !matches!(cast.plan.kind, Kind::Column) {
                    cast.step += 1;
                }
                if let Kind::Melee { times, .. } = &cast.plan.kind {
                    cast.next = times
                        .get(cast.step as usize)
                        .map(|t| cast.start + *t)
                        .unwrap_or(cast.end + Fp::ONE);
                    continue;
                }
                if matches!(cast.plan.kind, Kind::OwnerBuff | Kind::AttachedArea(_))
                    || cast.plan.duration == Fp::ZERO
                        && !matches!(cast.plan.kind, Kind::Column | Kind::SteamBurst { .. })
                {
                    cast.next = cast.end + Fp::ONE;
                    break;
                }
                cast.next += cast.plan.period;
                if matches!(cast.plan.kind, Kind::Column)
                    && cast.next
                        >= cast.start
                            + cast.plan.pre
                            + cast.plan.period.mul(Fp::from_int(self.level.height as i64))
                {
                    cast.next = cast.end + Fp::ONE;
                    break;
                }
                if matches!(cast.plan.kind, Kind::SteamBurst { .. })
                    && cast.step >= self.level.width
                {
                    cast.next = cast.end + Fp::ONE;
                    break;
                }
            }
            if self.enemy_casting_extras.generations.get(&key) != Some(&cast.id)
                || !self.extra_alive(owner)
            {
                self.extra_clear(&mut cast)?;
                continue;
            }
            // [STUB LassoProjectile] Link control ends with hit_duration;
            // the owner's recovery animation must not extend target control.
            if self.play_time>=payload_end && matches!(cast.plan.kind,Kind::Lasso{..}|Kind::LinkDamage{..}|Kind::LinkBuff{..}) {
                for id in std::mem::take(&mut cast.held){if !self.buffs.insts[id as usize].finished{self.remove_buff(id,"literal_link_duration_end");}}
            }
            if self.play_time >= cast.end {
                let before = self.refused.clone();
                if !self.enemy_casting_payload_event(owner, &cast.plan.path, 5) {
                    self.extra_clear(&mut cast)?;
                    return Err(format!(
                        "extra real natural finish event5 refused: {:?}",
                        self.refused.difference(&before).collect::<Vec<_>>()
                    ));
                }
                self.extra_during_finish(&mut cast, 5, false)?;
                self.extra_clear(&mut cast)?;
                if self.enemy_casting_extras.generations.get(&key) == Some(&cast.id) {
                    self.enemy_casting_extras.generations.remove(&key);
                }
            } else {
                self.enemy_casting_extras.casts.insert(key, cast);
            }
        }
        self.enemy_casting_extras.hitrate.retain(|id, _| {
            self.buffs
                .insts
                .get(*id as usize)
                .is_some_and(|b| !b.finished)
        });
        self.extra_attached_tick(owner)?;
        Ok(self
            .enemy_casting_extras
            .casts
            .keys()
            .any(|(u, _)| *u == owner))
    }
    fn extra_clear(&mut self, cast: &mut Cast) -> Result<(), String> {
        self.extra_during_finish(cast, 3, true)?;
        let epoch = self.node_refusal_epoch;
        for id in std::mem::take(&mut cast.held)
            .into_iter()
            .chain(cast.boost_id.take())
        {
            if self
                .buffs
                .insts
                .get(id as usize)
                .is_some_and(|b| !b.finished)
            {
                self.remove_buff(id, "literal_extra_cast_end");
            }
        }
        if self.node_refusal_epoch != epoch {
            Err("extra cast finish payload refused".into())
        } else {
            Ok(())
        }
    }
    fn extra_during_finish(
        &mut self,
        cast: &mut Cast,
        event: i64,
        cast_end: bool,
    ) -> Result<(), String> {
        let epoch = self.node_refusal_epoch;
        for (end, force, id) in std::mem::take(&mut cast.during_held) {
            if end == event || cast_end && force {
                if self
                    .buffs
                    .insts
                    .get(id as usize)
                    .is_some_and(|b| !b.finished)
                {
                    self.remove_buff(id, "literal_extra_owner_during_end");
                }
            } else {
                cast.during_held.push((end, force, id));
            }
        }
        if self.node_refusal_epoch != epoch {
            Err("extra owner-during end event refused".into())
        } else {
            Ok(())
        }
    }
    pub(crate) fn enemy_casting_extra_end(
        &mut self,
        owner: Uid,
        path: Option<&str>,
    ) -> Result<(), String> {
        for mut a in std::mem::take(&mut self.enemy_casting_extras.attached) {
            let keep=a.owner != owner
                || path.is_none() && matches!(&a.cast.plan.kind,Kind::AttachedArea(s) if !s.stop_source_invalid)
                || path.is_some_and(|p| {
                    a.cast.plan.path != p && !a.cast.plan.path.starts_with(&format!("{p}/"))
                })
                || path.is_some()
                    && matches!(&a.cast.plan.kind,Kind::AttachedArea(s) if s.keep_on_cast_end);
            if keep {self.enemy_casting_extras.attached.push(a);}
            else if let Some(state)=&mut a.extra {self.projectile_controller_event(state,Some(a.owner),a.cast.primary,crate::projectile_stop_buffs::Event::Stopped{eliminated:false});}
        }
        self.enemy_casting_extras.generations.retain(|(u, p), _| {
            !(*u == owner && path.is_none_or(|s| p == s || p.starts_with(&format!("{s}/"))))
        });
        let keys = self
            .enemy_casting_extras
            .casts
            .keys()
            .filter(|(u, p)| {
                *u == owner && path.is_none_or(|s| p == s || p.starts_with(&format!("{s}/")))
            })
            .cloned()
            .collect::<Vec<_>>();
        for key in keys {
            if let Some(mut c) = self.enemy_casting_extras.casts.remove(&key) {
                self.extra_clear(&mut c)?;
            }
        }
        Ok(())
    }
    pub(crate) fn extra_attached_tick(&mut self, owner: Uid) -> Result<(), String> {
        let pending = std::mem::take(&mut self.enemy_casting_extras.attached);
        for mut field in pending {
            if field.owner != owner {
                self.enemy_casting_extras.attached.push(field);
                continue;
            }
            let Kind::AttachedArea(area) = &field.cast.plan.kind else {
                unreachable!("attached field kind")
            };
            let area = area.clone();
            if area.stop_source_invalid && !self.extra_alive(owner) {
                if let Some(state)=&mut field.extra {self.projectile_controller_event(state,Some(owner),field.cast.primary,crate::projectile_stop_buffs::Event::Stopped{eliminated:false});}
                continue;
            }
            while field.next <= self.play_time
                && field.end.is_none_or(|end|field.next<end)
                && field.count < area.max_hits
            {
                let excluded = self
                    .world
                    .registered_units
                    .iter()
                    .copied()
                    .filter(|&u| {
                        let cell = World::cell_of(self.world.pos[u as usize]);
                        let outside=if let Some(radius)=area.radius {
                            crate::route::distance(self.world.pos[u as usize],field.position)>radius
                        }else{!area.grid.contains(&(cell.row-field.centre.row,cell.col-field.centre.col))};
                        outside
                            || field
                                .hits
                                .get(&u)
                                .is_some_and(|t| *t < Fp::ZERO || *t > field.next)
                    })
                    .collect::<Vec<_>>();
                // Exclude the fixed projectile footprint before the normal
                // selector's ordering, cap and max-target count are applied.
                let mut targets =
                    self.find_selector_targets_rng(owner, owner, &area.selector, &excluded)?;
                targets.truncate(area.max_hits - field.count);
                self.extra_damage_and_active(owner, &mut field.cast, &targets)?;
                for u in targets {
                    field.hits.insert(
                        u,
                        if area.keep_hit_time < Fp::ZERO {
                            area.keep_hit_time
                        } else {
                            field.next + area.keep_hit_time
                        },
                    );
                    field.count += 1;
                }
                field.next += area.interval;
                if area.reach_only {
                    field.end = Some(field.next);
                    break;
                }
            }
            if !area.reach_only && field.end.is_none_or(|end|self.play_time<end) && field.count < area.max_hits {
                self.enemy_casting_extras.attached.push(field);
            } else if let Some(state)=&mut field.extra {
                self.projectile_controller_event(state,Some(owner),field.cast.primary,crate::projectile_stop_buffs::Event::Stopped{eliminated:false});
            }
        }
        Ok(())
    }
    /// Ordinary native Act27sideModifyTileCachedSideType may call this too;
    /// explosions consume the same real steam tiles produced by the ray.
    pub(crate) fn enemy_casting_extra_set_tile_side(
        &mut self,
        cell: Cell,
        enemy: bool,
    ) -> Result<bool, String> {
        if self.level.tile(cell).is_none() {
            return Ok(false);
        }
        self.act27_paint(cell,if enemy {crate::faction_tiles::TileSide::Enemy}else{crate::faction_tiles::TileSide::None})
    }
    pub(crate) fn enemy_casting_extra_can_hit(&mut self, source: Uid, dtype: DamageType) -> bool {
        if !matches!(dtype, DamageType::Physical | DamageType::Magical) {
            return true;
        }
        let mut chance = Fp::ONE;
        for (id, (physical, magical)) in &self.enemy_casting_extras.hitrate {
            let Some(b) = self.buffs.insts.get(*id as usize) else {
                continue;
            };
            if !b.finished && b.enabled && b.owner == source {
                chance = chance.mul(crate::attributes::process_final_scaler(
                    if dtype == DamageType::Physical {
                        *physical
                    } else {
                        *magical
                    },
                ));
            }
        }
        chance >= Fp::ONE || self.roll(chance.max(Fp::ZERO))
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{AttrSet, N_ATTR},
        enemy_casting_extra::compile,
        event::{NullSink, Side},
    };
    fn attrs() -> AttrSet {
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::Atk.idx()] = Fp::from_int(100);
        raw[Attr::MaxHp.idx()] = Fp::from_int(10000);
        raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
        raw[Attr::BaseAttackTime.idx()] = Fp::ONE;
        AttrSet::new(raw)
    }
    fn field() -> (Battle<NullSink>, Uid, Uid) {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        let owner = b.world.spawn(Side::Enemy, 1, (Fp::ZERO, Fp::ONE), attrs());
        let target = b
            .world
            .spawn(Side::Ally, 1, (Fp::from_int(3), Fp::ONE), attrs());
        b.buffs.ensure_owner(owner);
        b.buffs.ensure_owner(target);
        (b, owner, target)
    }
    #[test]
    // TEXT enemy_1273_stmgun Cannon "每次对范围内当前生命比例最高的单位造成法术伤害": actual attached projectile fixes its footprint, reselects every.5s, delivers the original.55 magical Buff and stops after ten hits.
    fn attached_shell_uses_fixed_ground_and_real_selector_and_damage_buff() {
        let (mut b, owner, target) = field();
        let high = b
            .world
            .spawn(Side::Ally, 1, b.world.pos[target as usize], attrs());
        let low = b
            .world
            .spawn(Side::Ally, 1, b.world.pos[target as usize], attrs());
        b.buffs.ensure_owner(high);
        b.buffs.ensure_owner(low);
        b.world.hp[low as usize] = Fp::from_int(9000);
        let plan = compile(
            "enemy_1273_stmgun",
            "enemy_1273_stmgun/Skills/Cannon",
            &|k| match k {
                "atk_scale" => Some(0.55),
                _ => None,
            },
        )
        .unwrap();
        let Kind::AttachedArea(area) = &plan.kind else {
            panic!("attached area")
        };
        assert_eq!(area.life, Some(Fp::from_int(6)));
        assert_eq!(area.interval, Fp::from_data(0.5));
        assert_eq!(area.max_hits, 10);
        assert_eq!(plan.scale, Fp::ZERO);
        let launch = plan.first;
        b.enemy_casting_extra_start(owner, Arc::new(plan), &[target])
            .unwrap();
        b.play_time = launch;
        b.enemy_casting_extra_tick(owner).unwrap();
        assert_eq!(b.enemy_casting_extras.attached.len(), 1);
        b.world.pos[target as usize] = (Fp::from_int(7), Fp::ONE);
        b.play_time = launch + Fp::from_data(0.49);
        b.enemy_casting_extra_tick(owner).unwrap();
        assert!(!b.buffs.contains_enabled(high, "enemy_stmgun_s", None));
        b.play_time = launch + Fp::from_data(0.5);
        b.enemy_casting_extra_tick(owner).unwrap();
        assert!(b.buffs.contains_enabled(high, "enemy_stmgun_s", None));
        assert!(!b.buffs.contains_enabled(low, "enemy_stmgun_s", None));
        for _ in 0..12 {
            b.play_time += b.dt;
            b.tick_buffs(high);
        }
        assert!(
            (b.world.hp[high as usize].to_f64() - 9945.).abs() < 0.001,
            "hp={:?}, refused={:?}",
            b.world.hp[high as usize],
            b.refused
        );
        assert_eq!(b.world.hp[target as usize], Fp::from_int(10000));
        b.play_time = launch + Fp::from_int(5);
        b.enemy_casting_extra_tick(owner).unwrap();
        assert!(
            b.enemy_casting_extras.attached.is_empty(),
            "the real ten-hit budget is consumed"
        );
        assert!(b.refused.is_empty(), "{:?}", b.refused);
    }
    #[test]
    // TEXT enemy_1184_cadkgt ChargeAttack "蓄力一段时间后对目标周围所有单位造成法术伤害": the real reach-only selector emits once after seven seconds, with the authored 2.5 scale and no trace duplicate.
    fn charged_reach_area_waits_then_hits_all_eligible_targets_once() {
        let (mut b, owner, target) = field();
        let near = b
            .world
            .spawn(Side::Ally, 1, b.world.pos[target as usize], attrs());
        let far = b
            .world
            .spawn(Side::Ally, 1, (Fp::from_int(7), Fp::ONE), attrs());
        b.buffs.ensure_owner(near);
        b.buffs.ensure_owner(far);
        let p = compile(
            "enemy_1184_cadkgt",
            "enemy_1184_cadkgt/Skill/ChargeAttack",
            &|k| match k {
                "duration" => Some(7.),
                "atk_scale" => Some(2.5),
                "range_radius" => Some(2.2),
                _ => None,
            },
        )
        .unwrap();
        assert_eq!(p.first, Fp::from_int(7));
        let Kind::AttachedArea(a) = &p.kind else {
            panic!("reach area")
        };
        assert!(a.reach_only);
        assert_eq!(a.max_hits, usize::MAX);
        assert_eq!(a.life, Some(Fp::from_int(10)));
        b.enemy_casting_extra_start(owner, Arc::new(p), &[target])
            .unwrap();
        b.play_time = Fp::from_data(6.99);
        b.enemy_casting_extra_tick(owner).unwrap();
        assert_eq!(b.world.hp[target as usize], Fp::from_int(10000));
        b.play_time = Fp::from_int(7);
        b.enemy_casting_extra_tick(owner).unwrap();
        assert!((b.world.hp[target as usize] - Fp::from_int(9750)).abs() < Fp::from_data(0.0001));
        assert!((b.world.hp[near as usize] - Fp::from_int(9750)).abs() < Fp::from_data(0.0001));
        assert_eq!(b.world.hp[far as usize], Fp::from_int(10000));
        b.play_time = Fp::from_int(8);
        b.enemy_casting_extra_tick(owner).unwrap();
        assert!((b.world.hp[target as usize] - Fp::from_int(9750)).abs() < Fp::from_data(0.0001));
        assert!(b.enemy_casting_extras.attached.is_empty());
        assert!(b.refused.is_empty(), "{:?}", b.refused);
    }
    #[test]
    // TEXT enemy_10034_cnvsax fire "技能期间持续造成法术伤害和灼燃损伤": real speed10 links only its input target,.5s blackboard damage cadence, finite10.6s owner lifetime and interruption/silence cleanup.
    fn lasso_channel_flies_then_pulses_real_damage_and_burning_until_stopped() {
        let (mut b, owner, target) = field();
        // Source blackboard scalars pass through native f32 before the FP
        // damage pipeline; compare their actual values within 0.0001 HP.
        let near = |actual: Fp, expected: f64| {
            assert!(
                (actual.to_f64() - expected).abs() < 0.0001,
                "{actual:?} != {expected}"
            )
        };
        let other = b
            .world
            .spawn(Side::Ally, 1, b.world.pos[target as usize], attrs());
        b.buffs.ensure_owner(other);
        let plan = compile(
            "enemy_10034_cnvsax",
            "enemy_10034_cnvsax/Modes/Attack/Body/Skills/fire",
            &|k| match k {
                "atk_scale" => Some(0.2),
                "ep_damage_ratio" => Some(0.1),
                "hit_interval" => Some(0.5),
                "enemy_cnvsax[cd].duration" => Some(10.6),
                "enemy_cnvsax[cd].cooldown" => Some(10.),
                "enemy_cnvsax[cd].interval" => Some(6.),
                _ => None,
            },
        )
        .unwrap();
        assert!(matches!(plan.kind,Kind::Lasso{speed,..}if speed==Fp::from_int(10)));
        assert_eq!(plan.duration, Fp::from_data(10.6));
        b.enemy_casting_extra_start(owner, Arc::new(plan.clone()), &[target])
            .unwrap();
        let first = b.enemy_casting_extras.casts[&(owner, plan.path.clone())].next;
        b.play_time = first - Fp::from_data(0.001);
        b.enemy_casting_extra_tick(owner).unwrap();
        assert_eq!(b.world.hp[target as usize], Fp::from_int(10000));
        b.play_time = first;
        b.enemy_casting_extra_tick(owner).unwrap();
        near(b.world.hp[target as usize], 9980.);
        near(b.world.element[target as usize].bar[3], 10.);
        b.play_time = first + Fp::from_data(0.5);
        b.enemy_casting_extra_tick(owner).unwrap();
        near(b.world.hp[target as usize], 9960.);
        assert_eq!(b.world.hp[other as usize], Fp::from_int(10000));
        b.world.abnormal[owner as usize] |= crate::buff::ABN_SILENCED;
        b.play_time += Fp::ONE;
        b.enemy_casting_extra_tick(owner).unwrap();
        assert!(b.enemy_casting_extras.casts.is_empty());
        near(b.world.hp[target as usize], 9960.);
        b.world.abnormal[owner as usize] &= !crate::buff::ABN_SILENCED;
        b.enemy_casting_extra_start(owner, Arc::new(plan.clone()), &[target])
            .unwrap();
        b.enemy_casting_extra_end(owner, Some(&plan.path)).unwrap();
        assert!(b.enemy_casting_extras.casts.is_empty());
        b.enemy_casting_extra_start(owner, Arc::new(plan), &[target])
            .unwrap();
        b.play_time += Fp::from_int(11);
        b.enemy_casting_extra_tick(owner).unwrap();
        assert!(b.enemy_casting_extras.casts.is_empty());
        assert!(b.refused.is_empty(), "{:?}", b.refused);
    }
    #[test]
    // TEXT enemy_muwiz LockDamage / enemy_dwlock LineAttack "锁定目标持续造成法术伤害": source link lifetimes7/8, speed10/8 and native keepAlreadyHitTime1 drive only the locked target, without requiring a damage-only hit_interval key.
    fn finite_damage_links_use_their_actual_life_and_rehit_fields(){
        for (prefab,path,life,speed) in [
            ("enemy_10210_muwiz","enemy_10210_muwiz/Skills/LockDamage",7.,10.),
            ("enemy_1275_dwlock","enemy_1275_dwlock/Skills/DeathEye/LineAttack",8.,8.),
        ]{
            let (mut b,owner,target)=field();
            let other=b.world.spawn(Side::Ally,1,b.world.pos[target as usize],attrs());b.buffs.ensure_owner(other);
            let plan=compile(prefab,path,&|k|match k{"atk_scale"=>Some(0.4),"hit_duration"|"projectile_life_time"=>Some(life),_=>None}).unwrap();
            assert!(matches!(plan.kind,Kind::LinkDamage{speed:s,..}if s==Fp::from_data(speed)));assert_eq!(plan.period,Fp::ONE);assert_eq!(plan.duration,Fp::from_data(life));
            b.enemy_casting_extra_start(owner,Arc::new(plan.clone()),&[target]).unwrap();
            let first=b.enemy_casting_extras.casts[&(owner,path.to_string())].next;
            b.play_time=first-Fp::from_data(0.001);b.enemy_casting_extra_tick(owner).unwrap();assert_eq!(b.world.hp[target as usize],Fp::from_int(10000));
            b.play_time=first;b.enemy_casting_extra_tick(owner).unwrap();assert!((b.world.hp[target as usize].to_f64()-9960.).abs()<0.0001);
            b.play_time=first+Fp::ONE;b.enemy_casting_extra_tick(owner).unwrap();assert!((b.world.hp[target as usize].to_f64()-9920.).abs()<0.0001);assert_eq!(b.world.hp[other as usize],Fp::from_int(10000));
            b.play_time=Fp::from_data(life);b.enemy_casting_extra_tick(owner).unwrap();let at_end=b.world.hp[target as usize];
            b.play_time+=Fp::ONE;b.enemy_casting_extra_tick(owner).unwrap();assert_eq!(b.world.hp[target as usize],at_end);assert!(b.enemy_casting_extras.casts.is_empty());assert!(b.refused.is_empty(),"{:?}",b.refused);
        }
    }
    #[test]
    // TEXT enemy_1250_lyengs Charge "持续为未激活的R系列动力装甲恢复生命值": zero-damage link delivers the original 5%-max-HP Buff on the supplied same-side target once per source rehit period, for10s.
    fn restorative_link_runs_the_original_hp_buff_without_damage_packets(){
        let (mut b,owner,opponent)=field();
        let patient=b.world.spawn(Side::Enemy,1,(Fp::from_int(3),Fp::ONE),attrs());b.buffs.ensure_owner(patient);b.world.hp[patient as usize]=Fp::from_int(5000);
        let plan=compile("enemy_1250_lyengs","enemy_1250_lyengs/Skills/Charge",&|k|match k{"hit_duration"=>Some(10.),"hp_ratio"=>Some(0.05),_=>None}).unwrap();
        assert!(matches!(plan.kind,Kind::LinkBuff{..}));assert_eq!(plan.scale,Fp::ZERO);assert_eq!(plan.duration,Fp::from_int(10));assert_eq!(plan.period,Fp::ONE);assert_eq!(plan.active[0].key,"lyengs[modify_hp]");
        b.enemy_casting_extra_start(owner,Arc::new(plan.clone()),&[patient]).unwrap();
        let first=b.enemy_casting_extras.casts[&(owner,plan.path.clone())].next;
        b.play_time=first;b.enemy_casting_extra_tick(owner).unwrap();assert!((b.world.hp[patient as usize].to_f64()-5500.).abs()<0.0001);assert_eq!(b.world.hp[opponent as usize],Fp::from_int(10000));
        b.play_time+=Fp::ONE;b.enemy_casting_extra_tick(owner).unwrap();assert!((b.world.hp[patient as usize].to_f64()-6000.).abs()<0.0001);assert!(b.buffs.contains_enabled(patient,"lyengs[charge_effect]",None));
        b.enemy_casting_extra_end(owner,Some(&plan.path)).unwrap();let hp=b.world.hp[patient as usize];b.play_time+=Fp::from_int(12);b.enemy_casting_extra_tick(owner).unwrap();assert_eq!(b.world.hp[patient as usize],hp);assert!(b.enemy_casting_extras.casts.is_empty());assert!(b.refused.is_empty(),"{:?}",b.refused);
    }
    #[test]
    // TEXT enemy_1275_dwlock ChargeAttack "释放完成时造成群体凋亡损伤": the source's explicit zero cooldown emits one reach-only x-5 area,2.2xATK necrosis and no extra zero-scale magical packet.
    fn death_eye_completion_emits_one_real_necrosis_area(){
        let (mut b,owner,target)=field();let near=b.world.spawn(Side::Ally,1,b.world.pos[target as usize],attrs());let outside=b.world.spawn(Side::Ally,1,(Fp::from_int(7),Fp::ONE),attrs());b.buffs.ensure_owner(near);b.buffs.ensure_owner(outside);
        let p=compile("enemy_1275_dwlock","enemy_1275_dwlock/Skills/DeathEye/ChargeAttack",&|k|match k{"atk_scale"=>Some(0.4),"ep_damage_ratio"=>Some(2.2),"hit_duration"=>Some(8.),_=>None}).unwrap();assert_eq!(p.first,Fp::ZERO);assert_eq!(p.scale,Fp::ZERO);
        b.enemy_casting_extra_start(owner,Arc::new(p),&[target]).unwrap();
        assert!((b.world.element[target as usize].bar[4].to_f64()-220.).abs()<0.0001);assert!((b.world.element[near as usize].bar[4].to_f64()-220.).abs()<0.0001);assert_eq!(b.world.element[outside as usize].bar[4],Fp::ZERO);assert_eq!(b.world.hp[target as usize],Fp::from_int(10000));
        b.play_time+=Fp::ONE;b.enemy_casting_extra_tick(owner).unwrap();assert!((b.world.element[target as usize].bar[4].to_f64()-220.).abs()<0.0001);assert!(b.enemy_casting_extras.casts.is_empty());assert!(b.enemy_casting_extras.attached.is_empty());assert!(b.refused.is_empty(),"{:?}",b.refused);
    }
    #[test]
    // TEXT MultiMeleeAttack/BuffToOwnerDuringAbility "攻击为三连击，并造成物理溅射伤害": primary identity survives all three authored animation events.
    fn three_native_melee_events_keep_the_primary_and_scale_only_splash() {
        let (mut b, owner, target) = field();
        let other = b
            .world
            .spawn(Side::Ally, 1, (Fp::from_data(3.5), Fp::ONE), attrs());
        b.buffs.ensure_owner(other);
        let p = compile(
            "enemy_1581_mnchrs",
            "enemy_1581_mnchrs/Modes/Default/Body/Combat",
            &|k| match k {
                "atk_scale_splash" => Some(0.3),
                "range_radius" => Some(1.1),
                _ => None,
            },
        )
        .unwrap();
        let Kind::Melee { times, .. } = &p.kind else {
            panic!("melee")
        };
        assert_eq!(times.len(), 3);
        b.enemy_casting_extra_start(owner, Arc::new(p), &[target])
            .unwrap();
        b.play_time = Fp::from_int(2);
        assert!(b.enemy_casting_extra_tick(owner).unwrap());
        assert_eq!(b.world.hp[target as usize], Fp::from_int(9700));
        assert!((b.world.hp[other as usize].to_f64() - 9910.).abs() < 0.01);
        b.play_time = Fp::from_data(2.51);
        assert!(!b.enemy_casting_extra_tick(owner).unwrap());
        assert!(!b.buffs.contains_enabled(owner, "enemy_mnchrs_check", None));
    }
    #[test]
    // TEXT LrwzrdRangedAttack "消耗所有魂灵涡流…目标及其一条直线…持续法术伤害": both directions hit, source ATK grows every second and is restored on end.
    fn beam_consumes_real_souls_hits_both_sides_and_cleans_its_boost_uid() {
        let (mut b, owner, target) = field();
        b.world.pos[owner as usize] = (Fp::from_int(3), Fp::ONE);
        b.world.pos[target as usize] = (Fp::from_int(5), Fp::ONE);
        let back = b.world.spawn(Side::Ally, 1, (Fp::ONE, Fp::ONE), attrs());
        let outside = b
            .world
            .spawn(Side::Ally, 1, (Fp::from_int(5), Fp::from_int(2)), attrs());
        b.buffs.ensure_owner(back);
        b.buffs.ensure_owner(outside);
        let p = compile(
            "enemy_1429_lrwzrd",
            "enemy_1429_lrwzrd/Skill/Laser",
            &|k| match k {
                "atk_scale" => Some(0.4),
                "atk_ladder" => Some(0.25),
                "atk_step" => Some(0.4),
                _ => None,
            },
        )
        .unwrap();
        let Kind::Beam { boost, .. } = &p.kind else {
            panic!("beam")
        };
        let mut spirit = BuffSpec::simple(
            boost.soul_key.clone(),
            SourceKind::EnemyTalent,
            None,
            vec![],
        );
        spirit.override_type = crate::buff::OverrideType::Stack;
        spirit.max_stack = 3;
        let spec = b.buffs.register(spirit);
        for _ in 0..3 {
            b.add_buff(spec, owner, Some(owner));
        }
        b.enemy_casting_extra_start(owner, Arc::new(p), &[target])
            .unwrap();
        b.play_time = Fp::from_data(0.21);
        b.enemy_casting_extra_tick(owner).unwrap();
        assert!((b.world.hp[target as usize].to_f64() - 9960.).abs() < 0.01);
        assert_eq!(b.world.hp[target as usize], b.world.hp[back as usize]);
        assert_eq!(b.world.hp[outside as usize], Fp::from_int(10000));
        b.play_time = Fp::from_data(1.21);
        b.enemy_casting_extra_tick(owner).unwrap();
        assert!((b.world.stats[owner as usize].atk.to_f64() - 140.).abs() < 0.01);
        b.play_time = Fp::from_data(8.01);
        assert!(!b.enemy_casting_extra_tick(owner).unwrap());
        assert_eq!(b.world.stats[owner as usize].atk, Fp::from_int(100));
    }
    #[test]
    // TEXT RangedAttackWithExtraActions "从上至下…所有纵向地块…洋红蒸汽" then "从右至左依次引爆所有洋红蒸汽" use one shared tile set.
    fn column_locks_real_tile_column_and_burst_consumes_its_steam() {
        let (mut b, owner, target) = field();
        b.act27_test_init();
        b.range_grids.insert(
            "x-5".into(),
            crate::c10e_tests::data()
                .unwrap()
                .range_grids("x-5")
                .unwrap(),
        );
        let p = compile(
            "enemy_1545_shpkg",
            "enemy_1545_shpkg/Modes/Default/Body/Skills/Ray",
            &|k| match k {
                "atk_scale" => Some(1.),
                "interval" => Some(0.25),
                _ => None,
            },
        )
        .unwrap();
        let duration = b
            .enemy_casting_extra_start(owner, Arc::new(p), &[target])
            .unwrap();
        b.world.pos[target as usize] = (Fp::from_int(6), Fp::ONE);
        b.play_time = duration;
        b.enemy_casting_extra_tick(owner).unwrap();
        assert_eq!(b.act27_test_cells().len(), b.level.height as usize);
        assert!(b.act27_test_cells()
            .keys()
            .all(|&(_, col)| col == 3));
        // TEXT Act27SideChecker "纯白水汽": white cells share the environment
        // store but are not magenta steam and must survive the magenta burst.
        b.act27_test_force_side(crate::data::Cell{row:0,col:2},1);
        b.world.pos[target as usize] = (Fp::from_int(3), Fp::ONE);
        let p = compile(
            "enemy_1545_shpkg",
            "enemy_1545_shpkg/Modes/Default/Body/Skills/Burst",
            &|k| match k {
                "atk_scale" => Some(0.5),
                "interval" => Some(1.2),
                "ep_value" => Some(250.),
                "hit_interval" => Some(1.),
                _ => None,
            },
        )
        .unwrap();
        let duration = b
            .enemy_casting_extra_start(owner, Arc::new(p), &[target])
            .unwrap();
        b.play_time += duration;
        b.enemy_casting_extra_tick(owner).unwrap();
        b.act27_test_refresh();
        assert_eq!(b.act27_test_cells().len(), 1);
        assert_eq!(b.act27_test_cells().get(&(0, 2)), Some(&1));
        assert!(b.world.hp[target as usize] < Fp::from_int(10000));
        assert!(
            b.world.element[target as usize].bar[3] > Fp::ZERO
                || b.world.element[target as usize].until[3] > b.play_time
        );
    }
    #[test]
    // TEXT ChannelingMeleeAttack "持续撕咬…物理和法术攻击命中率大幅降低": native attrs33/34 are consumed by the ordinary hit predicate while their own BuffUID lives.
    fn bite_hitrate_controls_are_live_uid_scoped_not_labels() {
        let (mut b, owner, target) = field();
        let p = compile(
            "enemy_2137_shsdgo",
            "enemy_2137_shsdgo/Skills/Jump/Channeling",
            &|k| match k {
                "duration" => Some(10.),
                "hit_interval" => Some(1.5),
                "damage_hitrate_physical" | "damage_hitrate_magical" => Some(-1.),
                "ep_damage_ratio" => Some(0.3),
                _ => None,
            },
        )
        .unwrap();
        assert_eq!(p.period, Fp::ONE);
        b.enemy_casting_extra_start(owner, Arc::new(p), &[target])
            .unwrap();
        b.enemy_casting_extra_tick(owner).unwrap();
        assert!(!b.enemy_casting_extra_can_hit(target, DamageType::Physical));
        assert!(!b.enemy_casting_extra_can_hit(target, DamageType::Magical));
        assert!(b.enemy_casting_extra_can_hit(target, DamageType::True));
        let ids = b
            .enemy_casting_extras
            .hitrate
            .keys()
            .copied()
            .collect::<Vec<_>>();
        for id in ids {
            b.remove_buff(id, "text_own_hitrate_end");
        }
        assert!(b.enemy_casting_extra_can_hit(target, DamageType::Physical));
    }
    #[test]
    // TEXT BuffToOwnerDuringAbility/MultiMeleeAttack: ordinary root event4 follows.6/1.1667/1.8333, event5 only follows natural 2.5s completion.
    fn root_owner_events_follow_real_three_hit_times_and_skip_interrupt_finish() {
        let (mut b, owner, target) = field();
        let path = "enemy_1581_mnchrs/Modes/Default/Body/Combat";
        let mut template = b.level.enemies[0].clone();
        template.prefab = "enemy_1581_mnchrs".into();
        template.talent_bb = vec![
            ("atk_scale_splash".into(), 0.3, None),
            ("range_radius".into(), 1.1, None),
        ];
        b.level.enemies[0] = template.clone();
        b.world.enemy[owner as usize] = Some(crate::world::EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 1,
            range_radius: Fp::from_data(1.1),
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        let mut core = crate::enemy_casting_buff::compile_component(&template, path).unwrap();
        let probe = |name: &str| {
            crate::component::bind_buff(&crate::prefab::buff_of(&serde_json::json!({"buffKey":name,"templateKey":"empty","overrideOnEventPriority":0,"onEventPriority":0,"lifeTimeType":2,"overrideType":1,"maxStackCnt":99,"maxValidStackCnt":-1,"attributes":{"abnormalFlags":[],"abnormalImmunes":[],"abnormalAntis":[],"abnormalCombos":[],"abnormalComboImmunes":[],"attributeModifiers":[]}})),&|_|None,true,true).unwrap().unwrap()
        };
        core.events = vec![
            (4, false, vec![probe("text_real_spell_count")]),
            (5, false, vec![probe("text_real_finish_count")]),
        ];
        let extra = core.extra.clone().unwrap();
        let core = Arc::new(core);
        b.enemy_casting_held.casts.insert(
            (owner, usize::MAX),
            crate::enemy_casting_buff::Cast {
                id: 999,
                plan: core,
                target: Some(target),
                action_state: None,
                spell_at: Fp::ZERO,
                end_at: Fp::from_data(2.5),
                spelled: false,
                remaining: 3,
                children: vec![],
            },
        );
        let count = |b: &Battle<NullSink>, key: &str| {
            b.buffs.by_owner[owner as usize]
                .iter()
                .map(|&id| &b.buffs.insts[id as usize])
                .filter(|i| !i.finished && b.buffs.specs[i.spec as usize].key == key)
                .map(|i| i.stack)
                .sum::<i32>()
        };
        b.enemy_casting_extra_start(owner, extra.clone(), &[target])
            .unwrap();
        b.play_time = Fp::from_data(0.59);
        b.enemy_casting_extra_tick(owner).unwrap();
        assert_eq!(count(&b, "text_real_spell_count"), 0);
        b.play_time = Fp::from_data(0.61);
        b.enemy_casting_extra_tick(owner).unwrap();
        assert_eq!(count(&b, "text_real_spell_count"), 1);
        b.play_time = Fp::from_data(1.2);
        b.enemy_casting_extra_tick(owner).unwrap();
        assert_eq!(count(&b, "text_real_spell_count"), 2);
        b.play_time = Fp::from_data(1.84);
        b.enemy_casting_extra_tick(owner).unwrap();
        assert_eq!(count(&b, "text_real_spell_count"), 3);
        assert_eq!(count(&b, "text_real_finish_count"), 0);
        b.play_time = Fp::from_data(2.5);
        b.enemy_casting_extra_tick(owner).unwrap();
        assert_eq!(count(&b, "text_real_finish_count"), 1);
        b.enemy_casting_extra_start(owner, extra, &[target])
            .unwrap();
        b.enemy_casting_extra_end(owner, Some(path)).unwrap();
        assert_eq!(count(&b, "text_real_finish_count"), 1);
    }
    #[test]
    // TEXT enemy_1285_sgwlf FireBottle.damage "不会消失的燃烧区域，在燃烧区域中的我方干员每秒会受到真实伤害"
    fn fire_area_stays_at_launch_position_and_survives_cast_and_source_end(){
        let(mut b,owner,target)=field();let origin=b.world.pos[target as usize];
        let near=b.world.spawn(Side::Ally,1,origin,attrs());let far=b.world.spawn(Side::Ally,1,(origin.0+Fp::from_int(2),origin.1),attrs());
        b.buffs.ensure_owner(near);b.buffs.ensure_owner(far);
        let p=compile("enemy_1285_sgwlf","enemy_1285_sgwlf/Skill/FireBottle",&|k|match k {"damage"=>Some(400.),"interval"=>Some(1.),_=>None}).unwrap();
        let Kind::AttachedArea(area)=&p.kind else{panic!("fire ground area")};assert_eq!(area.life,None);assert_eq!(area.radius,Some(Fp::from_data(1.5)));assert_eq!(area.interval,Fp::ONE);assert_eq!(p.scale,Fp::ZERO);
        let launch=p.first;b.enemy_casting_extra_start(owner,Arc::new(p),&[target]).unwrap();b.play_time=launch;b.enemy_casting_extra_tick(owner).unwrap();
        assert_eq!(b.world.hp[near as usize],Fp::from_int(9600));assert_eq!(b.world.hp[far as usize],Fp::from_int(10000));
        b.world.pos[target as usize]=(origin.0+Fp::from_int(5),origin.1);b.enemy_casting_extra_end(owner,Some("enemy_1285_sgwlf/Skill/FireBottle")).unwrap();
        b.play_time=launch+Fp::ONE;b.enemy_casting_extra_tick(owner).unwrap();assert_eq!(b.world.hp[near as usize],Fp::from_int(9200));assert_eq!(b.world.hp[target as usize],Fp::from_int(9600));
        b.world.alive[owner as usize]=false;b.enemy_casting_extra_end(owner,None).unwrap();b.play_time=launch+Fp::from_int(2);b.passive_ground_areas_tick();assert_eq!(b.world.hp[near as usize],Fp::from_int(8800));assert_eq!(b.enemy_casting_extras.attached.len(),1);
        assert!(b.refused.is_empty(),"{:?}",b.refused);
    }

}
