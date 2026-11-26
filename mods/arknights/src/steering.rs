//! 2D vector steering, grid-based obstacle avoidance, crowd separation, and
//! impassable wall reflection.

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub row: i32,
    pub col: i32,
}

/// Ordered 8-neighbor offsets (clockwise starting at UP).
pub const EIGHT_WAYS: [Grid; 8] = [
    Grid { row: 1, col: 0 },
    Grid { row: 1, col: 1 },
    Grid { row: 0, col: 1 },
    Grid { row: -1, col: 1 },
    Grid { row: -1, col: 0 },
    Grid { row: -1, col: -1 },
    Grid { row: 0, col: -1 },
    Grid { row: 1, col: -1 },
];

/// Map a continuous position to its nearest grid cell (round half to even).
#[inline]
pub fn grid_of(p: V2) -> Grid {
    Grid { row: round_half_even_i32(p.y), col: round_half_even_i32(p.x) }
}

/// Branchless IEEE round-half-to-even `f32 -> i32`.
#[inline]
pub fn round_half_even_i32(x: f32) -> i32 {
    const TWO52: f64 = 4_503_599_627_370_496.0;
    let v = x as f64;
    let r = if v.abs() < TWO52 {
        if v >= 0.0 {
            (v + TWO52) - TWO52
        } else {
            (v - TWO52) + TWO52
        }
    } else {
        v
    };
    r as i32
}

