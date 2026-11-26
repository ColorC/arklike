//! Game-agnostic compiled grid, route, wave, and combat value types.
//!
//! External data adapters (such as JSON content packs or rule-pack loaders)
//! compile their input formats into these core types; `td_core` itself never
//! reads external game data files directly.

use crate::fp::Fp;
use serde::{Deserialize, Serialize};

/// Cardinal grid facing direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Direction {
    Up,
    Right,
    Down,
    Left,
}

impl Direction {
    pub fn name(self) -> &'static str {
        match self {
            Direction::Up => "UP",
            Direction::Right => "RIGHT",
            Direction::Down => "DOWN",
            Direction::Left => "LEFT",
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        match s.to_ascii_uppercase().as_str() {
            "UP" => Ok(Direction::Up),
            "RIGHT" => Ok(Direction::Right),
            "DOWN" => Ok(Direction::Down),
            "LEFT" => Ok(Direction::Left),
            _ => Err(format!("invalid direction: {s}")),
        }
    }
}

/// Grid cell coordinate (row 0 at the bottom, col 0 at the left).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
pub struct Cell {
    pub row: i32,
    pub col: i32,
}

/// Combat damage / healing channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DamageType {
    Physical = 1,
    Magical = 2,
    True = 3,
    Heal = 4,
    Elemental = 5,
}

impl DamageType {
    pub fn name(self) -> &'static str {
        match self {
            DamageType::Physical => "PHYSICAL",
            DamageType::Magical => "MAGICAL",
            DamageType::True => "TRUE",
            DamageType::Heal => "HEAL",
            DamageType::Elemental => "ELEMENTAL",
        }
    }
}

/// Structural classification of a map tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TileKind {
    Plain,
    Start,
    End,
    Hole,
    Unsupported,
}

/// Directional passability barrier between two adjacent cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockedEdge {
    pub cell: Cell,
    pub direction: i32,
    pub motion_mask: i64,
}

/// One route waypoint or wait / teleport checkpoint.
#[derive(Clone, Debug)]
pub struct Checkpoint {
    pub ty: i64,
    pub cell: Cell,
    pub time: Fp,
    pub reach_offset: (Fp, Fp),
    pub reach_distance: Fp,
}

/// Path specification from a spawn cell through checkpoints to a goal cell.
#[derive(Clone, Debug)]
pub struct Route {
    pub motion_mode: i64,
    pub start: Cell,
    pub end: Cell,
    pub checkpoints: Vec<Checkpoint>,
    pub allow_diagonal: bool,
    pub visit_every_tile_center: bool,
    pub visit_every_node_center: bool,
    pub visit_every_check_point: bool,
    pub spawn_offset: (Fp, Fp),
    pub spawn_random_range: (Fp, Fp),
}

/// One scheduled spawn or wave event action.
#[derive(Clone, Debug)]
pub struct Action {
    pub not_count_in_total: bool,
    pub ty: i64,
    pub key: String,
    pub enemy: Option<usize>,
    pub count: i64,
    pub pre_delay: Fp,
    pub interval: Fp,
    pub route: usize,
    pub group: Option<String>,
    pub pack: Option<String>,
    pub weight: i64,
    pub hidden: Option<String>,
    pub block_fragment: bool,
    pub auto_preview: bool,
    pub auto_display: bool,
    pub managed_by_scheduler: bool,
    pub dont_block_wave: bool,
    pub unharmful_and_always_count_as_killed: bool,
    pub force_block_wave_in_branch: bool,
}

/// Concurrent group of wave actions sharing a pre-delay.
#[derive(Clone, Debug)]
pub struct Fragment {
    pub pre_delay: Fp,
    pub actions: Vec<Action>,
}

/// Top-level wave containing ordered fragments and wait timeouts.
#[derive(Clone, Debug)]
pub struct Wave {
    pub pre_delay: Fp,
    pub post_delay: Fp,
    pub max_wait: Fp,
    pub fragments: Vec<Fragment>,
}

/// Per-level economy, life, movement, and steering configuration.
#[derive(Clone, Debug)]
pub struct LevelOptions {
    pub character_limit: i64,
    pub max_life_point: i64,
    pub initial_cost: i64,
    pub max_cost: i64,
    pub cost_increase_time: Fp,
    pub move_multiplier: Fp,
    pub steering_enabled: bool,
    pub reachable_check_ignore_start_tile: bool,
    pub max_play_time: Fp,
}
