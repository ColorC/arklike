//! Command logs ("replays") and verification.
//!
//! A replay holds everything needed to reproduce a battle: pack, level, squad,
//! seed and the commands with the ticks they were applied at. It optionally
//! stores the expected result so that [`verify`] can detect any behavioral
//! drift.

use crate::pack::battle::{Battle, BattleConfig, BattleError, LoggedCommand, Outcome, Registry, Reject};
use crate::pack::content::ContentPack;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::Arc;

/// Default safety limit for replays: 30 simulated minutes.
pub const DEFAULT_MAX_TICKS: u32 = 30 * 60 * 30;

/// The observable result of a finished battle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayResult {
    /// Win or loss.
    pub outcome: Outcome,
    /// Ticks simulated.
    pub ticks: u32,
    /// Lives left.
    pub lives: u32,
    /// Number of events emitted.
    pub event_count: u64,
    /// FNV-1a 64 hash of the event stream, 16 lowercase hex digits.
    pub event_hash: String,
}

/// A recorded battle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replay {
    /// Replay format version (1).
    pub format: u32,
    /// Pack id.
    pub pack: String,
    /// Level id.
    pub level: String,
    /// Squad unit ids.
    pub squad: Vec<String>,
    /// Random seed.
    pub seed: u64,
    /// Commands in application order.
    pub commands: Vec<LoggedCommand>,
    /// Expected result, if known.
    #[serde(default)]
    pub result: Option<ReplayResult>,
}

/// Problems found while replaying.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplayError {
    /// The battle could not be created.
    Battle(BattleError),
    /// A recorded command was rejected.
    Rejected {
        /// Index into the command list.
        index: usize,
        /// Reason.
        reason: Reject,
    },
    /// Commands remain after the battle ended or the tick limit was hit.
    UnusedCommands {
        /// Number of commands that were never applied.
        count: usize,
    },
    /// The replay belongs to a different pack.
    WrongPack {
        /// Pack id in the replay.
        expected: String,
        /// Pack id supplied.
        found: String,
    },
    /// The result differs from the recorded one.
    Mismatch {
        /// Recorded result.
        expected: Box<ReplayResult>,
        /// Result of the re-run.
        actual: Box<ReplayResult>,
    },
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReplayError::Battle(e) => write!(f, "cannot start battle: {e}"),
            ReplayError::Rejected { index, reason } => {
                write!(f, "command #{index} was rejected: {reason:?}")
            }
            ReplayError::UnusedCommands { count } => {
                write!(f, "{count} command(s) were never reached")
            }
            ReplayError::WrongPack { expected, found } => {
                write!(f, "replay is for pack `{expected}`, got `{found}`")
            }
            ReplayError::Mismatch { expected, actual } => write!(
                f,
                "result mismatch: expected {:?} at tick {} hash {}, got {:?} at tick {} hash {}",
                expected.outcome,
                expected.ticks,
                expected.event_hash,
                actual.outcome,
                actual.ticks,
                actual.event_hash
            ),
        }
    }
}

impl std::error::Error for ReplayError {}

/// Computes the [`ReplayResult`] of a battle in its current state.
pub fn result_of(battle: &Battle) -> ReplayResult {
    ReplayResult {
        outcome: battle.outcome(),
        ticks: battle.tick(),
        lives: battle.lives(),
        event_count: battle.event_count(),
        event_hash: format!("{:016x}", battle.event_hash()),
    }
}

/// Builds a replay from a battle's command log and current result.
pub fn record(battle: &Battle) -> Replay {
    let cfg = battle.config();
    Replay {
        format: 1,
        pack: battle.content().manifest.id.clone(),
        level: cfg.level.clone(),
        squad: cfg.squad.clone(),
        seed: cfg.seed,
        commands: battle.command_log().to_vec(),
        result: Some(result_of(battle)),
    }
}

/// Re-runs a replay until the battle ends (or `max_ticks` pass) and returns
/// the finished battle using [`crate::slots::SimpleRules`].
pub fn run(
    pack: Arc<ContentPack>,
    replay: &Replay,
    registry: Registry,
    max_ticks: u32,
) -> Result<Battle, ReplayError> {
    run_with_rules(
        pack,
        replay,
        registry,
        crate::slots::RulesBox::default(),
        max_ticks,
    )
}

/// Re-runs a replay using a custom [`crate::slots::RulesBox`] policy bundle.
pub fn run_with_rules(
    pack: Arc<ContentPack>,
    replay: &Replay,
    registry: Registry,
    rules: crate::slots::RulesBox,
    max_ticks: u32,
) -> Result<Battle, ReplayError> {
    if replay.pack != pack.manifest.id {
        return Err(ReplayError::WrongPack {
            expected: replay.pack.clone(),
            found: pack.manifest.id.clone(),
        });
    }
    let mut b = Battle::with_rules(
        pack,
        BattleConfig {
            level: replay.level.clone(),
            squad: replay.squad.clone(),
            seed: replay.seed,
        },
        registry,
        rules,
    )
    .map_err(ReplayError::Battle)?;
    let mut next = 0usize;
    loop {
        while next < replay.commands.len() && replay.commands[next].tick <= b.tick() {
            b.apply(replay.commands[next].command.clone())
                .map_err(|reason| ReplayError::Rejected {
                    index: next,
                    reason,
                })?;
            next += 1;
        }
        if b.outcome() != Outcome::Running || b.tick() >= max_ticks {
            break;
        }
        b.step();
    }
    if next < replay.commands.len() {
        return Err(ReplayError::UnusedCommands {
            count: replay.commands.len() - next,
        });
    }
    Ok(b)
}

/// Re-runs a replay and checks the recorded result, if any. Returns the
/// actual result.
pub fn verify(
    pack: Arc<ContentPack>,
    replay: &Replay,
    registry: Registry,
) -> Result<ReplayResult, ReplayError> {
    let b = run(pack, replay, registry, DEFAULT_MAX_TICKS)?;
    let actual = result_of(&b);
    if let Some(expected) = &replay.result {
        if *expected != actual {
            return Err(ReplayError::Mismatch {
                expected: Box::new(expected.clone()),
                actual: Box::new(actual),
            });
        }
    }
    Ok(actual)
}
