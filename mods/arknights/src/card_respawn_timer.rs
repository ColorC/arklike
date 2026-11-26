//! Deck.Card m_respawnTimer's actual Q32 state. ready_frame is a derived
//! compatibility deadline, never an input used to recover remaining time.
//! Reset6ee800/6ee690, OnTick6ed530 -> PeriodicTimer.Update1e4b380,
//! RemainingRespawnTimeModifier718be0/718d30 and Card._UpdateCardBuff6f0c30.
use crate::{battle::Battle, event::Sink, fp::Fp};

#[cfg(all(test, feature = "repo-tests"))]
pub const CARD_DT: Fp = Fp::from_raw(143_165_440);

#[derive(Clone, Debug, PartialEq)]
pub struct RechargePlan {
    pub key: String,
    pub count: crate::nodes::BbRef,
    pub timing: i32,
    pub refresh: bool,
}
pub(crate) fn compile_recharge(
    v: &serde_json::Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<RechargePlan, String> {
    let timing = match v["_rechargeTiming"].as_str() {
        Some("NORMAL") => 0,
        Some("ON_FINISH") => 1,
        _ => return Err("RechargeTokenByKey rechargeTiming missing".into()),
    };
    let refresh = v["_refreshRemainingCnt"]
        .as_bool()
        .or_else(|| {
            v["_refreshRemainingCnt"]
                .as_i64()
                .filter(|v| matches!(v, 0 | 1))
                .map(|v| v != 0)
        })
        .ok_or("RechargeTokenByKey refreshRemainingCnt missing")?;
    Ok(RechargePlan {
        key: strings("token_key")
            .or_else(|| v["_tokenKey"].as_str().map(str::to_owned))
            .ok_or("RechargeTokenByKey token key missing")?,
        count: crate::nodes::bbref("cnt", bb),
        timing,
        refresh,
    })
}

/// Card ctor callback71e770 initializes queue=0 and remaining=initialCnt;
/// Init6ec670 makes state READY(1). Policy is virtual slot11, not CLR type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeCard {
    pub state: u8,
    pub policy: u8,
    pub queued_respawn_count: i32,
    pub new_respawn_period: Fp,
    pub recharge_count: i32,
    pub recharge_only_once: bool,
    pub infinity: bool,
    pub max_deploy: Option<i32>,
    pub max_stack: Option<i32>,
    pub dont_occupy_max_deploy: bool,
    pub add_cost_count: bool,
}
impl NativeCard {
    pub fn from_template(t: &crate::data::OperatorTemplate) -> Result<Self, String> {
        let period = Fp::from_int(t.respawn_time_data.unwrap_or(t.respawn_time).max(0));
        let mut result = Self {
            state: 1,
            policy: 1,
            queued_respawn_count: 0,
            new_respawn_period: period,
            recharge_count: 0,
            recharge_only_once: false,
            infinity: true,
            max_deploy: None,
            max_stack: None,
            dont_occupy_max_deploy: false,
            add_cost_count: true,
        };
        if let Some(p) = &t.level_token_card {
            result.policy = u8::try_from(p.policy.ok_or("TokenCard cardPolicy absent")?)
                .map_err(|_| "TokenCard cardPolicy outside u8")?;
            if result.policy > 2 {
                return Err("TokenCard cardPolicy outside native branches".into());
            }
            result.infinity = p.infinity.ok_or("TokenCard isInfinity absent")?;
            result.recharge_only_once = p
                .recharge_only_once
                .ok_or("TokenCard rechargeOnlyOnce absent")?;
            result.max_deploy = Some(
                i32::try_from(p.max_deploy.ok_or("TokenCard maxDeployCnt absent")?)
                    .map_err(|_| "TokenCard maxDeployCnt outside i32")?,
            );
            result.max_stack = Some(
                i32::try_from(p.max_deck_stack.ok_or("TokenCard maxDeckStackCnt absent")?)
                    .map_err(|_| "TokenCard maxDeckStackCnt outside i32")?,
            );
        }
        Ok(result)
    }
    /// Draw6eb980, after CheckDrawable. Returns whether Reset(timer,newPeriod)
    /// is called. Policy2 can keep ticking in state4 while another charge draws.
    pub fn draw(
        &mut self,
        remaining: &mut i32,
        freely: bool,
        force_reduce: bool,
        dont_update: bool,
    ) -> bool {
        if !self.infinity && (!freely || force_reduce) {
            *remaining = remaining.wrapping_sub(1);
        }
        if dont_update {
            return false;
        }
        match self.policy {
            1 => {
                self.state = 2;
                false
            }
            2 => {
                if self.queued_respawn_count >= *remaining && self.queued_respawn_count >= 1 {
                    self.state = 3;
                }
                false
            }
            _ => {
                self.state = 3;
                true
            }
        }
    }
    /// Card.OnRecycle6ecc70; TokenCard override then adjusts spawned count.
    pub fn recycle(&mut self, remaining: i32) -> bool {
        match self.policy {
            1 if self.state == 2 => {
                self.state = 3;
                true
            }
            2 => {
                if self.state == 4 || remaining <= self.queued_respawn_count {
                    if self.state == 3 || self.queued_respawn_count < remaining {
                        return false;
                    }
                    self.state = 3;
                } else {
                    self.state = 4;
                }
                true
            }
            _ => false,
        }
    }
    /// TokenCard.Recharge71d4d0 / ForceRecharge71c510. Timing1 enqueues;
    /// timing0 is the only timing gated by rechargeOnlyOnce.
    pub fn recharge(
        &mut self,
        remaining: &mut i32,
        cnt: i32,
        timing: i32,
        refresh: bool,
        force_extend: Option<bool>,
    ) -> Result<bool, String> {
        if self.infinity || (timing == 0 && self.recharge_only_once && self.recharge_count >= 1) {
            return Ok(false);
        }
        let mut max = self
            .max_stack
            .ok_or("TokenCard recharge maxDeckStackCnt absent")?;
        if let Some(extend) = force_extend {
            max = max.wrapping_add(cnt);
            self.max_stack = Some(max);
            if extend {
                self.max_deploy = Some(
                    self.max_deploy
                        .ok_or("TokenCard force recharge maxDeployCnt absent")?
                        .wrapping_add(cnt),
                );
            }
        }
        *remaining = if refresh {
            cnt
        } else {
            remaining.wrapping_add(cnt)
        }
        .min(max);
        if self.recharge_only_once {
            self.recharge_count = self.recharge_count.wrapping_add(1);
        }
        if self.policy == 2 && timing == 1 {
            self.queued_respawn_count = self
                .queued_respawn_count
                .wrapping_add(cnt)
                .min(*remaining)
                .max(0);
        }
        Ok(true)
    }
    /// OnTick6ed530 after PeriodicTimer.Update returns true. Only policy2
    /// consumes queue; resetting the next charge always publishes state4.
    pub fn timer_finished(&mut self) -> bool {
        if self.policy == 2 && self.queued_respawn_count > 0 {
            self.queued_respawn_count = self.queued_respawn_count.wrapping_sub(1);
            if self.queued_respawn_count > 0 {
                self.state = 4;
                return true;
            }
        }
        self.state = 1;
        false
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NativeRespawnTimer {
    pub period: Fp,
    pub remaining: Fp,
    /// Timer is running for Card.state3 or4. Setting remaining to zero does
    /// not change native state until the following Card.OnTick.
    pub respawning: bool,
}
impl NativeRespawnTimer {
    pub fn reset(period: Fp) -> Self {
        let period = period.max(Fp::ZERO);
        Self {
            period,
            remaining: period,
            respawning: true,
        }
    }
    pub fn update(&mut self, delta: Fp) {
        if !self.respawning {
            return;
        }
        self.remaining = (self.remaining - delta).max(Fp::ZERO);
        if self.remaining == Fp::ZERO {
            self.respawning = false;
        }
    }
    pub fn set_remaining(&mut self, value: Fp) {
        // PeriodicTimer.SetRemainingTime1e4b1e0 has only the upper bound.
        self.remaining = value.min(self.period);
    }
    pub fn ready_frame(&self, frame: u32, delta: Fp) -> Result<u32, String> {
        if !self.respawning {
            return Ok(frame);
        }
        if delta <= Fp::ZERO {
            return Err("native card deadline requires positive battle deltaTime".into());
        }
        let frames = (self.remaining.raw().max(0) as u64)
            .div_ceil(delta.raw() as u64)
            .max(1);
        frame
            .checked_add(
                u32::try_from(frames).map_err(|_| "native card countdown frame span overflow")?,
            )
            .ok_or_else(|| "native card countdown deadline overflow".into())
    }
    pub fn mark_invalid(&mut self) {
        self.period = Fp::from_int(-1);
        self.remaining = Fp::from_int(-1);
    }
    pub fn is_valid(&self) -> bool {
        self.period.raw() > 42950
    }
    /// 6f0c30 uses MathUtil.Equals(FP,FP), abs difference < EN5 raw42950, before
    /// SetRemainingTime. The one-shot modifier is removed after this pass.
    pub fn modify_remaining(&mut self, value: Fp, ratio: bool) {
        self.modify_remaining_with_validity(value, ratio, true);
    }
    fn modify_remaining_with_validity(&mut self, value: Fp, ratio: bool, require_valid: bool) {
        if !self.respawning || (require_valid && !self.is_valid()) {
            return;
        }
        let next = if ratio {
            self.remaining.mul(value)
        } else {
            self.remaining - value
        };
        if i128::from((self.remaining - next).raw()).abs() >= 42950 {
            // Card._UpdateCardBuff6f0c30 clamps below zero before the timer
            // applies its own period upper bound; preserve both call sites.
            self.set_remaining(next.max(Fp::ZERO));
        }
    }
}

/// Card ctor/Init transport, used by Battle's actual initial deck producer.
pub(crate) fn construct_card(
    t: &crate::data::OperatorTemplate,
) -> Result<crate::systems::deploy::Card, String> {
    let remaining = t
        .level_token_card
        .as_ref()
        .map(|p| {
            i32::try_from(p.initial)
                .map(i64::from)
                .map_err(|_| "TokenCard initialCnt outside i32")
        })
        .transpose()?;
    let native = match NativeCard::from_template(t) {
        Ok(native) => native,
        Err(why)
            if t.level_token_card
                .as_ref()
                .is_some_and(|p| p.refusal.is_some()) =>
        {
            // The unavailable hand row retains its exact original refusal;
            // no Card state, count limit or timer is fabricated for it.
            let _ = why;
            return Ok(crate::systems::deploy::Card {
                remaining,
                ..Default::default()
            });
        }
        Err(why) => return Err(why),
    };
    Ok(crate::systems::deploy::Card {
        remaining,
        native: Some(native),
        respawn_timer: Some(NativeRespawnTimer {
            period: native.new_respawn_period,
            remaining: native.new_respawn_period,
            respawning: false,
        }),
        ..Default::default()
    })
}
impl<S: Sink> Battle<S> {
    pub(crate) fn native_card_state(&self, ti: usize) -> Result<u8, String> {
        let card = self.cards.get(ti).ok_or("native card slot absent")?;
        card.native.map(|n| n.state).ok_or_else(|| {
            self.ops
                .get(ti)
                .and_then(|t| t.level_token_card.as_ref())
                .and_then(|p| p.refusal.clone())
                .unwrap_or_else(|| "native Card ctor/Init transport absent".into())
        })
    }
    pub(crate) fn native_card_change_state(&mut self, ti: usize, state: u8) -> Result<(), String> {
        self.cards
            .get_mut(ti)
            .ok_or("native ChangeStateManually card absent")?
            .native
            .as_mut()
            .ok_or("native ChangeStateManually Card transport absent")?
            .state = state;
        self.native_card_sync_deadline(ti)
    }
    pub(crate) fn card_respawning(&self, ti: usize) -> Result<bool, String> {
        let card = self
            .cards
            .get(ti)
            .ok_or("native respawning card slot absent")?;
        let state = self.native_card_state(ti)?;
        if matches!(state, 3 | 4) {
            if card.respawn_timer.is_none() {
                return Err("native remaining-respawn timer absent for cooling card".into());
            }
            return Ok(true);
        }
        // Expose legacy cooling writers that have not transported Card.state.
        if card.on_field.is_none() && card.respawn_timer.is_none() && card.ready_frame > self.frame
        {
            return Err("native remaining-respawn timer absent for cooling card".into());
        }
        Ok(false)
    }
    pub(crate) fn next_respawning_card(&self) -> Result<Option<usize>, String> {
        let mut next = None;
        for ti in 0..self.cards.len() {
            if self.card_respawning(ti)? {
                let key = (
                    self.cards[ti]
                        .respawn_timer
                        .ok_or("native respawning timer absent")?
                        .remaining,
                    ti,
                );
                if next.is_none_or(|old| key < old) {
                    next = Some(key);
                }
            }
        }
        Ok(next.map(|(_, ti)| ti))
    }
    pub(crate) fn native_card_sync_deadline(&mut self, ti: usize) -> Result<(), String> {
        let card = self
            .cards
            .get_mut(ti)
            .ok_or("native deadline card absent")?;
        let native = card.native.ok_or("native deadline Card transport absent")?;
        let timer = card
            .respawn_timer
            .as_mut()
            .ok_or("native deadline timer absent")?;
        timer.respawning = matches!(native.state, 3 | 4);
        // state4 remains drawable while its queued charge timer runs.
        card.ready_frame = if native.state == 3 {
            timer.ready_frame(self.frame, self.dt)?
        } else {
            self.frame
        };
        Ok(())
    }
    fn native_card_reset_timer(&mut self, ti: usize) -> Result<(), String> {
        let card = self.cards.get_mut(ti).ok_or("native reset card absent")?;
        let period = card
            .native
            .ok_or("native reset Card transport absent")?
            .new_respawn_period;
        card.respawn_timer = Some(NativeRespawnTimer::reset(period));
        self.native_card_sync_deadline(ti)
    }
    pub(crate) fn reset_card_respawn(&mut self, ti: usize, period: Fp) -> Result<(), String> {
        let native = self
            .cards
            .get_mut(ti)
            .ok_or("native reset card absent")?
            .native
            .as_mut()
            .ok_or("native reset Card transport absent")?;
        native.new_respawn_period = period.max(Fp::ZERO);
        native.state = 3;
        self.native_card_reset_timer(ti)
    }
    fn modify_card_respawn(&mut self, ti: usize, value: Fp, ratio: bool) -> Result<(), String> {
        if !self.card_respawning(ti)? {
            return Ok(());
        }
        let require_valid = self.native_card_state(ti)? == 3;
        self.cards[ti]
            .respawn_timer
            .as_mut()
            .ok_or("native remaining timer absent")?
            .modify_remaining_with_validity(value, ratio, require_valid);
        self.native_card_sync_deadline(ti)?;
        self.casting_card_tick();
        Ok(())
    }
    pub(crate) fn reduce_card_respawn(&mut self, ti: usize, value: Fp) -> Result<(), String> {
        self.modify_card_respawn(ti, value, false)
    }
    pub(crate) fn scale_card_respawn(&mut self, ti: usize, value: Fp) -> Result<(), String> {
        self.modify_card_respawn(ti, value, true)
    }
    pub(crate) fn finish_card_respawn(&mut self, ti: usize) {
        if let Some(card) = self.cards.get_mut(ti) {
            if let Some(native) = card.native.as_mut() {
                native.state = 1;
            }
            if let Some(timer) = card.respawn_timer.as_mut() {
                timer.remaining = Fp::ZERO;
                timer.respawning = false;
            }
            card.ready_frame = self.frame;
        }
    }
    /// The entire existing producer chain keeps FP until native timer Reset.
    pub(crate) fn native_card_period_for(
        &mut self,
        uid: crate::world::Uid,
        ti: usize,
    ) -> Result<Fp, String> {
        let base = self.ops.get(ti).ok_or("native period card data absent")?;
        let period = Fp::from_int(base.respawn_time_data.unwrap_or(base.respawn_time));
        let period = self.lifecycle_respawn_period(self.runtime_module_respawn_period(
            ti,
            self.small_c_redeploy_period(ti, self.passive_respawn_period(ti, period)),
        ));
        let period = self.casting_card_respawn_period(ti, period)?;
        let period = self.equipment_attack_respawn(uid, period);
        let period = self.remaining_layer_respawn(
            uid,
            self.relic_remaining_respawn(uid, self.dynamic_respawn(uid, period)),
        );
        let period = self.remaining_device_respawn(uid, period);
        let period = self.irene54_respawn(ti, period);
        let period = self.shadow54_owner_respawn(uid, period);
        let period =
            self.small_a_respawn_period(uid, self.global_talent_respawn_period(ti, period));
        let period = self.act44_respawn_period(ti, period);
        Ok(self.act46_card_period(ti, period)?.max(Fp::ZERO))
    }
    /// Actual Deck.Draw + TokenCard.OnSpawned transport. Normal deployments
    /// use freely=false; native free-spawn callers may call the full wrapper.
    pub(crate) fn native_card_deployed(
        &mut self,
        ti: usize,
        uid: crate::world::Uid,
    ) -> Result<(), String> {
        self.native_card_draw_deployed(ti, uid, false, false, false)
    }
    pub(crate) fn native_card_draw_deployed(
        &mut self,
        ti: usize,
        uid: crate::world::Uid,
        freely: bool,
        force_reduce: bool,
        dont_update: bool,
    ) -> Result<(), String> {
        let token = self
            .ops
            .get(ti)
            .ok_or("native deployed card data absent")?
            .level_token_card
            .is_some();
        let period = if token {
            Some(self.native_card_period_for(uid, ti)?)
        } else {
            None
        };
        let card = self
            .cards
            .get_mut(ti)
            .ok_or("native deployed card absent")?;
        let native = card
            .native
            .as_mut()
            .ok_or("native deployed Card transport absent")?;
        if let Some(period) = period {
            native.new_respawn_period = period;
        }
        let count = match card.remaining {
            Some(count) => count,
            None if !token => 0,
            None => return Err("TokenCard remainingCnt absent".into()),
        };
        // Ordinary CharacterCard is infinite: Draw never reads this argument.
        let mut remaining = i32::try_from(count).map_err(|_| "native remainingCnt outside i32")?;
        let reset = native.draw(&mut remaining, freely, force_reduce, dont_update);
        if card.remaining.is_some() {
            card.remaining = Some(i64::from(remaining));
        }
        if token {
            if !native.dont_occupy_max_deploy {
                card.spawned = card.spawned.wrapping_add(1);
            }
        } else {
            card.on_field = Some(uid);
        }
        if reset {
            self.native_card_reset_timer(ti)?;
        } else {
            self.native_card_sync_deadline(ti)?;
        }
        Ok(())
    }
    pub(crate) fn native_token_card_recycled(
        &mut self,
        uid: crate::world::Uid,
        ti: usize,
    ) -> Result<(), String> {
        let period = self.native_card_period_for(uid, ti)?;
        let card = self.cards.get_mut(ti).ok_or("native recycle card absent")?;
        let remaining = i32::try_from(card.remaining.ok_or("TokenCard remainingCnt absent")?)
            .map_err(|_| "TokenCard remainingCnt outside i32")?;
        let native = card
            .native
            .as_mut()
            .ok_or("native recycle Card transport absent")?;
        native.new_respawn_period = period;
        let add_cost = native.policy == 1 && native.state == 2 && native.add_cost_count;
        let reset = native.recycle(remaining);
        if add_cost {
            card.mult_cnt = card.mult_cnt.wrapping_add(1);
        }
        if !native.dont_occupy_max_deploy {
            card.spawned = card.spawned.wrapping_sub(1);
        }
        if reset {
            self.native_card_reset_timer(ti)?;
        } else {
            self.native_card_sync_deadline(ti)?;
        }
        Ok(())
    }
    /// Shared source Recharge/ForceRecharge queue producer. Deck key/UID
    /// callers use this exact state, never a second inventory of charges.
    pub(crate) fn native_token_card_recharge(
        &mut self,
        ti: usize,
        cnt: i32,
        timing: i32,
        refresh: bool,
        force_extend: Option<bool>,
    ) -> Result<bool, String> {
        if self
            .ops
            .get(ti)
            .ok_or("native recharge data absent")?
            .level_token_card
            .is_none()
        {
            return Ok(false);
        }
        let card = self
            .cards
            .get_mut(ti)
            .ok_or("native recharge card absent")?;
        let mut remaining = i32::try_from(card.remaining.ok_or("TokenCard remainingCnt absent")?)
            .map_err(|_| "TokenCard remainingCnt outside i32")?;
        let changed = card
            .native
            .as_mut()
            .ok_or("native recharge Card transport absent")?
            .recharge(&mut remaining, cnt, timing, refresh, force_extend)?;
        card.remaining = Some(i64::from(remaining));
        Ok(changed)
    }
    pub(crate) fn run_native_card_recharge(
        &mut self,
        cx: &crate::systems::nodes::Ctx,
        plan: &RechargePlan,
    ) -> bool {
        let result = (|| {
            let key = cx
                .buff
                .and_then(|buff| self.rt_strings.get(&buff))
                .and_then(|v| v.get("token_key"))
                .unwrap_or(&plan.key)
                .clone();
            if key.is_empty() {
                return Ok(false);
            }
            let count = match plan.count {
                crate::nodes::BbRef::Lit(v) => v,
                crate::nodes::BbRef::Rt(_) => cx.buff.and_then(|b| self.bb_get(b, plan.count)),
            }
            .map_or(1, crate::g3f::pc_blackboard_int);
            let ti = self
                .ops
                .iter()
                .take(self.cards.len())
                .position(|t| t.char_id == key && t.level_token_card.is_some())
                .ok_or_else(|| {
                    format!(
                        "RechargeTokenByKey {key}: native Deck tokenMap entry/ctor Host missing"
                    )
                })?;
            if self.game_mode.mode == crate::roguelike_game_mode::Mode::Duel
                || self.enemy_casting_cards.legion
            {
                return Err("RechargeTokenByKey nondefault GameMode.OnCardListChanged Host readable but unimplemented".into());
            }
            self.native_token_card_recharge(ti, count, plan.timing, plan.refresh, None)?;
            // DefaultGameMode.OnCardListChangedc9daa0 has an empty original
            // body. The card's state/remaining/queue share this actual slot.
            Ok(true)
        })();
        match result {
            Ok(v) => v,
            Err(why) => {
                self.refuse(crate::backend::Mech::Component, why);
                false
            }
        }
    }
    /// Card.OnTick6ed530's exact state3/state4 clock and policy2 queue branch.
    pub(crate) fn native_card_respawn_tick(&mut self) {
        for ti in 0..self.cards.len() {
            if self.cards[ti].native.is_none()
                && self
                    .ops
                    .get(ti)
                    .and_then(|t| t.level_token_card.as_ref())
                    .is_some_and(|p| p.refusal.is_some())
            {
                continue;
            }
            let result = (|| {
                if !self.card_respawning(ti)? {
                    return Ok(());
                }
                let card = &mut self.cards[ti];
                let timer = card
                    .respawn_timer
                    .as_mut()
                    .ok_or("native cooling timer absent")?;
                if card.respawn_disabled {
                    timer.mark_invalid();
                } else if !card.respawn_timer_stopped {
                    timer.update(self.dt);
                    if !timer.respawning {
                        let native = card
                            .native
                            .as_mut()
                            .ok_or("native tick Card transport absent")?;
                        if native.timer_finished() {
                            *timer = NativeRespawnTimer::reset(native.new_respawn_period);
                        }
                    }
                }
                self.native_card_sync_deadline(ti)
            })();
            if let Err(why) = result {
                self.refuse(crate::backend::Mech::Component, why);
            }
            if let Err(why)=self.native_card_buffs_tick_card(ti){self.refuse(crate::backend::Mech::Component,why);}
        }
        self.casting_card_tick();
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    fn finite_card(policy: u8) -> NativeCard {
        NativeCard {
            state: 1,
            policy,
            queued_respawn_count: 0,
            new_respawn_period: Fp::from_int(5),
            recharge_count: 0,
            recharge_only_once: false,
            infinity: false,
            max_deploy: Some(3),
            max_stack: Some(3),
            dont_occupy_max_deploy: false,
            add_cost_count: true,
        }
    }
    #[test]
    fn native_policy2_recharge_draw_recycle_and_tick_keep_real_queue_and_state4() {
        let mut n = finite_card(2);
        let mut remaining = 3;
        assert!(!n.draw(&mut remaining, false, false, false));
        assert_eq!((remaining, n.state, n.queued_respawn_count), (2, 1, 0));
        n.recharge(&mut remaining, 2, 1, false, None).unwrap();
        assert_eq!((remaining, n.queued_respawn_count), (3, 2));
        assert!(n.recycle(remaining));
        assert_eq!(n.state, 4);
        assert!(!n.draw(&mut remaining, false, false, false));
        assert_eq!((remaining, n.state, n.queued_respawn_count), (2, 3, 2));
        assert!(n.timer_finished());
        assert_eq!((n.state, n.queued_respawn_count), (4, 1));
        assert!(!n.draw(&mut remaining, false, false, false));
        assert_eq!((remaining, n.state), (1, 3));
        assert!(!n.timer_finished());
        assert_eq!((n.state, n.queued_respawn_count), (1, 0));
    }
    #[test]
    fn token_recharge_only_once_refresh_and_force_extension_follow_native_fields() {
        let mut n = finite_card(2);
        n.recharge_only_once = true;
        let mut remaining = 1;
        assert!(n.recharge(&mut remaining, 1, 0, false, None).unwrap());
        assert!(!n.recharge(&mut remaining, 1, 0, false, None).unwrap());
        assert_eq!((remaining, n.recharge_count), (2, 1));
        assert!(n.recharge(&mut remaining, 2, 1, true, Some(true)).unwrap());
        assert_eq!(
            (remaining, n.max_stack, n.max_deploy, n.queued_respawn_count),
            (2, Some(5), Some(5), 2)
        );
        n.recharge(&mut remaining, -5, 1, false, None).unwrap();
        assert_eq!((remaining, n.queued_respawn_count), (-3, 0));
    }
    fn token_battle(level: &str) -> Battle<crate::event::NullSink> {
        let mut b = Battle::new(
            crate::c10e_tests::data().expect("actual data"),
            &crate::c13_tests::level_snap(level, "rogue_6"),
            crate::event::NullSink,
            false,
        )
        .unwrap();
        b.deploy_queue.clear();
        b
    }
    fn deploy_token(b: &mut Battle<crate::event::NullSink>, ti: usize) -> crate::world::Uid {
        let cell = (0..b.level.tiles.len())
            .map(|i| crate::data::Cell {
                row: i as i32 / b.level.width,
                col: i as i32 % b.level.width,
            })
            .find(|&cell| {
                b.token_card_buildable(ti, cell) == Ok(true)
                    && b.op_at_cell[(cell.row * b.level.width + cell.col) as usize].is_none()
            })
            .expect("actual token buildable tile");
        b.deploy_squad_unit(ti, cell, crate::snapshot::Direction::Right, 0)
    }
    #[test]
    fn actual_stmbot_policy1_infinite_card_recycles_then_paint_reduces_real_timer() {
        let mut b = token_battle("Obt/Roguelike/RO6/level_rogue6_c-5");
        let ti = b
            .ops
            .iter()
            .position(|t| t.char_id == "trap_123_stmbot")
            .unwrap();
        let n = b.cards[ti].native.unwrap();
        assert_eq!(
            (n.policy, n.infinity, n.queued_respawn_count, n.max_deploy),
            (1, true, 0, Some(1))
        );
        assert_eq!(b.cards[ti].remaining, Some(2));
        let profile = b.ops[ti]
            .level_token_card
            .as_ref()
            .unwrap()
            .profile
            .as_ref()
            .unwrap()
            .clone();
        let epoch = b.node_refusal_epoch;
        let uid = deploy_token(&mut b, ti);
        assert_eq!(
            b.world.side[uid as usize],
            crate::event::Side::Enemy,
            "BuildAt preserves the native stmbot side"
        );
        assert!(b.world.enemy_units.contains(&uid));
        assert!(!b.world.ally_units.contains(&uid));
        let meta = &b.world.unit_meta[uid as usize];
        assert!(meta.actual_character && meta.predefined);
        assert_eq!(
            (meta.native_kind, meta.category),
            (profile.native_kind, profile.category)
        );
        assert_eq!(meta.id, "trap_123_stmbot");
        assert_eq!(
            meta.player_side, 0,
            "Deck player side is distinct from entity SideType"
        );
        assert_eq!(
            b.world.op[uid as usize].as_ref().unwrap().template as usize,
            ti
        );
        assert!(
            b.world.enemy[uid as usize].is_none(),
            "Enemy faction Character is not CLR Enemy"
        );
        assert_eq!(
            (
                b.native_card_state(ti).unwrap(),
                b.cards[ti].spawned,
                b.cards[ti].remaining
            ),
            (2, 1, Some(2))
        );
        assert!(b.withdraw_node(uid, false, true, false));
        assert_eq!(
            (b.native_card_state(ti).unwrap(), b.cards[ti].spawned),
            (3, 0)
        );
        let before = b.cards[ti].respawn_timer.unwrap().remaining;
        let tile = b.environments.act27[crate::act27_environment::KEY]
            .tiles
            .keys()
            .copied()
            .find(|&i| b.environments.act27[crate::act27_environment::KEY].switchable(i))
            .unwrap();
        let cell = crate::data::Cell {
            row: tile as i32 / b.level.width,
            col: tile as i32 % b.level.width,
        };
        assert!(b
            .act27_paint(cell, crate::faction_tiles::TileSide::Ally)
            .unwrap());
        assert_eq!(
            b.cards[ti].respawn_timer.unwrap().remaining,
            (before - Fp::ONE).max(Fp::ZERO)
        );
        assert_eq!(b.native_card_state(ti).unwrap(), 3);
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    }
    #[test]
    fn unavailable_native_profile_rejects_before_deployment_mutation() {
        let mut b = token_battle("Obt/Roguelike/RO6/level_rogue6_c-2");
        let ti = b
            .ops
            .iter()
            .position(|t| t.char_id == "trap_001_crate")
            .unwrap();
        let cell = crate::data::Cell { row: 0, col: 0 };
        b.ops[ti].level_token_card.as_mut().unwrap().profile = None;
        b.cost = 50;
        let (world_len, cost, deployed, seq, positions, remaining, state, epoch) = (
            b.world.len(),
            b.cost,
            b.deployed,
            b.deploy_seq,
            b.op_at_cell.clone(),
            b.cards[ti].remaining,
            b.native_card_state(ti).unwrap(),
            b.node_refusal_epoch,
        );
        assert_eq!(
            b.try_deploy_squad_unit(ti, cell, crate::snapshot::Direction::Right, 5)
                .unwrap_err(),
            "TokenCard native profile absent"
        );
        assert_eq!(
            (b.world.len(), b.cost, b.deployed, b.deploy_seq),
            (world_len, cost, deployed, seq)
        );
        assert_eq!(b.op_at_cell, positions);
        assert_eq!(
            (b.cards[ti].remaining, b.native_card_state(ti).unwrap()),
            (remaining, state)
        );
        assert_eq!(
            b.node_refusal_epoch, epoch,
            "caller receives the failure for its own refusal transport"
        );
    }
    #[test]
    fn shared_free_draw_wrapper_preserves_finite_token_inventory_at_zero_paid_cost() {
        let mut b = token_battle("Obt/Roguelike/RO6/level_rogue6_c-2");
        let ti = b
            .ops
            .iter()
            .position(|t| t.char_id == "trap_001_crate")
            .unwrap();
        let cell = (0..b.level.tiles.len())
            .map(|i| crate::data::Cell {
                row: i as i32 / b.level.width,
                col: i as i32 % b.level.width,
            })
            .find(|&cell| {
                b.token_card_buildable(ti, cell) == Ok(true)
                    && b.op_at_cell[(cell.row * b.level.width + cell.col) as usize].is_none()
            })
            .unwrap();
        let before = b.cards[ti].remaining;
        let epoch = b.node_refusal_epoch;
        let uid = b
            .try_deploy_squad_unit_with_card_draw(
                ti,
                cell,
                crate::snapshot::Direction::Right,
                0,
                true,
                false,
                false,
            )
            .unwrap();
        assert!(b.world.alive[uid as usize]);
        assert_eq!(b.cards[ti].remaining, before);
        assert_eq!(b.native_card_state(ti).unwrap(), 3);
        assert_eq!(b.node_refusal_epoch, epoch);
    }

    #[test]
    fn actual_crate_policy0_keeps_draw_timer_across_recycle_and_preserves_initial_count() {
        let mut b = token_battle("Obt/Roguelike/RO6/level_rogue6_c-2");
        let ti = b
            .ops
            .iter()
            .position(|t| t.char_id == "trap_001_crate")
            .unwrap();
        let n = b.cards[ti].native.unwrap();
        assert_eq!(
            (n.policy, n.infinity, n.queued_respawn_count),
            (0, false, 0)
        );
        assert_eq!(b.cards[ti].remaining, Some(8));
        let epoch = b.node_refusal_epoch;
        let uid = deploy_token(&mut b, ti);
        let timer = b.cards[ti].respawn_timer.unwrap();
        assert_eq!(
            (b.native_card_state(ti).unwrap(), b.cards[ti].remaining),
            (3, Some(7))
        );
        b.frame += 1;
        b.native_card_respawn_tick();
        let remaining = b.cards[ti].respawn_timer.unwrap().remaining;
        assert_eq!(remaining, timer.remaining - CARD_DT);
        assert!(b.withdraw_node(uid, false, true, false));
        assert_eq!(b.cards[ti].respawn_timer.unwrap().remaining, remaining);
        assert_eq!((b.cards[ti].spawned, b.cards[ti].remaining), (0, Some(7)));
        assert_eq!(b.node_refusal_epoch, epoch);
    }
    #[test]
    fn policy2_actual_card_transport_enqueues_and_ticks_without_blocking_state4_draw() {
        let mut b = token_battle("Obt/Roguelike/RO6/level_rogue6_c-2");
        let ti = b
            .ops
            .iter()
            .position(|t| t.char_id == "trap_001_crate")
            .unwrap();
        // Controlled native policy branch on the same actual ctor/Draw/
        // OnRecycle/OnTick transport, independent of any stage-ID behavior.
        b.ops[ti].level_token_card.as_mut().unwrap().policy = Some(2);
        b.cards[ti] = construct_card(&b.ops[ti]).unwrap();
        let uid = deploy_token(&mut b, ti);
        assert_eq!(
            (b.native_card_state(ti).unwrap(), b.cards[ti].remaining),
            (1, Some(7))
        );
        b.native_token_card_recharge(ti, 1, 1, false, None).unwrap();
        assert_eq!(b.cards[ti].native.unwrap().queued_respawn_count, 1);
        assert!(b.withdraw_node(uid, false, true, false));
        assert_eq!(b.native_card_state(ti).unwrap(), 4);
        assert!(b.card_ready(ti));
        let period = b.cards[ti].respawn_timer.unwrap().period;
        let uid = deploy_token(&mut b, ti);
        assert_eq!(b.native_card_state(ti).unwrap(), 4);
        b.frame += 1;
        b.native_card_respawn_tick();
        let remaining = b.cards[ti].respawn_timer.unwrap().remaining;
        assert_eq!(remaining, period - CARD_DT);
        assert!(b.withdraw_node(uid, false, true, false));
        assert_eq!(b.cards[ti].respawn_timer.unwrap().remaining, remaining);
        for _ in 0..1000 {
            b.frame += 1;
            b.native_card_respawn_tick();
            if b.native_card_state(ti).unwrap() == 1 {
                break;
            }
        }
        assert_eq!(
            (
                b.native_card_state(ti).unwrap(),
                b.cards[ti].native.unwrap().queued_respawn_count
            ),
            (1, 0)
        );
    }
    #[test]
    fn actual_card_tick_consumes_battle_delta_and_projects_the_same_deadline() {
        let mut b = Battle::new(
            crate::c10e_tests::data().expect("actual Battle data"),
            &crate::c13_tests::basic(),
            crate::event::NullSink,
            false,
        )
        .unwrap();
        b.frame = 7;
        b.dt = Fp::from_f32(0.25);
        b.reset_card_respawn(0, Fp::ONE).unwrap();
        assert_eq!(b.cards[0].ready_frame, 11);
        let refused = b.refused.len();
        b.frame = 8;
        b.native_card_respawn_tick();
        assert_eq!(
            b.cards[0].respawn_timer.unwrap().remaining,
            Fp::from_f32(0.75)
        );
        assert_eq!(b.cards[0].ready_frame, 11);
        assert_eq!(b.native_card_state(0).unwrap(), 3);
        for frame in 9..=11 {
            b.frame = frame;
            b.native_card_respawn_tick();
        }
        assert_eq!(b.cards[0].respawn_timer.unwrap().remaining, Fp::ZERO);
        assert_eq!(b.native_card_state(0).unwrap(), 1);
        assert_eq!(b.cards[0].ready_frame, 11);
        assert_eq!(b.refused.len(), refused);
    }
    #[test]
    fn recycle_period_producers_keep_fractional_fp_and_native_modifier_pass_order() {
        let b = Battle::new(
            crate::c10e_tests::data().expect("actual Battle data"),
            &crate::c13_tests::basic(),
            crate::event::NullSink,
            false,
        )
        .unwrap();
        let fraction = Fp::from_f32(60.75);
        assert_eq!(b.passive_respawn_period(0, fraction), fraction);
        assert_eq!(b.small_c_redeploy_period(0, fraction), fraction);
        assert_eq!(b.runtime_module_respawn_period(0, fraction), fraction);
        assert_eq!(b.lifecycle_respawn_period(fraction), fraction);
        let mut b = b;
        b.enemy_casting_cards.effects.insert(
            0,
            vec![
                crate::enemy_casting_card::CardEffect {
                    absolute: false,
                    key: "ratio".into(),
                    value: Some(-0.25),
                    ratio: true,
                },
                crate::enemy_casting_card::CardEffect {
                    absolute: false,
                    key: "addition".into(),
                    value: Some(0.5),
                    ratio: false,
                },
            ],
        );
        assert_eq!(
            b.casting_card_respawn_period(0, Fp::from_int(81)).unwrap(),
            Fp::from_f32(61.125)
        );
        b.enemy_casting_cards.effects.get_mut(&0).unwrap()[0].value = Some(0.75);
        assert_eq!(
            b.casting_card_respawn_period(0, Fp::from_int(81)).unwrap(),
            Fp::from_f32(61.125)
        );
    }
    #[test]
    fn native_set_remaining_upper_bound_and_card_modifier_lower_bound_are_distinct() {
        let mut timer = NativeRespawnTimer::reset(Fp::from_int(5));
        timer.set_remaining(Fp::from_int(-2));
        assert_eq!(timer.remaining, Fp::from_int(-2));
        timer.set_remaining(Fp::from_int(9));
        assert_eq!(timer.remaining, timer.period);
        timer.update(Fp::ONE);
        timer.modify_remaining(Fp::from_int(2), true);
        assert_eq!(timer.remaining, timer.period);
        timer.update(Fp::ONE);
        timer.modify_remaining(Fp::from_int(-3), false);
        assert_eq!(timer.remaining, timer.period);
        timer.modify_remaining(Fp::from_int(-2), true);
        assert_eq!(timer.remaining, Fp::ZERO);
        assert!(timer.respawning);
    }
    #[test]
    fn native_invalid_timer_becomes_ready_after_disabled_flag_clears() {
        let mut timer = NativeRespawnTimer::reset(Fp::from_int(5));
        timer.mark_invalid();
        assert_eq!(timer.remaining, Fp::from_int(-1));
        assert_eq!(timer.period, Fp::from_int(-1));
        assert!(!timer.is_valid());
        assert!(timer.respawning);
        // disabled=false next Card.OnTick directly calls Update.
        timer.update(CARD_DT);
        assert_eq!(timer.remaining, Fp::ZERO);
        assert!(!timer.respawning);
        assert_eq!(timer.period, Fp::from_int(-1));
    }
    #[test]
    fn fractional_reductions_preserve_exact_native_remainder_and_state_boundary() {
        let mut t = NativeRespawnTimer::reset(Fp::from_int(2));
        for _ in 0..7 {
            t.update(CARD_DT);
        }
        let before = t.remaining;
        let small = Fp::from_f32(0.011);
        t.modify_remaining(small, false);
        t.modify_remaining(small, false);
        assert_eq!(t.remaining, before - small - small);
        t.modify_remaining(Fp::from_int(9), false);
        assert_eq!(t.remaining, Fp::ZERO);
        assert!(t.respawning);
        assert_eq!(t.ready_frame(7, CARD_DT).unwrap(), 8);
        t.update(CARD_DT);
        assert!(!t.respawning);
        assert_eq!(t.ready_frame(8, CARD_DT).unwrap(), 8);
    }
    #[test]
    fn native_seconds_and_timer_delta_do_not_round_to_thirty_frames() {
        let mut t = NativeRespawnTimer::reset(Fp::ONE);
        for _ in 0..30 {
            t.update(CARD_DT);
        }
        assert!(t.respawning);
        assert!(t.remaining > Fp::ZERO);
        t.update(CARD_DT);
        assert!(!t.respawning);
    }
    #[test]
    fn tiny_card_modifier_obeys_native_equals_epsilon() {
        let mut t = NativeRespawnTimer::reset(Fp::ONE);
        t.modify_remaining(Fp::from_raw(42949), false);
        assert_eq!(t.remaining, Fp::ONE);
        t.modify_remaining(Fp::from_raw(42951), false);
        assert_eq!(t.remaining, Fp::ONE - Fp::from_raw(42951));
    }
}
