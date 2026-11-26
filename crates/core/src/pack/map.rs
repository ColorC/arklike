//! Grid, path finding and route geometry.

use crate::data::Cell;
use crate::fp::Fp;
use crate::pack::content::model::{MoveKind, RouteDef, TeleportDef};
use crate::slots::{RouteSmoothingPolicy, SimpleRouteSmoother};
use crate::steering::V2;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Facing direction of a deployed unit. Screen coordinates: `x` grows to the
/// right, `y` grows downward.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dir {
    /// Facing +x.
    #[default]
    Right,
    /// Facing +y.
    Down,
    /// Facing -x.
    Left,
    /// Facing -y.
    Up,
}

impl Dir {
    /// All four facings in index order.
    pub const ALL: [Dir; 4] = [Dir::Right, Dir::Down, Dir::Left, Dir::Up];

    /// Index used for per-facing tables.
    pub fn index(self) -> usize {
        match self {
            Dir::Right => 0,
            Dir::Down => 1,
            Dir::Left => 2,
            Dir::Up => 3,
        }
    }

    /// Rotates an offset written for a unit facing right.
    pub fn rotate(self, x: i32, y: i32) -> (i32, i32) {
        match self {
            Dir::Right => (x, y),
            Dir::Down => (-y, x),
            Dir::Left => (-x, -y),
            Dir::Up => (y, -x),
        }
    }
}

/// A rectangular grid of tile-kind indices (into the pack's tile list).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    /// Width in tiles.
    pub w: i32,
    /// Height in tiles.
    pub h: i32,
    /// Row-major tile kind indices.
    pub cells: Vec<u16>,
}

impl Grid {
    /// Whether the coordinate lies on the grid.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.w && y < self.h
    }
    /// Tile kind index at a coordinate, if inside the grid.
    pub fn get(&self, x: i32, y: i32) -> Option<u16> {
        if self.contains(x, y) {
            Some(self.cells[(y * self.w + x) as usize])
        } else {
            None
        }
    }
}

/// Precomputed geometry of a route: a polyline with cumulative lengths.
///
/// Positions are expressed in tile coordinates where tile `(x, y)` has its
/// center at `(x, y)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoutePath {
    /// Ground or air.
    pub move_kind: MoveKind,
    /// Polyline vertices. Consecutive equal-distance vertices are teleports.
    pub points: Vec<(Fp, Fp)>,
    /// Cumulative distance of each vertex.
    pub cum: Vec<Fp>,
    /// Waits as `(distance along route, ticks)`, ascending by distance.
    pub waits: Vec<(Fp, u32)>,
    /// Total length.
    pub total: Fp,
}

impl RoutePath {
    /// Position after travelling `dist` along the route (clamped).
    pub fn position(&self, dist: Fp) -> (Fp, Fp) {
        let n = self.points.len();
        if n == 0 {
            return (Fp::ZERO, Fp::ZERO);
        }
        let d = dist.clamp(Fp::ZERO, self.total);
        // Last vertex whose cumulative distance is <= d.
        let idx = self.cum.partition_point(|c| *c <= d).saturating_sub(1);
        if idx + 1 >= n {
            return self.points[n - 1];
        }
        let seg = self.cum[idx + 1] - self.cum[idx];
        if seg == Fp::ZERO {
            return self.points[idx];
        }
        let t = (d - self.cum[idx]).div(seg);
        let (ax, ay) = self.points[idx];
        let (bx, by) = self.points[idx + 1];
        (ax + (bx - ax).mul(t), ay + (by - ay).mul(t))
    }

    /// Next polyline waypoint ahead of arc-length `dist` (ignoring zero-length teleport edges).
    pub fn next_waypoint(&self, dist: Fp) -> (Fp, Fp) {
        let n = self.points.len();
        if n == 0 {
            return (Fp::ZERO, Fp::ZERO);
        }
        let d = dist.clamp(Fp::ZERO, self.total);
        let idx = self.cum.partition_point(|c| *c <= d).saturating_sub(1);
        for j in (idx + 1)..n {
            if self.cum[j] > self.cum[j - 1] {
                return self.points[j];
            }
        }
        self.points[n - 1]
    }
}

/// Neighbor order used by the path finder (right, down, left, up).
const DIRS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

