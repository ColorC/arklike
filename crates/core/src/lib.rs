//! # td_core
//!
//! Deterministic, copyright-neutral simulation core and single unified battle
//! loop for grid-map tower-defence games.
//!
//! Architecture:
//! - [`engine`]: THE single battle simulation loop (`BattleDriver`, `step_tick`, `run_ticks`, `run_to_end`)
//! - [`slots`]: eight pluggable mechanism slots (`PhasePolicy`, `AttackTimingPolicy`, `BlockPolicy`, `SpChargePolicy`, `TargetingPolicy`, `SteeringPolicy`, `FacingPolicy`, `RouteSmoothingPolicy`, aggregated in `RulePolicies`) with simple, readable default implementations ([`slots::SimpleRules`])
//! - [`event`]: unified zero-cost generic event bus (`Sink`, `NullSink`, `JsonlSink`, SHA-256 digest)
//! - [`session`]: unified interactive session operations (`Operation`, `direction`)
//! - [`world`]: entity storage, timers (`PeriodicTimer`, `SpRecoveryTimer`), and core components
//! - [`fp`]: Q32.32 signed fixed-point arithmetic (`Fp`)
//! - [`rng`]: deterministic 55-state subtractive RNG (`SubtractiveRng`) and 64-bit FNV-1a hasher
//! - [`attributes`]: generic 4-layer stat folding (`Attr`, `FormulaItem`, `Modifiers`, `AttrSet`)
//! - [`buff`] & [`buff_iteration`]: override groups, stacking, priority, lifetime, and re-entrant iteration
//! - [`data`], [`grid_range`], [`path_field`], [`route`]: grid maps, range rotation, reverse-Dijkstra flow fields, line-of-sight, and waypoint smoothing
//! - [`steering`], [`facing`], [`block_balancer`], [`selector`]: simple default seek/avoidance steering, 4-way facing, radial-fan blocked-unit spacing, and weighted target sorting
//! - [`pack`]: JSON content-pack loader, replay verifier, and reference AI running on [`engine`] with [`slots::SimpleRules`]
//!
//! This crate performs no filesystem I/O, reads no system clock or environment
//! variables, contains zero `unsafe` code, zero bit-cast float constants, and
//! carries no game-specific identifiers or assets.

#![forbid(unsafe_code)]

pub mod attributes;
pub mod block_balancer;
pub mod buff;
pub mod buff_iteration;
pub mod data;
pub mod engine;
pub mod event;
pub mod facing;
pub mod fp;
pub mod grid_range;
pub mod pack;
pub mod path_field;
pub mod rng;
pub mod route;
pub mod selector;
pub mod session;
pub mod slots;
pub mod steering;
pub mod world;
