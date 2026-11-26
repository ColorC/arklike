//! Generic reverse-Dijkstra grid flow field and grid line-of-sight raycast.
//!
//! Computes shortest-cost next-cell pointers from every passable cell toward a
//! goal cell using standard 4-neighbor relaxation, plus a clean supercover
//! line-of-sight helper for waypoint smoothing.

use crate::data::Cell;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

const ORTHO_DIRS: [(i32, i32); 4] = [(0, 1), (1, 0), (0, -1), (-1, 0)];

/// Precomputed shortest-path field directing each grid cell toward a goal.
#[derive(Clone, Debug)]
pub struct GridFlowField {
    pub width: i32,
    pub height: i32,
    pub dist: Vec<i64>,
    pub next: Vec<Option<Cell>>,
}

impl GridFlowField {
    #[inline]
    pub fn contains(&self, c: Cell) -> bool {
        c.row >= 0 && c.col >= 0 && c.row < self.height && c.col < self.width
    }

    #[inline]
    fn idx(&self, c: Cell) -> usize {
        (c.row * self.width + c.col) as usize
    }

    /// Build a flow field pointing every reachable passable cell toward `goal`.
    pub fn build(
        width: i32,
        height: i32,
        goal: Cell,
        passable: impl Fn(Cell) -> bool,
        move_cost: impl Fn(Cell) -> i64,
    ) -> Self {
        let len = (width.max(0) as usize) * (height.max(0) as usize);
        let mut field = Self {
            width: width.max(0),
            height: height.max(0),
            dist: vec![i64::MAX; len],
            next: vec![None; len],
        };
        if !field.contains(goal) || !passable(goal) {
            return field;
        }
        let goal_idx = field.idx(goal);
        field.dist[goal_idx] = 0;
        let mut heap = BinaryHeap::new();
        heap.push(Reverse((0_i64, goal.row, goal.col)));

        while let Some(Reverse((d, r, c))) = heap.pop() {
            let cur = Cell { row: r, col: c };
            let cur_idx = field.idx(cur);
            if d > field.dist[cur_idx] {
                continue;
            }
            for (dr, dc) in ORTHO_DIRS {
                let nb = Cell { row: r + dr, col: c + dc };
                if !field.contains(nb) || !passable(nb) {
                    continue;
                }
                let step = move_cost(nb).max(1);
                let nd = d.saturating_add(step);
                let nb_idx = field.idx(nb);
                if nd < field.dist[nb_idx] {
                    field.dist[nb_idx] = nd;
                    field.next[nb_idx] = Some(cur);
                    heap.push(Reverse((nd, nb.row, nb.col)));
                }
            }
        }
        field
    }

    pub fn next_of(&self, c: Cell) -> Option<Cell> {
        self.contains(c).then(|| self.next[self.idx(c)]).flatten()
    }

    pub fn distance_of(&self, c: Cell) -> Option<i64> {
        if !self.contains(c) {
            return None;
        }
        let d = self.dist[self.idx(c)];
        (d < i64::MAX).then_some(d)
    }
}

/// Clean grid line-of-sight test verifying all cells touched by the segment
/// from `a` to `b` (including diagonal corner flanks) are passable.
pub fn has_line_of_sight(a: Cell, b: Cell, passable: &impl Fn(Cell) -> bool) -> bool {
    let dx = b.col - a.col;
    let dy = b.row - a.row;
    let steps = dx.abs().max(dy.abs());
    if steps == 0 {
        return passable(a);
    }
    let mut prev = a;
    if !passable(prev) {
        return false;
    }
    for s in 1..=steps {
        let t = s as f32 / steps as f32;
        let cur = Cell {
            row: (a.row as f32 + dy as f32 * t).round() as i32,
            col: (a.col as f32 + dx as f32 * t).round() as i32,
        };
        if !passable(cur) {
            return false;
        }
        if cur.row != prev.row && cur.col != prev.col {
            let c1 = Cell { row: prev.row, col: cur.col };
            let c2 = Cell { row: cur.row, col: prev.col };
            if !passable(c1) || !passable(c2) {
                return false;
            }
        }
        prev = cur;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flow_field_routes_around_obstacle() {
        let blocked = Cell { row: 1, col: 1 };
        let f = GridFlowField::build(
            3,
            3,
            Cell { row: 2, col: 2 },
            |c| c != blocked,
            |_| 1,
        );
        assert_eq!(f.distance_of(Cell { row: 0, col: 0 }), Some(4));
        assert_eq!(f.distance_of(blocked), None);
        assert!(f.next_of(Cell { row: 0, col: 0 }).is_some());
    }

    #[test]
    fn line_of_sight_blocks_on_wall() {
        let wall = Cell { row: 1, col: 1 };
        assert!(!has_line_of_sight(
            Cell { row: 0, col: 0 },
            Cell { row: 2, col: 2 },
            &|c| c != wall,
        ));
        assert!(has_line_of_sight(
            Cell { row: 0, col: 0 },
            Cell { row: 0, col: 2 },
            &|c| c != wall,
        ));
    }
}