/// Shortest 4-connected path over walkable tiles, using teleporters as
/// one-step edges. Returns the tile sequence including both endpoints.
pub fn find_path(
    grid: &Grid,
    walkable: &dyn Fn(i32, i32) -> bool,
    teleports: &[TeleportDef],
    from: (i32, i32),
    to: (i32, i32),
) -> Option<Vec<(i32, i32)>> {
    if !grid.contains(from.0, from.1) || !grid.contains(to.0, to.1) {
        return None;
    }
    if !walkable(from.0, from.1) || !walkable(to.0, to.1) {
        return None;
    }
    let idx = |p: (i32, i32)| (p.1 * grid.w + p.0) as usize;
    let mut prev: Vec<Option<(i32, i32)>> = vec![None; (grid.w * grid.h) as usize];
    let mut seen = vec![false; (grid.w * grid.h) as usize];
    let mut q = VecDeque::new();
    seen[idx(from)] = true;
    q.push_back(from);
    while let Some(cur) = q.pop_front() {
        if cur == to {
            break;
        }
        let mut next: Vec<(i32, i32)> = Vec::with_capacity(5);
        for (dx, dy) in DIRS {
            next.push((cur.0 + dx, cur.1 + dy));
        }
        for t in teleports {
            if (t.from[0], t.from[1]) == cur {
                next.push((t.to[0], t.to[1]));
            }
        }
        for n in next {
            if grid.contains(n.0, n.1) && walkable(n.0, n.1) && !seen[idx(n)] {
                seen[idx(n)] = true;
                prev[idx(n)] = Some(cur);
                q.push_back(n);
            }
        }
    }
    if !seen[idx(to)] {
        return None;
    }
    let mut path = vec![to];
    let mut cur = to;
    while cur != from {
        cur = prev[idx(cur)]?;
        path.push(cur);
    }
    path.reverse();
    Some(path)
}

/// Builds the geometry of a route using [`SimpleRouteSmoother`].
pub fn build_route(
    grid: &Grid,
    walkable: &dyn Fn(i32, i32) -> bool,
    teleports: &[TeleportDef],
    def: &RouteDef,
    ticks_per_second: i32,
) -> Result<RoutePath, String> {
    build_route_with_smoother(grid, walkable, teleports, def, ticks_per_second, &SimpleRouteSmoother)
}

