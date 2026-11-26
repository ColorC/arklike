//! C9 projectile entities: emit, flight, hit (backend `Projectile`).
//!
//! A projectile is created by Nodes.EmitProjectile (`nodes.rs`
//! Op::EmitProjectile), by a ranged normal attack (RangedAttack:
//! CreateProjectile + NewDamageNode, rule-spec spec
//! RangedAttack__CreateProjectile.c / RangedAttack__NewDamageNode.c -- the
//! damage is a node registered on the projectile, run when it hits) or by
//! the BslimeTalent_1 death projectile (`systems/components.rs`).
//!
//! * **Emit**: BattleController.CreateProjectile(key, source, start, trace
//!   target); event `projectile_emit` (src = source, dst = trace target,
//!   logic.{key, speed, distance}).
//! * **Flight**: each tick the projectile moves `speed x dt` straight at
//!   the trace target's current map position 假设：
//!
//!
//!.
//!   Projectiles update after every unit of the Units phase, in creation
//!   order, including ones created this tick 假设：
//!.
//! * **Hit**: when the remaining distance is <= the step the projectile
//!   reaches (Projectile.DealProjectileReached ->
//!   _DealHitTraceTarget ): with a HitBehaviour
//!   `_onlyCheckHitWhenReachTarget` + CircleCollider2D radius every live
//!   unit inside the radius around the reach point passing the target
//!   options takes the hit (ascending uid), otherwise the trace target does;
//!   event `projectile_reach` (logic.{key, hits}). A trace target that is
//!   no longer alive before the reach drops the projectile without a hit
//!   (`projectile_reach` logic.hits 0, reason `target_lost`) 假设：
//!.

use crate::battle::Battle;
use crate::data::DamageType;
use crate::event::{Kind, Sink};
use crate::fp::Fp;
use crate::nodes::ProjSpec;
use crate::world::Uid;
use serde_json::json;
use std::sync::Arc;

fn action_supported(op:&crate::nodes::Op)->bool {
    matches!(op,crate::nodes::Op::AdvancedApplyDamage{..})
        || matches!(op,crate::nodes::Op::CastingAdjacent(p) if matches!(&**p,crate::enemy_casting_adjacent::Plan::HitBuffs(_)))
        || matches!(op, crate::nodes::Op::IfElse { cond, then, els }
            if matches!(&**cond, crate::nodes::Op::FilterEpBreakRecovery { at: crate::nodes::Role::Target, element: 4 })
                && matches!(then.as_slice(), [
                    crate::nodes::Op::AdvancedApplyDamage { dtype: crate::data::DamageType::Magical, .. },
                    crate::nodes::Op::AlwaysNext,
                    crate::nodes::Op::AdvancedDamageTyped { dtype: crate::data::DamageType::Elemental, .. },
                ])
                && matches!(els.as_slice(), [crate::nodes::Op::AdvancedApplyDamage { dtype: crate::data::DamageType::Magical, .. }]))
}

/// What a projectile does at its hit.
#[derive(Clone, Debug)]
pub enum Payload {
    EnemyPayload(super::enemy_projectile_payload_hosts::Flight),
    EnemySpecial(super::enemy_special_ranged_hosts::Flight),
    EnemyTalent(super::enemy_projectile_talents::State),
    OperatorAttackCast {
        birth_frame: u32,
        attack_scale: Fp,
        launch_atk: Fp,
        cached_atk: bool,
        damage_type: DamageType,
        attack_type: crate::damage_context::SourceAttackType,
        buffs: Arc<[crate::buff::SpecId]>,
    },
    /// [STUB BoomberangBehaviour] Remaining contacts travel between enemies.
    NextAttackExtra(Arc<crate::next_attack_extra::Plan>, u32),
    /// [STUB ReplacementSkill] Literal compound payload at normal projectile reach.
    ReplacementRemaining(Arc<crate::replacement_remaining::Plan>, bool),
    /// [STUB RangedAttackWithExtraActions] Own event-selected action list.
    RangedExtra(Arc<crate::prefab_ranged_extra::Plan>),
    /// The spec's hit actions (EmitProjectile): each hit unit is TARGET,
    /// the projectile source SOURCE.
    Actions,
    /// A ranged normal attack's damage (or heal) node: def / res and every
    /// packet callback at the hit; `atk` says whether the launch-time cache
    /// or the hit-time attribute chain supplies the attack value.
    ///
    /// `own_buffs` (review round 4): an enemy RangedAttack's own
    /// `_activeBuffs`, captured at the spell (AbilityStandard.OnSpellStart
    /// ) and carried by the projectile its CreateProjectile
    ///  makes with that ability as the source ability; None keeps
    /// the historical every-AttachOnHit pass.
    Packet { element: Option<crate::enemy_element_attack_payload_hosts::Hit>, atk: PacketAtk, dtype: DamageType, penetrate_ratio: Fp, penetrate_fixed: Fp, heal: bool, enemy_callbacks: bool, own_buffs: Option<Vec<crate::buff::SpecId>>, attachment: bool },
    /// EnemySkill source-ability payload, not the normal-attack callback pass.
    ///  L64-85: own buffs/attachments precede event0 damage.
    EnemySkillChild { damage: Option<(PacketAtk, DamageType, Fp)>, buffs: Vec<crate::buff::SpecId>, attach: bool,
        element:Option<(u8,Fp,crate::damage_context::SourceAttackType)> },
    /// A6 g5b: an enemy RangedHeal projectile (RangedHeal.OnCastOnTarget
    /// f6bfa0 CreateProjectile; GetProjectileActions f6bcf0 event 0 =
    /// [ApplyHeal(healScale)]). `cached_atk`: ApplyHeal.PreprocessForProjectile
    /// 11571d0 launch-time source atk.
    EnemyRangedHeal { scale: Fp, cached_atk: Fp },
}

