//! PC2.7.91 BObject allocation and DefaultGameMode entity pool release.
//! get_isValid6b0340 is `instanceUid != 0`, independent of alive/Born/Init.
//! OnAllocate6afbd0 publishes a nonzero UID before Reset and registration;
//! OnRecycle6afcb0 unregisters the BObject before clearing its UID to zero.
//! World Uids are never reused, so retaining the zero/nonzero predicate is
//! sufficient for reference validity without inventing native global UID values.
use crate::{
    battle::Battle,
    event::Sink,
    world::{Uid, World},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Allocation {
    /// Exact predicate of the original instanceUid field, not Entity.alive.
    pub nonzero_uid: bool,
    pub recycle_wait: Option<RecycleWait>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RecycleWait {
    pub coroutine: u64,
    pub remaining_frames: i32,
}
impl Allocation {
    pub fn on_allocate() -> Self {
        Self {
            nonzero_uid: true,
            recycle_wait: None,
        }
    }
}

impl World {
    pub(crate) fn bobject_is_valid(&self, uid: Uid) -> Result<bool, String> {
        self.bobjects
            .get(uid as usize)
            .map(|a| a.nonzero_uid)
            .ok_or("BObject allocation field missing".into())
    }
    /// Reset6afe70 clears these lifecycle fields but never the instance UID.
    pub(crate) fn bobject_on_reset(&mut self, uid: Uid) -> Result<(), String> {
        self.bobjects
            .get(uid as usize)
            .ok_or("BObject.Reset allocation missing")?;
        self.inited[uid as usize] = false;
        self.born_phase[uid as usize] = crate::world::BornPhase::Allocated;
        self.disappeared[uid as usize] = false;
        Ok(())
    }
    /// Tail of BObject.OnRecycle, after Unit/Entity virtual recycle callbacks.
    pub(crate) fn bobject_on_recycle(&mut self, uid: Uid) -> Result<(), String> {
        let allocation = self
            .bobjects
            .get_mut(uid as usize)
            .ok_or("BObject.OnRecycle allocation missing")?;
        allocation.nonzero_uid = false;
        allocation.recycle_wait = None;
        Ok(())
    }
}

/// AsyncUtil float WaitForFixedSeconds676b10/68ff50: f32 divide by actual
/// deltaPlayTime, MathUtil.RoundToInt(float) ties-even, then max(frameCnt,1).
pub(crate) fn wait_frames(delay: f32, delta: f32) -> Result<i32, String> {
    if !delta.is_finite() || delta <= 0.0 {
        return Err("BObject recycle deltaPlayTime invalid".into());
    }
    let n = (delay / delta) as f64;
    let trunc = n.trunc();
    let fraction = n - trunc;
    let round = if fraction.abs() == 0.5 {
        if (trunc as i64) & 1 == 0 {
            trunc
        } else {
            trunc + fraction.signum()
        }
    } else if n >= 0.0 {
        (n + 0.5).floor()
    } else {
        (n - 0.5).ceil()
    };
    let value = if !round.is_finite() || round < i32::MIN as f64 || round > i32::MAX as f64 {
        i32::MIN
    } else {
        round as i32
    };
    Ok(value.max(1))
}

impl<S: Sink> Battle<S> {
    pub(crate) fn bobject_lifecycle_error(&mut self, why: String) {
        self.refuse(crate::backend::Mech::Component, why.clone());
        if self.strict_error.is_none() {
            self.strict_error = Some(format!("BObject source/Host failure: {why}"));
        }
    }
    fn native_recycle_delay(&self, uid: Uid) -> Result<f32, String> {
        let u = uid as usize;
        let meta = self
            .world
            .unit_meta
            .get(u)
            .ok_or("delayToRecycle allocation missing")?;
        match meta.native_kind {
            // Character ctoraae1f0/OnResetaa3f20 and Enemy ctorac9870/
            // OnResetabff40 both write m_delayToRecycle=1f. No other writers
            // occur in the readable PC91 Character/Enemy method population.
            // PropLikeStaticBlockToken.ctor -> Token.ctor; RallyPoint
            // ctor -> Trap.ctor.
            "Character" | "Token" | "PropLikeStaticBlockToken" | "Enemy" => Ok(1.0),
            "Trap" | "MapDependentTrap" | "BossHudTrap" | "RallyPoint" => {
                let key = self.world.op[u]
                    .as_ref()
                    .map(|o| self.ops[o.template as usize].char_id.as_str())
                    .unwrap_or(meta.id.as_str());
                let raw = if let Some(asset) = crate::predefined_assets::entity(key) {
                    let components = asset["components"].as_array()
                        .ok_or("Trap recycle component array missing")?;
                    let mut roots = components.iter()
                        .filter(|c| c["fields"].get("_customRecycleDelay").is_some());
                    let raw = &roots.next().ok_or("Trap _customRecycleDelay source field missing")?["fields"];
                    if roots.next().is_some() {
                        return Err("Trap recycle delay component identity ambiguous".into());
                    }
                    raw
                } else {
                    // Crowd summons have their own actual root catalogue;
                    // these scalar inputs do not admit any ability payload.
                    let root=crate::token_native_roots::root(key)
                        .ok_or_else(||format!("Trap {key}: recycle delay source asset missing"))?;
                    if root["class"].as_str()!=Some(meta.native_kind) {
                        return Err(format!("Trap {key}: recycle receiver class differs from original root"));
                    }
                    &root["fields"]
                };
                let custom = match &raw["_customRecycleDelay"] {
                    serde_json::Value::Bool(v) => *v,
                    v if v.as_i64() == Some(0) => false,
                    v if v.as_i64() == Some(1) => true,
                    _ => return Err("Trap _customRecycleDelay bool missing".into()),
                };
                if custom {
                    Ok(raw["_overrideRecycleDelay"]
                        .as_f64()
                        .ok_or("Trap _overrideRecycleDelay float missing")?
                        as f32)
                } else {
                    Ok(1.0)
                }
            }
            "Entity" => Ok(0.0), // base get_delayToRecycle734830
            kind => Err(format!(
                "{kind}.get_delayToRecycle native receiver not established"
            )),
        }
    }
    /// Unit.OnRecycleb199f0 unregisters UnitManager before Entity.OnRecycle
    /// clears BuffContainer and finally BObject.OnRecycle clears instanceUid.
    pub(crate) fn native_bobject_recycle(&mut self, uid: Uid) -> Result<(), String> {
        if !self.world.bobject_is_valid(uid)? {
            return Ok(());
        }
        self.world.unregister_unit(uid);
        let before = self.node_refusal_epoch;
        self.clear_buffs(uid, "owner_recycle");
        if self.node_refusal_epoch != before {
            return Err("BObject recycle BuffContainer callback refused".into());
        }
        self.world.bobject_on_recycle(uid)
    }
    /// DefaultGameMode.DestroyEntityc9c740, after FinishMe's OnFinish virtual
    /// has returned. A dead or leaked Entity remains valid while its original
    /// pool coroutine waits. Other reasons recycle synchronously.
    pub(crate) fn native_destroy_finished_entity(
        &mut self,
        uid: Uid,
        reason: u8,
    ) -> Result<(), String> {
        if !self.world.bobject_is_valid(uid)? {
            return Ok(());
        }
        let delayed =
            crate::world::finish::is_death(reason) || reason == crate::world::finish::REACH_EXIT;
        let delay = if delayed {
            self.native_recycle_delay(uid)?
        } else {
            0.0
        };
        // BObject.DestroyMe6af9f0 uses MathUtil.LE(float,0), epsilon1e-5.
        if delay < 1.0e-5 {
            return self.native_bobject_recycle(uid);
        }
        let frames = wait_frames(delay, self.dt.as_f32())?;
        if self.world.bobjects[uid as usize].recycle_wait.is_some() {
            return Err("BObject duplicate delayed DestroyEntity".into());
        }
        self.native_next_coroutine = self.native_next_coroutine.wrapping_add(1);
        let id = self.native_next_coroutine;
        self.world.bobjects[uid as usize].recycle_wait = Some(RecycleWait {
            coroutine: id,
            remaining_frames: frames,
        });
        self.native_coroutines.push((
            id,
            crate::common_ability::NativeCoroutineTarget::BObjectRecycle(uid),
        ));
        Ok(())
    }
    pub(crate) fn native_bobject_recycle_tick(&mut self, uid: Uid, id: u64) -> Result<(), String> {
        let Some(wait) = self
            .world
            .bobjects
            .get_mut(uid as usize)
            .and_then(|a| a.recycle_wait.as_mut())
        else {
            return Ok(());
        };
        if wait.coroutine != id {
            return Ok(());
        }
        // StartCoroutine68be10 already entered the nested wait and yielded.
        // RuntimeHandler68eb70 resumes it once per shared pending snapshot.
        wait.remaining_frames = wait.remaining_frames.wrapping_sub(1);
        if wait.remaining_frames > 0 {
            return Ok(());
        }
        self.native_bobject_recycle(uid)
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn r1_summon_recycle_uses_original_token_or_trap_receiver() {
        let (mut b,u)=enemy();
        for (key,kind) in [("token_10035_wisdel_wward","Token"),
                           ("token_10000_silent_healrb","Trap"),
                           ("token_10006_vodfox_doll","Trap"),
                           ("token_10044_wulfen_mine","Trap")] {
            let original=crate::token_native_roots::kind(key).unwrap();
            assert_eq!(original,kind);
            b.world.unit_meta[u as usize].native_kind=original;
            b.world.unit_meta[u as usize].id=key.into();
            assert_eq!(b.native_recycle_delay(u),Ok(1.0));
        }
        assert!(crate::token_native_roots::kind("missing_source_asset").is_err());
    }
    fn enemy() -> (Battle<crate::event::NullSink>, Uid) {
        crate::c21_tests::battle_with_enemy().expect("real enemy fixture required")
    }
    #[test]
    fn allocated_valid_before_init_born_and_during_temporary_unregister() {
        let (mut b, e) = enemy();
        let attrs = b.world.attrs[e as usize];
        let pos = b.world.pos[e as usize];
        let fresh = b.world.spawn_unborn(
            crate::event::Side::Enemy,
            b.world.class[e as usize],
            pos,
            attrs,
        );
        b.world.unit_meta[fresh as usize].native_kind = "Enemy";
        assert!(!b.world.inited[fresh as usize]);
        assert_eq!(b.unit_is_valid(fresh), Ok(true));
        b.world.register_unit(fresh);
        b.world.unregister_unit(fresh);
        assert_eq!(
            b.unit_is_valid(fresh),
            Ok(true),
            "registration changes never clear allocation UID"
        );
        b.world.alive[fresh as usize] = false;
        assert_eq!(
            b.unit_is_valid(fresh),
            Ok(true),
            "finish flags cannot clear allocated UID"
        );
        b.world.bobject_on_reset(fresh).unwrap();
        assert_eq!(
            b.unit_is_valid(fresh),
            Ok(true),
            "Reset preserves instanceUid"
        );
        b.native_bobject_recycle(fresh).unwrap();
        assert_eq!(b.unit_is_valid(fresh), Ok(false));
    }
    #[test]
    fn death_and_reach_exit_use_same_delayed_pool_release() {
        for reason in [
            crate::world::finish::HP_ZERO,
            crate::world::finish::REACH_EXIT,
        ] {
            let (mut b, e) = enemy();
            b.world.alive[e as usize] = false;
            b.native_destroy_finished_entity(e, reason).unwrap();
            let wait = b.world.bobjects[e as usize].recycle_wait.unwrap();
            assert_eq!(wait.remaining_frames, 30);
            assert_eq!(b.unit_is_valid(e), Ok(true));
            assert!(b.world.registered_units.contains(&e));
            for _ in 0..29 {
                b.native_bobject_recycle_tick(e, wait.coroutine).unwrap();
            }
            assert_eq!(b.unit_is_valid(e), Ok(true));
            b.native_bobject_recycle_tick(e, wait.coroutine).unwrap();
            assert_eq!(b.unit_is_valid(e), Ok(false));
            assert!(!b.world.registered_units.contains(&e));
        }
    }
    #[test]
    fn withdrawal_recycles_after_finish_callbacks_without_wait() {
        let (mut b, e) = enemy();
        b.finish_unit_code(e, None, "withdraw", crate::world::finish::WITHDRAW);
        assert_eq!(b.unit_is_valid(e), Ok(false));
        assert!(b.world.bobjects[e as usize].recycle_wait.is_none());
    }
    #[test]
    fn actual_escape_notifies_environment_and_cached_validity_expires_at_recycle() {
        let (mut b, e) = enemy();
        let data = crate::c10e_tests::data().unwrap();
        b.level.global_env_runes = vec![
            serde_json::json!({"key":"env_system_new","blackboard":[{"key":"key","valueStr":"env_026_act41side"}]}),
        ];
        b.init_environment_systems(data);
        assert!(b.environments.entities.entities.contains_key(&e));
        b.enemy_escape(e);
        assert!(!b.world.alive[e as usize]);
        assert_eq!(b.unit_is_valid(e), Ok(true));
        assert!(b.environments.entities.entities[&e].finished);
        assert!(!b
            .environments
            .entities
            .on_tile
            .values()
            .any(|list| list.contains(&e)));
        assert!(!b.environments.act41["env_026_act41side"]
            .registered_providers
            .contains(&e));
        let wait = b.world.bobjects[e as usize].recycle_wait.unwrap();
        for _ in 0..wait.remaining_frames {
            b.native_bobject_recycle_tick(e, wait.coroutine).unwrap();
        }
        assert_eq!(b.unit_is_valid(e), Ok(false));
        assert!(!b
            .refused
            .iter()
            .any(|(_, s)| s.contains("inactive allocation recycle state")));
    }
    #[test]
    fn float_wait_uses_real_delta_and_half_even_rounding() {
        assert_eq!(wait_frames(1.0, 1.0 / 30.0).unwrap(), 30);
        assert_eq!(wait_frames(2.5, 1.0).unwrap(), 2);
        assert_eq!(wait_frames(3.5, 1.0).unwrap(), 4);
    }
}
