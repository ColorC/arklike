//! Simple 2D vector geometry, grid obstacle avoidance, and steering defaults.
//!
//! Provides plain, readable default steering (`SimpleSteeringPolicy`) for
//! standalone content packs. Rule packs with domain-specific steering kernels
//! implement [`crate::slots::SteeringPolicy`] in their own crate.

/// 2D floating-point coordinate or velocity vector.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V2 {
    pub x: f32,
    pub y: f32,
}

impl V2 {
    pub const ZERO: V2 = V2 { x: 0.0, y: 0.0 };

    #[inline]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    #[inline]
    pub fn is_zero(self) -> bool {
        self.x == 0.0 && self.y == 0.0
    }

    #[inline]
    pub fn length_sq(self) -> f32 {
        self.x * self.x + self.y * self.y
    }

    #[inline]
    pub fn length(self) -> f32 {
        self.length_sq().sqrt()
    }

    #[inline]
    pub fn dot(self, rhs: V2) -> f32 {
        self.x * rhs.x + self.y * rhs.y
    }

    #[inline]
    pub fn add(self, rhs: V2) -> V2 {
        V2 { x: self.x + rhs.x, y: self.y + rhs.y }
    }

    #[inline]
    pub fn sub(self, rhs: V2) -> V2 {
        V2 { x: self.x - rhs.x, y: self.y - rhs.y }
    }

    #[inline]
    pub fn scale(self, s: f32) -> V2 {
        V2 { x: self.x * s, y: self.y * s }
    }

    /// Unit vector in the same direction, or `V2::ZERO` when length <= `1e-4`.
    #[inline]
    pub fn normalized(self) -> V2 {
        let len = self.length();
        if !len.is_finite() || len <= 1.0e-4 {
            V2::ZERO
        } else {
            V2 { x: self.x / len, y: self.y / len }
        }
    }
}

/// Discrete grid coordinate `(row, col)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Grid {
    pub row: i32,
    pub col: i32,
}

/// Nearest grid cell center for a continuous 2D position.
#[inline]
pub fn grid_of(p: V2) -> Grid {
    Grid {
        row: p.y.round() as i32,
        col: p.x.round() as i32,
    }
}

/// Center point `(col, row)` of a grid cell.
#[inline]
pub fn cell_center(g: Grid) -> V2 {
    V2 { x: g.col as f32, y: g.row as f32 }
}

/// Read-only passability plane indexed by `row * width + col`.
pub struct PassMap<'a> {
    pub width: i32,
    pub height: i32,
    pub passable: &'a [bool],
}

impl PassMap<'_> {
    #[inline]
    pub fn valid(&self, g: Grid) -> bool {
        g.row >= 0 && g.col >= 0 && g.row < self.height && g.col < self.width
    }

    #[inline]
    pub fn passable(&self, g: Grid) -> bool {
        self.valid(g) && self.passable[(g.row * self.width + g.col) as usize]
    }
}

/// Tunable parameters for the default steering step.
#[derive(Clone, Copy, Debug)]
pub struct SteeringParams {
    /// Acceleration gain pulling velocity toward desired velocity.
    pub responsiveness: f32,
    /// Maximum acceleration magnitude in tiles/s^2.
    pub max_accel: f32,
    /// Clearance margin from impassable neighbor cell edges (tiles).
    pub avoid_margin: f32,
    /// Weight applied to obstacle avoidance repulsion.
    pub avoid_weight: f32,
}

impl Default for SteeringParams {
    fn default() -> Self {
        Self {
            responsiveness: 6.0,
            max_accel: 10.0,
            avoid_margin: 0.25,
            avoid_weight: 1.5,
        }
    }
}

/// Minimal kinematic state for the default steering policy.
#[derive(Clone, Copy, Debug, Default)]
pub struct SteeringState {
    pub pos: V2,
    pub velocity: V2,
}

const NEIGHBORS_8: [(i32, i32); 8] = [
    (1, 0), (1, 1), (0, 1), (-1, 1),
    (-1, 0), (-1, -1), (0, -1), (1, -1),
];

