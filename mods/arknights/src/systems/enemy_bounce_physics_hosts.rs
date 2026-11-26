//! [STUB RO4DLC2BounceAbility/RO4DLC2BounceEnemy] Persistent velocity and
//! swept contacts, called by ordinary Enemy update; no route-clock movement.
use crate::{
    battle::Battle,
    component::CKind,
    data::{Cell, TileKind},
    enemy_bounce_physics_hosts::{self as host, Body, ForceNode},
    event::Sink,
    fp::Fp,
    nodes::BbRef,
    systems::nodes::Ctx,
    world::Uid,
};
use std::collections::BTreeSet;
#[derive(Clone, Copy, Debug)]
enum Contact {
    Solid,
    Tile(Cell, usize),
    Unit(Uid, usize),
}
impl<S: Sink> Battle<S> {
    pub(crate) fn bounce_on_spawn(&mut self, uid: Uid) {
        let Some(t) = self.world.enemy[uid as usize].map(|e| e.template as usize) else {
            return;
        };
        let Some(params) = self.level.enemies[t].comp.bounce.clone() else {
            return;
        };
        self.enemy_bounce_physics.bodies.entry(uid).or_insert(Body {
            params,
            velocity: (Fp::ZERO, Fp::ZERO),
            accumulated_damage: Fp::ZERO,
            collisions: 0,
            last_frame: None,
        });
    }
    pub(crate) fn bounce_clear(&mut self, uid: Uid) {
        self.enemy_bounce_physics.bodies.remove(&uid);
    }
    pub(crate) fn run_bounce_force(&mut self, cx: &Ctx, node: &ForceNode) -> bool {
        let Some(target) = self.node_role(cx, node.target) else {
            return false;
        };
        let source = self.node_role(cx, node.source);
        if !self.world.alive[target as usize] {
            return false;
        }
        let value = match node.direction {
            BbRef::Lit(v) => v,
            BbRef::Rt(_) => cx.buff.and_then(|b| self.bb_get(b, node.direction)),
        };
        let Some(value) = value.filter(|v| v.is_finite() && v.fract() == 0.) else {
            self.refuse(
                crate::backend::Mech::Component,
                "bounce direction missing/invalid".into(),
            );
            return false;
        };
        let Some(dir) = host::direction(value as i32) else {
            self.refuse(
                crate::backend::Mech::Component,
                format!("bounce direction {value} outside four directions"),
            );
            return false;
        };
        if !node.directly {
            // Non-direct node sources contribute a force of the source's ATK;
            // this is accumulated against physic.value, not HP damage.
            let Some(source) = source else { return false };
            let amount = self.world.attrs[source as usize].get(crate::attributes::Attr::Atk);
            return self.bounce_accumulate(target, dir, amount);
        }
        self.bounce_set_velocity(target, dir, Fp::ONE)
    }
    fn bounce_set_velocity(&mut self, uid: Uid, dir: (f64, f64), factor: Fp) -> bool {
        let Some(body) = self.enemy_bounce_physics.bodies.get_mut(&uid) else {
            self.refuse(
                crate::backend::Mech::Component,
                "bounce force requires a physical owner".into(),
            );
            return false;
        };
        // ApplyForce: Rigidbody velocity = direction * force / 100.
        let speed = body.params.force.mul(factor).div(Fp::from_int(100));
        body.velocity = (
            Fp::from_data(dir.0).mul(speed),
            Fp::from_data(dir.1).mul(speed),
        );
        true
    }
    fn bounce_accumulate(&mut self, uid: Uid, dir: (f64, f64), amount: Fp) -> bool {
        let Some(body) = self.enemy_bounce_physics.bodies.get_mut(&uid) else {
            return false;
        };
        if amount <= Fp::ZERO {
            return false;
        }
        body.accumulated_damage += amount;
        if body.accumulated_damage < body.params.damage_threshold {
            return true;
        }
        // Assumption for the unspecified excess/rounding: one kick at the
        // threshold, reset its meter; no guessed damage-dependent speed.
        body.accumulated_damage = Fp::ZERO;
        self.bounce_set_velocity(uid, host::cardinal(dir.0, dir.1), Fp::ONE)
    }
    pub(crate) fn bounce_take_force(&mut self, uid: Uid, source: Option<Uid>, amount: Fp) {
        if !self.enemy_bounce_physics.bodies.contains_key(&uid) {
            return;
        }
        let Some(source) = source.filter(|s| *s != uid) else {
            return;
        };
        let a = self.world.pos[uid as usize];
        let b = self.world.pos[source as usize];
        // [STUB InteractableBounceEnemy.ApplyForce] Literal TOTAL_DAMAGE
        // filter: incoming positive pre-UNHURTABLE damage charges physic.value.
        // The permanent passive continues to cancel actual HP loss.
        self.bounce_accumulate(uid, ((a.0 - b.0).to_f64(), (a.1 - b.1).to_f64()), amount);
    }
    fn bounce_colliders(&self, uid: Uid) -> Vec<(usize, std::sync::Arc<host::Collision>)> {
        let Some(t) = self.comp_tpl(uid) else {
            return vec![];
        };
        (0..self.comp_n(t))
            .filter(|&i| self.comp_active(uid, t, i))
            .filter_map(|i| match &self.comp_ability(t, i).kind {
                CKind::Bounce { plan } => Some((i, plan.clone())),
                _ => None,
            })
            .collect()
    }
    fn bounce_marked(&self, target: Uid, p: &host::Collision) -> bool {
        self.world.alive[target as usize]
            && !self.world.disappeared[target as usize]
            && if self.world.side[target as usize] == crate::event::Side::Enemy {
                self.buffs.contains_enabled(target, &p.enemy_mark, None)
                    || self.buffs.contains_enabled(target, &p.boss_mark, None)
            } else {
                self.buffs.contains_enabled(target, &p.character_mark, None)
            }
    }
    fn bounce_payload(&mut self, uid: Uid, target: Uid, index: usize) {
        let Some(t) = self.comp_tpl(uid) else { return };
        for spec in self.comp_specs[t][index].main.clone() {
            self.add_buff(spec, target, Some(uid));
        }
    }
    /// BattleController.OnTick: with Physics2DAutoSimulation off the
    /// battle runs Physics2D.Simulate ( call) after
    /// ObjectManager.OnFixedUpdate, the map and the input drain, and before
    /// CoroutineSimulator.SimulateTick. Bodies step in their owners' tick
    /// order.
    pub(crate) fn phase_bounce_physics(&mut self) {
        for uid in std::mem::take(&mut self.enemy_bounce_physics.due) {
            self.bounce_update(uid);
        }
    }
    pub(crate) fn bounce_update(&mut self, uid: Uid) -> bool {
        let Some(body) = self.enemy_bounce_physics.bodies.get(&uid) else {
            return false;
        };
        if !self.world.alive[uid as usize] {
            self.bounce_clear(uid);
            return true;
        }
        if body.last_frame == Some(self.frame as u64) {
            return true;
        }
        self.enemy_bounce_physics
            .bodies
            .get_mut(&uid)
            .unwrap()
            .last_frame = Some(self.frame as u64);
        if self.world.disappeared[uid as usize] {
            return true;
        }
        let colliders = self.bounce_colliders(uid);
        let params = self.enemy_bounce_physics.bodies[&uid].params.clone();
        let u = uid as usize;
        let mut pos = (self.world.pos[u].0.to_f64(), self.world.pos[u].1.to_f64());
        let mut remaining = self.dt.to_f64();
        let mut touched = BTreeSet::new();
        // Assumption: a circle uses continuous collision detection against
        // tile faces (expanded AABB at corners), consuming residual frame time.
        // We only visit tiles crossed by this body's swept broad phase.
        while remaining > 1e-10 && self.world.alive[u] {
            let v = self.enemy_bounce_physics.bodies[&uid].velocity;
            let velocity = (v.0.to_f64(), v.1.to_f64());
            let delta = (velocity.0 * remaining, velocity.1 * remaining);
            if delta.0.abs() + delta.1.abs() < 1e-12 {
                break;
            }
            let mut hit: Option<(f64, (f64, f64), Contact)> = None;
            let mut select = |time: f64, normal: (f64, f64), target: Contact| {
                if hit.as_ref().is_none_or(|h| time < h.0 - 1e-9) {
                    hit = Some((time, normal, target));
                } else if let Some(h) = hit.as_mut() {
                    if (h.0 - time).abs() < 1e-9
                        && matches!(h.2, Contact::Solid)
                        && matches!(target, Contact::Solid)
                    {
                        h.1 .0 += normal.0;
                        h.1 .1 += normal.1;
                    }
                }
            };
            let radius = params.radius;
            let broad_radius = colliders
                .iter()
                .filter(|(_, p)| p.tile)
                .map(|(_, p)| p.radius)
                .fold(radius, f64::max);
            let end = (pos.0 + delta.0, pos.1 + delta.1);
            let lo_col = ((pos.0.min(end.0) - broad_radius + 0.5).floor() as i32).max(-1);
            let hi_col =
                ((pos.0.max(end.0) + broad_radius + 0.5).floor() as i32).min(self.level.width);
            let lo_row = ((pos.1.min(end.1) - broad_radius + 0.5).floor() as i32).max(-1);
            let hi_row =
                ((pos.1.max(end.1) + broad_radius + 0.5).floor() as i32).min(self.level.height);
            for row in lo_row..=hi_row {
                for col in lo_col..=hi_col {
                    let tile = self.level.tile(Cell { row, col });
                    let solid = tile.map_or(params.cannot_exit, |t| {
                        t.height_type == 1 || (!t.walkable() && t.kind != TileKind::Hole)
                    });
                    if !solid {
                        continue;
                    }
                    if tile.is_some() {
                        for (index, p) in colliders.iter().filter(|(_, p)| p.tile) {
                            let radius = p.radius;
                            if let Some((time, n)) = sweep_box(
                                pos,
                                delta,
                                (col as f64 - 0.5 - radius, row as f64 - 0.5 - radius),
                                (col as f64 + 0.5 + radius, row as f64 + 0.5 + radius),
                            ) {
                                select(time, n, Contact::Tile(Cell { row, col }, *index));
                            }
                        }
                    }
                    if let Some((time, n)) = sweep_box(
                        pos,
                        delta,
                        (col as f64 - 0.5 - radius, row as f64 - 0.5 - radius),
                        (col as f64 + 0.5 + radius, row as f64 + 0.5 + radius),
                    ) {
                        select(time, n, Contact::Solid);
                    }
                }
            }
            for (index, p) in colliders.iter().filter(|(_, p)| !p.tile) {
                for &target in &self.world.registered_units {
                    if target == uid || touched.contains(&target) || !self.bounce_marked(target, p)
                    {
                        continue;
                    }
                    let center = self.world.pos[target as usize];
                    // Assumption: retained entity contact is a tile-centred
                    // circle of radius 0.2, matching the ball's source collider.
                    if let Some((time, n)) = sweep_circle(
                        pos,
                        delta,
                        (center.0.to_f64(), center.1.to_f64()),
                        p.radius + params.radius,
                    ) {
                        select(time, n, Contact::Unit(target, *index));
                    }
                }
            }
            let Some((time, normal, target)) = hit else {
                pos = end;
                break;
            };
            pos.0 += delta.0 * time;
            pos.1 += delta.1 * time;
            self.world.pos[u] = (Fp::from_data(pos.0), Fp::from_data(pos.1));
            remaining *= 1. - time;
            if let Contact::Tile(cell, index) = target {
                let p = colliders
                    .iter()
                    .find(|(i, _)| *i == index)
                    .unwrap()
                    .1
                    .clone();
                // OnTriggerEnter2D, unlike Bounce's OnTriggerStay2D. Native
                // tile kick reverses the incoming cardinal direction and writes
                // the fixed force velocity, rather than accumulating impulse.
                let dir = host::cardinal(-velocity.0, -velocity.1);
                let lookback = p.probe_radius
                    + (velocity.0 * velocity.0 + velocity.1 * velocity.1).sqrt() * p.frame_interval;
                let probe = crate::world::World::cell_of((
                    Fp::from_data(pos.0 + dir.0 * lookback),
                    Fp::from_data(pos.1 + dir.1 * lookback),
                ));
                if self.level.tile(probe).is_some_and(|t| t.height_type != 1) {
                    self.bounce_set_velocity(uid, dir, p.velocity_factor);
                }
                let targets = self
                    .world
                    .registered_units
                    .iter()
                    .copied()
                    .filter(|&x| {
                        self.world.op[x as usize]
                            .as_ref()
                            .is_some_and(|o| o.tile == cell)
                            && self.bounce_marked(x, &p)
                    })
                    .collect::<Vec<_>>();
                for target in targets {
                    self.bounce_payload(uid, target, index);
                }
            } else if let Contact::Unit(target, index) = target {
                touched.insert(target);
                let p = colliders
                    .iter()
                    .find(|(i, _)| *i == index)
                    .unwrap()
                    .1
                    .clone();
                self.bounce_set_velocity(
                    uid,
                    host::cardinal(normal.0, normal.1),
                    p.velocity_factor,
                );
                self.bounce_payload(uid, target, index);
            } else {
                let body = self.enemy_bounce_physics.bodies.get_mut(&uid).unwrap();
                // Physical material: restitution reflects the normal velocity;
                // friction damps its tangent. Both are the actual physic fields.
                let rest = body.params.restitution;
                let tangent = (Fp::ONE - body.params.friction).max(Fp::ZERO);
                if normal.0 != 0. {
                    body.velocity.0 = -body.velocity.0.mul(rest);
                    body.velocity.1 = body.velocity.1.mul(tangent);
                }
                if normal.1 != 0. {
                    body.velocity.1 = -body.velocity.1.mul(rest);
                    body.velocity.0 = body.velocity.0.mul(tangent);
                }
            }
            if !self.world.alive[u] {
                break;
            }
            if let Some(body) = self.enemy_bounce_physics.bodies.get_mut(&uid) {
                body.collisions += 1;
            }
            // Numerical separation only, far below FP/gameplay tile scale.
            let next = self.enemy_bounce_physics.bodies[&uid].velocity;
            let separation = if next.0.to_f64() * normal.0 + next.1.to_f64() * normal.1 < 0. {
                -1e-8
            } else {
                1e-8
            };
            pos.0 += normal.0 * separation;
            pos.1 += normal.1 * separation;
        }
        if self.world.alive[u] {
            self.world.pos[u] = (Fp::from_data(pos.0), Fp::from_data(pos.1));
            if let Some(steer) = self.world.steer[u].as_mut() {
                steer.pos = crate::steering::V2 {
                    x: pos.0 as f32,
                    y: pos.1 as f32,
                };
                let v = self.enemy_bounce_physics.bodies[&uid].velocity;
                steer.velocity = crate::steering::V2 {
                    x: v.0.to_f64() as f32,
                    y: v.1.to_f64() as f32,
                };
            }
            let v = self.enemy_bounce_physics.bodies[&uid].velocity;
            if v.0 != Fp::ZERO {
                self.world.facing[u] = if v.0 > Fp::ZERO { 1 } else { -1 };
            }
            self.update_enemy_current_tile(uid, false);
            if self
                .level
                .tile(crate::world::World::cell_of(self.world.pos[u]))
                .is_none()
                && !params.cannot_exit
            {
                self.enemy_escape(uid);
            }
        }
        true
    }
}
fn sweep_box(
    p: (f64, f64),
    d: (f64, f64),
    lo: (f64, f64),
    hi: (f64, f64),
) -> Option<(f64, (f64, f64))> {
    let mut enter = f64::NEG_INFINITY;
    let mut leave = f64::INFINITY;
    let mut normal = (0., 0.);
    for (axis, x, dx, a, b) in [(0, p.0, d.0, lo.0, hi.0), (1, p.1, d.1, lo.1, hi.1)] {
        if dx.abs() < 1e-14 {
            if x <= a || x >= b {
                return None;
            }
            continue;
        }
        let t1 = (a - x) / dx;
        let t2 = (b - x) / dx;
        let near = t1.min(t2);
        let far = t1.max(t2);
        let n = if dx > 0. { -1. } else { 1. };
        if near > enter + 1e-10 {
            enter = near;
            normal = if axis == 0 { (n, 0.) } else { (0., n) };
        } else if (near - enter).abs() < 1e-10 {
            if axis == 0 {
                normal.0 = n;
            } else {
                normal.1 = n;
            }
        }
        leave = leave.min(far);
    }
    if enter < -1e-9 || enter > 1. || enter > leave || leave < 0. {
        None
    } else {
        Some((enter.max(0.), normal))
    }
}
fn sweep_circle(
    p: (f64, f64),
    d: (f64, f64),
    c: (f64, f64),
    radius: f64,
) -> Option<(f64, (f64, f64))> {
    let q = (p.0 - c.0, p.1 - c.1);
    let a = d.0 * d.0 + d.1 * d.1;
    let b = q.0 * d.0 + q.1 * d.1;
    if b >= 0. || a <= 0. {
        return None;
    }
    let gap = q.0 * q.0 + q.1 * q.1 - radius * radius;
    let disc = b * b - a * gap;
    if disc < 0. {
        return None;
    }
    let time = if gap <= 0. {
        0.
    } else {
        (-b - disc.sqrt()) / a
    };
    if !(0. ..=1.).contains(&time) {
        return None;
    }
    Some((time, (q.0 + d.0 * time, q.1 + d.1 * time)))
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn swept_contacts_do_not_tunnel_and_combine_corner_normals() {
        assert_eq!(
            sweep_box((0., 0.), (10., 0.), (2., -1.), (3., 1.)),
            Some((0.2, (-1., 0.)))
        );
        assert_eq!(
            sweep_box((0., 0.), (10., 10.), (2., 2.), (3., 3.)),
            Some((0.2, (-1., -1.)))
        );
        assert!(sweep_box((2., 0.), (-1., 0.), (2., -1.), (3., 1.)).is_none());
        let (t, _) = sweep_circle((0., 0.), (10., 0.), (5., 0.), 0.4).unwrap();
        assert!((t - 0.46).abs() < 1e-10);
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod behavior_tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        buff::{BuffSpec, SourceKind},
        data::DamageType,
        event::{NullSink, Side},
    };
    fn field(key: &str) -> (Battle<NullSink>, Uid) {
        let mut snap = crate::c13_tests::basic();
        snap.level_id = "Obt/Roguelike/RO4/level_rogue4_b-8".into();
        snap.deploy_script.clear();
        let mut b =
            Battle::new(crate::c10e_tests::data().unwrap(), &snap, NullSink, false).unwrap();
        let t = b.level.enemies.iter().position(|t| t.key == key).unwrap();
        assert!(
            b.level.enemies[t].comp.refused.is_empty(),
            "{:?}",
            b.level.enemies[t].comp.refused
        );
        for tile in &mut b.level.tiles {
            tile.kind = TileKind::Plain;
            tile.key = "tile_floor".into();
            tile.height_type = 0;
            tile.passable_mask = 1;
        }
        let route = b.plans.iter().position(Option::is_some).unwrap();
        let uid = b.world.len() as Uid;
        b.spawn_at(
            t,
            route,
            (Fp::from_int(3), Fp::from_int(3)),
            0,
            Fp::ZERO,
            Fp::ZERO,
            (usize::MAX, usize::MAX, usize::MAX),
            None,
        );
        assert_eq!(b.world.len(), uid as usize + 1, "{:?}", b.refused);
        assert!(
            b.enemy_bounce_physics.bodies.contains_key(&uid),
            "{:?}",
            b.refused
        );
        (b, uid)
    }
    fn plain(b: &mut Battle<NullSink>, side: Side, x: f64, y: f64) -> Uid {
        let mut a = [Fp::ZERO; N_ATTR];
        a[Attr::MaxHp.idx()] = Fp::from_int(10000);
        a[Attr::Atk.idx()] = Fp::from_int(1000);
        let uid = b.world.spawn(
            side,
            1,
            (Fp::from_data(x), Fp::from_data(y)),
            AttrSet::new(a),
        );
        b.buffs.ensure_owner(uid);
        uid
    }
    fn mark(b: &mut Battle<NullSink>, uid: Uid, key: &str) -> u32 {
        if key == "enemy_rogue4_dlc2[lock_mark]"
            && !b.buffs.contains_enabled(uid, "rogue4_enemy_summon", None)
        {
            let mut spec =
                BuffSpec::simple("rogue4_enemy_summon", SourceKind::EnemyTalent, None, vec![]);
            spec.trigger_count = Ok(-1);
            spec.trigger_actions_known_empty = true;
            let spec = b.buffs.register(spec);
            b.add_buff(spec, uid, Some(uid));
        }
        let s = b
            .buffs
            .register(BuffSpec::simple(key, SourceKind::EnemyTalent, None, vec![]));
        b.add_buff(s, uid, Some(uid)).unwrap()
    }
    fn frame(b: &mut Battle<NullSink>, uid: Uid) {
        b.frame += 1;
        b.play_time += b.dt;
        b.enemy_update(uid);
        b.phase_bounce_physics();
    }
    #[test]
    // TEXT enemy_2094_skzamb physic.force "碰触昔日道标后改变方向": initial-speed Buff uses the actual force, direction and lifetime, independently of route speed.
    fn birth_initial_buff_and_ordinary_motion() {
        // The Buff is added before the owner is inited, so its ON_BUFF_START
        // (the force) runs on the first Buff tick (NewBuff 6b6940 L275-277,
        // Buff.OnTick 6d54d0), before that frame's Physics2D step.
        let (mut b, uid) = field("enemy_2094_skzamb");
        let p = b.world.pos[uid as usize];
        frame(&mut b, uid);
        let v = b.enemy_bounce_physics.bodies[&uid].velocity;
        assert!((v.1.to_f64() - 0.36).abs() < 1e-6);
        assert_eq!(v.0, Fp::ZERO);
        assert!(b.world.pos[uid as usize].1 > p.1);
        assert!(b
            .buffs
            .contains_enabled(uid, "enemy_ro4dlc2_bounceBall_passive", None));
        assert!(b
            .buffs
            .contains_enabled(uid, "enemy_ro4dlc2_bounceBall_ensure_life", None));
        assert!(!b
            .buffs
            .contains_enabled(uid, "enemy_ro4dlc2_initialSpeed", None));
        let (mut b, uid) = field("enemy_2094_skzamb_2");
        frame(&mut b, uid);
        let v = b.enemy_bounce_physics.bodies[&uid].velocity;
        assert!((v.0.to_f64() - 0.35).abs() < 1e-6);
        assert_eq!(v.1, Fp::ZERO);
    }
    #[test]
    // TEXT enemy_2094_skzamb Bounce "碰触昔日道标后改变方向": actual seal contact unlocks exactly the target; repeat entry, invalid marks and unmarked units are distinct.
    fn marker_contact_changes_velocity_unlocks_and_can_repeat() {
        let (mut b, uid) = field("enemy_2094_skzamb_2");
        let target = plain(&mut b, Side::Enemy, 3.405, 3.);
        let marker = mark(&mut b, target, "enemy_rogue4_dlc2[lock_mark]");
        let other = plain(&mut b, Side::Enemy, 3.1, 3.);
        frame(&mut b, uid);
        assert!(
            b.enemy_bounce_physics.bodies[&uid].velocity.0 < Fp::ZERO,
            "{:?}",
            b.refused
        );
        assert!(b.buffs.insts[marker as usize].finished, "{:?}", b.refused);
        assert!(b.world.alive[other as usize]);
        let n = b.enemy_bounce_physics.bodies[&uid].collisions;
        b.world.pos[uid as usize] = (Fp::from_int(3), Fp::from_int(3));
        b.bounce_set_velocity(uid, (1., 0.), Fp::ONE);
        frame(&mut b, uid);
        assert_eq!(b.enemy_bounce_physics.bodies[&uid].collisions, n);
        mark(&mut b, target, "enemy_rogue4_dlc2[lock_mark]");
        b.world.pos[uid as usize] = (Fp::from_int(3), Fp::from_int(3));
        b.bounce_set_velocity(uid, (1., 0.), Fp::ONE);
        frame(&mut b, uid);
        assert!(b.enemy_bounce_physics.bodies[&uid].collisions > n);
        let marker = mark(&mut b, target, "enemy_rogue4_dlc2[lock_mark]");
        b.buffs.insts[marker as usize].enabled = false;
        b.world.pos[uid as usize] = (Fp::from_int(3), Fp::from_int(3));
        b.bounce_set_velocity(uid, (1., 0.), Fp::ONE);
        let n = b.enemy_bounce_physics.bodies[&uid].collisions;
        frame(&mut b, uid);
        assert_eq!(b.enemy_bounce_physics.bodies[&uid].collisions, n);
    }
    #[test]
    // TEXT enemy_2094_skzamb physic.friction_factor/physic.restitution_factor "碰触昔日道标后改变方向": tile collision consumes residual frame time and both physical material fields, including simultaneous corner contacts.
    fn material_corner_and_multiple_contacts_in_one_frame() {
        let (mut b, uid) = field("enemy_2094_skzamb_2");
        let template = b.world.enemy[uid as usize].unwrap().template as usize;
        for a in &mut b.level.enemies[template].comp.abilities {
            if matches!(&a.kind,CKind::Bounce{plan}if plan.tile) {
                a.mode = Some(255);
            }
        }
        // The birth force Buff starts on the first Buff tick (NewBuff 6b6940
        // defers OnStart until the owner is inited; Buff.OnTick 6d54d0) and
        // sets the velocity before that frame's physics: pass it first.
        frame(&mut b, uid);
        b.world.pos[uid as usize] = (Fp::from_int(3), Fp::from_int(3));
        let width = b.level.width;
        for (row, col) in [(3, 4), (3, 2)] {
            b.level.tiles[(row * width + col) as usize].height_type = 1;
        }
        b.dt = Fp::from_int(2);
        b.enemy_bounce_physics
            .bodies
            .get_mut(&uid)
            .unwrap()
            .velocity = (Fp::from_int(1), Fp::ZERO);
        frame(&mut b, uid);
        assert!(b.enemy_bounce_physics.bodies[&uid].collisions >= 3);
        let p = b.world.pos[uid as usize].0.to_f64();
        assert!((2.7..=3.3).contains(&p), "{p}");
        let body = b.enemy_bounce_physics.bodies.get_mut(&uid).unwrap();
        let p = std::sync::Arc::make_mut(&mut body.params);
        p.restitution = Fp::from_f32(0.5);
        p.friction = Fp::from_f32(0.25);
        b.world.pos[uid as usize] = (Fp::from_int(3), Fp::from_int(3));
        b.dt = Fp::from_f32(0.31);
        b.enemy_bounce_physics
            .bodies
            .get_mut(&uid)
            .unwrap()
            .velocity = (Fp::ONE, Fp::from_f32(0.1));
        frame(&mut b, uid);
        let v = b.enemy_bounce_physics.bodies[&uid].velocity;
        assert_eq!(v.0, -Fp::from_f32(0.5));
        assert!((v.1.to_f64() - 0.075).abs() < 1e-6);
        // Shared tile corner: both axes reflect in one physical contact.
        let (mut b, uid) = field("enemy_2094_skzamb_2");
        let template = b.world.enemy[uid as usize].unwrap().template as usize;
        for a in &mut b.level.enemies[template].comp.abilities {
            if matches!(&a.kind,CKind::Bounce{plan}if plan.tile) {
                a.mode = Some(255);
            }
        }
        frame(&mut b, uid);
        b.world.pos[uid as usize] = (Fp::from_int(3), Fp::from_int(3));
        let w = b.level.width;
        b.level.tiles[(4 * w + 4) as usize].height_type = 1;
        b.dt = Fp::ONE;
        b.enemy_bounce_physics
            .bodies
            .get_mut(&uid)
            .unwrap()
            .velocity = (Fp::ONE, Fp::ONE);
        frame(&mut b, uid);
        let v = b.enemy_bounce_physics.bodies[&uid].velocity;
        assert!(v.0 < Fp::ZERO && v.1 < Fp::ZERO);
    }
    #[test]
    // TEXT enemy_2094_skzamb physic.value "碰触昔日道标后改变方向": TOTAL_DAMAGE threshold charges a force meter while the ordinary passive preserves HP; finishing clears state.
    fn damage_threshold_passive_and_finish_cleanup() {
        let (mut b, uid) = field("enemy_2094_skzamb_2");
        let source = plain(&mut b, Side::Ally, 2., 3.);
        let hp = b.world.hp[uid as usize];
        b.enemy_bounce_physics
            .bodies
            .get_mut(&uid)
            .unwrap()
            .velocity = (Fp::ZERO, Fp::ZERO);
        b.deal_normal_damage_ex(
            source,
            uid,
            Fp::from_int(4999),
            DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        assert_eq!(b.world.hp[uid as usize], hp);
        assert_eq!(
            b.enemy_bounce_physics.bodies[&uid].velocity,
            (Fp::ZERO, Fp::ZERO)
        );
        assert_eq!(
            b.enemy_bounce_physics.bodies[&uid].accumulated_damage,
            Fp::from_int(4999)
        );
        b.deal_normal_damage_ex(
            source,
            uid,
            Fp::ONE,
            DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        assert!((b.enemy_bounce_physics.bodies[&uid].velocity.0.to_f64() - 0.35).abs() < 1e-6);
        assert_eq!(b.world.hp[uid as usize], hp);
        b.finish_unit(uid, Some(source), "text_cleanup");
        assert!(!b.enemy_bounce_physics.bodies.contains_key(&uid));
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod lifetime_tests {
    use super::*;
    use crate::{enemy_casting_bridge::GlobalValue, event::NullSink};
    #[test]
    // TEXT enemy_2094_skzamb SuicideWhenSkzamyDead "碰触昔日道标后改变方向": summoned balls retain the host UID and ordinary ensure_dur=2s Buff checks the actual boss-death global at expiry, then removes physics.
    fn ordinary_summon_lifetime_and_escape_remove_physics() {
        let mut snap = crate::c13_tests::basic();
        snap.level_id = "Obt/Roguelike/RO4/level_rogue4_b-8".into();
        snap.deploy_script.clear();
        let mut b =
            Battle::new(crate::c10e_tests::data().unwrap(), &snap, NullSink, false).unwrap();
        let t = b
            .level
            .enemies
            .iter()
            .position(|t| t.key == "enemy_2094_skzamb_2")
            .unwrap();
        let r = b.plans.iter().position(Option::is_some).unwrap();
        let parent = b.world.spawn(
            crate::event::Side::Enemy,
            1,
            (Fp::ONE, Fp::ONE),
            crate::attributes::AttrSet::new([Fp::ZERO; crate::attributes::N_ATTR]),
        );
        b.buffs.ensure_owner(parent);
        let uid = b.world.len() as Uid;
        b.spawn_at(
            t,
            r,
            (Fp::from_int(3), Fp::from_int(3)),
            0,
            Fp::ZERO,
            Fp::ZERO,
            (usize::MAX, usize::MAX, usize::MAX),
            Some(parent),
        );
        assert_eq!(b.world.host[uid as usize], Some(parent));
        assert!(b.enemy_bounce_physics.bodies.contains_key(&uid));
        b.enemy_casting_bridge.global.insert(
            ("ENEMY".into(), "enemy_skzamy_dead".into()),
            GlobalValue::Number(Fp::ONE),
        );
        b.dt = Fp::from_f32(1.99);
        b.tick_buffs(uid);
        assert!(b.world.alive[uid as usize]);
        b.dt = Fp::from_f32(0.02);
        b.tick_buffs(uid);
        b.flush_finished_buffs_native(uid);
        assert!(!b.world.alive[uid as usize], "{:?}", b.refused);
        assert!(!b.enemy_bounce_physics.bodies.contains_key(&uid));
        let next = b.world.len() as Uid;
        b.spawn_at(
            t,
            r,
            (Fp::from_int(3), Fp::from_int(3)),
            0,
            Fp::ZERO,
            Fp::ZERO,
            (usize::MAX, usize::MAX, usize::MAX),
            Some(parent),
        );
        b.enemy_escape(next);
        assert!(!b.enemy_bounce_physics.bodies.contains_key(&next));
        // A leaked unit stays registered until its pool recycle: only
        // Unit.OnRecycle calls BattleController.UnregisterUnit
        //  (-> UnitManager.Unregister ); FinishMe /
        // Unit.OnFinish do not, and DefaultGameMode.DestroyEntity
        //  waits Enemy m_delayToRecycle 1 s for REACH_EXIT.
        assert!(b.world.registered_units.contains(&next));
        let wait = b.world.bobjects[next as usize].recycle_wait.expect("delayed recycle");
        for _ in 1..wait.remaining_frames {
            b.native_bobject_recycle_tick(next, wait.coroutine).unwrap();
        }
        assert!(b.world.registered_units.contains(&next));
        b.native_bobject_recycle_tick(next, wait.coroutine).unwrap();
        assert!(!b.world.registered_units.contains(&next));
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod collision_effect_tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        buff::{BuffSpec, SourceKind},
        event::{NullSink, Side},
    };
    fn field() -> (Battle<NullSink>, Uid) {
        let mut s = crate::c13_tests::basic();
        s.level_id = "Obt/Roguelike/RO4/level_rogue4_b-8".into();
        s.deploy_script.clear();
        let mut b = Battle::new(crate::c10e_tests::data().unwrap(), &s, NullSink, false).unwrap();
        for t in &mut b.level.tiles {
            t.kind = TileKind::Plain;
            t.height_type = 0;
            t.passable_mask = 1;
        }
        let t = b
            .level
            .enemies
            .iter()
            .position(|t| t.key == "enemy_2094_skzamb_2")
            .unwrap();
        let r = b.plans.iter().position(Option::is_some).unwrap();
        let uid = b.world.len() as Uid;
        b.spawn_at(
            t,
            r,
            (Fp::from_int(3), Fp::from_int(3)),
            0,
            Fp::ZERO,
            Fp::ZERO,
            (usize::MAX, usize::MAX, usize::MAX),
            None,
        );
        (b, uid)
    }
    fn mark(b: &mut Battle<NullSink>, target: Uid, key: &str) {
        let s = b
            .buffs
            .register(BuffSpec::simple(key, SourceKind::EnemyTalent, None, vec![]));
        b.add_buff(s, target, Some(target));
    }
    #[test]
    // TEXT enemy_2094_skzamb BounceTile "碰触昔日道标后改变方向": tile-enter contact uses its own trigger radius and unlocks only the sealed Character on that tile, with the authored arts damage.
    fn tile_entry_unlocks_character_and_deals_authored_damage() {
        let (mut b, uid) = field();
        let target = b.deploy_squad_unit(
            0,
            Cell { row: 3, col: 4 },
            crate::snapshot::Direction::Right,
            0,
        );
        let w = b.level.width;
        b.level.tiles[(3 * w + 4) as usize].height_type = 1;
        mark(&mut b, target, "[g]rogue_4_lock_all_chars");
        let hp = b.world.hp[target as usize];
        b.world.pos[uid as usize] = (Fp::from_f32(3.249), Fp::from_int(3));
        b.frame += 1;
        b.enemy_update(uid);
        b.phase_bounce_physics();
        assert!(
            b.enemy_bounce_physics.bodies[&uid].velocity.0 < Fp::ZERO,
            "{:?}",
            b.refused
        );
        assert!(
            !b.buffs
                .contains_enabled(target, "[g]rogue_4_lock_all_chars", None),
            "{:?}",
            b.refused
        );
        assert!(b.world.hp[target as usize] < hp, "{:?}", b.refused);
        assert_eq!(b.enemy_bounce_physics.bodies[&uid].collisions, 1);
    }
    #[test]
    // TEXT enemy_2094_skzamb Bounce "碰触昔日道标后改变方向": boss-mark contact adds the real trigger_AOE stack and consumes the ball through ordinary source death cleanup.
    fn boss_contact_uses_buff_payload_and_cleans_source() {
        let (mut b, uid) = field();
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(10000);
        let target = b.world.spawn(
            Side::Enemy,
            1,
            (Fp::from_f32(3.405), Fp::from_int(3)),
            AttrSet::new(raw),
        );
        b.buffs.ensure_owner(target);
        mark(&mut b, target, "enemy_amiy[s4_mark]");
        b.frame += 1;
        b.enemy_update(uid);
        b.phase_bounce_physics();
        assert!(!b.world.alive[uid as usize], "{:?}", b.refused);
        assert!(!b.enemy_bounce_physics.bodies.contains_key(&uid));
        let id = b.buffs.by_owner[target as usize]
            .iter()
            .copied()
            .find(|&i| {
                !b.buffs.insts[i as usize].finished
                    && b.buffs.spec_of(i).key == "enemy_amiy[trigger_AOE]"
            })
            .unwrap();
        assert_eq!(b.buffs.insts[id as usize].stack, 1);
    }
}
