//! Generic grid Dijkstra pathfinding and simple waypoint smoothing.
//!
//! Provides a clean default route smoother (`smooth_waypoints`) using readable
//! collinearity and line-of-sight checks. Rule packs needing custom flow-field
//! turn caching implement [`crate::slots::RouteSmoothingPolicy`].

use crate::data::Cell;
use crate::fp::Fp;
use crate::path_field::has_line_of_sight;
use crate::steering::{grid_of, V2};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Default direction-change threshold below which consecutive segments are treated as collinear.
pub const DEFAULT_COLLINEAR_EPS: f32 = 0.01;

/// Read-only grid surface queried during pathfinding.
pub trait RouteMapView {
    fn width(&self) -> i32;
    fn height(&self) -> i32;
    fn passable(&self, cell: Cell) -> bool;
    fn move_cost(&self, _cell: Cell) -> i64 {
        1
    }
}

/// Center coordinate `(col, row)` of a grid cell in Q32.32 fixed-point.
pub fn centre(c: Cell) -> (Fp, Fp) {
    (Fp::from_int(c.col as i64), Fp::from_int(c.row as i64))
}

/// Euclidean distance between two fixed-point 2D coordinates.
pub fn distance(a: (Fp, Fp), b: (Fp, Fp)) -> Fp {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    (dx.mul(dx) + dy.mul(dy)).sqrt()
}

/// Standard grid Dijkstra between `from` and `to` (excluding `from`, including `to`).
pub fn find_path_on<M: RouteMapView>(
    map: &M,
    from: Cell,
    to: Cell,
    diagonal: bool,
) -> Option<Vec<Cell>> {
    let w = map.width();
    let h = map.height();
    let in_bounds = |c: Cell| c.row >= 0 && c.col >= 0 && c.row < h && c.col < w;
    if !in_bounds(from) || !in_bounds(to) {
        return None;
    }
    let idx = |c: Cell| (c.row * w + c.col) as usize;
    let n = (w * h) as usize;
    let mut best = vec![i64::MAX; n];
    let mut prev = vec![usize::MAX; n];
    let mut heap = BinaryHeap::new();
    best[idx(from)] = 0;
    heap.push(Reverse((0_i64, idx(from))));

    let dirs = [
        (0, 1), (1, 0), (0, -1), (-1, 0),
        (1, 1), (1, -1), (-1, 1), (-1, -1),
    ];

    while let Some(Reverse((d, i))) = heap.pop() {
        if d > best[i] {
            continue;
        }
        if i == idx(to) {
            break;
        }
        let c = Cell { row: (i as i32) / w, col: (i as i32) % w };
        for (dr, dc) in dirs {
            let diag = dr != 0 && dc != 0;
            if diag && !diagonal {
                continue;
            }
            let nc = Cell { row: c.row + dr, col: c.col + dc };
            if !in_bounds(nc) || (!map.passable(nc) && nc != to) {
                continue;
            }
            if diag {
                let c1 = Cell { row: c.row + dr, col: c.col };
                let c2 = Cell { row: c.row, col: c.col + dc };
                if !map.passable(c1) || !map.passable(c2) {
                    continue;
                }
            }
            let weight = if diag { 14 } else { 10 };
            let nd = d.saturating_add(weight * map.move_cost(c).max(1));
            let ni = idx(nc);
            if nd < best[ni] {
                best[ni] = nd;
                prev[ni] = i;
                heap.push(Reverse((nd, ni)));
            }
        }
    }
    if best[idx(to)] == i64::MAX {
        return None;
    }
    let mut out = Vec::new();
    let mut cur = idx(to);
    while cur != idx(from) {
        out.push(Cell { row: (cur as i32) / w, col: (cur as i32) % w });
        cur = prev[cur];
    }
    out.reverse();
    Some(out)
}

/// Remove redundant collinear waypoints and greedily shortcut clear line-of-sight
/// segments over passable grid cells.
pub fn smooth_waypoints(
    waypoints: &[V2],
    passable: impl Fn(Cell) -> bool,
    collinear_eps: f32,
) -> Vec<V2> {
    if waypoints.len() <= 2 {
        return waypoints.to_vec();
    }
    // 1. Greedy line-of-sight shortcutting.
    let mut simplified = vec![waypoints[0]];
    let mut anchor = 0;
    while anchor + 1 < waypoints.len() {
        let mut furthest = anchor + 1;
        let a = grid_of(waypoints[anchor]);
        let ca = Cell { row: a.row, col: a.col };
        for j in (anchor + 2)..waypoints.len() {
            let b = grid_of(waypoints[j]);
            let cb = Cell { row: b.row, col: b.col };
            if has_line_of_sight(ca, cb, &passable) {
                furthest = j;
            } else {
                break;
            }
        }
        simplified.push(waypoints[furthest]);
        anchor = furthest;
    }
    // 2. Drop near-collinear interior points.
    if simplified.len() <= 2 {
        return simplified;
    }
    let mut out = vec![simplified[0]];
    for i in 1..(simplified.len() - 1) {
        let prev = *out.last().unwrap();
        let cur = simplified[i];
        let next = simplified[i + 1];
        let d1 = cur.sub(prev).normalized();
        let d2 = next.sub(cur).normalized();
        let cross = (d1.x * d2.y - d1.y * d2.x).abs();
        if cross > collinear_eps || d1.dot(d2) < 0.0 {
            out.push(cur);
        }
    }
    out.push(*simplified.last().unwrap());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    struct SimpleMap {
        w: i32,
        h: i32,
        blocked: Vec<Cell>,
    }

    impl RouteMapView for SimpleMap {
        fn width(&self) -> i32 { self.w }
        fn height(&self) -> i32 { self.h }
        fn passable(&self, cell: Cell) -> bool { !self.blocked.contains(&cell) }
    }

    #[test]
    fn dijkstra_and_smoothing_collapse_straight_and_clear_segments() {
        let map = SimpleMap { w: 4, h: 4, blocked: vec![Cell { row: 1, col: 1 }] };
        let path = find_path_on(&map, Cell { row: 0, col: 0 }, Cell { row: 0, col: 3 }, false).unwrap();
        assert_eq!(path.len(), 3);

        let pts: Vec<V2> = std::iter::once(Cell { row: 0, col: 0 })
            .chain(path)
            .map(|c| V2::new(c.col as f32, c.row as f32))
            .collect();
        let smoothed = smooth_waypoints(&pts, |c| map.passable(c), DEFAULT_COLLINEAR_EPS);
        assert_eq!(smoothed, vec![V2::new(0.0, 0.0), V2::new(3.0, 0.0)]);
    }
}
