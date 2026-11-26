//! ActiveBuff wait iterators. Completing either iterator does not finish a cast.
use crate::fp::Fp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Pre, Post }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Yield { FixedUpdate, BasePre, BasePost, WhileBuffs(Fp) }
#[derive(Clone, Debug)]
pub struct Wait { pub kind: Kind, pub state: i32 }

pub trait Host {
    fn enter(&mut self, token: u32) -> Result<(), String>;
    fn wait_for_casting(&mut self) -> Result<bool, String>;
    fn check_early_finish(&mut self) -> Result<bool, String>;
    fn fixed_yield(&mut self) -> Result<Yield, String>;
    fn base_pre(&mut self) -> Result<Yield, String>;
    fn base_post(&mut self) -> Result<Yield, String>;
    fn duration_snapshot(&mut self) -> Result<Fp, String>;
    fn fixed_time(&mut self) -> Result<Fp, String>;
    fn real_start(&mut self) -> Result<Fp, String>;
    fn wait_while_buffs(&mut self, remaining: Fp) -> Result<Yield, String>;
}

impl Wait {
    /// Factory/5a L40-46 creates state0 and captures the ability.
    pub fn new(kind: Kind) -> Self { Self { kind, state: 0 } }

    /// Pre L36-70 / Post L43-112. The iterator first writes
    /// state=-1, then reads the ability fields; exceptions keep that prefix.
    pub fn move_next(&mut self, host: &mut impl Host) -> Result<Option<Yield>, String> {
        host.enter(match self.kind { Kind::Pre => 0x06016374, Kind::Post => 0x0601637a })?;
        let last = if self.kind == Kind::Pre { 2 } else { 3 };
        if (1..=last).contains(&self.state) { self.state = -1; return Ok(None); }
        if self.state != 0 { return Ok(None); }
        self.state = -1;
        let (next, value) = if !host.wait_for_casting()? {
            (1, host.fixed_yield()?)
        } else if self.kind == Kind::Pre {
            (2, host.base_pre()?)
        } else if !host.check_early_finish()? {
            (3, host.base_post()?)
        } else {
            // Post L80-105: snapshot - (fixedPlayTime - realStartTime),
            // clamped at0, before constructing the _CheckNotAllFinished wait.
            let duration = host.duration_snapshot()?;
            let now = host.fixed_time()?;
            let start = host.real_start()?;
            (2, host.wait_while_buffs((duration - (now - start)).max(Fp::ZERO))?)
        };
        self.state = next;
        Ok(Some(value))
    }
}

pub fn original_bool(input: &crate::active_buff_lifetime::Input, field: &str) -> Result<bool, String> {
    match input.other_fields.get(field).and_then(serde_json::Value::as_i64) {
        Some(0) => Ok(false), Some(1) => Ok(true),
        _ => Err(format!("ActiveBuff original {field} input missing/invalid")),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage { Pre, Post, WaitsComplete, Failed }
#[derive(Clone, Debug)]
pub struct Pending {
    pub id: u64,
    pub template: usize,
    pub stage: Stage,
    pub wait: Wait,
    pub failure: Option<String>,
        pub cast: Option<crate::standard_cast::Cast>,
}
impl Pending {
    pub fn waiting(&self) -> bool { matches!(self.stage, Stage::Pre | Stage::Post) }
}