/// Which attack value a projectile's damage node uses (`A-6207`).
///
/// `RangedAttack.NewDamageNode ` L45-49 branches on
/// `_useCachedAtkOnly` (+0x242): 0 builds the base
/// `AbstractAnimatedAbility.NewDamageNode` node (`ApplyDamage`), 1 builds an
/// `ApplyCacheAtkDamageFromProjectile` (ctor ).
///
/// * `ApplyDamage.CreateDamageModifier ` ->
///   `BattleUtil.CalculateDamageBySource `: `Entity.get_atk` of the
///   source is read **when the packet settles**, so every attribute change
///   between launch and hit belongs to the packet.
/// * `ApplyCacheAtkDamageFromProjectile.CreateDamageModifier ` ->
///   `BattleUtil.CalculateCachedAtkDamageFromProjectile`: node `+0x28`, which
///   `ApplyDamage.PreprocessForProjectile ` filled with the
///   launch-time `Entity.atk` (`Fp(-1)` when there was no source).
#[derive(Clone, Copy, Debug)]
pub enum PacketAtk {
    /// The launch-time `Entity.atk` (`PreprocessForProjectile `).
    Cached(Fp),
    /// `Entity.get_atk` at the hit, times the packet's own scale (the
    /// caller's `_atkScale` / talent / mode factors, already folded in).
    Live { scale: Fp },
}

impl PacketAtk {
    /// The final attack value of one packet.
    pub fn resolve(self, live_atk: Fp) -> Fp {
        match self {
            PacketAtk::Cached(v) => v,
            PacketAtk::Live { scale } => live_atk.mul(scale),
        }
    }
}

