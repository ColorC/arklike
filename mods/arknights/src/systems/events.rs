//! C4 presentation events (vfx-v1 report §4). Everything here runs only
//! when the sink is enabled (`S::ENABLED`); none of it feeds back into the
//! battle state, so the benchmark path and the rules are unchanged.
//!
//! * `move` -- an enemy's per-tick displacement, as a velocity in tiles/s,
//!   changed: emitted when |v - v_last|_1 > 0.01 tiles/s, or on start /
//!   stop. `logic.reason` = start | stop | turn (direction changed by more
//!   than ~0.5 deg) | speed. `post.x/y` = position after the tick,
//!   `logic.vx/vy` = the new velocity; the renderer extrapolates linearly
//!   until the next `move` (or `block_change` / `death` / `escape`).
//!   C7: that is the `render` event level. At the `core` level (batch
//!   default, `battle::EventLevel`) a `move` is emitted only on `start` /
//!   `stop`, when the enemy becomes `blocked`, and when it passes to the
//!   next route node (`waypoint`); same fields, `pre.vx/vy` = the last
//!   velocity emitted at that level.
//! * `cost_change` -- `logic.reason` natural (cost_increase_time tick) |
//!   deploy (value = -cost) | trait_cost_on_kill (C3); `pre.cost`,
//!   `post.cost`.
//! * `attack_start` render hints (`logic.anim_*`, `logic.projectile_*`,
//!   `logic.hit_frame`): the engine still settles the packet on the
//!   attack_start frame (AttackHitTiming, `hit_frame` = that frame); the
//!   Spine clip's OnAttack time and the projectile prefab speed are given so
//!   the renderer can place wind-up and flight without guessing.
//! * `abnormal_change` -- the owner's abnormal flag set changed (`pre.abnormal`,
//!   `post.abnormal`, `logic.flags` names of the new set).

use crate::battle::Battle;
use crate::event::{Kind, Payload, Sink};
use crate::fp::Fp;
use crate::world::Uid;
use serde_json::{json, Map, Value};

pub use td_core::event::{abnormal_names, AttackHint};

fn r6(x: f64) -> Value {
    json!((x * 1_000_000.0).round() / 1_000_000.0)
}

impl<S: Sink> Battle<S> {
    /// Prefab key of a unit (operator char id / enemy key).
    fn unit_key(&self, uid: Uid) -> Option<&str> {
        let u = uid as usize;
        if self.enemy_host(uid) {
            self.world.enemy[u].as_ref().map(|e| self.level.enemies[e.template as usize].prefab.as_str())
        } else {
            self.world.op[u].as_ref().map(|o| self.ops[o.template as usize].char_id.as_str())
        }
    }

    pub(crate) fn attack_hint(&self, uid: Uid) -> AttackHint {
        let p = crate::prefab::get();
        let Some(key) = self.unit_key(uid) else { return AttackHint::default() };
        let anim = p.attack_anims.get(key);
        let projectile = if self.enemy_host(uid) {
            p.enemy(key).and_then(|e| e.attack.as_ref()).and_then(|a| a.projectile.as_deref())
        } else {
            p.op_projectile.get(key).map(String::as_str)
        };
        AttackHint {
            anim_on_attack: anim.and_then(|a| a.on_attack),
            anim_duration: anim.map(|a| a.duration),
            projectile,
            projectile_speed: projectile.and_then(|k| p.projectiles.get(k)).and_then(|x| x.speed),
        }
    }

    /// Before an enemy's update slot (sink-enabled only): its route step and
    /// whether it is blocked, for the C7 core `move` rule.
    pub(crate) fn move_probe(&self, uid: Uid) -> (u32, bool) {
        let u = uid as usize;
        (self.world.mover[u].map(|m| m.step as u32).unwrap_or(0), self.world.blocked_by[u].is_some())
    }

