//! Standalone JSON content-pack loader, deterministic battle runner, replay
//! verifier, and reference AI built on [`crate::fp::Fp`],
//! [`crate::rng::SubtractiveRng`], and [`crate::slots::SimpleRules`].

pub mod ai;
pub mod battle;
pub mod content;
pub mod map;
pub mod replay;

pub mod prelude {
    pub use crate::fp::Fp;
    pub use crate::pack::battle::{
        Battle, BattleConfig, BattleError, BattleView, Command, CustomCall, EntityView, Event,
        EventRecord, MapView, Outcome, Registry, Reject, Snapshot,
    };
    pub use crate::pack::content::{model::*, ContentError, ContentPack, TICKS_PER_SECOND};
    pub use crate::pack::map::Dir;
    pub use crate::pack::replay::{self, Replay, ReplayResult};
}
