//! AbilityStandard._DoCast iterator. Its dependencies remain fallible; an
//! iterator object is never evidence that StartCastingInternal has executed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Yield { Pre, TriggerDelta, Post }

#[derive(Clone, Debug)]
pub struct Cast {
    pub state: i32,
    /// Ability fields: unknown until their real writes in MoveNext.
    /// get/set_spellCnt/a1: complete current ARM ordinary paths
    /// @2556114/@255618c load/store Int32+110; no extra callback.
    pub waiting_pre: Option<bool>,
    pub spell_count: Option<i32>,
}

pub trait Host {
    fn enter(&mut self) -> Result<(), String>;
    fn behaviours_start(&mut self, cast: &mut Cast) -> Result<(), String>;
    fn event(&mut self, event: u8, run_action: bool, cast: &mut Cast) -> Result<(), String>;
    fn before_spell(&mut self, cast: &mut Cast) -> Result<(), String>;
    fn selection_timing(&mut self) -> Result<i32, String>;
    fn search_targets(&mut self, update: bool) -> Result<bool, String>;
    fn cast_target_alive(&mut self) -> Result<bool, String>;
    fn refresh_cast_target_from_first(&mut self) -> Result<(), String>;
    fn spell(&mut self, cast: &mut Cast) -> Result<bool, String>;
    fn is_casting(&mut self) -> Result<bool, String>;
    fn another_spell(&mut self, count: i32) -> Result<bool, String>;
    fn owner_exists(&mut self) -> Result<bool, String>;
    fn owner_alive(&mut self) -> Result<bool, String>;
    fn ignore_owner_dead(&mut self) -> Result<bool, String>;
    fn wait(&mut self, kind: Yield, cast: &mut Cast) -> Result<(), String>;
    fn finish(&mut self, reason: u8, reset_cd: bool, cast: &mut Cast) -> Result<(), String>;
    fn battle_cast_end_event(&mut self, event: u8) -> Result<(), String>;
}

impl Cast {
    /// Factory L39-45 allocates d__85(state0), captures this.
    /// It does not set isCasting, waitingPre or spellCnt.
    pub fn new() -> Self { Self { state: 0, waiting_pre: None, spell_count: None } }

    fn yield_wait(&mut self, h: &mut impl Host, kind: Yield, state: i32) -> Result<Option<Yield>, String> {
        // The virtual wait factory executes before the iterator state write.
        h.wait(kind, self)?;
        self.state = state;
        Ok(Some(kind))
    }

    ///  L57-291. Calling again after a dependency exception cannot
    /// replay its already executed prefix: native state=-1 is retained.
    pub fn move_next(&mut self, h: &mut impl Host) -> Result<Option<Yield>, String> {
        h.enter()?;
        let old = self.state;
        if !(0..=3).contains(&old) { return Ok(None); }
        self.state = -1;
        match old {
            0 => {
                // L62-96: complete ordered behaviours, event2, waiting flag,
                // then virtual pre-wait (+620 -> slot78, virtual-dispatch).
                h.behaviours_start(self)?;
                h.event(2, true, self)?;
                self.waiting_pre = Some(true);
                return self.yield_wait(h, Yield::Pre, 1);
            }
            1 => {
                // L99-109: both writes precede owner.OnBeforeAbilitySpellOn.
                self.waiting_pre = Some(false);
                self.spell_count = Some(0);
                h.before_spell(self)?;
            }
            2 => {}, // trigger-delta resume skips the first-spell prefix.
            3 => {
                // L116-133: FinishIfNot(0,false), THEN eventPool.Send(15).
                h.finish(0, false, self)?;
                h.battle_cast_end_event(15)?;
                return Ok(None);
            }
            _ => unreachable!(),
        }
        // L142-223: preserve repeated virtual reads and lazy branches.
        // +590 -> slot69 -> get_selectTargetTiming (virtual-dispatch).
        if h.selection_timing()? == 1 && !h.search_targets(true)? {
            h.finish(3, false, self)?;
            return Ok(None);
        }
        if h.selection_timing()? == 3 && self.spell_count.ok_or("Standard spellCnt producer missing")? == 0
            && !h.search_targets(true)? {
            h.finish(3, false, self)?;
            return Ok(None);
        }
        if h.selection_timing()? == 2 && !h.cast_target_alive()? {
            if !h.search_targets(true)? {
                h.finish(3, false, self)?;
                return Ok(None);
            }
            h.refresh_cast_target_from_first()?;
        }
        // L228-254: false spell or interrupted cast returns WITHOUT count,
        // event5, post wait, FinishIfNot or the global end event.
        if !h.spell(self)? || !h.is_casting()? { return Ok(None); }
        let count = self.spell_count.ok_or("Standard spellCnt producer missing")?.wrapping_add(1);
        self.spell_count = Some(count);
        // +6e0 -> slot90 -> CheckAnotherSpell (virtual-dispatch).
        if h.another_spell(count)? { return self.yield_wait(h, Yield::TriggerDelta, 2); }
        h.event(5, true, self)?;
        // L254-290: Unity existence is distinct from virtual Entity.isAlive.
        if h.owner_exists()? && (h.owner_alive()? || h.ignore_owner_dead()?) {
            return self.yield_wait(h, Yield::Post, 3);
        }
        h.finish(2, false, self)?;
        Ok(None)
    }
}
