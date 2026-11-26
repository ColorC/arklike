//! Ordinary native cast-start audio and VisualObject position subchain.
//! Unity transforms and BattleController audio remain fallible dependencies.
use crate::world::Uid;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position(pub [f32; 3]);
impl Position {
    /// Vector3.zero, read at ARM255d510..255d524; Core
    /// full252B cctor ARM97986fc..9798714 stores zero to static+0/+8.
    pub const ZERO: Self = Self([0.0; 3]);
}

/// Audit of produced native locals, not extra native ability fields. None
/// means execution never produced the local; Some(None) is managed null.
#[derive(Clone, Debug, Default)]
pub struct Locals {
    pub signal_id: Option<Option<String>>,
    pub position: Option<Position>,
    pub bind_to: Option<Option<Uid>>,
}

pub trait Host {
    fn enter(&mut self, token: u32) -> Result<(), String>;
    fn signal_id(&mut self) -> Result<Option<String>, String>;
    fn owner(&mut self) -> Result<Option<Uid>, String>;
    /// Unity Object implicit bool; this is independent of Entity.isAlive.
    fn owner_exists(&mut self, owner: Option<Uid>) -> Result<bool, String>;
    fn world_position(&mut self, owner: Uid) -> Result<Position, String>;
    fn play_audio_at_pos(&mut self, signal: &str, key: Option<&str>,
        position: Position, bind_to: Option<Uid>) -> Result<(), String>;
}

/// DoEmitAudioSignalForCastStart full current420B ARM:
/// 255d488..255d4c8 signalId then owner/Unity bool; 255d4cc..255d524
/// re-read owner/worldPosition OR Vector3.zero; 255d530..255d580 re-read
/// owner again for bindTo, then tail PlayAudioAtPos. Current metadata
/// usage0xcb99670 (GOT0xc6efa70) is exactly ON_ABILITY_START.
pub fn emit_cast_start(locals: &mut Locals, h: &mut impl Host) -> Result<(), String> {
    h.enter(0x0600f6d5)?;
    locals.signal_id = Some(h.signal_id()?);
    let owner = h.owner()?;
    let position = if h.owner_exists(owner)? {
        let reread = h.owner()?.ok_or("native cast audio owner re-read is null (0600f6d5)")?;
        h.world_position(reread)?
    } else {
        Position::ZERO
    };
    locals.position = Some(position);
    let bind_to = h.owner()?;
    locals.bind_to = Some(bind_to);
    // A known-null or empty key is passed through, never an early-out.
    h.play_audio_at_pos("ON_ABILITY_START", locals.signal_id.as_ref().unwrap().as_deref(), position, bind_to)
}

pub trait PositionHost {
    type Transform;
    fn enter_position(&mut self) -> Result<(), String>;
    fn component_transform(&mut self, owner: Uid) -> Result<Option<Self::Transform>, String>;
    fn transform_position(&mut self, transform: Self::Transform) -> Result<Position, String>;
}

/// VisualObject.get_worldPosition L26-32 / full32B ARM:
/// Component.get_transform Core, direct managed-null check, then
/// Transform.get_position Core. No Unity bool or alive test here.
pub fn world_position(owner: Uid, h: &mut impl PositionHost) -> Result<Position, String> {
    h.enter_position()?;
    let transform = h.component_transform(owner)?
        .ok_or("native VisualObject.worldPosition Transform is null (06013032)")?;
    h.transform_position(transform)
}