/// Cell center coordinate `(col, row)`.
#[inline]
pub fn local_of(g: Grid) -> V2 {
    V2 { x: g.col as f32, y: g.row as f32 }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V2 {
    pub x: f32,
    pub y: f32,
}

impl V2 {
    pub const ZERO: V2 = V2 { x: 0.0, y: 0.0 };

    #[inline]
    pub fn is_zero(self) -> bool {
        self.x == 0.0 && self.y == 0.0
    }

    /// Normalize vector; magnitude `<= 1e-5` (or NaN) yields zero.
    #[inline]
    pub fn normalized(self) -> V2 {
        let m = (self.x * self.x + self.y * self.y).sqrt();
        if m.is_nan() || m <= 1.0e-5 {
            V2::ZERO
        } else {
            V2 { x: self.x / m, y: self.y / m }
        }
    }

    /// Quantize coordinates to 4 decimal places (round half to even) for deterministic runs.
    #[inline]
    pub fn deterministic(self) -> V2 {
        let r = |v: f32| ((v as f64 * 10000.0).round_ties_even() / 10000.0) as f32;
        V2 { x: r(self.x), y: r(self.y) }
    }
}

/// Static steering parameters supplied per mover archetype.
#[derive(Clone, Copy, Debug)]
pub struct MoveControllerFields {
    pub steering_factor: f32,
    pub max_steering_force: f32,
    pub half_body_width: f32,
    pub foot_offset: V2,
}

impl Default for MoveControllerFields {
    fn default() -> Self {
        Self {
            steering_factor: 8.0,
            max_steering_force: 10.0,
            half_body_width: 0.2,
            foot_offset: V2::ZERO,
        }
    }
}

/// Per-unit steering & avoidance integration state.
#[derive(Clone, Copy, Debug)]
pub struct MoveState {
    pub pos: V2,
    pub velocity: V2,
    pub avoid: V2,
    pub ticker: Ticker,
    pub factor: f32,
    pub max_force: f32,
    pub half_width: f32,
    pub foot_offset: V2,
    pub centre_offset: V2,
    pub sep: Option<Separation>,
}

/// Optional neighbor-separation steering parameters and cache.
#[derive(Clone, Copy, Debug)]
pub struct Separation {
    pub factor: f32,
    pub radius: f32,
    pub min_sum: f32,
    pub ticker: Ticker,
    pub last: V2,
}

impl Separation {
    pub fn force(&self, pos: V2, neighbours: impl Iterator<Item = V2>) -> V2 {
        let (mut sx, mut sy) = (0.0_f32, 0.0_f32);
        for n in neighbours {
            let dx = n.x - pos.x;
            let dy = n.y - pos.y;
            if dx.abs() < self.radius && dy.abs() < self.radius {
                let mut d = dx.abs() + dy.abs();
                if d <= self.min_sum {
                    d = self.min_sum;
                }
                sx += dx / d;
                sy += dy / d;
            }
        }
        let m = (sx * sx + sy * sy).sqrt();
        if 1e-5 < m {
            V2 { x: -(sx / m) * self.factor, y: -(sy / m) * self.factor }
        } else {
            V2 { x: -0.0 * self.factor, y: -0.0 * self.factor }
        }
    }
}

impl MoveState {
    pub fn reset(pos: V2, f: MoveControllerFields) -> Self {
        MoveState {
            pos,
            velocity: V2::ZERO,
            avoid: V2::ZERO,
            ticker: Ticker::new(3),
            factor: f.steering_factor,
            max_force: f.max_steering_force,
            half_width: f.half_body_width,
            foot_offset: f.foot_offset,
            centre_offset: V2::ZERO,
            sep: None,
        }
    }
}

/// Periodic integer-tick countdown gate.
#[derive(Clone, Copy, Debug)]
pub struct Ticker {
    pub period: i32,
    pub count: i32,
}

impl Ticker {
    pub fn new(period: i32) -> Self {
        Ticker { period, count: 0 }
    }

    #[inline]
    pub fn tick(&mut self) -> bool {
        let next = self.count.wrapping_sub(1);
        let mut current = self.count;
        if next >= 0 {
            current = next;
            self.count = next;
        }
        current == 0
    }

    #[inline]
    pub fn next(&mut self) {
        self.count = self.period;
    }
}

/// Steering acceleration capped by `max_force`.
#[inline]
pub fn steering_force(st: &MoveState, move_force: V2, dir: V2, speed: f32, steering_enabled: bool) -> V2 {
    let dx = dir.x * speed - st.velocity.x;
    let dy = dir.y * speed - st.velocity.y;
    let (factor, cap) = if steering_enabled {
        (st.factor, st.max_force)
    } else {
        (100.0_f32, 100.0_f32)
    };
    let fx = move_force.x + dx * factor;
    let fy = move_force.y + dy * factor;
    let sq = fx * fx + fy * fy;
    if cap * cap < sq {
        let m = sq.sqrt();
        V2 { x: cap * (fx / m), y: cap * (fy / m) }
    } else {
        V2 { x: fx, y: fy }
    }
}

fn fmax_zero(v: f32) -> f32 {
    if v.is_nan() {
        f32::from_bits(v.to_bits() | 0x0040_0000)
    } else if v > 0.0 {
        v
    } else {
        0.0
    }
}

/// Compute normalized repulsion away from impassable/obstacle neighboring cells.
pub fn obstacle_avoid_force_with<E>(
    map: &PassMap,
    half_width: f32,
    map_pos: V2,
    foot: V2,
    obstacle: &mut impl FnMut(Grid) -> Result<bool, E>,
) -> Result<V2, E> {
    let center = grid_of(map_pos);
    let mut force = V2::ZERO;
    if !map.valid(center) {
        return Ok(force);
    }
    let origin = local_of(center);
    if !map.passable(center) {
        let mut best = f32::from_bits(0x7f7fffff);
        for off in EIGHT_WAYS {
            let c = Grid { row: center.row + off.row, col: center.col + off.col };
            if map.valid(c) && map.passable(c) {
                let p = local_of(c);
                let dx = map_pos.x - p.x;
                let dy = map_pos.y - p.y;
                let d = dx * dx + dy * dy;
                if d < best {
                    force = local_of(off);
                    best = d;
                }
            }
        }
        return Ok(force);
    }
    for off in EIGHT_WAYS {
        let c = Grid { row: center.row + off.row, col: center.col + off.col };
        let (ox, oy) = (off.row, off.col);
        if map.valid(c) && obstacle(c)? {
            let foot_y = foot.y + half_width * 0.0_f32;
            let projected_x = foot.x + half_width * oy as f32;
            let dx = projected_x - origin.x;
            let first = dx * oy as f32;
            let dy = foot_y - origin.y;
            let clamped_first = fmax_zero(first);
            let second = dy * ox as f32;
            let y_before = clamped_first + -0.25_f32;
            let y = y_before * (oy.wrapping_abs()) as f32;
            let clamped_second = fmax_zero(second);
            let x_before = clamped_second + -0.25_f32;
            let x = x_before * (ox.wrapping_abs()) as f32;
            if y > 0.0 && x > 0.0 {
                let scale = (y + x) * -0.5_f32;
                let fx = oy as f32 * scale;
                let fy = ox as f32 * scale;
                force.x += fx + fx;
                force.y += fy + fy;
            } else {
                let no_positive = !(x > 0.0) && !(y > 0.0);
                let manhattan = ox.wrapping_abs() + oy.wrapping_abs();
                if !no_positive && manhattan == 1 {
                    let fx = y * oy as f32;
                    let fy = x * ox as f32;
                    force.x -= fx + fx;
                    force.y -= fy + fy;
                }
            }
        }
    }
    let len = (force.x * force.x + force.y * force.y).sqrt();
    Ok(if !(len > 1.0e-5_f32) {
        V2::ZERO
    } else {
        V2 { x: force.x / len, y: force.y / len }
    })
}

/// Update periodic perpendicular avoidance and combine with optional crowd separation.
pub fn is_hanging_force_with<E>(
    st: &mut MoveState,
    map: &PassMap,
    dir: V2,
    result: V2,
    speed: f32,
    obstacle: &mut impl FnMut(Grid) -> Result<bool, E>,
) -> Result<V2, E> {
    if st.ticker.tick() {
        let foot = V2 { x: st.pos.x + st.foot_offset.x, y: st.pos.y + st.foot_offset.y };
        let centre = V2 { x: st.pos.x + st.centre_offset.x, y: st.pos.y + st.centre_offset.y };
        let a = obstacle_avoid_force_with(map, st.half_width, centre, foot, obstacle)?;
        let dot = dir.x * a.x + dir.y * a.y;
        st.avoid = V2 { x: a.x - dir.x * dot, y: a.y - dir.y * dot };
        st.ticker.next();
    }
    let vel = (st.velocity.x * st.velocity.x + st.velocity.y * st.velocity.y).sqrt();
    let mut k = vel / speed;
    if k <= 0.5 {
        k = 0.5;
    }
    let mut out = V2 { x: result.x + st.avoid.x * k, y: result.y + st.avoid.y * k };
    if let Some(s) = st.sep {
        out.x += s.last.x * vel / speed;
        out.y += s.last.y * vel / speed;
    }
    Ok(out)
}

pub fn total_force_with<E>(
    st: &mut MoveState,
    map: &PassMap,
    direction: V2,
    speed: f32,
    steering_enabled: bool,
    obstacle: &mut impl FnMut(Grid) -> Result<bool, E>,
) -> Result<(V2, bool), E> {
    let n = direction.normalized();
    let force = is_hanging_force_with(st, map, n, V2::ZERO, speed, obstacle)?;
    let hanging = n.is_zero() && force.is_zero();
    Ok((steering_force(st, force, n, speed, steering_enabled), hanging))
}

/// Integrate velocity and return `(delta_pos, is_hanging)` for one tick `dt`.
pub fn move_delta_with<E>(
    st: &mut MoveState,
    map: &PassMap,
    direction: V2,
    dt: f32,
    speed: f32,
    steering_enabled: bool,
    obstacle: &mut impl FnMut(Grid) -> Result<bool, E>,
) -> Result<(V2, bool), E> {
    if speed <= 0.0 {
        return Ok((V2::ZERO, true));
    }
    let v0 = st.velocity;
    let (force, hanging) = total_force_with(st, map, direction, speed, steering_enabled, obstacle)?;
    let fx = force.x * dt;
    let fy = force.y * dt;
    let mut vx = v0.x + fx;
    let mut vy = v0.y + fy;
    let sq = vx * vx + vy * vy;
    if sq > speed * speed {
        let m = sq.sqrt();
        vx = vx / m * speed;
        vy = vy / m * speed;
    }
    st.velocity = V2 { x: vx, y: vy };
    Ok((V2 { x: vx * dt, y: vy * dt }, hanging))
}

fn infallible<T>(result: Result<T, std::convert::Infallible>) -> T {
    match result {
        Ok(v) => v,
        Err(e) => match e {},
    }
}

pub fn obstacle_avoid_force(map: &PassMap, half_width: f32, map_pos: V2, foot: V2) -> V2 {
    infallible(obstacle_avoid_force_with(map, half_width, map_pos, foot, &mut |c| Ok(!map.passable(c))))
}

pub fn is_hanging_force(st: &mut MoveState, map: &PassMap, dir: V2, result: V2, speed: f32) -> V2 {
    infallible(is_hanging_force_with(st, map, dir, result, speed, &mut |c| Ok(!map.passable(c))))
}

pub fn total_force(st: &mut MoveState, map: &PassMap, direction: V2, speed: f32, enabled: bool) -> (V2, bool) {
    infallible(total_force_with(st, map, direction, speed, enabled, &mut |c| Ok(!map.passable(c))))
}

pub fn move_delta(st: &mut MoveState, map: &PassMap, direction: V2, dt: f32, speed: f32, enabled: bool) -> (V2, bool) {
    infallible(move_delta_with(st, map, direction, dt, speed, enabled, &mut |c| Ok(!map.passable(c))))
}

/// Reflect a step that crosses into an impassable cell across the cell normal.
pub fn reflect_off_unpassable(map: &PassMap, pos: V2, delta: V2) -> V2 {
    let here = grid_of(pos);
    let next = grid_of(V2 { x: pos.x + delta.x, y: pos.y + delta.y });
    if next == here || map.passable(next) {
        return delta;
    }
    let c = local_of(next);
    let n = V2 { x: c.x - pos.x, y: c.y - pos.y }.normalized();
    let d = delta.y * n.y + delta.x * n.x;
    let d = d + d;
    V2 { x: delta.x - n.x * d, y: delta.y - n.y * d }
}


impl From<td_core::steering::V2> for V2 {
    #[inline]
    fn from(v: td_core::steering::V2) -> Self {
        Self { x: v.x, y: v.y }
    }
}

impl From<V2> for td_core::steering::V2 {
    #[inline]
    fn from(v: V2) -> Self {
        Self { x: v.x, y: v.y }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st() -> MoveState {
        MoveState::reset(V2::ZERO, MoveControllerFields::default())
    }

    #[test]
    fn steering_accelerates_with_the_capped_force() {
        let pass = vec![true; 9];
        let map = PassMap { width: 3, height: 3, passable: &pass };
        let mut s = st();
        s.pos = V2 { x: 1.0, y: 1.0 };
        let (d, hanging) = move_delta(&mut s, &map, V2 { x: 1.0, y: 0.0 }, 1.0 / 30.0, 1.0, true);
        assert!(!hanging);
        assert_eq!(s.velocity.x, 8.0 * (1.0_f32 / 30.0));
        assert_eq!(d.x, s.velocity.x * (1.0_f32 / 30.0));
        let mut s2 = st();
        s2.pos = V2 { x: 1.0, y: 1.0 };
        move_delta(&mut s2, &map, V2 { x: 1.0, y: 0.0 }, 1.0 / 30.0, 1.0, false);
        assert_eq!(s2.velocity.x, 1.0);
    }

    #[test]
    fn avoidance_pushes_away_from_an_unpassable_neighbour() {
        let mut pass = vec![true; 9];
        for c in 0..3 {
            pass[(2 * 3 + c) as usize] = false;
        }
        let map = PassMap { width: 3, height: 3, passable: &pass };
        let f = obstacle_avoid_force(&map, 0.2, V2 { x: 1.0, y: 1.4 }, V2 { x: 1.0, y: 1.4 });
        assert!(f.y < 0.0 && f.x == 0.0, "{f:?}");
        let mut s = st();
        s.pos = V2 { x: 1.0, y: 1.4 };
        let r = is_hanging_force(&mut s, &map, V2 { x: 1.0, y: 0.0 }, V2::ZERO, 1.0);
        assert!(r.y < 0.0 && r.x == 0.0);
    }

    #[test]
    fn grid_rounding_is_half_to_even_and_reflection_mirrors() {
        assert_eq!(grid_of(V2 { x: 0.5, y: 1.5 }), Grid { row: 2, col: 0 });
        assert_eq!(grid_of(V2 { x: 2.5, y: -0.5 }), Grid { row: 0, col: 2 });
        let mut pass = vec![true; 9];
        pass[5] = false;
        let map = PassMap { width: 3, height: 3, passable: &pass };
        let d = reflect_off_unpassable(&map, V2 { x: 1.49, y: 1.0 }, V2 { x: 0.05, y: 0.0 });
        assert!(d.x < 0.0 && d.y.abs() < 1e-6, "{d:?}");
    }

    #[test]
    fn foot_offset_shifts_avoidance_probe() {
        let rows = [
            ".........",
            "..#####..",
            ".##...##.",
            ".#.###.#.",
            ".#.#####.",
            ".#.......",
            "#########",
            ".........",
        ];
        let pass: Vec<bool> = rows.iter().flat_map(|r| r.bytes().map(|b| b == b'#')).collect();
        let map = PassMap { width: 9, height: 8, passable: &pass };
        let walk = |foot: V2| {
            let mut s = st();
            s.foot_offset = foot;
            s.pos = V2 { x: 0.754166, y: 6.0 };
            s.velocity = V2 { x: 0.5, y: 0.0 };
            for _ in 0..75 {
                let dir = V2 { x: 1.0 - s.pos.x, y: 2.0 - s.pos.y };
                let (d, _) = move_delta(&mut s, &map, dir, 1.0_f32 / 30.0, 0.5, true);
                let d = reflect_off_unpassable(&map, s.pos, d);
                s.pos = V2 { x: s.pos.x + d.x, y: s.pos.y + d.y };
            }
            s.pos
        };
        let zero_foot = walk(V2::ZERO);
        let shifted_foot = walk(V2 { x: 0.01, y: -0.2 });
        assert_ne!(zero_foot, shifted_foot);
    }
}