/// Simple radial repulsion away from adjacent impassable cells within `margin`.
pub fn simple_avoid_force(map: &PassMap, pos: V2, margin: f32) -> V2 {
    let here = grid_of(pos);
    if !map.valid(here) {
        return V2::ZERO;
    }
    let threshold = 0.5 + margin.max(0.0);
    let mut sum = V2::ZERO;
    for (dr, dc) in NEIGHBORS_8 {
        let nb = Grid { row: here.row + dr, col: here.col + dc };
        if !map.valid(nb) || map.passable(nb) {
            continue;
        }
        let away = pos.sub(cell_center(nb));
        let dist = away.length();
        if dist > 0.01 && dist < threshold {
            let strength = (threshold - dist) / threshold;
            sum = sum.add(away.scale(strength / dist));
        }
    }
    sum.normalized()
}

/// Integrate one steering tick with simple seek, obstacle repulsion, and wall slide.
pub fn simple_step(
    state: &mut SteeringState,
    map: &PassMap,
    desired_dir: V2,
    speed: f32,
    dt: f32,
    params: SteeringParams,
) -> V2 {
    if speed <= 0.0 || dt <= 0.0 {
        state.velocity = V2::ZERO;
        return V2::ZERO;
    }
    let dir = desired_dir.normalized();
    let desired_vel = dir.scale(speed);
    let seek = desired_vel.sub(state.velocity).scale(params.responsiveness);
    let avoid = simple_avoid_force(map, state.pos, params.avoid_margin).scale(params.avoid_weight);
    let mut accel = seek.add(avoid);
    let accel_len = accel.length();
    if accel_len > params.max_accel && params.max_accel > 0.0 {
        accel = accel.scale(params.max_accel / accel_len);
    }
    let mut vel = state.velocity.add(accel.scale(dt));
    let vel_len = vel.length();
    if vel_len > speed {
        vel = vel.scale(speed / vel_len);
    }
    let mut delta = vel.scale(dt);
    let next_cell = grid_of(state.pos.add(delta));
    if !map.passable(next_cell) {
        // Simple axis slide: retain whichever axis stays on a passable cell.
        let try_x = V2::new(delta.x, 0.0);
        let try_y = V2::new(0.0, delta.y);
        let x_ok = map.passable(grid_of(state.pos.add(try_x)));
        let y_ok = map.passable(grid_of(state.pos.add(try_y)));
        delta = match (x_ok, y_ok) {
            (true, false) => try_x,
            (false, true) => try_y,
            _ => V2::ZERO,
        };
    }
    state.velocity = vel;
    state.pos = state.pos.add(delta);
    delta
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_step_accelerates_toward_desired_direction() {
        let pass = vec![true; 9];
        let map = PassMap { width: 3, height: 3, passable: &pass };
        let mut st = SteeringState { pos: V2::new(1.0, 1.0), velocity: V2::ZERO };
        let d = simple_step(&mut st, &map, V2::new(1.0, 0.0), 1.0, 1.0 / 30.0, SteeringParams::default());
        assert!(d.x > 0.0 && d.y.abs() < 1e-5);
        assert!(st.velocity.x > 0.0 && st.velocity.x <= 1.0);
    }

    #[test]
    fn simple_avoid_pushes_away_from_wall_row() {
        let mut pass = vec![true; 9];
        for c in 0..3 {
            pass[2 * 3 + c] = false;
        }
        let map = PassMap { width: 3, height: 3, passable: &pass };
        let f = simple_avoid_force(&map, V2::new(1.0, 1.4), 0.25);
        assert!(f.y < 0.0 && f.x.abs() < 1e-5, "{f:?}");
    }

    #[test]
    fn simple_step_slides_instead_of_entering_wall() {
        let mut pass = vec![true; 9];
        pass[1 * 3 + 2] = false;
        let map = PassMap { width: 3, height: 3, passable: &pass };
        let mut st = SteeringState { pos: V2::new(1.48, 1.0), velocity: V2::new(1.0, 0.5) };
        let d = simple_step(&mut st, &map, V2::new(1.0, 0.5), 1.0, 0.1, SteeringParams::default());
        assert!(map.passable(grid_of(st.pos)), "ended on impassable cell: {:?}", st.pos);
        assert!(d.y >= 0.0);
    }
}