    /// After an enemy's update slot: emit `move` by the event level
    /// (`battle::EventLevel`). Render: on a velocity change (C4 rule).
    /// Core: on start / stop, on becoming blocked, on passing to the next
    /// route node. Neither reads back into the battle state.
    pub(crate) fn track_move(&mut self, uid: Uid, p0: (Fp, Fp), s0: (u32, bool)) {
        let u = uid as usize;
        if self.move_vel.len() <= u {
            self.move_vel.resize(u + 1, (0.0, 0.0));
        }
        if !self.world.alive[u] {
            return;
        }
        let p1 = self.world.pos[u];
        let dt = self.dt.to_f64();
        let v = ((p1.0 - p0.0).to_f64() / dt, (p1.1 - p0.1).to_f64() / dt);
        let last = self.move_vel[u];
        let still = |w: (f64, f64)| w.0.abs() + w.1.abs() <= 1e-9;
        let reason = match self.events {
            crate::battle::EventLevel::Render => {
                if (v.0 - last.0).abs() + (v.1 - last.1).abs() <= 0.01 {
                    return;
                }
                if still(last) {
                    "start"
                } else if still(v) {
                    "stop"
                } else {
                    let (a, b) = (v.0.hypot(v.1), last.0.hypot(last.1));
                    let cos = (v.0 * last.0 + v.1 * last.1) / (a * b);
                    if cos < 0.99996 {
                        "turn"
                    } else {
                        "speed"
                    }
                }
            }
            crate::battle::EventLevel::Core => {
                let (step1, blocked1) = self.move_probe(uid);
                if still(last) && !still(v) {
                    "start"
                } else if !still(last) && still(v) {
                    "stop"
                } else if blocked1 && !s0.1 {
                    "blocked"
                } else if step1 != s0.0 && !still(v) && (v.0 - last.0).abs() + (v.1 - last.1).abs() > 0.01 {
                    // next route node with a changed velocity (a straight
                    // constant-speed walk through nodes stays one segment)
                    "waypoint"
                } else {
                    return;
                }
            }
        };
        self.move_vel[u] = v;
        let me = self.world.uref(uid);
        self.emit(Kind::Move, Some(me), None, || {
            let mut logic = Map::new();
            logic.insert("reason".into(), json!(reason));
            logic.insert("vx".into(), r6(v.0));
            logic.insert("vy".into(), r6(v.1));
            logic.insert("speed".into(), r6(v.0.hypot(v.1)));
            let mut pre = Map::new();
            pre.insert("vx".into(), r6(last.0));
            pre.insert("vy".into(), r6(last.1));
            let mut post = Map::new();
            post.insert("x".into(), r6(p1.0.to_f64()));
            post.insert("y".into(), r6(p1.1.to_f64()));
            Payload::Raw { logic, pre, post }
        });
    }

    pub(crate) fn emit_cost_change(&mut self, who: Option<Uid>, reason: &'static str, pre: i64, post: i64) {
        if post<pre{if let Some(o)=who{self.equipment_mode_cost_paid(o,pre-post);}}
        if post<pre&&matches!(reason,"cast_skill_with_cost"|"literal_equipment_skill_cost"){if let Some(o)=who{self.equipment_family_paid(o,pre-post);}}
        if post<pre&&reason!="deploy" {if let Some(o)=who{self.small_b_spent(o);}}
        if post>pre {if let Some(o)=who{self.stats_cost(o,post-pre);}}
        let r = who.map(|w| self.world.uref(w));
        self.emit(Kind::CostChange, r, None, || {
            let mut logic = Map::new();
            logic.insert("reason".into(), json!(reason));
            logic.insert("value".into(), json!(post - pre));
            let mut a = Map::new();
            a.insert("cost".into(), json!(pre));
            let mut b = Map::new();
            b.insert("cost".into(), json!(post));
            Payload::Raw { logic, pre: a, post: b }
        });
    }

    pub(crate) fn emit_abnormal_change(&mut self, uid: Uid, pre: u32, post: u32) {
        let me = self.world.uref(uid);
        self.emit(Kind::AbnormalChange, Some(me), None, || {
            let mut logic = Map::new();
            logic.insert("flags".into(), json!(abnormal_names(post)));
            logic.insert("added".into(), json!(abnormal_names(post & !pre)));
            logic.insert("removed".into(), json!(abnormal_names(pre & !post)));
            let mut a = Map::new();
            a.insert("abnormal".into(), json!(pre));
            let mut b = Map::new();
            b.insert("abnormal".into(), json!(post));
            Payload::Raw { logic, pre: a, post: b }
        });
    }
}