impl<S: Sink> Battle<S> {
    /// T11a `A-6207`: `RangedAttack.NewDamageNode ` L45-49 picks the
    /// damage node by `_useCachedAtkOnly` (+0x242). `cached` is that option;
        /// behaviour, where every projectile packet used the launch-time atk.
    pub(crate) fn packet_atk(&self, live_scale: Fp, launch_atk: Fp, cached: bool) -> PacketAtk {
        if cached {
            PacketAtk::Cached(launch_atk)
        } else {
            PacketAtk::Live { scale: live_scale }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Projectile {
    pub id: u32,
    pub spec: Arc<ProjSpec>,
    pub source: Option<Uid>,
    pub trace: Uid,
    pub pos: (Fp, Fp),
    pub payload: Payload,
    /// P3 D5/D12: the 3-D flight (projectile_motion.rs) and the trace
    /// target's last known hit mount offset; None keeps the 2-D flight.
    pub flight: Option<(crate::projectile_motion::Flight, crate::projectile_motion::V3)>,
    /// A stationary timed projectile's remaining lifetime
    /// (projectile_motion::stationary_life); it hits its trace target where
    /// it stands when the lifetime runs out. None for a moving projectile.
    pub life: Option<Fp>,
}

/// Review round 3: a projectile past its reach whose AdvancedMovement stop
/// (`_delayAfterReached`, _ScheduleDeferredStop ) and stop hits
/// are still due.
#[derive(Clone, Debug)]
pub struct PendingStop {
    pub p: Projectile,
    /// Seconds left until the stop.
    pub left: Fp,
    /// Projectile.m_alreadyHitTargets: (target, entry).
    pub already: Vec<(Uid, Fp)>,
}

/// The two action events hosted here. Other native events still need their
/// producers and are not silently treated as a hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActionEvent { HitObject, ReachedTarget }

impl Projectile {
    ///  L43-76: SOURCE/projectile stay fixed; absent rewriteTarget
    /// falls back to traceTarget; mainTarget always remains traceTarget.
    /// No alive predicate replaces Unity null at this context boundary.
    pub(crate) fn action_context(&self, rewrite_target: Option<Uid>, native: bool) -> crate::systems::nodes::Ctx {
        crate::systems::nodes::Ctx {
            source: self.source, target: rewrite_target.or(Some(self.trace)),
            main_target: native.then_some(self.trace),
            projectile: Some((self.source, Some(self.trace))), ..Default::default()
        }
    }
}

/// T09a: a straight-line projectile (RangedAttack `_selectTargetSource` 2
/// with no selector, e.g. sktok_ballis' `projectile_ballis`).
///
/// `SimpleProjectile + FarthestPointMovement + HitBehaviour` (data
/// `projectiles[key]`, `hit.on_reach=false`): the projectile moves along the
/// caster's facing at `speed` and hits the first entity of `side` /
/// `category` whose position is within `radius` of the swept segment. The
/// damage packet's attack is cached at launch (`ApplyDamage.PreprocessForProjectile`
///  -> `get_cacheAtk` ).
#[derive(Clone, Debug)]
pub struct LineProjectile {
    pub id: u32,
    pub key: String,
    pub source: Uid,
    pub pos: (Fp, Fp),
    pub dir: (Fp, Fp),
    pub speed: Fp,
    pub radius: Fp,
    pub remaining: Fp,
    /// `ApplyDamage.CreateDamageModifier ` reads `Entity.get_atk`
    /// at the hit; only `_useCachedAtkOnly` +0x242 caches it at launch.
    pub atk: PacketAtk,
    pub dtype: DamageType,
    pub side: i64,
    pub category: i64,
    pub motion: i64,
}

/// Squared distance from `p` to segment `a -> a + dir*t` clamped to `[0, len]`.
pub(super) fn segment_hit(a: (Fp, Fp), dir: (Fp, Fp), len: Fp, p: (Fp, Fp), radius: Fp) -> Option<Fp> {
    let vx = p.0 - a.0;
    let vy = p.1 - a.1;
    let dot = vx.mul(dir.0) + vy.mul(dir.1);
    let t = dot.clamp(Fp::ZERO, len);
    let cx = a.0 + dir.0.mul(t);
    let cy = a.1 + dir.1.mul(t);
    let dx = p.0 - cx;
    let dy = p.1 - cy;
    (dx.mul(dx) + dy.mul(dy) <= radius.mul(radius)).then_some(t)
}

fn r6(v: Fp) -> serde_json::Value {
    json!((v.to_f64() * 1_000_000.0).round() / 1_000_000.0)
}

impl<S: Sink> Battle<S> {
    pub(crate) fn spawn_projectile(&mut self, spec: Arc<ProjSpec>, source: Option<Uid>, trace: Uid, start: (Fp, Fp), payload: Payload) {
        self.proj_seq += 1;
        let id = self.proj_seq;
        self.casting_manage_projectile(source,&spec.key,id);
        let d = crate::route::distance(start, self.world.pos[trace as usize]);
        let (s, t) = (source.map(|x| self.world.uref(x)), self.world.uref(trace));
        let (key, speed) = (spec.key.clone(), spec.speed);
        self.emit(Kind::ProjectileEmit, s, Some(t), || {
            let mut logic = serde_json::Map::new();
            logic.insert("id".into(), json!(id));
            logic.insert("key".into(), json!(key));
            logic.insert("speed".into(), r6(speed));
            logic.insert("distance".into(), r6(d));
            crate::event::Payload::Raw { logic, pre: Default::default(), post: Default::default() }
        });
        if let Payload::EnemyPayload(f)=&payload {self.projectile_extra_init(id,Ok(f.plan.extra.clone()));}
        else if let Some(plan)=&spec.hits {self.projectile_extra_init(id,plan.extra_payload.clone());}
        let life = if spec.speed == Fp::ZERO { crate::projectile_motion::stationary_life(&spec.key).map(Fp::from_data) } else { None };
        self.projectiles.push(Projectile { id, spec, source, trace, pos: start, payload, flight: None, life });
    }

    /// P3 D5/D12: a unit's mount offset in map space (data/mount_points.json):
    /// an operator's by its CharacterAnimator face (Up -> back skeleton,
    /// faceSign < 0 -> mirrored), an enemy's by its faceSign. A BoneFollower
    /// muzzle is posed by the cast clip (`op_cast_anim`) at this frame's clip
    /// time (`op_cast_clip_time`).
    fn mount_offset(&self, u: Uid, muzzle: bool) -> Option<crate::projectile_motion::V3> {
        self.mount_offset_at(u, muzzle, None)
    }
    /// As `mount_offset`; `special` = an operator's specialPoint index
    /// (ChargeRangedAttack `_mountPointForProjectiles`) in place of the muzzle.
    fn mount_offset_at(&self, u: Uid, muzzle: bool, special: Option<u8>) -> Option<crate::projectile_motion::V3> {
        let f = &self.world.native_facing[u as usize];
        let left = f.face_sign() < 0;
        let clip_time = || self.op_cast_clip_time.get(&u).map(|&(at_strike, strike, step)| at_strike + self.frame.saturating_sub(strike) as f32 * step);
        if let Some(o) = self.world.op[u as usize].as_ref() {
            if f.animator != 1 { return None; }
            let id = &self.ops[o.template as usize].char_id;
            let read = |back: bool, left: bool| if let Some(n) = special {
                crate::projectile_motion::operator_special(id, back, left, n, self.op_cast_anim.get(&u)?, clip_time())
            } else if muzzle {
                crate::projectile_motion::operator_muzzle(id, back, left, self.op_cast_anim.get(&u)?, clip_time())
            } else {
                crate::projectile_motion::operator_hit(id, back, left)
            };
            // Until the turn's phase switch the visual is the old face, yawed;
            // otherwise (or a point off the skeleton plane) the logical face.
            let yawed = self.face_turn_phase0(u).and_then(|(b, l, yaw)| {
                crate::projectile_motion::operator_face_yaw(id, read(b, l)?, read(b, !l)?, yaw)
            });
            let mut p = match yawed {
                Some(p) => p,
                None => read(f.up_or_down == crate::facing::Direction::Up, left)?,
            };
            // The unit stands Tile.get_locateHeight above the plane (map z = -height).
            let ht = self.level.tile(o.tile)?.height_type;
            p[2] -= crate::projectile_motion::tile_height(&self.level.level_id, ht)?;
            Some(p)
        } else if let Some(e) = self.world.enemy[u as usize] {
            let prefab = &self.level.enemies[e.template as usize].prefab;
            if muzzle {
                crate::projectile_motion::enemy_muzzle(prefab, left, self.op_cast_anim.get(&u).copied(), clip_time())
            } else {
                crate::projectile_motion::enemy_hit(prefab, left)
            }
        } else { None }
    }

    fn mount_point(&self, u: Uid, off: crate::projectile_motion::V3) -> crate::projectile_motion::V3 {
        let p = self.world.pos[u as usize];
        [p.0.as_f32() + off[0], p.1.as_f32() + off[1], off[2]]
    }

    /// P3 D5/D12: an operator's or enemy's normal-attack / heal projectile.
    /// With a ported movement (projectile_motion::spec) and both mount points
    /// it flies in 3-D from the owner's muzzle at the target's hit point
    /// (RangedAttack.CreateProjectile, OnCastOnTarget
    /// L213); otherwise the 2-D flight from the owner's position.
    pub(crate) fn spawn_unit_projectile(&mut self, spec: Arc<ProjSpec>, uid: Uid, trace: Uid, payload: Payload) {
        self.spawn_unit_projectile_from(spec, uid, trace, payload, None)
    }
    /// As `spawn_unit_projectile`, leaving from the owner's specialPoint
    /// `special` when given (P3 mystic, ChargeRangedAttack.CreateProjectile f443f0).
    pub(crate) fn spawn_unit_projectile_from(&mut self, spec: Arc<ProjSpec>, uid: Uid, trace: Uid, payload: Payload, special: Option<u8>) {
        let flight = crate::projectile_motion::spec(&spec.key).ok().and_then(|ms| {
            let (m, h) = (self.mount_offset_at(uid, true, special)?, self.mount_offset(trace, false)?);
            Some((crate::projectile_motion::Flight::launch(&ms, self.mount_point(uid, m), self.mount_point(trace, h))?, h))
        });
        let start = match &flight { Some((f, _)) => (Fp::from_f32(f.pos()[0]), Fp::from_f32(f.pos()[1])), None => self.world.pos[uid as usize] };
        self.spawn_projectile(spec, Some(uid), trace, start, payload);
        if let Some(f) = flight {
            let id = self.proj_seq;
            if let Some(p) = self.projectiles.iter_mut().rev().find(|p| p.id == id) { p.flight = Some(f); }
        }
    }

    /// [STUB HitBehaviour] A self-targeted contact burst hits its authored
    /// footprint before a following BlinkNode moves the caster away.
    pub(crate) fn casting_contact_burst(&mut self,spec:Arc<ProjSpec>,source:Uid,start:(Fp,Fp),stop:Option<Arc<crate::projectile_stop_buffs::Plan>>) {
        self.spawn_projectile(spec,Some(source),source,start,Payload::Actions);
        self.projectile_extra_init(self.proj_seq,Ok(stop));
        let projectile=self.projectiles.pop().expect("just spawned contact burst");
        self.projectile_hit(&projectile);
    }

    /// T09a: spawn the straight projectile described by `LineProjectile`.
    pub(crate) fn spawn_line_projectile(&mut self, mut p: LineProjectile) -> u32 {
        self.proj_seq += 1;
        p.id = self.proj_seq;
        let id = p.id;
        self.casting_manage_projectile(Some(p.source),&p.key,id);
        let (s, key, speed, dist) = (self.world.uref(p.source), p.key.clone(), p.speed, p.remaining);
        self.emit(Kind::ProjectileEmit, Some(s), None, || {
            let mut logic = serde_json::Map::new();
            logic.insert("id".into(), json!(id));
            logic.insert("key".into(), json!(key));
            logic.insert("speed".into(), r6(speed));
            logic.insert("distance".into(), r6(dist));
            crate::event::Payload::Raw { logic, pre: Default::default(), post: Default::default() }
        });
        self.line_projectiles.push(p);
        id
    }

    /// T09a: every tick after the Units phase, move each straight projectile
    /// `speed x dt` and hit the first valid unit on the swept segment.
    pub(crate) fn line_projectiles_tick(&mut self) {
        let mut i = 0;
        while i < self.line_projectiles.len() {
            if let Some(removed)=self.special_ranged_line_step(i){if !removed{i+=1;}continue;}
            if let Some(removed)=self.ranged_extra_line_step(i) {if !removed{i+=1;}continue;}
            let p = &self.line_projectiles[i];
            let step = p.speed.mul(self.dt).mul(self.other_lz_projectile_scale(Some(p.source),p.pos)).min(p.remaining);
            let a = p.pos;
            let dir = p.dir;
            let radius = p.radius;
            let source = p.source;
            let side = p.side;
            let category = p.category;
            let motion = p.motion;
            let mut best: Option<(Fp, Uid)> = None;
            for &u in self.live_hostiles().iter().chain(self.live_ops.iter()) {
                if u == source || !self.world.alive[u as usize] { continue; }
                if !self.target_side_matches(source, u, side) { continue; }
                if self.world.unit_meta[u as usize].category & category == 0 { continue; }
                let air = self.world.enemy[u as usize].is_some_and(|e| e.flying);
                if motion & (if air { 2 } else { 1 }) == 0 { continue; }
                if let Some(t) = segment_hit(a, dir, step, self.world.pos[u as usize], radius) {
                    if best.is_none_or(|(bt, _)| t < bt) { best = Some((t, u)); }
                }
            }
            let travelled=best.map_or(step,|(t,_)|t);
            let next=(a.0+dir.0.mul(travelled),a.1+dir.1.mul(travelled));
            if self.ability_group_projectile_crossing(self.line_projectiles[i].id,Some(source),a,next){let p=self.line_projectiles.remove(i);self.line_reach(&p,0,"firewall");continue;}
            if let Some((t, target)) = best {
                let mut p = self.line_projectiles.remove(i);
                p.pos = (a.0 + dir.0.mul(t), a.1 + dir.1.mul(t));
                self.line_reach(&p, 1, "hit");
                let atk = p.atk.resolve(self.world.stats[source as usize].atk);
                let hp_before=self.world.hp[target as usize];
                self.ability_group_projectile_begin_hit(Some(source),target);
                self.deal_normal_damage_ex(source, target, atk, p.dtype, Fp::ZERO, Fp::ZERO,false);
                self.ability_group_projectile_end_hit(p.id,target,p.dtype,(hp_before-self.world.hp[target as usize]).max(Fp::ZERO));
                self.ability_group_projectile_finished(p.id);
                continue;
            }
            let p = &mut self.line_projectiles[i];
            p.pos = (a.0 + dir.0.mul(step), a.1 + dir.1.mul(step));
            p.remaining = p.remaining - step;
            if p.remaining <= Fp::ZERO {
                let p = self.line_projectiles.remove(i);
                self.line_reach(&p, 0, "out");
                self.ability_group_projectile_finished(p.id);
                continue;
            }
            i += 1;
        }
    }

    pub(super) fn line_reach(&mut self, p: &LineProjectile, hits: u32, reason: &'static str) {
        let s = self.world.uref(p.source);
        let (id, key, pos) = (p.id, p.key.clone(), p.pos);
        self.emit(Kind::ProjectileReach, Some(s), None, || {
            let mut logic = serde_json::Map::new();
            logic.insert("id".into(), json!(id));
            logic.insert("key".into(), json!(key));
            logic.insert("hits".into(), json!(hits));
            logic.insert("reason".into(), json!(reason));
            let mut post = serde_json::Map::new();
            post.insert("x".into(), r6(pos.0));
            post.insert("y".into(), r6(pos.1));
            crate::event::Payload::Raw { logic, pre: Default::default(), post }
        });
    }

    /// After the Units phase's unit slots (module doc).
    pub(crate) fn projectiles_tick(&mut self) {
        // Review round 3: deferred stops first, in reach order 假设：.
        if !self.projectile_stops.is_empty() {
            let mut j = 0;
            while j < self.projectile_stops.len() {
                let left = self.projectile_stops[j].left - self.dt;
                if left > Fp::ZERO {
                    self.projectile_stops[j].left = left;
                    j += 1;
                    continue;
                }
                let mut s = self.projectile_stops.remove(j);
                self.projectile_stop(&s.p, &mut s.already);
                self.ability_group_projectile_finished(s.p.id);
            }
        }
        let mut i = 0;
        while i < self.projectiles.len() {
            if let Some(removed)=self.projectile_payload_step(i){if !removed{i+=1;}continue;}
            if let Some(removed)=self.special_ranged_step(i){if !removed{i+=1;}continue;}
            if matches!(self.projectiles[i].payload,Payload::EnemyTalent(_)) {
                let p=self.projectiles.remove(i);
                if let Some(p)=self.enemy_projectile_talent_step(p){self.projectiles.insert(i,p);i+=1;}
                continue;
            }
            let p = &self.projectiles[i];
            // Projectile._InitInline disables the object until
            // InvokeFixedDelayGlobal reaches OnBorn, after this frame's ticks.
            if matches!(p.payload, Payload::OperatorAttackCast { birth_frame, .. } if self.frame <= birth_frame) {
                i += 1;
                continue;
            }
            let trace = p.trace;
            let alive = self.world.alive[trace as usize];
            if !alive {
                let p = self.projectiles.remove(i);
                self.projectile_extra_finish(&p,true);
                self.emit_reach(&p, 0, "target_lost");
                self.ability_group_projectile_finished(p.id);
                continue;
            }
            if let Some(left) = p.life {
                // Projectile.OnTick: currentTime += timeScale * dt,
                // StopMe at the lifetime; OnProjectileStop ->
                // _DealHitTraceTarget (device 02-08 svrash: born 738, hit 745).
                let left = left - self.dt.mul(self.other_lz_projectile_scale(p.source, p.pos));
                if left > Fp::ZERO {
                    self.projectiles[i].life = Some(left);
                    i += 1;
                    continue;
                }
                let p = self.projectiles.remove(i);
                self.projectile_hit(&p);
                if !self.projectile_stops.iter().any(|s|s.p.id==p.id){self.ability_group_projectile_finished(p.id);}
                continue;
            }
            if let Some((mut f, off)) = p.flight {
                // P3 D5/D12: Projectile.OnTick -> movement OnTick
                // (projectile_motion.rs) at the target's live hit mount point.
                let off = self.mount_offset(trace, false).unwrap_or(off);
                let goal = self.mount_point(trace, off);
                let k = self.other_lz_projectile_scale(p.source,p.pos);
                let dt = if k == Fp::ONE { self.dt.as_f32() } else { self.dt.mul(k).as_f32() };
                let reached = f.tick(goal, dt);
                let np = f.pos();
                let next = (Fp::from_f32(np[0]), Fp::from_f32(np[1]));
                if self.ability_group_projectile_crossing(p.id,p.source,p.pos,next){
                    let p=self.projectiles.remove(i);self.projectile_extra_finish(&p,true);self.emit_reach(&p,0,"firewall");continue;
                }
                if !reached {
                    let q = &mut self.projectiles[i];
                    q.pos = next;
                    q.flight = Some((f, off));
                    i += 1;
                    continue;
                }
                let mut p = self.projectiles.remove(i);
                p.pos = next;
                self.projectile_hit(&p);
                if !self.projectile_stops.iter().any(|s|s.p.id==p.id){self.ability_group_projectile_finished(p.id);}
                continue;
            }
            let goal = self.world.pos[trace as usize];
            let step = p.spec.speed.mul(self.dt).mul(self.other_lz_projectile_scale(p.source,p.pos));
            let d = crate::route::distance(p.pos, goal);
            let next=if d>step{let k=step.div(d);(p.pos.0+(goal.0-p.pos.0).mul(k),p.pos.1+(goal.1-p.pos.1).mul(k))}else{goal};
            if self.ability_group_projectile_crossing(p.id,p.source,p.pos,next){
                let p=self.projectiles.remove(i);self.projectile_extra_finish(&p,true);self.emit_reach(&p,0,"firewall");continue;
            }
            if d > step {
                self.projectiles[i].pos = next;
                i += 1;
                continue;
            }
            let mut p = self.projectiles.remove(i);
            p.pos = goal;
            self.projectile_hit(&p);
            if !self.projectile_stops.iter().any(|s|s.p.id==p.id){self.ability_group_projectile_finished(p.id);}
        }
    }

    pub(crate) fn enemy_projectile_reach_event(&mut self,p:&Projectile,hits:u32){self.emit_reach(p,hits,"reached");}
    fn emit_reach(&mut self, p: &Projectile, hits: u32, reason: &'static str) {
        let (s, t) = (p.source.map(|x| self.world.uref(x)), self.world.uref(p.trace));
        let (id, key, pos) = (p.id, p.spec.key.clone(), p.pos);
        self.emit(Kind::ProjectileReach, s, Some(t), || {
            let mut logic = serde_json::Map::new();
            logic.insert("id".into(), json!(id));
            logic.insert("key".into(), json!(key));
            logic.insert("hits".into(), json!(hits));
            logic.insert("reason".into(), json!(reason));
            let mut post = serde_json::Map::new();
            post.insert("x".into(), r6(pos.0));
            post.insert("y".into(), r6(pos.1));
            crate::event::Payload::Raw { logic, pre: Default::default(), post }
        });
    }

    ///  L82-97: run the selected list with a scoped snapshot. This
    /// strict stage hosts the already-supported AdvancedApplyDamage lists;
    /// ability/buff/Tile consumers and registration are not manufactured.
    pub(crate) fn run_projectile_actions(&mut self, p: &Projectile, ev: ActionEvent, rewrite_target: Option<Uid>) -> bool {
        let ops = match ev { ActionEvent::HitObject => &p.spec.actions, ActionEvent::ReachedTarget => &p.spec.reached_actions };
        if ops.is_empty() { return true; }
        let native = true;
        {}
        if ops.iter().any(|op| !action_supported(op)) {
            self.refuse(crate::backend::Mech::Component,"Projectile action context: unsupported ability/buff/Tile action Host (0601171f)".into());
            return false;
        }
        let cx = p.action_context(rewrite_target, native);
        for op in ops {
            let crate::nodes::Op::AdvancedApplyDamage{dtype,..}=op else{
                if !self.run_list(&cx,std::slice::from_ref(op)){return false;}
                continue;
            };
            let target=rewrite_target.unwrap_or(p.trace);let before=self.world.hp[target as usize];
            self.ability_group_projectile_begin_hit(p.source,target);
            let result=self.run_list(&cx,std::slice::from_ref(op));
            self.ability_group_projectile_end_hit(p.id,target,*dtype,(before-self.world.hp[target as usize]).max(Fp::ZERO));
            if !result{return false;}
        }
        true
    }

    pub(super) fn projectile_hit(&mut self, p: &Projectile) {
        if matches!(p.payload, Payload::Actions) && p.spec.actions.iter().chain(&p.spec.reached_actions)
            .any(|op| !action_supported(op)) {
            self.refuse(crate::backend::Mech::Component,"Projectile action context: unsupported ability/buff/Tile action Host (0601171f)".into());
            return;
        }
        if !p.spec.reached_actions.is_empty() {
            if !matches!(p.payload, Payload::Actions) {
                self.refuse(crate::backend::Mech::Component,"Projectile reached actions: packet/death-burst ability registration Host not installed".into());
                return;
            }
            {}
            // OnProjectileReached L27 -> event1/null rewrite;
            // DealProjectileReached L46-63 runs it before hit
            // behaviour/target enumeration. False ends this list, not the
            // whole event dispatch (the native _RunActions return is void).
            self.run_projectile_actions(p, ActionEvent::ReachedTarget, None);
        }
        self.projectile_extra_reached(p);
        // [STUB RangedAttack] Handbook "目标及其周围四格" is a tile cross,
        // not a circular collider. Every hit uses the ordinary damage and
        // talent callbacks, including elemental accumulation and burst.
        if matches!(p.payload,Payload::Packet {enemy_callbacks:true,..}) {
            if let Some(source)=p.source.filter(|&u| self.world.enemy[u as usize].is_some_and(|e|self.level.enemies[e.template as usize].comp.attack_cross_splash)) {
                let centre=crate::world::World::cell_of(p.pos);
                let targets:Vec<_>=self.world.registered_units.iter().copied().filter(|&target| {
                    let u=target as usize;
                    let cell=crate::world::World::cell_of(self.world.pos[u]);
                    self.world.alive[u] && self.target_side_matches(source,target,2)
                        && self.world.unit_meta[u].category&1!=0
                        && (cell.row-centre.row).abs()+(cell.col-centre.col).abs()<=1
                }).collect();
                for target in targets {self.packet_hit(p,target,None);}
                return;
            }
        }
        if let (Some(plan), Payload::Packet { .. }) = (p.spec.hits.clone(), &p.payload) {
            self.projectile_plan_reach(p, &plan);
            return;
        }
        let hits: Vec<Uid> = match p.spec.area {
            Some((r, f)) => {
                let src = p.source.unwrap_or(p.trace);
                let mut v: Vec<Uid> = self.live_hostiles().iter()
                    .chain(self.live_ops.iter())
                    .copied()
                    .filter(|&x| x != src && self.passes(src, x, f) && crate::route::distance(p.pos, self.world.pos[x as usize]) <= r)
                    .collect();
                v.sort_unstable();
                v
            }
            None => vec![p.trace],
        };
        let circuit=self.passive_circuit_targets(p);
        let hits=if let Some(targets)=&circuit{targets.clone()}else{hits};
        self.emit_reach(p, hits.len() as u32, "reached");
        for x in hits {
            if !self.world.alive[x as usize] {
                continue;
            }
            match &p.payload {
                Payload::EnemyPayload(_)|Payload::EnemySpecial(_)=>unreachable!("special projectile has its own reach"),
                Payload::EnemyTalent(_)=>unreachable!("talent contact field has its own lifecycle"),
                Payload::OperatorAttackCast { attack_scale, launch_atk, cached_atk, damage_type, attack_type, buffs, .. } => {
                    let source = p.source.filter(|&u| self.world.alive[u as usize]);
                    let epoch = self.node_refusal_epoch;
                    for &buff in buffs.iter() {
                        self.add_buff(buff, x, source);
                        if self.node_refusal_epoch != epoch { return; }
                    }
                    let atk = source.filter(|_| !cached_atk)
                        .map_or(*launch_atk, |u| self.world.stats[u as usize].atk.mul(*attack_scale));
                    self.node_damage(super::damage::NodePacket {
                        src: source, at: x, dst: x, atk, dtype: *damage_type,
                        attack_type: Some(*attack_type), calc: true, skip: false, unhurtable: true,
                        ignore_for_sp: false,
                    });
                }
                Payload::NextAttackExtra(plan,remaining)=>self.next_attack_extra_hit(p.source.expect("next-attack source"),x,plan,*remaining),
                Payload::ReplacementRemaining(plan,charged)=>self.replacement_remaining_hit(p.source.expect("replacement source"),x,plan,*charged),
                Payload::RangedExtra(plan)=>self.ranged_extra_hit(p.source.expect("ranged extra source"),x,plan,0,false),
                Payload::Actions => {
                    self.run_projectile_actions(p, ActionEvent::HitObject, Some(x));
                }
                Payload::Packet { .. } => self.packet_hit(p, x, if x!=p.trace && circuit.is_some(){self.passive_circuit_scale(p)}else{None}),
                Payload::EnemyRangedHeal { scale, cached_atk } => self.enemy_ranged_heal_hit(p, x, *scale, *cached_atk),
                Payload::EnemySkillChild { .. } => {
                    if let Err(why) = self.enemy_skill_projectile_hit(p, x) {
                        self.refuse(crate::backend::Mech::EnemySkill, why);
                        return;
                    }
                }
            }
        }
        if let Some(delay)=self.projectile_extra.get(&p.id).map(|s|s.plan.delay) {
            if delay>Fp::ZERO {self.projectile_stops.push(PendingStop{p:p.clone(),left:delay,already:vec![]});}
            else {self.projectile_extra_finish(p,false);}
        }
    }

    /// A6 g5b: ApplyHeal.Execute 1156e10 at the projectile hit: heal =
    /// BattleFormula.CalculateHeal 686810 (heal type: source atk x healScale)
    /// -> Modifier.NewHeal -> target.ApplyModifier(`_ignoreHealFree` 0: the
    /// target's heal-free state applies, `heal`). [猜想] A dead source maps to
    /// the native null source, whose branch uses the launch cache.
    fn enemy_ranged_heal_hit(&mut self, p: &Projectile, x: Uid, scale: Fp, cached_atk: Fp) {
        let Some(s) = p.source else { return };
        let atk = if self.world.alive[s as usize] { self.world.stats[s as usize].atk } else { cached_atk };
        if atk < Fp::ZERO { return; }
        self.heal(s, x, atk.mul(scale));
    }

    /// One damage / heal packet of a ranged normal attack on `x`; `scale`
    /// (Review round 3, ScaleableHitBehaviour): the merged hit scale over
    /// the packet's attack value.
    fn packet_hit(&mut self, p: &Projectile, x: Uid, scale: Option<Fp>) {
        let Payload::Packet { element, atk, dtype, penetrate_ratio, penetrate_fixed, heal, enemy_callbacks, own_buffs, attachment } = &p.payload else { return };
        let Some(s) = p.source else { return };
        //  /: the live form reads the source's atk
        // here; uses the launch cache.
        let mut atk = atk.resolve(self.world.stats[s as usize].atk);
        if let Some(k) = scale {
            atk = atk.mul(k);
        }
        if *heal {
            // AbilityStandard.OnCastOnTarget runs AbilityAttachment.Apply (L70) before the cast actions for
            // a heal cast too: the authored operator attachments (Limbus rows; none in a vanilla battle) apply here.
            self.operator_attachments_hit(s, x, 1);
            self.equipment_wave48_c_normal_heal(s, x, atk);
            self.support_normal_heal(s,x);
            self.misc_talent_normal_heal(s,x,atk);
            self.ammo_after_heal(s, x);
            return;
        }
        let hp_before=self.world.hp[x as usize];
        self.ability_group_projectile_begin_hit(Some(s),x);
        if *attachment{self.equipment_native_ability_hit(s,x);}
        let direct_box_hit = *enemy_callbacks
            && p.spec.hits.as_ref().is_some_and(|plan| plan.root_box_half.is_some());
        if direct_box_hit {
            // Projectile.ActionController.OnHitTarget attaches the active
            // buffs and ability attachments before executing the hit action.
            for &spec in own_buffs.iter().flatten() {
                self.add_buff(spec, x, Some(s));
            }
            self.comp_on_attack_hit_attachments(s, x);
        }
        // Projectile.ActionController.OnHitTarget: _AttachBuffs and
        // AbilityAttachment.Apply (the Trait PassiveAttachmentAbility
        // `_additiveActiveBuffs`, fc4ec0) run before _RunActions(0) deals
        // the damage, so a killing hit still attaches the slow and the death
        // clears it. P3 c6-orchid 1702: buff_start, finish, then damage.
        if !*enemy_callbacks { self.trait_slow_hit(s, x); }
        let attack_type = if direct_box_hit && x != p.trace {
            crate::damage_context::SourceAttackType::SPLASH
        } else {
            crate::damage_context::SourceAttackType::NORMAL
        };
        let accepted = self.deal_damage_typed_outcome(s, x, atk, *dtype, *penetrate_ratio, *penetrate_fixed,false,Some(attack_type)).0;
        if *attachment {self.comp_on_attack_hit_attachments(s,x);}
        self.ability_group_projectile_end_hit(p.id,x,*dtype,(hp_before-self.world.hp[x as usize]).max(Fp::ZERO));
        if accepted { if let Some(hit) = element { self.enemy_element_attack_hit(s,x,*hit); } }
        // C10-O skill hit crowd control riding on the projectile.
        if !*enemy_callbacks {
            self.projectile_hit_cc(p.id, s, x);
            self.small_c_projectile_hit(p.id,s,x);
            self.ammo_on_hit(s, x);
        }
        if *enemy_callbacks && self.world.alive[s as usize] {
            self.talent_on_attack_hit(s, x);
            if direct_box_hit { return; }
            match own_buffs {
                // Review round 4 假设：: only the casting
                // RangedAttack's own list (after the damage, as before);
                // the owner's other normal-attack abilities' lists stay
                // with their own casts.
                Some(specs) => {
                    for &spec in specs {
                        if !self.world.alive[x as usize] { break; }
                        self.add_buff(spec, x, Some(s));
                    }
                    if self.world.alive[x as usize] { self.comp_on_attack_hit_attachments(s, x); }
                }
                None => self.comp_on_attack_hit(s, x),
            }
        }
    }

    /// Review round 3: the reach of a projectile with a hit plan
    /// (Projectile.DealProjectileReached ): each reach behaviour
    /// in component order hits every live unit within the plan radius of
    /// the reach point passing its target options (ascending uid
    /// 假设：), then the trace target when
    /// `_alwaysHitTraceTarget*` and not already hit; the stop follows at
    /// once or `_delayAfterReached` later (A-9302).
    fn projectile_plan_reach(&mut self, p: &Projectile, plan: &crate::projectile_hits::HitPlan) {
        self.projectile_extra_reached(p);
        let mut already = Vec::new();
        if let Some(ch) = &plan.chain {
            let n = self.projectile_chain_reach(p, plan, ch, &mut already);
            self.emit_reach(p, n, "reached");
            return;
        }
        let mut n = match self.plan_stages(p, plan, &plan.reach, &mut already, false) {
            Ok(count) => count,
            Err(why) => {
                self.refuse(crate::backend::Mech::SplashOrMultiTarget, why);
                return;
            }
        };
        if plan.trace_at_reach && self.world.alive[p.trace as usize] && self.plan_check_hit(plan, &mut already, p.trace) {
            self.projectile_extra_active(p,p.trace);
            self.packet_hit(p, p.trace, None);
            n += 1;
        }
        self.emit_reach(p, n, "reached");
        if plan.stop.iter().all(|s| !s.valid) && plan.extra_buffs.is_empty() {
            return;
        }
        if plan.stop_delay > Fp::ZERO {
            self.projectile_stops.push(PendingStop { p: p.clone(), left: plan.stop_delay, already });
        } else {
            self.projectile_stop(p, &mut already);
        }
    }

    /// ChainLightningHitBehaviour at the reach (`projectile_hits::ChainHit`):
    /// select the whole chain first, then hit it in order. P3 c10-pudd
    /// (20261118-080339) 872: 310 on the first slime, 263.5 on the second;
    /// 941: 310 / 263.5 / 179.18 (x0.85 per jump).
    fn projectile_chain_reach(&mut self, p: &Projectile, plan: &crate::projectile_hits::HitPlan, ch: &crate::projectile_hits::ChainHit, already: &mut Vec<(Uid, Fp)>) -> u32 {
        let src = p.source.unwrap_or(p.trace);
        let mut list: Vec<Uid> = Vec::new();
        let mut at = p.pos;
        while list.len() < ch.max_target {
            // [猜想] equal distance: the native virtual hook comparison is not
            // modelled; the smaller uid wins.
            let next = self.live_hostiles().iter().chain(self.live_ops.iter()).copied()
                .filter(|&x| !list.contains(&x) && self.passes(src, x, ch.filter) && self.circle_range_finds(at, plan.radius, x))
                .min_by_key(|&x| (crate::route::distance(at, self.world.pos[x as usize]), x));
            let Some(x) = next else { break };
            list.push(x);
            at = self.world.pos[x as usize];
        }
        let mut scale = Fp::ONE;
        let mut n = 0;
        for (i, &x) in list.iter().enumerate() {
            if i > 0 { scale = scale.mul(ch.atk_scale).max(Fp::ZERO); }
            if !self.world.alive[x as usize] || !self.plan_check_hit(plan, already, x) { continue; }
            self.projectile_extra_active(p, x);
            self.packet_hit(p, x, Some(scale));
            n += 1;
        }
        n
    }

    /// A CircleRange FindTargets body test: an enemy by its root Collider2D
    /// (`enemy_root_geometry::Geometry::overlaps_circle`), any other unit
    /// by its centre.
    fn circle_range_finds(&self, centre: (Fp, Fp), r: Fp, x: Uid) -> bool {
        match self.world.enemy[x as usize] {
            Some(e) => self.level.enemies[e.template as usize].root_geometry.as_ref()
                .expect("enemy spawn validates source Collider2D geometry")
                .overlaps_circle(self.world.pos[x as usize], centre, r),
            None => crate::route::distance(centre, self.world.pos[x as usize]) <= r,
        }
    }

    /// HitBehaviour.OnProjectileStop at the reach point.
    fn projectile_stop(&mut self, p: &Projectile, already: &mut Vec<(Uid, Fp)>) {
        let Some(plan) = p.spec.hits.clone() else {self.projectile_extra_finish(p,false);return;};
        let n = match self.plan_stages(p, &plan, &plan.stop, already, true) {
            Ok(count) => count,
            Err(why) => {
                self.refuse(crate::backend::Mech::SplashOrMultiTarget, why);
                return;
            }
        };
        self.projectile_extra_finish(p,false);
        self.emit_reach(p, n, "stopped");
    }

    /// CheckTargetAlreadyHitAndUpdate: false when `x` is already
    /// hit (entry negative or later than now), else records the entry.
    fn plan_check_hit(&self, plan: &crate::projectile_hits::HitPlan, already: &mut Vec<(Uid, Fp)>, x: Uid) -> bool {
        let now = self.play_time;
        if let Some(&(_, e)) = already.iter().find(|(u, _)| *u == x) {
            if e < Fp::ZERO || e > now {
                return false;
            }
        }
        let entry = if plan.keep < Fp::ZERO { -Fp::ONE } else { now + plan.keep };
        match already.iter_mut().find(|(u, _)| *u == x) {
            Some(slot) => slot.1 = entry,
            None => already.push((x, entry)),
        }
        true
    }

    fn plan_stages(&mut self, p: &Projectile, plan: &crate::projectile_hits::HitPlan, stages: &[crate::projectile_hits::HitStage], already: &mut Vec<(Uid, Fp)>, stop: bool) -> Result<u32, String> {
        let src = p.source.unwrap_or(p.trace);
        let mut n = 0;
        for st in stages.iter().filter(|s| s.valid) {
            let mut v: Vec<Uid> = if let Some(half) = plan.root_box_half {
                self.projectile_box_targets(src, p.pos, half, st.filter)?
            } else {
                self.live_hostiles().iter().chain(self.live_ops.iter()).copied()
                    .filter(|&x| self.passes(src, x, st.filter) && crate::route::distance(p.pos, self.world.pos[x as usize]) <= plan.radius)
                    .collect()
            };
            v.sort_unstable();
            v.dedup();
            if let Some(source)=p.source{self.small_b_splash_begin(source,v.len());}
            let scaled = st.trace.is_some() || st.exclude.is_some() || st.extra.is_some();
            for x in v {
                if !self.world.alive[x as usize] || !self.plan_check_hit(plan, already, x) {
                    continue;
                }
                self.projectile_extra_active(p,x);
                if stop {self.projectile_extra_stop_hit(p,x);}
                self.packet_hit(p, x, scaled.then(|| st.scale(x == p.trace)));
                n += 1;
            }
        }
        Ok(n)
    }

    fn projectile_box_targets(&self, src: Uid, center: (Fp, Fp), half: [f32; 2], filter: crate::component::TargetFilter) -> Result<Vec<Uid>, String> {
        let mut targets = Vec::new();
        for &target in &self.world.registered_units {
            let u = target as usize;
            if !self.world.alive[u] || !self.passes(src, target, filter)
                || (filter.tf && self.world.unit_meta[u].actual_character
                    && self.world.op_state[u] == super::combat::OP_BORN)
            {
                continue;
            }
            let (x, y) = self.world.pos[u];
            let gap = (x.as_f32() - center.0.as_f32(), y.as_f32() - center.1.as_f32());
            let overlaps = if let Some(e) = self.world.enemy[u] {
                let template = &self.level.enemies[e.template as usize];
                template.root_geometry.as_ref()
                    .map_err(|err| format!("{}: projectile target collider: {err}", template.prefab))?
                    .overlaps_plain_box(gap, half)
            } else {
                let key = &self.world.unit_meta[u].id;
                if let Some(cp) = self.custom_profiles.operator(key) {
                    crate::enemy_root_geometry::plain_box_overlaps_circle(gap, half, cp.collider_radius.max(0.05) as f32)
                } else {
                    crate::physical_range::plain_box_overlaps_character(key, gap, half).map_err(|err| err.to_string())?
                }
            };
            if overlaps { targets.push(target); }
        }
        Ok(targets)
    }
}
