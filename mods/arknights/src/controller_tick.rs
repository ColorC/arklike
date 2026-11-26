//! Per-tile velocity-source listeners and bounded conveyor displacement kernels.

/// Stable identity of an attached tile listener.
pub type ListenerId = u64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TileListener {
    Other { id: ListenerId },
    Conveyor { id: ListenerId, class: String },
    Unresolved { id: ListenerId, class: String },
}

#[derive(Clone, Debug)]
pub struct TileListeners {
    pub listeners: Vec<TileListener>,
}

impl TileListeners {
    pub fn initialized_empty() -> Self {
        Self { listeners: Vec::new() }
    }

    pub fn from_list(listeners: Vec<TileListener>) -> Self {
        Self { listeners }
    }

    #[inline]
    pub fn from_native_list(listeners: Vec<TileListener>) -> Self {
        Self::from_list(listeners)
    }

    pub fn require_no_conveyor_source(&self) -> Result<(), String> {
        for listener in &self.listeners {
            match listener {
                TileListener::Other { .. } => {}
                TileListener::Conveyor { id, class } => {
                    return Err(format!(
                        "conveyor tile listener {class}#{id} requires active velocity accumulator host"
                    ));
                }
                TileListener::Unresolved { id, class } => {
                    return Err(format!(
                        "tile listener {class}#{id} has unresolved conveyor velocity interface"
                    ));
                }
            }
        }
        Ok(())
    }
}

pub fn on_tick_without_velocity_source(root_tile: Option<&TileListeners>) -> Result<(), String> {
    match root_tile {
        Some(tile) => tile.require_no_conveyor_source(),
        None => Ok(()),
    }
}

pub mod clamp {
    //! Sub-stepped conveyor movement clamping against passable grid boundaries.
    use crate::steering::{grid_of, Grid, V2};

    pub fn is_zero_scalar(value: f32) -> bool {
        let magnitude = if value < 0.0 { -value } else { value };
        magnitude <= f32::from_bits(0x3727_c5ac)
    }

    pub fn is_zero(value: V2) -> bool {
        is_zero_scalar(value.x) && is_zero_scalar(value.y)
    }

    fn finite(value: V2) -> bool {
        value.x.is_finite() && value.y.is_finite()
    }

    pub fn clamp_body_edge(
        origin: V2,
        mut delta: V2,
        half_width: f32,
        can_enter: &mut impl FnMut(Grid) -> Result<bool, String>,
    ) -> Result<V2, String> {
        if !finite(origin) || !finite(delta) || !half_width.is_finite() {
            return Err("conveyor clamp: non-finite input".into());
        }
        if !is_zero_scalar(delta.x) {
            let sign = if delta.x > 0.0 { 1.0_f32 } else { -1.0_f32 };
            let edge = V2 { x: (origin.x + delta.x) + half_width * sign, y: origin.y + delta.y };
            let grid = grid_of(edge);
            if !can_enter(grid)? {
                let bound = ((grid.col as f32 + sign * -0.5) - half_width * sign) - origin.x;
                if sign > 0.0 {
                    if bound < 0.0 {
                        delta.x = 0.0;
                    } else if bound <= delta.x {
                        delta.x = bound;
                    }
                } else if bound >= delta.x {
                    delta.x = bound.min(0.0);
                }
            }
        }
        Ok(delta)
    }

    pub fn clamp_single_step(
        origin: V2,
        delta: V2,
        half_width: f32,
        can_enter: &mut impl FnMut(Grid) -> Result<bool, String>,
    ) -> Result<V2, String> {
        if !finite(origin) || !finite(delta) {
            return Err("conveyor clamp: non-finite input".into());
        }
        let mut result = delta;
        if !can_enter(grid_of(V2 { x: origin.x + delta.x, y: origin.y + delta.y }))? {
            result = V2::ZERO;
            if !is_zero(V2 { x: delta.x, y: 0.0 })
                && can_enter(grid_of(V2 { x: origin.x + delta.x, y: origin.y + 0.0 }))?
            {
                result.x = delta.x + result.x;
                result.y += 0.0;
            }
            if !is_zero(V2 { x: 0.0, y: delta.y })
                && can_enter(grid_of(V2 {
                    x: (origin.x + result.x) + 0.0,
                    y: delta.y + (origin.y + result.y),
                }))?
            {
                result.x += 0.0;
                result.y = delta.y + result.y;
            }
        }
        clamp_body_edge(origin, result, half_width, can_enter)
    }

    pub fn clamp_delta(
        origin: V2,
        delta: V2,
        half_width: f32,
        can_enter: &mut impl FnMut(Grid) -> Result<bool, String>,
    ) -> Result<V2, String> {
        if !finite(origin) || !finite(delta) || !half_width.is_finite() {
            return Err("conveyor clamp: non-finite input".into());
        }
        let magnitude = (delta.x * delta.x + delta.y * delta.y).sqrt();
        let count = (magnitude + magnitude).ceil();
        if !count.is_finite() || count >= i32::MAX as f32 {
            return Err("conveyor clamp: step-count overflow".into());
        }
        let count = (count as i32).max(1);
        let divisor = count as f32;
        let step = V2 { x: delta.x / divisor, y: delta.y / divisor };
        let mut sum = V2::ZERO;
        for _ in 0..count {
            let at = V2 { x: origin.x + sum.x, y: origin.y + sum.y };
            let accepted = clamp_single_step(at, step, half_width, can_enter)?;
            let difference = V2 { x: accepted.x - step.x, y: accepted.y - step.y };
            sum.x += accepted.x;
            sum.y += accepted.y;
            if !is_zero(difference) {
                break;
            }
        }
        Ok(sum)
    }
}