/// Builds the geometry of a route, smoothing each contiguous ground segment through `smoother`.
pub fn build_route_with_smoother(
    grid: &Grid,
    walkable: &dyn Fn(i32, i32) -> bool,
    teleports: &[TeleportDef],
    def: &RouteDef,
    ticks_per_second: i32,
    smoother: &dyn RouteSmoothingPolicy,
) -> Result<RoutePath, String> {
    if def.points.len() < 2 {
        return Err("a route needs at least two points".into());
    }
    let is_tp_pair = |a: (i32, i32), b: (i32, i32)| -> bool {
        teleports
            .iter()
            .any(|t| (t.from[0], t.from[1]) == a && (t.to[0], t.to[1]) == b)
    };
    let passable = |c: Cell| grid.contains(c.col, c.row) && walkable(c.col, c.row);

    let mut points: Vec<(Fp, Fp)> = Vec::new();
    let mut is_teleport_edge: Vec<bool> = Vec::new();
    let mut checkpoint_at: Vec<usize> = Vec::new();

    for (i, p) in def.points.iter().enumerate() {
        let here = (p.at[0], p.at[1]);
        if !grid.contains(here.0, here.1) {
            return Err(format!("point {i} {:?} is outside the map", p.at));
        }
        if i == 0 {
            points.push((Fp::from_int(here.0 as i64), Fp::from_int(here.1 as i64)));
            checkpoint_at.push(0);
            continue;
        }
        let prev_pt = def.points[i - 1].at;
        let last = (prev_pt[0], prev_pt[1]);
        match def.move_kind {
            MoveKind::Air => {
                points.push((Fp::from_int(here.0 as i64), Fp::from_int(here.1 as i64)));
                is_teleport_edge.push(false);
            }
            MoveKind::Ground => {
                let seg = find_path(grid, walkable, teleports, last, here).ok_or_else(|| {
                    format!(
                        "no walkable path from point {} {:?} to point {i} {:?}",
                        i - 1,
                        prev_pt,
                        p.at
                    )
                })?;
                // Split `seg` at teleport edges and smooth each contiguous walkable sub-run via `smoother`.
                let mut run_start = 0usize;
                while run_start < seg.len() {
                    let mut run_end = run_start;
                    while run_end + 1 < seg.len() && !is_tp_pair(seg[run_end], seg[run_end + 1]) {
                        run_end += 1;
                    }
                    let raw: Vec<V2> = seg[run_start..=run_end]
                        .iter()
                        .map(|&(x, y)| V2::new(x as f32, y as f32))
                        .collect();
                    let smoothed = smoother.smooth_waypoints(&raw, &passable);
                    let pts_to_emit = if smoothed.is_empty() { raw } else { smoothed };
                    for v in pts_to_emit.into_iter().skip(1) {
                        points.push((Fp::from_f64(v.x as f64), Fp::from_f64(v.y as f64)));
                        is_teleport_edge.push(false);
                    }
                    if run_end + 1 < seg.len() {
                        let dst = seg[run_end + 1];
                        points.push((Fp::from_int(dst.0 as i64), Fp::from_int(dst.1 as i64)));
                        is_teleport_edge.push(true);
                    }
                    run_start = run_end + 1;
                }
            }
        }
        checkpoint_at.push(points.len() - 1);
    }

    let mut cum = Vec::with_capacity(points.len());
    let mut acc = Fp::ZERO;
    cum.push(acc);
    for i in 1..points.len() {
        if !is_teleport_edge[i - 1] {
            let dx = points[i].0 - points[i - 1].0;
            let dy = points[i].1 - points[i - 1].1;
            acc += (dx.mul(dx) + dy.mul(dy)).sqrt();
        }
        cum.push(acc);
    }
    let mut waits = Vec::new();
    for (i, p) in def.points.iter().enumerate() {
        if p.wait > Fp::ZERO {
            let ticks = (p.wait.mul(Fp::from_int(ticks_per_second as i64)).round_int() as i32).max(1) as u32;
            waits.push((cum[checkpoint_at[i]], ticks));
        }
    }
    Ok(RoutePath {
        move_kind: def.move_kind,
        total: acc,
        points,
        cum,
        waits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::content::model::RoutePoint;

    fn grid(rows: &[&str]) -> (Grid, Vec<Vec<bool>>) {
        let h = rows.len() as i32;
        let w = rows[0].len() as i32;
        let mut walk = vec![vec![false; w as usize]; h as usize];
        for (y, r) in rows.iter().enumerate() {
            for (x, c) in r.chars().enumerate() {
                walk[y][x] = c == '.';
            }
        }
        (
            Grid {
                w,
                h,
                cells: vec![0; (w * h) as usize],
            },
            walk,
        )
    }

    fn pt(x: i32, y: i32) -> RoutePoint {
        RoutePoint {
            at: [x, y],
            wait: Fp::ZERO,
        }
    }

    #[test]
    fn finds_shortest_path_around_wall() {
        let (g, walk) = grid(&["...", ".#.", "..."]);
        let w = |x: i32, y: i32| walk[y as usize][x as usize];
        let p = find_path(&g, &w, &[], (0, 0), (2, 2)).unwrap();
        assert_eq!(p.len(), 5);
        assert_eq!(p[0], (0, 0));
        assert_eq!(*p.last().unwrap(), (2, 2));
    }

    #[test]
    fn no_path_when_blocked() {
        let (g, walk) = grid(&[".#.", ".#.", ".#."]);
        let w = |x: i32, y: i32| walk[y as usize][x as usize];
        assert!(find_path(&g, &w, &[], (0, 0), (2, 0)).is_none());
    }

    #[test]
    fn teleport_connects_regions() {
        let (g, walk) = grid(&["..#..", "..#.."]);
        let w = |x: i32, y: i32| walk[y as usize][x as usize];
        let tp = [TeleportDef {
            from: [1, 0],
            to: [3, 0],
        }];
        let def = RouteDef {
            move_kind: MoveKind::Ground,
            points: vec![pt(0, 0), pt(4, 0)],
        };
        let r = build_route(&g, &w, &tp, &def, 30).unwrap();
        // 0,0 -> 1,0 (1) then jump (0) then 3,0 -> 4,0 (1)
        assert_eq!(r.total, Fp::from_int(2));
        let before = r.position(Fp::from_f64(0.5));
        assert_eq!(before.0, Fp::HALF);
        let after = r.position(Fp::from_f64(1.5));
        assert_eq!(after.0, Fp::from_f64(3.5));
    }

    #[test]
    fn air_route_is_straight() {
        let (g, walk) = grid(&["...", "...", "..."]);
        let w = |x: i32, y: i32| walk[y as usize][x as usize];
        let def = RouteDef {
            move_kind: MoveKind::Air,
            points: vec![pt(0, 0), pt(2, 0)],
        };
        let r = build_route(&g, &w, &[], &def, 30).unwrap();
        assert_eq!(r.total, Fp::from_int(2));
    }
}
