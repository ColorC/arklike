//! ActiveBuffAbility spell leaf. A successful leaf is not a completed cast.
use crate::{active_buff_lifetime::Input, fp::Fp, world::PeriodicTimer};

#[derive(Clone, Debug)]
pub struct Plan {
    pub input: &'static Input,
    pub board: serde_json::Value,
    /// Original BuffData index -> compiled spec index. Null AddBuff results
    /// retain their slot; flattened compiled arrays are not source arrays.
    pub buff_slots: Vec<Option<usize>>,
}

pub fn has_plain_event_list(input: &Input) -> bool {
    input.same_object_classes.iter().any(|c| c.as_deref() == Some("ActiveBuffAbility"))
        && input.same_object_classes.iter().all(|c|
            matches!(c.as_deref(), Some("ActiveBuffAbility" | "EnemySkill")))
}

#[derive(Clone, Debug)]
pub struct State {
    pub lifetime: Fp,
    /// Unknown before a full timer write; never inferred from EnemySkill CD.
    pub timer: Option<PeriodicTimer>,
    pub held: Vec<u32>,
}

pub trait Host {
    fn enter(&mut self, token: u32) -> Result<(), String>;
    fn update_lifetime_on_spell(&mut self) -> Result<bool, String>;
    fn set_lifetime(&mut self, state: &mut State) -> Result<(), String>;
    /// Unity object null, not !Entity.isAlive.
    fn owner_is_null(&mut self) -> Result<bool, String>;
    fn finish_if_not(&mut self, reason: u8, reset_cd: bool) -> Result<(), String>;
    fn buff_count(&mut self) -> Result<usize, String>;
    fn add_buff(&mut self, index: usize, state: &mut State) -> Result<Option<u32>, String>;
    fn on_event(&mut self, event: u8, run_action: bool, state: &mut State) -> Result<(), String>;
}

impl State {
    /// Lifetime supplied by the existing SetLifeTime producer; the held list
    /// is per ability (.ctor L58-66), not per scheduled expiration.
    pub fn from_lifetime(lifetime: Fp) -> Self {
        Self { lifetime, timer: None, held: Vec::new() }
    }

    /// OnSpellStart L37-42 recomputes BEFORE even testing owner null.
    pub fn on_spell_start(&mut self, host: &mut impl Host) -> Result<bool, String> {
        host.enter(0x0601635e)?;
        if host.update_lifetime_on_spell()? {
            host.enter(0x0601635f)?;
            host.set_lifetime(self)?;
        }
        self.do_on_spell_start(host)
    }

    /// DoOnSpellStart L58-143. Preserve the executed prefix on Err.
    /// Clear only held references; never remove their underlying buffs here.
    pub fn do_on_spell_start(&mut self, host: &mut impl Host) -> Result<bool, String> {
        host.enter(0x06016360)?;
        if host.owner_is_null()? {
            host.finish_if_not(2, false)?;
            return Ok(false);
        }
        self.held.clear();
        let mut index = 0;
        while index < host.buff_count()? {
            if let Some(id) = host.add_buff(index, self)? { self.held.push(id); }
            index += 1;
        }
        //  L37-45 directly resets the timer after virtual cooldown;
        // it DOES NOT dispatch UpdateCooldown(FP,bool,bool).
        host.enter(0x0600f664)?;
        // +0x250 -> slot17 -> ActiveBuff.get_cooldown L36
        // (virtual-dispatch): m_lifeTime, not the EnemySkill trigger cooldown.
        host.enter(0x0601634b)?;
        host.enter(0x0600657b)?;
        let mut timer = PeriodicTimer::new_ready(self.lifetime);
        timer.reset(true);
        self.timer = Some(timer);
        host.enter(0x0600f6b2)?;
        host.on_event(4, false, self)?;
        Ok(true)
    }

    /// ActiveBuff.UpdateCooldown L39-54: base FIRST, then optionally
    /// update m_lifeTime and reset again. KeepPassedTime must have old state.
    pub fn update_cooldown(&mut self, period: Fp, wait: bool, keep: bool,
        enable_update: bool) -> Result<(), String> {
        if keep {
            self.timer.as_mut().ok_or("ActiveBuff old timer producer missing")?.reset_keep_past(period);
        } else {
            let mut timer = PeriodicTimer::new_ready(period);
            timer.reset(wait);
            self.timer = Some(timer);
        }
        if enable_update {
            self.lifetime = period;
            let timer = self.timer.as_mut().ok_or("ActiveBuff base timer write missing")?;
            if keep { timer.reset_keep_past(period); } else { timer.reset(wait); }
        }
        Ok(())
    }
}