pub mod source {
    //! Latched conveyor velocity-source state and accumulation.
    use crate::facing::Direction;
    use crate::steering::V2;
    use std::collections::BTreeSet;

    #[derive(Clone, Debug)]
    pub struct ConveyorSourceState {
        pub has_locked_velocity: bool,
        pub velocity_per_second: V2,
        pub applied_tiles: BTreeSet<usize>,
        pub target_validator: Option<u64>,
    }

    impl ConveyorSourceState {
        pub fn try_lock_velocity(
            &mut self,
            speed: f32,
            get_direction: impl FnOnce() -> Result<V2, String>,
        ) -> Result<(), String> {
            if self.has_locked_velocity {
                return Ok(());
            }
            let direction = get_direction()?;
            if !direction.x.is_finite() || !direction.y.is_finite() || !speed.is_finite() {
                return Err("conveyor velocity latch: non-finite input".into());
            }
            if !crate::controller_tick::clamp::is_zero(direction) {
                self.has_locked_velocity = true;
                self.velocity_per_second = V2 { x: direction.x * speed, y: direction.y * speed };
            }
            Ok(())
        }

        pub fn accumulate(
            &self,
            tile: Option<usize>,
            entity: u32,
            sum: &mut V2,
            validate: impl FnOnce(u64, u32) -> Result<bool, String>,
        ) -> Result<(), String> {
            let Some(tile) = tile else {
                return Ok(());
            };
            if !self.applied_tiles.contains(&tile)
                || !self.has_locked_velocity
                || crate::controller_tick::clamp::is_zero(self.velocity_per_second)
            {
                return Ok(());
            }
            if let Some(validator) = self.target_validator {
                if !validate(validator, entity)? {
                    return Ok(());
                }
            }
            sum.x += self.velocity_per_second.x;
            sum.y += self.velocity_per_second.y;
            Ok(())
        }
    }

    pub fn unit_direction(
        use_caster_facing: bool,
        direction: i32,
        invert: bool,
        caster_facing: impl FnOnce() -> Result<Option<Direction>, String>,
    ) -> Result<V2, String> {
        let direction = if use_caster_facing {
            let Some(caster_direction) = caster_facing()? else {
                return Ok(V2::ZERO);
            };
            caster_direction
        } else {
            Direction::from_code(direction).map_err(|_| "conveyor direction out of range".to_string())?
        };
        let (x, y) = direction.vector();
        Ok(if invert { V2 { x: -x, y: -y } } else { V2 { x, y } })
    }
}

pub mod flow {
    //! Conveyor tick pipeline over a pluggable host boundary.
    use crate::steering::V2;

    pub trait ConveyorHost {
        fn can_apply_conveyor(&mut self) -> Result<bool, String>;
        fn root_tile(&mut self) -> Result<Option<usize>, String>;
        fn tile_velocity(&mut self, tile: usize) -> Result<Option<V2>, String>;
        fn clamp_delta(&mut self, delta: V2) -> Result<V2, String>;
        fn map_position(&mut self) -> Result<V2, String>;
        fn set_position(&mut self, position: V2) -> Result<(), String>;
    }

    pub fn can_apply(
        is_enemy: bool,
        in_combat: bool,
        levitate: bool,
        unbalanced: bool,
        conveyor_immune: bool,
    ) -> bool {
        is_enemy && !in_combat && !levitate && !unbalanced && !conveyor_immune
    }

    pub fn on_tick(host: &mut impl ConveyorHost, dt: f32) -> Result<bool, String> {
        if !dt.is_finite() {
            return Err("conveyor tick: non-finite deltaTime".into());
        }
        if dt <= f32::from_bits(0x3727_c5ac) {
            return Ok(false);
        }
        if !host.can_apply_conveyor()? {
            return Ok(false);
        }
        let Some(tile) = host.root_tile()? else {
            return Ok(false);
        };
        let Some(velocity) = host.tile_velocity(tile)? else {
            return Ok(false);
        };
        let delta = host.clamp_delta(V2 { x: velocity.x * dt, y: velocity.y * dt })?;
        if crate::controller_tick::clamp::is_zero(delta) {
            return Ok(false);
        }
        let position = host.map_position()?;
        host.set_position(V2 { x: delta.x + position.x, y: delta.y + position.y })?;
        Ok(true)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct UnitConveyorFlags {
    pub levitate: bool,
    pub unbalanced: bool,
    pub conveyor_immune: bool,
}

#[derive(Clone, Debug)]
pub struct ControllerState {
    pub tiles: Vec<TileListeners>,
    pub sources: std::collections::BTreeMap<ListenerId, source::ConveyorSourceState>,
    pub unit_flags: std::collections::BTreeMap<u32, UnitConveyorFlags>,
    pub tile_type_masks: Vec<Option<u32>>,
}

impl ControllerState {
    pub fn initialized_tiles(count: usize) -> Self {
        Self {
            tiles: (0..count).map(|_| TileListeners::initialized_empty()).collect(),
            sources: std::collections::BTreeMap::new(),
            unit_flags: std::collections::BTreeMap::new(),
            tile_type_masks: vec![None; count],
        }
    }
}
