//! BuffAfterAffecting's shared state and fallible native dependency boundary.
//! This is not an ability clock: callers must supply the real virtual
//! isAffecting and Entity.AddBuff context. Missing hosts cannot return success.
use serde::{Deserialize, Deserializer};
use std::sync::OnceLock;

fn required_nullable<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<String>>, D::Error> {
    Option::deserialize(d)
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    #[serde(rename = "category")]
    pub source: String,
    pub prefab: String,
    pub path: String,
    #[serde(rename = "cid", alias = "path_id")]
    pub path_id: i64,
    pub component_ordinal: usize,
    pub enabled: bool,
    pub only_check_on_stop_affect: bool,
    /// Null is an actual null BuffData; is an actual empty array.
    /// Index identifies the original array entry, never a buff-key lookup.
    #[serde(deserialize_with = "required_nullable")]
    pub buff_keys: Option<Vec<String>>,
    /// The binding has unresolved scripts on two known objects. Preserve null.
    pub owner_classes: Vec<Option<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub schema: String,
    pub records: Vec<Input>,
}

pub fn catalog() -> &'static Catalog {
    static DATA: OnceLock<Catalog> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(crate::rule_data_str!("after_affecting_inputs.json"))
        .expect("original BuffAfterAffecting inputs"))
}

/// Values belong to one behaviour instance, not one cast or buff UID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub only_check_on_stop_affect: bool,
    /// None means AssignData has not supplied the actual base SetData host.
    /// It must not be treated as a known false pending flag.
    pub pending: Option<bool>,
}

/// Each callback is a required dependency, including the independent base
/// method dispatch. Implementations must propagate unavailable/hotfix paths.
/// The buff array is re-read after every AddBuff callback, as in the native
/// loop. add_buff must resolve owner twice, ability twice and its blackboard
/// in source order ( L64-80 / L51-67); it may re-enter State.
pub trait Host {
    /// The method's own independent ordinary/hotfix dispatch boundary.
    fn enter_method(&mut self, token: u32) -> Result<(), String>;
    fn base_set_data(&mut self) -> Result<(), String>;
    fn base_on_event(&mut self, event: i32) -> Result<(), String>;
    fn base_on_tick(&mut self, delta: crate::fp::Fp) -> Result<(), String>;
    fn is_affecting(&mut self) -> Result<bool, String>;
    fn buff_count(&mut self) -> Result<usize, String>;
    fn add_buff(&mut self, index: usize, state: &mut State) -> Result<(), String>;
}

impl State {
    pub fn unbound(input: &Input) -> Self {
        Self { only_check_on_stop_affect: input.only_check_on_stop_affect, pending: None }
    }

    //  L34-35: a failed/unknown base call must not clear old pending.
    pub fn set_data(&mut self, host: &mut impl Host) -> Result<(), String> {
        host.enter_method(0x06016fac)?;
        host.base_set_data()?;
        self.pending = Some(false);
        Ok(())
    }

    //  L37-40: only event 2 writes pending; no buff addition here.
    pub fn on_event(&mut self, host: &mut impl Host, event: i32) -> Result<(), String> {
        host.enter_method(0x06016fad)?;
        host.base_on_event(event)?;
        if event == 2 { self.pending = Some(true); }
        Ok(())
    }

    //  L43-59: base Tick even on the skip branches; +0x280 ->
    // slot20 -> Ability.get_isAffecting / derived override (virtual-dispatch).
    // Clear pending BEFORE reading the buff array or calling Entity.AddBuff.
    pub fn on_tick(&mut self, host: &mut impl Host, delta: crate::fp::Fp) -> Result<(), String> {
        host.enter_method(0x06016fb0)?;
        host.base_on_tick(delta)?;
        if self.only_check_on_stop_affect { return Ok(()); }
        if !self.pending.ok_or("BuffAfterAffecting SetData/pending producer missing")? { return Ok(()); }
        if host.is_affecting()? { return Ok(()); }
        self.pending = Some(false);
        self.add_buffs(host)
    }

    //  L39-67: independent Stop-only branch, no base call, no read
    // or clear of pending, and no owner-alive guard before the array loop.
    pub fn on_stop_affect(&mut self, host: &mut impl Host) -> Result<(), String> {
        host.enter_method(0x06016fb1)?;
        if self.only_check_on_stop_affect { self.add_buffs(host)?; }
        Ok(())
    }

    fn add_buffs(&mut self, host: &mut impl Host) -> Result<(), String> {
        let mut index = 0;
        loop {
            //  L60-83 / L43-70: reread after each callback.
            // An empty array never asks for owner/ability/blackboard.
            if index >= host.buff_count()? { return Ok(()); }
            host.add_buff(index, self)?;
            index += 1;
        }
    }
}

///  L41-58: base isAffecting first; only when false query the real
/// timer's virtual isReady (+0x180 -> slot4 -> PeriodicTimer.get_isReady
/// , exact metadata signature; virtual-dispatch omits non-Battle utilities).
/// No lifetime shortcut and no implementation of the timer producer here.
pub fn active_buff_is_affecting(
    enter_method: impl FnOnce() -> Result<(), String>,
    base: impl FnOnce() -> Result<bool, String>,
    timer_ready: impl FnOnce() -> Result<bool, String>,
) -> Result<bool, String> {
    enter_method()?;
    if base()? { Ok(true) } else { timer_ready().map(|ready| !ready) }
}

#[derive(Clone, Debug)]
pub struct Bound {
    pub input_index: usize,
    pub state: State,
}

/// Preserve every serialized behaviour at the original EnemySkill object.
/// Data binding is not AssignData/SetData execution or an admitted cast.
pub fn bind_skill(path: &str) -> Result<Vec<Bound>, String> {
    let mut ids = std::collections::BTreeSet::new();
    catalog().records.iter().enumerate()
        .filter(|(_, input)| input.source == "enemies" && input.path == path)
        .map(|(input_index, input)| {
            if !ids.insert(input.path_id) { return Err("duplicate BuffAfterAffecting source identity".into()); }
            Ok(Bound { input_index, state: State::unbound(input) })
        }).collect()
}
