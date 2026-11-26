//! [STUB RangedAttackWithExtraActions] Ordinary skill, projectile and element
//! hosts. Prose supplies effect shape; ActionArray supplies events/append order.
use crate::{
    battle::Battle,
    data::DamageType,
    event::Sink,
    fp::Fp,
    prefab_ranged_extra::{Action, Kind, Plan},
    world::{Uid, World},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Default)]
pub(crate) struct Runtime {
    rockets: BTreeMap<u32, Rocket>,
    pub(super) token_plans: BTreeMap<usize, Arc<Plan>>,
    pub(super) token_cooldowns: BTreeMap<usize, Fp>,
    pub(super) token_respawn: BTreeMap<usize, Fp>,
}
struct Rocket {
    plan: Arc<Plan>,
    hit: BTreeSet<Uid>,
    wall: bool,
}
impl<S: Sink> Battle<S> {
    fn ranged_extra_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        let ti = self.world.op[owner as usize].as_ref()?.template as usize;
        self.ops[ti]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .ranged_extra
            .clone()
    }
    pub(crate) fn cast_ranged_extra(&mut self, owner: Uid, spec: u32) -> bool {
        let Some(p) = self.ranged_extra_plan(owner) else {
            return false;
        };
        if p.kind == Kind::NextAttack {
            let b = self.add_buff(spec, owner, Some(owner));
            if let Some(mut s) = self.skill_state(owner) {
                s.active = b;
                self.set_skill_state(owner, s);
            }
        } else {
            self.fire_ranged_extra(owner, p.clone());
            if p.kind == Kind::Burst {
                let tokens: Vec<_> = self
                    .live_ops
                    .iter()
                    .copied()
                    .filter_map(|t| {
                        if !self.world.alive[t as usize]
                            || self.world.unit_meta[t as usize].token_host != Some(owner)
                        {
                            return None;
                        }
                        let ti = self.world.op[t as usize].as_ref()?.template as usize;
                        Some((t, self.ranged_extra_runtime.token_plans.get(&ti)?.clone()))
                    })
                    .collect();
                for (token, plan) in tokens {
                    self.fire_ranged_extra(token, plan);
                }
            }
        }
        true
    }
    fn fire_ranged_extra(&mut self, owner: Uid, p: Arc<Plan>) {
        if p.kind == Kind::Launcher {
            let op = self.world.op[owner as usize].as_ref().unwrap();
            let (dr, dc) = super::deploy::rotate(0, 1, op.range_dir);
            let dir = (Fp::from_int(dc as i64), Fp::from_int(dr as i64));
            let pos = self.world.pos[owner as usize];
            let tpl = &self.ops[op.template as usize];
            // Text does not specify travel length: launch to the forward edge
            // of the selected skill range, stopping sooner on low -> high.
            let grid = tpl.skill_range.as_ref().unwrap_or(&tpl.range);
            let mut remaining =
                Fp::from_int(grid.iter().map(|&(_, c)| c).max().unwrap_or(1).max(1) as i64)
                    + Fp::from_data(0.5);
            remaining = remaining.min(p.speed.mul(p.lifetime));
            let mut previous = self.level.tile(op.tile).map(|t| t.height_type).unwrap_or(0);
            let mut wall = false;
            for n in 1..=(self.level.width + self.level.height) {
                let d = Fp::from_int(n as i64) - Fp::from_data(0.5);
                if d > remaining {
                    break;
                }
                let cell = crate::data::Cell {
                    row: op.tile.row + dr * n,
                    col: op.tile.col + dc * n,
                };
                let Some(tile) = self.level.tile(cell) else {
                    remaining = d;
                    break;
                };
                if previous == 0 && tile.height_type > 0 {
                    remaining = d;
                    wall = true;
                    break;
                }
                previous = tile.height_type;
            }
            let id = self.spawn_line_projectile(super::projectile::LineProjectile {
                id: 0,
                key: p.projectile.clone(),
                source: owner,
                pos,
                dir,
                speed: p.speed,
                radius: p.radius,
                remaining,
                atk: super::projectile::PacketAtk::Live {
                    scale: p.v("atk_scale"),
                },
                dtype: p.base_dtype,
                side: 2,
                category: 1,
                motion: 3,
            });
            self.ranged_extra_runtime.rockets.insert(
                id,
                Rocket {
                    plan: p,
                    hit: BTreeSet::new(),
                    wall,
                },
            );
        } else if let Some(target) = self.ranged_extra_target(owner) {
            self.launch_ranged_extra(owner, target, p);
        }
    }
    fn ranged_extra_target(&self, owner: Uid) -> Option<Uid> {
        let op = self.world.op[owner as usize].as_ref()?;
        let tpl = &self.ops[op.template as usize];
        let grid = tpl.skill_range.as_ref().unwrap_or(&tpl.range);
        self.live_hostiles().iter()
            .copied()
            .filter(|&t| {
                let cell = World::cell_of(self.world.pos[t as usize]);
                self.world.alive[t as usize]
                    && self.target_side_matches(owner, t, 2)
                    && self.world.abnormal[t as usize] & crate::buff::ABN_TARGET_FREE_SET == 0
                    && grid.iter().any(|&(r, c)| {
                        let (r, c) = super::deploy::rotate(r, c, op.range_dir);
                        cell.row == op.tile.row + r && cell.col == op.tile.col + c
                    })
            })
            .min_by_key(|&t| (self.remaining_distance(t), t))
    }
    fn launch_ranged_extra(&mut self, source: Uid, target: Uid, p: Arc<Plan>) {
        let spec = Arc::new(crate::nodes::ProjSpec {
            key: p.projectile.clone(),
            speed: p.speed,
            area: None,
            actions: vec![],
            reached_actions: vec![],
            hits: None,
        });
        self.spawn_projectile(
            spec,
            Some(source),
            target,
            self.world.pos[source as usize],
            super::projectile::Payload::RangedExtra(p),
        );
    }
    pub(crate) fn deliver_ranged_extra_next(&mut self, owner: Uid, targets: &[Uid]) -> bool {
        let Some(p) = self
            .ranged_extra_plan(owner)
            .filter(|p| p.kind == Kind::NextAttack)
        else {
            return false;
        };
        let Some(b) = self.skill_state(owner).and_then(|s| s.active) else {
            return false;
        };
        if targets.is_empty() {
            return false;
        }
        for &target in targets {
            self.launch_ranged_extra(owner, target, p.clone());
        }
        // Consume on the attack, retaining the selected plan on the projectile
        // so ending/withdrawing the owner cannot erase an in-flight effect.
        self.remove_buff(b, "next_attack");
        self.flush_finished_buff_native(b);
        true
    }
    pub(super) fn ranged_extra_hit(
        &mut self,
        source: Uid,
        target: Uid,
        p: &Plan,
        event: i32,
        wall: bool,
    ) {
        let selected = p
            .input
            .input
            .select_event(event)
            .expect("validated action event");
        let mut damage = Fp::ZERO;
        if selected.include_base_actions {
            let before = self.world.hp[target as usize];
            self.deal_normal_damage_ex(
                source,
                target,
                self.world.stats[source as usize].atk.mul(p.v("atk_scale")),
                p.base_dtype,
                Fp::ZERO,
                Fp::ZERO,
                false,
            );
            damage = (before - self.world.hp[target as usize]).max(Fp::ZERO);
            if p.kind == Kind::Launcher && self.world.alive[target as usize] {
                self.literal_cc_shift_forward(source, target, p.v("force"));
            }
        }
        if selected.extra_array.is_none() {
            return;
        }
        for action in &p.actions {
            match action {
                Action::Damage(key, dtype, normal) => {
                    let before = self.world.hp[target as usize];
                    let amount = self.world.stats[source as usize].atk.mul(p.v(key));
                    if *normal {
                        self.deal_normal_damage_ex(
                            source,
                            target,
                            amount,
                            *dtype,
                            Fp::ZERO,
                            Fp::ZERO,
                            false,
                        );
                    } else {
                        self.deal_damage_ex(
                            source,
                            target,
                            amount,
                            *dtype,
                            Fp::ZERO,
                            Fp::ZERO,
                            false,
                        );
                    }
                    damage = (before - self.world.hp[target as usize]).max(Fp::ZERO);
                }
                Action::Neural(key) => {
                    self.element_add(source, target, 1, damage.mul(p.v(key)), p.v(key));
                }
                Action::DuringNeural(key)
                    if self.play_time < self.world.element[target as usize].until[1] =>
                {
                    self.deal_normal_damage_ex(
                        source,
                        target,
                        self.world.stats[source as usize].atk.mul(p.v(key)),
                        DamageType::Elemental,
                        Fp::ZERO,
                        Fp::ZERO,
                        false,
                    );
                }
                Action::Explosion {
                    normal,
                    wall: wall_key,
                } => {
                    self.deal_normal_damage_ex(
                        source,
                        target,
                        self.world.stats[source as usize].atk.mul(p.v(if wall {
                            wall_key
                        } else {
                            normal
                        })),
                        DamageType::Physical,
                        Fp::ZERO,
                        Fp::ZERO,
                        false,
                    );
                }
                _ => {}
            }
        }
    }
    pub(super) fn ranged_extra_line_step(&mut self, index: usize) -> Option<bool> {
        let mut projectile = self.line_projectiles[index].clone();
        let mut state = self.ranged_extra_runtime.rockets.remove(&projectile.id)?;
        let step = projectile.speed.mul(self.dt).min(projectile.remaining);
        let mut hits: Vec<_> = self.live_hostiles().iter()
            .copied()
            .filter_map(|t| {
                if state.hit.contains(&t)
                    || !self.world.alive[t as usize]
                    || !self.target_side_matches(projectile.source, t, projectile.side)
                    || self.world.abnormal[t as usize] & crate::buff::ABN_TARGET_FREE_SET != 0
                    || self.world.unit_meta[t as usize].category & projectile.category == 0
                {
                    return None;
                }
                super::projectile::segment_hit(
                    projectile.pos,
                    projectile.dir,
                    step,
                    self.world.pos[t as usize],
                    projectile.radius,
                )
                .map(|d| (d, t))
            })
            .collect();
        hits.sort_unstable();
        for (_, target) in hits {
            state.hit.insert(target);
            self.ranged_extra_hit(projectile.source, target, &state.plan, 0, false);
        }
        projectile.pos = (
            projectile.pos.0 + projectile.dir.0.mul(step),
            projectile.pos.1 + projectile.dir.1.mul(step),
        );
        projectile.remaining -= step;
        if projectile.remaining <= Fp::ZERO {
            let targets: Vec<_> = self.live_hostiles().iter()
                .copied()
                .filter(|&t| {
                    self.world.alive[t as usize]
                        && self.target_side_matches(projectile.source, t, 2)
                        && self.world.abnormal[t as usize] & crate::buff::ABN_TARGET_FREE_SET == 0
                        && self.world.unit_meta[t as usize].category & 1 != 0
                        && crate::route::distance(projectile.pos, self.world.pos[t as usize])
                            <= state.plan.v("range_radius")
                })
                .collect();
            self.line_reach(
                &projectile,
                targets.len() as u32,
                if state.wall { "highland" } else { "reached" },
            );
            for target in targets {
                self.ranged_extra_hit(projectile.source, target, &state.plan, 1, state.wall);
            }
            self.line_projectiles.remove(index);
            Some(true)
        } else {
            self.line_projectiles[index] = projectile;
            self.ranged_extra_runtime
                .rockets
                .insert(self.line_projectiles[index].id, state);
            Some(false)
        }
    }
}
