//! Ability.StartCastingInternal -> EasyToStart/Standard.OnCastStart.
//! Source fields remain unknown until their own writes, including failed starts.
use crate::fp::Fp;

#[derive(Clone, Debug, Default)]
pub struct State {
    pub is_casting: Option<bool>,
    pub cast_frame: Option<u32>,
    pub attack_finished: Option<bool>,
    pub playback_speed: Option<f32>,
    pub duration_snapshot: Option<Fp>,
    /// Successful registrations only, in EventPool.Add order. They do not
    /// stand in for the actual event-pool callback Host.
    pub subscriptions: Vec<(u8, usize)>,
    /// Audio virtual local prefix: unknown vs a known nullable signal.
    pub audio_signal: Option<Option<String>>,
    /// Exact locals produced by the native audio subchain, including Err.
    pub audio_locals: Option<crate::ability_audio::Locals>,
    /// Adapter bookkeeping, not native ability fields.
    pub completed: bool,
    pub failure: Option<String>,
}

pub trait Host {
    type Owner: Copy;
    type Callback: Copy;
    fn enter(&mut self, token: u32) -> Result<(), String>;
    fn fixed_frame(&mut self) -> Result<u32, String>;
    fn own_playback(&mut self, timing: u8, out: &mut f32, state: &mut State) -> Result<bool, String>;
    fn behaviour_count(&mut self) -> Result<usize, String>;
    fn behaviour_playback(&mut self, index: usize, timing: u8, out: &mut f32, state: &mut State) -> Result<bool, String>;
    fn set_playback(&mut self, speed: f32, state: &mut State) -> Result<(), String>;
    fn owner(&mut self) -> Result<Self::Owner, String>;
    fn emit_start_audio(&mut self, state: &mut State) -> Result<(), String>;
    fn owner_exists(&mut self, owner: Self::Owner) -> Result<bool, String>;
    fn subscribe(&mut self, owner: Self::Owner, event: u8, method_offset: usize, state: &mut State) -> Result<(), String>;
    fn owner_start(&mut self, owner: Self::Owner, state: &mut State) -> Result<(), String>;
    fn start_callback(&mut self, state: &mut State) -> Result<Option<Self::Callback>, String>;
    fn invoke_start_callback(&mut self, callback: Self::Callback, state: &mut State) -> Result<(), String>;
    fn duration(&mut self, state: &mut State) -> Result<Fp, String>;
}

impl State {
    ///  L38-49: casting=true, fixedFrameCnt, then virtual start.
    /// +480 -> slot52 -> EasyToStart.OnCastStart (virtual-dispatch).
    /// No isCasting/attached guard is added to this original method.
    pub fn start_internal(&mut self, h: &mut impl Host) -> Result<(), String> {
        h.enter(0x0600f686)?;
        self.is_casting = Some(true);
        self.cast_frame = Some(h.fixed_frame()?);
        self.easy_start(h)
    }

    ///  L38-43: Standard start must finish before snapshot capture.
    pub fn easy_start(&mut self, h: &mut impl Host) -> Result<(), String> {
        h.enter(0x060166cc)?;
        self.standard_start(h)?;
        // +7a0 -> slot102 -> ActiveBuff.GetDuration, which uses
        // +250 -> slot17 -> ActiveBuff.get_cooldown (virtual-dispatch).
        self.duration_snapshot = Some(h.duration(self)?);
        Ok(())
    }

    ///  L44-113. Owner is captured BEFORE virtual audio dispatch,
    /// then checked using Unity existence, separately from Entity.isAlive.
    pub fn standard_start(&mut self, h: &mut impl Host) -> Result<(), String> {
        h.enter(0x0600f6c0)?;
        h.enter(0x0600f6a6)?;
        // Current81 full128B ARM @25563c4 writes +115 (old61 +10d is wrong).
        self.attack_finished = Some(false);
        self.update_playback(1, h)?;
        let owner = h.owner()?;
        // +730 -> slot95 -> Standard.DoEmitAudioSignalForCastStart.
        h.emit_start_audio(self)?;
        if h.owner_exists(owner)? {
            // L66/76/86/96: delegate target/method ownership is per ability.
            for (event, method) in [(0x14,0x670),(0x19,0x680),(0x1a,0x690),(0x21,0x6a0)] {
                h.subscribe(owner, event, method, self)?;
                self.subscriptions.push((event,method));
            }
            h.owner_start(owner, self)?;
        }
        //  L35-45: the +18 delegate may be null OR callable. A
        // missing producer is neither case, so the adapter must return Err.
        h.enter(0x0600f675)?;
        if let Some(callback) = h.start_callback(self)? {
            h.invoke_start_callback(callback, self)?;
        }
        Ok(())
    }

    ///  L49-106: own virtual first, then behaviours in reverse order.
    /// A false result still writes out; only accepted results replace chosen.
    /// Playback setter ABI/clamp is its own fallible dependency.
    pub fn update_playback(&mut self, timing: u8, h: &mut impl Host) -> Result<bool, String> {
        h.enter(0x0600f6d0)?;
        let mut out = 0.0f32;
        let mut any = h.own_playback(timing, &mut out, self)?;
        let mut chosen = if any { out } else { 0.0 };
        let count = h.behaviour_count()?;
        for index in (0..count).rev() {
            let accepted = h.behaviour_playback(index, timing, &mut out, self)?;
            any |= accepted;
            if accepted { chosen = out; }
        }
        if any {
            // Native comparison, including NaN: not Rust f32::max semantics.
            if chosen < 0.01f32 { chosen = 0.01f32; }
            h.set_playback(chosen, self)?;
        }
        Ok(any)
    }
}
