//! Unified interactive session operation types and direction parser.

use crate::data::Direction;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Player or scripted battle operation submitted through a session queue.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Operation {
    Deploy {
        card: String,
        col: i32,
        row: i32,
        dir: String,
    },
    Retreat {
        uid: u32,
    },
    Skill {
        uid: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slot: Option<u32>,
    },
    SkillStop {
        uid: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slot: Option<u32>,
    },
    DeviceRelease {
        uid: u32,
    },
    Ui {
        action: String,
    },
    Script {
        script: String,
        order: Value,
    },
}

/// Parse a cardinal direction string (`UP`, `RIGHT`, `DOWN`, `LEFT`, case-insensitive).
pub fn direction(s: &str) -> Result<Direction, String> {
    Direction::parse(s)
}
