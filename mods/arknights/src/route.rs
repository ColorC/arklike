//! Route compilation, grid pathfinding, flow-field turn caching, and route cursor state.
//!
//! Supports both waypoint-list routes (Dijkstra over 4/8 neighbours) and
//! reverse-SPFA smoothed flow fields (`FlowPlan`) queried per tick by moving
//! units.

use crate::data::{BlockedEdge, Cell, Route};
use crate::fp::Fp;
use crate::native_path_source as source;
use crate::steering::{self, V2};
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

/// Read-only map surface queried during route compilation and path queries.
pub trait RouteMapView {
    fn width(&self) -> i32;
    fn height(&self) -> i32;
    fn tile_count(&self) -> usize;
    fn passable_mask(&self, idx: usize) -> i64;
    fn is_hole(&self, idx: usize) -> bool;
    fn blocked_edges(&self) -> &[BlockedEdge];
    fn ignore_start_tile_in_reachable_check(&self) -> bool {
        false
    }
    fn static_move_cost(&self, idx: usize) -> i64 {
        if self.is_hole(idx) {
            1_000_000
        } else {
            1
        }
    }
    fn dynamic_move_cost(&self, idx: usize) -> Result<i32, String> {
        i32::try_from(self.static_move_cost(idx)).map_err(|_| "move cost outside i32".to_string())
    }
    fn dynamic_obstacle_like(&self, idx: usize) -> Result<bool, String> {
        Ok(self.is_hole(idx) || self.passable_mask(idx) & 1 == 0)
    }
}

/// Reason a route compilation step could not be satisfied cleanly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteRefusalKind {
    UnsupportedMotion,
    NoGridPath,
    HazardTileOnPath,
    UnsupportedCheckpoint,
}

/// Structured refusal emitted by [`compile_with_view`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteRefusal {
    pub kind: RouteRefusalKind,
    pub motion_mode: Option<i64>,
    pub checkpoint_type: Option<i64>,
    pub from: Option<Cell>,
    pub to: Option<Cell>,
    pub flow_mode: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Step {
    MoveTo {
        x: Fp,
        y: Fp,
        remain_after: Fp,
        fallback: bool,
    },
    WaitSeconds(Fp),
    WaitFragment(Fp),
    WaitWave(Fp),
    Disappear,
    AppearAt {
        x: Fp,
        y: Fp,
    },
}

/// Core compiled route with structured refusals.
#[derive(Clone, Debug, Default)]
pub struct CoreRoutePlan {
    pub start: (Fp, Fp),
    pub steps: Vec<Step>,
    pub refusals: Vec<RouteRefusal>,
    pub hole_cells: Vec<Cell>,
    pub flow: Option<FlowPlan>,
}

pub fn centre(c: Cell) -> (Fp, Fp) {
    (Fp::from_int(c.col as i64), Fp::from_int(c.row as i64))
}

fn dist(a: (Fp, Fp), b: (Fp, Fp)) -> Fp {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    (dx.mul(dx) + dy.mul(dy)).sqrt()
}

pub fn distance(a: (Fp, Fp), b: (Fp, Fp)) -> Fp {
    dist(a, b)
}

/// Grid Dijkstra between two cells; returns cells excluding `from`, including `to`.
/// Orthogonal step weight is 10, diagonal is 14 (only when both orthogonal
/// neighbours are walkable non-hole tiles), scaled by leaving tile move cost.
pub fn find_path_on<M: RouteMapView>(
    map: &M,
    from: Cell,
    to: Cell,
    diagonal: bool,
) -> Option<Vec<Cell>> {
    let w = map.width();
    let h = map.height();
    let idx = |c: Cell| (c.row * w + c.col) as usize;
    let in_bounds = |c: Cell| c.row >= 0 && c.col >= 0 && c.row < h && c.col < w;
    let walk = |c: Cell| in_bounds(c) && (map.passable_mask(idx(c)) & 1 != 0);
    let corner = |c: Cell| {
        in_bounds(c) && {
            let i = idx(c);
            (map.passable_mask(i) & 1 != 0) && !map.is_hole(i)
        }
    };
    let n = (w * h) as usize;
    let mut best = vec![i64::MAX; n];
    let mut prev = vec![usize::MAX; n];
    let mut heap = BinaryHeap::new();
    best[idx(from)] = 0;
    heap.push(std::cmp::Reverse((0_i64, idx(from))));
    while let Some(std::cmp::Reverse((d, i))) = heap.pop() {
        if d > best[i] {
            continue;
        }
        if i == idx(to) {
            break;
        }
        let c = Cell {
            row: (i as i32) / w,
            col: (i as i32) % w,
        };
        for (dr, dc) in [
            (0, 1),
            (1, 0),
            (0, -1),
            (-1, 0),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ] {
            let diag = dr != 0 && dc != 0;
            if diag && !diagonal {
                continue;
            }
            let nc = Cell {
                row: c.row + dr,
                col: c.col + dc,
            };
            if !in_bounds(nc) {
                continue;
            }
            if !walk(nc) && nc != to {
                continue;
            }
            if diag
                && !(corner(Cell {
                    row: c.row + dr,
                    col: c.col,
                }) && corner(Cell {
                    row: c.row,
                    col: c.col + dc,
                }))
            {
                continue;
            }
            let step: i64 = if diag { 14 } else { 10 };
            let leave_cost = if in_bounds(c) {
                map.static_move_cost(idx(c))
            } else {
                1
            };
            let nd = d + step * leave_cost;
            let ni = idx(nc);
            if nd < best[ni] || (nd == best[ni] && i < prev[ni]) {
                best[ni] = nd;
                prev[ni] = i;
                heap.push(std::cmp::Reverse((nd, ni)));
            }
        }
    }
    if best[idx(to)] == i64::MAX {
        return None;
    }
    let mut out = Vec::new();
    let mut cur = idx(to);
    while cur != idx(from) {
        out.push(Cell {
            row: (cur as i32) / w,
            col: (cur as i32) % w,
        });
        cur = prev[cur];
    }
    out.reverse();
    Some(out)
}

/// Switches controlling route compilation features.
#[derive(Clone, Copy, Debug, Default)]
pub struct CompileOpts {
    pub teleport: bool,
    pub hole_route: bool,
    pub native_route: bool,
    pub native_flying: bool,
    pub native_no_grid: bool,
    pub native_checkpoint: bool,
    pub native_appear_turns: bool,
    pub native_final_distance: bool,
    pub native_tile_cost: bool,
    pub native_tile_obstacle: bool,
}

const WAYS: [(source::Cell, i32); 4] = [
    (source::Cell { row: 1, col: 0 }, 2),
    (source::Cell { row: 0, col: 1 }, 3),
    (source::Cell { row: -1, col: 0 }, 0),
    (source::Cell { row: 0, col: -1 }, 1),
];

fn sc(c: Cell) -> source::Cell {
    source::Cell {
        row: c.row,
        col: c.col,
    }
}

fn dc(c: source::Cell) -> Cell {
    Cell {
        row: c.row,
        col: c.col,
    }
}

fn vector(c: source::Cell) -> V2 {
    V2 {
        x: c.col as f32,
        y: c.row as f32,
    }
}

fn grid(p: V2) -> source::Cell {
    let c = steering::grid_of(p);
    source::Cell {
        row: c.row,
        col: c.col,
    }
}

fn difference(a: V2, b: V2) -> V2 {
    V2 {
        x: a.x - b.x,
        y: a.y - b.y,
    }
}

fn square(v: V2) -> f32 {
    v.x * v.x + v.y * v.y
}

struct MapViewHost<'a, M: RouteMapView> {
    map: &'a M,
    dynamic_cost: bool,
    dynamic_obstacle: bool,
}

impl<M: RouteMapView> MapViewHost<'_, M> {
    fn mask(&self, cell: Cell, motion: i32) -> Result<i32, String> {
        if !(0..2).contains(&motion) {
            return Err(format!("Tile goToMasks motion index {motion}"));
        }
        let mut mask = 15;
        for edge in self.map.blocked_edges() {
            if edge.motion_mask & (1_i64 << motion) == 0 {
                continue;
            }
            let direction = edge.direction;
            if !(0..4).contains(&direction) {
                return Err(format!("blockEdges direction index {direction}"));
            }
            let off = WAYS[direction as usize].0;
            if edge.cell == cell {
                mask &= !(1 << direction);
            }
            if cell.row == edge.cell.row + off.row && cell.col == edge.cell.col + off.col {
                mask &= !(1 << ((direction + 2) & 3));
            }
        }
        Ok(mask)
    }
}

impl<M: RouteMapView> source::Host<usize> for MapViewHost<'_, M> {
    type Error = String;

    fn tile_at(&mut self, c: source::Cell) -> Result<Option<usize>, String> {
        if c.row < 0 || c.col < 0 || c.row >= self.map.height() || c.col >= self.map.width() {
            Ok(None)
        } else {
            Ok(Some((c.row * self.map.width() + c.col) as usize))
        }
    }

    fn tile_valid(&mut self, t: Option<usize>) -> Result<bool, String> {
        Ok(t.is_some_and(|i| i < self.map.tile_count()))
    }

    fn passable(&mut self, t: usize, motion: i32) -> Result<bool, String> {
        Ok(self.map.passable_mask(t) & (1_i64 << motion) != 0)
    }

    fn goto(&mut self, t: usize, request: source::Request, direction: i32) -> Result<bool, String> {
        self.node_goto_direction(t, request.motion, direction)
    }

    fn move_cost(&mut self, t: usize) -> Result<i32, String> {
        if self.dynamic_cost {
            self.map.dynamic_move_cost(t)
        } else {
            i32::try_from(self.map.static_move_cost(t))
                .map_err(|_| "Tile.moveCost outside i32".to_string())
        }
    }

    fn obstacle_like(&mut self, t: usize) -> Result<bool, String> {
        if self.dynamic_obstacle {
            self.map.dynamic_obstacle_like(t)
        } else {
            Ok(self.map.is_hole(t) || self.map.passable_mask(t) & 1 == 0)
        }
    }

    fn node_goto_direction(&mut self, t: usize, motion: i32, direction: i32) -> Result<bool, String> {
        let w = self.map.width();
        let c = Cell {
            row: t as i32 / w,
            col: t as i32 % w,
        };
        Ok(self.passable(t, motion)? && self.mask(c, motion)? & (1 << direction) != 0)
    }

    fn node_goto_delta(
        &mut self,
        t: usize,
        motion: i32,
        delta: source::Cell,
    ) -> Result<bool, String> {
        for (direction, (off, _)) in WAYS.iter().enumerate() {
            if (off.row != 0 && delta.row.signum() == off.row)
                || (off.col != 0 && delta.col.signum() == off.col)
            {
                if !self.node_goto_direction(t, motion, direction as i32)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}

/// One smoothed flow-field segment leading to a checkpoint or exit cell.
#[derive(Clone, Debug)]
pub struct FlowSegment {
    pub map: source::Map<usize>,
    pub target: Cell,
    pub offset: V2,
    pub reach_distance: f32,
    pub remain_after: i32,
    pub turns: Vec<V2>,
}

impl FlowSegment {
    fn node(&self, p: V2) -> Option<&source::Node<usize>> {
        let c = grid(p);
        self.map
            .index::<()>(c)
            .ok()
            .map(|i| &self.map.nodes[i])
            .filter(|n| n.distance >= 0 && n.tile.is_some())
    }

    pub fn target_position(&self) -> V2 {
        V2 {
            x: self.target.col as f32 + self.offset.x,
            y: self.target.row as f32 + self.offset.y,
        }
    }

    pub fn reached(&self, p: V2) -> bool {
        self.node(p).is_none()
            || square(difference(self.target_position(), p))
                <= self.reach_distance.max(0.05).powi(2)
    }

    pub fn safe_next(&self, c: source::Cell) -> source::Cell {
        self.map
            .index::<()>(c)
            .ok()
            .map(|i| self.map.nodes[i])
            .filter(|n| n.distance >= 0 && n.tile.is_some())
            .map(|n| if n.has_next { n.next } else { n.pos })
            .unwrap_or(c)
    }

    fn safe_direction(&self, c: source::Cell) -> V2 {
        difference(vector(self.safe_next(c)), vector(c)).normalized()
    }

    pub fn direction(&self, p: V2) -> V2 {
        let Some(n) = self.node(p) else {
            return V2::ZERO;
        };
        let next = if n.has_next { n.next } else { n.pos };
        let mut target = vector(next);
        if dc(next) == self.target {
            target.x += self.offset.x;
            target.y += self.offset.y;
        }
        difference(target, p).normalized()
    }
}

/// Complete multi-segment flow-field route plan.
#[derive(Clone, Debug)]
pub struct FlowPlan {
    pub segments: Vec<Option<FlowSegment>>,
    pub end: Cell,
    pub visit_every_tile_center: bool,
    pub visit_every_node_center: bool,
    pub visit_every_node_stably: bool,
    pub visit_every_check_point: bool,
    pub locator_offset: V2,
    pub passable: Vec<bool>,
    pub native_no_grid: bool,
}

/// Per-unit traversal state over a [`FlowPlan`].
#[derive(Clone, Debug)]
pub struct CursorState {
    pub visited: Vec<bool>,
    pub next_grid: source::Cell,
    pub locator_offset: Option<V2>,
}

impl CursorState {
    pub fn new(width: i32, height: i32, pos: V2) -> Self {
        Self {
            visited: vec![false; (width * height) as usize],
            next_grid: grid(pos),
            locator_offset: None,
        }
    }
}

impl FlowPlan {
    pub fn segment(&self, step: usize) -> Option<&FlowSegment> {
        self.segments.get(step).and_then(Option::as_ref)
    }

    pub fn locator(&self, pos: V2) -> V2 {
        V2 {
            x: pos.x + self.locator_offset.x,
            y: pos.y + self.locator_offset.y,
        }
    }

    pub fn rebase_checkpoint_cursor(&self, pos: V2, state: &mut CursorState) {
        state.next_grid = grid(self.cursor_locator(pos, state));
    }

    pub fn cursor_offset(&self, state: &CursorState) -> V2 {
        state.locator_offset.unwrap_or(self.locator_offset)
    }

    pub fn cursor_locator(&self, pos: V2, state: &CursorState) -> V2 {
        let offset = state.locator_offset.unwrap_or(self.locator_offset);
        V2 {
            x: pos.x + offset.x,
            y: pos.y + offset.y,
        }
    }

    fn cursor_world_position(&self, locator: V2, state: &CursorState) -> V2 {
        let offset = state.locator_offset.unwrap_or(self.locator_offset);
        V2 {
            x: locator.x - offset.x,
            y: locator.y - offset.y,
        }
    }

    pub fn reached(&self, step: usize, pos: V2) -> bool {
        self.reached_at_locator(step, self.locator(pos))
    }

    pub fn cursor_reached(&self, step: usize, pos: V2, state: &CursorState) -> bool {
        self.reached_at_locator(step, self.cursor_locator(pos, state))
    }

    fn reached_at_locator(&self, step: usize, pos: V2) -> bool {
        (!self.visit_every_check_point || step + 1 >= self.segments.len())
            && square(difference(vector(sc(self.end)), pos)) <= 0.05_f32 * 0.05_f32
    }

    pub fn checkpoint_reached(&self, step: usize, pos: V2) -> bool {
        self.checkpoint_reached_at_locator(step, self.locator(pos))
    }

    pub fn cursor_checkpoint_reached(&self, step: usize, pos: V2, state: &CursorState) -> bool {
        self.checkpoint_reached_at_locator(step, self.cursor_locator(pos, state))
    }

    fn checkpoint_reached_at_locator(&self, step: usize, locator: V2) -> bool {
        if self.native_no_grid && step + 1 >= self.segments.len() {
            return false;
        }
        self.segment(step)
            .is_some_and(|segment| segment.reached(locator))
    }

    pub fn next_target(&self, step: usize, pos: V2, state: &mut CursorState) -> V2 {
        let Some(segment) = self.segment(step) else {
            return pos;
        };
        let pos = self.cursor_locator(pos, state);
        let current = grid(pos);
        let checked_index = |c| segment.map.index::<()>(c).ok();
        if self.visit_every_tile_center {
            if let Some(i) = checked_index(current) {
                if !state.visited[i] {
                    let target = vector(current);
                    if square(difference(target, pos)) > 0.05_f32 * 0.05_f32 {
                        return self.cursor_world_position(target, state);
                    }
                    state.visited[i] = true;
                }
            }
        } else if self.visit_every_node_center {
            if current != state.next_grid {
                state.next_grid = segment.safe_next(current);
            }
            if let Some(i) = checked_index(state.next_grid) {
                if !state.visited[i] {
                    let target = vector(state.next_grid);
                    if square(difference(target, pos)) > 0.05_f32 * 0.05_f32 {
                        return self.cursor_world_position(target, state);
                    }
                    state.visited[i] = true;
                    state.next_grid = segment.safe_next(state.next_grid);
                }
            }
        } else if self.visit_every_node_stably {
            if current != state.next_grid {
                state.next_grid = segment.safe_next(current);
            }
            if let Some(i) = checked_index(state.next_grid) {
                if self.passable[i] {
                    let target = vector(state.next_grid);
                    if square(difference(target, pos)) > 0.25_f32 * 0.25_f32 {
                        return self.cursor_world_position(target, state);
                    }
                    state.next_grid = segment.safe_next(state.next_grid);
                }
            }
        }
        self.cursor_world_position(segment.target_position(), state)
    }

    pub fn direction(&self, step: usize, pos: V2, state: &mut CursorState) -> V2 {
        if self.native_no_grid {
            if let Some(segment) = self.segments.iter().find_map(Option::as_ref) {
                let current = grid(self.cursor_locator(pos, state));
                if !segment.map.valid_cell(current) {
                    return V2 {
                        x: if current.col < 0 {
                            1.0
                        } else if current.col >= segment.map.width {
                            -1.0
                        } else {
                            0.0
                        },
                        y: if current.row < 0 {
                            1.0
                        } else if current.row >= segment.map.height {
                            -1.0
                        } else {
                            0.0
                        },
                    }
                    .normalized();
                }
            }
        }
        let target = self.next_target(step, pos, state);
        if self.visit_every_tile_center
            || self.visit_every_node_center
            || self.visit_every_node_stably
        {
            let target_is_checkpoint = self
                .segment(step)
                .is_some_and(|s| target == self.cursor_world_position(s.target_position(), state));
            if !target_is_checkpoint {
                return difference(target, pos).normalized();
            }
        }
        self.segment(step)
            .map(|s| s.direction(self.cursor_locator(pos, state)))
            .unwrap_or(V2::ZERO)
    }

    pub fn next_turn(&self, step: usize, pos: V2, move_direction: V2) -> V2 {
        self.next_turn_at_locator(step, self.locator(pos), move_direction)
    }

    pub fn cursor_next_turn(
        &self,
        step: usize,
        pos: V2,
        move_direction: V2,
        state: &CursorState,
    ) -> V2 {
        self.next_turn_at_locator(step, self.cursor_locator(pos, state), move_direction)
    }

    fn next_turn_at_locator(&self, step: usize, locator: V2, move_direction: V2) -> V2 {
        let current = grid(locator);
        let selected = self
            .segments
            .iter()
            .enumerate()
            .skip(step)
            .filter_map(|(i, s)| s.as_ref().map(|s| (i, s)))
            .find(|(_, s)| sc(s.target) != current)
            .or_else(|| {
                self.segments
                    .last()
                    .and_then(Option::as_ref)
                    .map(|s| (self.segments.len() - 1, s))
            });
        let Some((index, segment)) = selected else {
            return V2::ZERO;
        };
        let direction = if index + 1 == self.segments.len() {
            segment.safe_direction(current)
        } else {
            segment.direction(locator)
        };
        if !(direction.x * move_direction.x + direction.y * move_direction.y > 0.9_f32) {
            return direction;
        }
        segment
            .map
            .index::<()>(current)
            .ok()
            .map(|i| segment.turns[i])
            .unwrap_or(V2::ZERO)
    }

    pub fn remaining_distance_for(
        &self,
        step: usize,
        pos: (Fp, Fp),
        state: Option<&CursorState>,
    ) -> Fp {
        let world = V2 {
            x: pos.0.to_f64() as f32,
            y: pos.1.to_f64() as f32,
        };
        let pos = state.map_or_else(|| self.locator(world), |s| self.cursor_locator(world, s));
        let Some(segment) = self.segments.iter().skip(step).find_map(Option::as_ref) else {
            return Fp::ZERO;
        };
        let Some(node) = segment.node(pos) else {
            return Fp::from_int(-1);
        };
        if segment.remain_after < 0 {
            return Fp::from_int(-1);
        }
        let direction = difference(
            vector(if node.has_next { node.next } else { node.pos }),
            vector(node.pos),
        )
        .normalized();
        let centre_delta = difference(vector(node.pos), pos);
        Fp::from_f32(
            node.dist_to_final as f32
                + segment.remain_after as f32
                + direction.x * centre_delta.x
                + direction.y * centre_delta.y,
        )
    }
}

fn generate_turns(
    segment: &mut FlowSegment,
    following: Option<&FlowSegment>,
) -> Result<(), String> {
    const SAME_DIRECTION_SQUARED: f32 = f32::from_bits(0x2edbe6fe);
    fn get(
        segment: &mut FlowSegment,
        following: Option<&FlowSegment>,
        done: &mut [bool],
        c: source::Cell,
    ) -> Result<V2, String> {
        let i = segment
            .map
            .index::<()>(c)
            .map_err(|e| format!("flow turn index: {e:?}"))?;
        if done[i] {
            return Ok(segment.turns[i]);
        }
        done[i] = true;
        let node = segment.map.nodes[i];
        if !node.has_next {
            segment.turns[i] = V2::ZERO;
            return Ok(V2::ZERO);
        }
        let own = segment.safe_direction(c);
        let turn = if let Some(next) = following.filter(|_| node.next == sc(segment.target)) {
            let next_direction = next.safe_direction(sc(segment.target));
            if square(difference(next_direction, own)) < SAME_DIRECTION_SQUARED {
                let j = next
                    .map
                    .index::<()>(sc(segment.target))
                    .map_err(|e| format!("flow next-map turn: {e:?}"))?;
                next.turns[j]
            } else {
                next_direction
            }
        } else {
            let next_direction = segment.safe_direction(node.next);
            if square(difference(next_direction, own)) < SAME_DIRECTION_SQUARED {
                get(segment, following, done, node.next)?
            } else {
                next_direction
            }
        };
        segment.turns[i] = turn;
        Ok(turn)
    }
    let mut done = vec![false; segment.map.nodes.len()];
    let target = segment
        .map
        .index::<()>(sc(segment.target))
        .map_err(|e| format!("flow turn target: {e:?}"))?;
    done[target] = true;
    segment.turns[target] = if let Some(next) = following {
        let i = next
            .map
            .index::<()>(sc(segment.target))
            .map_err(|e| format!("flow turn next target: {e:?}"))?;
        next.turns[i]
    } else {
        V2::ZERO
    };
    for row in 0..segment.map.height {
        for col in 0..segment.map.width {
            get(segment, following, &mut done, source::Cell { row, col })?;
        }
    }
    Ok(())
}

/// Check whether `route` has an obstacle-free reachable path on `map`.
pub fn route_reachable_on<M: RouteMapView>(map: &M, route: &Route) -> Result<bool, String> {
    let from = route
        .checkpoints
        .iter()
        .filter(|c| c.ty == 6)
        .last()
        .map(|c| c.cell)
        .unwrap_or(route.start);
    let mut field = source::Map::<usize>::new(map.width(), map.height())
        .map_err(|e| format!("route shape: {e:?}"))?;
    let mut host = MapViewHost {
        map,
        dynamic_cost: true,
        dynamic_obstacle: true,
    };
    let request = source::Request {
        target: sc(route.end),
        motion: route.motion_mode as i32,
        diagonal: route.allow_diagonal,
    };
    source::generate(&mut host, &mut field, request, WAYS)
        .map_err(|e| format!("route generation: {e:?}"))?;
    let start = field
        .index::<()>(sc(from))
        .map_err(|e| format!("route start: {e:?}"))?;
    let node = field.nodes[start];
    let cost = if map.ignore_start_tile_in_reachable_check() {
        node.distance - map.dynamic_move_cost(start)?
    } else {
        node.distance
    };
    Ok(node.distance >= 0 && cost < 1000 && node.tile.is_some())
}

/// Trace a smoothed path between `from` and `to` on `map`.
pub fn target_path_on<M: RouteMapView>(
    map: &M,
    from: Cell,
    to: Cell,
    motion: i32,
    diagonal: bool,
) -> Result<Option<Vec<Cell>>, String> {
    if !(0..2).contains(&motion) {
        return Err(format!("route motion {motion} unsupported"));
    }
    let mut field = source::Map::<usize>::new(map.width(), map.height())
        .map_err(|e| format!("route shape: {e:?}"))?;
    let mut host = MapViewHost {
        map,
        dynamic_cost: true,
        dynamic_obstacle: true,
    };
    let request = source::Request {
        target: sc(to),
        motion,
        diagonal,
    };
    source::generate(&mut host, &mut field, request, WAYS)
        .map_err(|e| format!("route flow generation: {e:?}"))?;
    source::smooth(&mut host, &mut field, request)
        .map_err(|e| format!("route flow smoothing: {e:?}"))?;
    let start = field
        .index::<()>(sc(from))
        .map_err(|e| format!("route start: {e:?}"))?;
    if field.nodes[start].distance < 0 {
        return Ok(None);
    }
    let mut current = sc(from);
    let mut seen = BTreeSet::new();
    let mut path = Vec::new();
    for _ in 0..=field.nodes.len() {
        if current == sc(to) {
            return Ok(Some(path));
        }
        let i = field
            .index::<()>(current)
            .map_err(|e| format!("route next: {e:?}"))?;
        if !seen.insert(i) {
            return Err("route cycle detected".into());
        }
        let node = field.nodes[i];
        if !node.has_next {
            return Err("reachable route lacks next node".into());
        }
        current = node.next;
        path.push(dc(current));
    }
    Err("route did not reach target".into())
}

/// Compile `route` against `map` using `opts`.
pub fn compile_with_view<M: RouteMapView>(
    map: &M,
    route: &Route,
    opts: CompileOpts,
) -> Result<CoreRoutePlan, String> {
    if opts.native_route
        && (route.motion_mode == 0 || (opts.native_flying && route.motion_mode == 1))
    {
        return compile_flow(map, route, opts);
    }
    let mut plan = CoreRoutePlan::default();
    let s = centre(route.start);
    plan.start = (s.0 + route.spawn_offset.0, s.1 + route.spawn_offset.1);
    if route.motion_mode != 0 {
        plan.refusals.push(RouteRefusal {
            kind: RouteRefusalKind::UnsupportedMotion,
            motion_mode: Some(route.motion_mode),
            checkpoint_type: None,
            from: None,
            to: None,
            flow_mode: false,
        });
    }
    let mut cur = route.start;
    let flying = route.motion_mode != 0;
    let w = map.width();
    let push_path = |plan: &mut CoreRoutePlan, from: Cell, to: Cell| -> Result<(), String> {
        if from == to {
            return Ok(());
        }
        if flying {
            let (x, y) = centre(to);
            plan.steps.push(Step::MoveTo {
                x,
                y,
                remain_after: Fp::ZERO,
                fallback: true,
            });
            return Ok(());
        }
        let Some(cells) = find_path_on(map, from, to, route.allow_diagonal) else {
            plan.refusals.push(RouteRefusal {
                kind: RouteRefusalKind::NoGridPath,
                motion_mode: None,
                checkpoint_type: None,
                from: Some(from),
                to: Some(to),
                flow_mode: false,
            });
            let (x, y) = centre(to);
            plan.steps.push(Step::MoveTo {
                x,
                y,
                remain_after: Fp::ZERO,
                fallback: true,
            });
            return Ok(());
        };
        let holes: Vec<Cell> = cells
            .iter()
            .copied()
            .filter(|&c| {
                c.row >= 0
                    && c.col >= 0
                    && c.row < map.height()
                    && c.col < w
                    && map.is_hole((c.row * w + c.col) as usize)
            })
            .collect();
        if !holes.is_empty() {
            if !opts.hole_route {
                plan.refusals.push(RouteRefusal {
                    kind: RouteRefusalKind::HazardTileOnPath,
                    motion_mode: None,
                    checkpoint_type: None,
                    from: Some(from),
                    to: Some(to),
                    flow_mode: false,
                });
            }
            plan.hole_cells.extend(holes);
        }
        for c in cells {
            let (x, y) = centre(c);
            plan.steps.push(Step::MoveTo {
                x,
                y,
                remain_after: Fp::ZERO,
                fallback: false,
            });
        }
        Ok(())
    };
    for cp in &route.checkpoints {
        match cp.ty {
            0 => {
                push_path(&mut plan, cur, cp.cell)?;
                cur = cp.cell;
            }
            1 => plan.steps.push(Step::WaitSeconds(cp.time)),
            3 => plan.steps.push(Step::WaitFragment(cp.time)),
            4 if opts.native_checkpoint => plan.steps.push(Step::WaitWave(cp.time)),
            5 if opts.teleport => plan.steps.push(Step::Disappear),
            6 if opts.teleport => {
                let (x, y) = centre(cp.cell);
                plan.steps.push(Step::AppearAt {
                    x: x + cp.reach_offset.0,
                    y: y + cp.reach_offset.1,
                });
                cur = cp.cell;
            }
            t => plan.refusals.push(RouteRefusal {
                kind: RouteRefusalKind::UnsupportedCheckpoint,
                motion_mode: None,
                checkpoint_type: Some(t),
                from: None,
                to: None,
                flow_mode: false,
            }),
        }
    }
    push_path(&mut plan, cur, route.end)?;
    let mut acc = Fp::ZERO;
    let mut next: Option<(Fp, Fp)> = None;
    for step in plan.steps.iter_mut().rev() {
        match step {
            Step::MoveTo {
                x,
                y,
                remain_after,
                ..
            } => {
                if let Some(n) = next {
                    acc += dist((*x, *y), n);
                }
                *remain_after = acc;
                next = Some((*x, *y));
            }
            Step::AppearAt { x, y } => {
                if let Some(n) = next {
                    acc += dist((*x, *y), n);
                }
                next = None;
            }
            _ => {}
        }
    }
    Ok(plan)
}

fn compile_flow<M: RouteMapView>(
    map: &M,
    route: &Route,
    opts: CompileOpts,
) -> Result<CoreRoutePlan, String> {
    let mut plan = CoreRoutePlan::default();
    let start = centre(route.start);
    plan.start = (
        start.0 + route.spawn_offset.0,
        start.1 + route.spawn_offset.1,
    );
    let passable = (0..map.tile_count())
        .map(|i| map.passable_mask(i) & (1_i64 << route.motion_mode) != 0)
        .collect();
    let mut flow = FlowPlan {
        segments: Vec::new(),
        end: route.end,
        visit_every_tile_center: route.visit_every_tile_center,
        visit_every_node_center: route.visit_every_node_center,
        visit_every_node_stably: route.checkpoints.is_empty(),
        visit_every_check_point: route.visit_every_check_point,
        locator_offset: V2 {
            x: -route.spawn_offset.0.to_f64() as f32,
            y: -route.spawn_offset.1.to_f64() as f32,
        },
        passable,
        native_no_grid: opts.native_no_grid,
    };
    let mut move_starts = Vec::new();
    let mut appear_cells = BTreeMap::new();
    let mut from = route.start;
    let mut push = |plan: &mut CoreRoutePlan,
                    flow: &mut FlowPlan,
                    to: Cell,
                    offset: (Fp, Fp),
                    reach: Fp,
                    from: Cell|
     -> Result<(), String> {
        let request = source::Request {
            target: sc(to),
            motion: route.motion_mode as i32,
            diagonal: route.allow_diagonal,
        };
        let mut field = source::Map::new(map.width(), map.height())
            .map_err(|e| format!("flow node shape: {e:?}"))?;
        let mut host = MapViewHost {
            map,
            dynamic_cost: opts.native_tile_cost,
            dynamic_obstacle: opts.native_tile_obstacle,
        };
        source::generate(&mut host, &mut field, request, WAYS)
            .map_err(|e| format!("flow SPFA: {e:?}"))?;
        source::smooth(&mut host, &mut field, request)
            .map_err(|e| format!("flow smoothing: {e:?}"))?;
        let i = field
            .index::<()>(sc(from))
            .map_err(|e| format!("flow route start: {e:?}"))?;
        if field.nodes[i].distance < 0 && !opts.native_no_grid {
            plan.refusals.push(RouteRefusal {
                kind: RouteRefusalKind::NoGridPath,
                motion_mode: None,
                checkpoint_type: None,
                from: Some(from),
                to: Some(to),
                flow_mode: true,
            });
        }
        let mut c = sc(from);
        for _ in 0..field.nodes.len() {
            let node = field.nodes[field
                .index::<()>(c)
                .map_err(|e| format!("flow next: {e:?}"))?];
            if route.motion_mode == 0
                && map.is_hole(node.tile.unwrap())
                && !plan.hole_cells.contains(&dc(c))
            {
                plan.hole_cells.push(dc(c));
            }
            if !node.has_next {
                break;
            }
            c = node.next;
        }
        if !opts.hole_route && !plan.hole_cells.is_empty() {
            plan.refusals.push(RouteRefusal {
                kind: RouteRefusalKind::HazardTileOnPath,
                motion_mode: None,
                checkpoint_type: None,
                from: None,
                to: None,
                flow_mode: true,
            });
        }
        let pos = centre(to);
        plan.steps.push(Step::MoveTo {
            x: pos.0 + offset.0,
            y: pos.1 + offset.1,
            remain_after: Fp::ZERO,
            fallback: false,
        });
        move_starts.push((plan.steps.len() - 1, from));
        flow.segments.push(Some(FlowSegment {
            map: field,
            target: to,
            offset: V2 {
                x: offset.0.to_f64() as f32,
                y: offset.1.to_f64() as f32,
            },
            reach_distance: reach.to_f64() as f32,
            remain_after: 0,
            turns: vec![V2::ZERO; (map.width() * map.height()) as usize],
        }));
        Ok(())
    };
    for cp in &route.checkpoints {
        match cp.ty {
            0 => {
                push(
                    &mut plan,
                    &mut flow,
                    cp.cell,
                    cp.reach_offset,
                    cp.reach_distance,
                    from,
                )?;
                from = cp.cell;
            }
            1 => {
                plan.steps.push(Step::WaitSeconds(cp.time));
                flow.segments.push(None);
            }
            3 => {
                plan.steps.push(Step::WaitFragment(cp.time));
                flow.segments.push(None);
            }
            4 if opts.native_checkpoint => {
                plan.steps.push(Step::WaitWave(cp.time));
                flow.segments.push(None);
            }
            5 if opts.teleport => {
                plan.steps.push(Step::Disappear);
                flow.segments.push(None);
            }
            6 if opts.teleport => {
                appear_cells.insert(plan.steps.len(), cp.cell);
                let pos = centre(cp.cell);
                plan.steps.push(Step::AppearAt {
                    x: pos.0 + cp.reach_offset.0,
                    y: pos.1 + cp.reach_offset.1,
                });
                flow.segments.push(None);
                from = cp.cell;
            }
            ty => plan.refusals.push(RouteRefusal {
                kind: RouteRefusalKind::UnsupportedCheckpoint,
                motion_mode: None,
                checkpoint_type: Some(ty),
                from: None,
                to: None,
                flow_mode: true,
            }),
        }
    }
    push(
        &mut plan,
        &mut flow,
        route.end,
        (Fp::ZERO, Fp::ZERO),
        Fp::ZERO,
        from,
    )?;
    if !opts.native_final_distance {
        let mut remain = 0_i32;
        for (index, start) in move_starts.into_iter().rev() {
            let segment = flow.segments[index].as_mut().unwrap();
            segment.remain_after = remain;
            if let Step::MoveTo { remain_after, .. } = &mut plan.steps[index] {
                *remain_after = Fp::from_int(remain as i64);
            }
            let i = segment.map.index::<()>(sc(start)).unwrap();
            let distance = segment.map.nodes[i].dist_to_final;
            remain = if remain < 0 || distance < 0 {
                -1
            } else {
                remain
                    .checked_add(distance)
                    .ok_or("flow route distance overflow")?
            };
        }
    }
    let mut next = None;
    let mut across_appear = false;
    let mut distance_appear = None;
    for index in (0..flow.segments.len()).rev() {
        if flow.segments[index].is_none() {
            if let Some(&cell) = appear_cells.get(&index) {
                if opts.native_appear_turns {
                    across_appear = true;
                }
                distance_appear = Some(cell);
            }
            continue;
        }
        let (before, after) = flow.segments.split_at_mut(index + 1);
        let following = next.and_then(|j: usize| after[j - index - 1].as_ref());
        let current = before[index].as_mut().unwrap();
        generate_turns(current, if across_appear { None } else { following })?;
        if opts.native_final_distance {
            if let Some(following) = following {
                let target = distance_appear.unwrap_or(current.target);
                source::complement_final_distance(
                    &mut MapViewHost {
                        map,
                        dynamic_cost: opts.native_tile_cost,
                        dynamic_obstacle: opts.native_tile_obstacle,
                    },
                    &mut current.map,
                    Some(&following.map),
                    sc(target),
                    map.width(),
                    map.height(),
                )
                .map_err(|e| format!("flow final distance: {e:?}"))?;
            }
        }
        next = Some(index);
        across_appear = false;
        distance_appear = None;
    }
    plan.flow = Some(flow);
    Ok(plan)
}

// ---- Rule-pack Level adapter ----
use crate::backend::Mech;
use crate::data::{Level, TileKind};
pub use FlowPlan as NativePlan;
pub use FlowSegment as NativeSegment;


#[derive(Clone, Debug, Default)]
pub struct RoutePlan {
    pub start: (Fp, Fp),
    pub steps: Vec<Step>,
    pub refusals: Vec<(Mech, String)>,
    pub hole_cells: Vec<Cell>,
    pub native: Option<NativePlan>,
}

impl RoutePlan {
    pub fn native_remaining_distance(&self, step: usize, pos: (Fp, Fp)) -> Option<Fp> {
        self.native_remaining_distance_for(step, pos, None)
    }

    pub fn native_remaining_distance_for(
        &self,
        step: usize,
        pos: (Fp, Fp),
        state: Option<&CursorState>,
    ) -> Option<Fp> {
        let native = self.native.as_ref()?;
        Some(native.remaining_distance_for(step, pos, state))
    }
}

struct LevelRouteView<'a>(&'a Level);

impl RouteMapView for LevelRouteView<'_> {
    fn width(&self) -> i32 {
        self.0.width
    }

    fn height(&self) -> i32 {
        self.0.height
    }

    fn tile_count(&self) -> usize {
        self.0.tiles.len()
    }

    fn passable_mask(&self, idx: usize) -> i64 {
        self.0.tiles[idx].passable_mask
    }

    fn is_hole(&self, idx: usize) -> bool {
        self.0.tiles[idx].kind == TileKind::Hole
    }

    fn blocked_edges(&self) -> &[BlockedEdge] {
        &self.0.blocked_edges
    }

    fn ignore_start_tile_in_reachable_check(&self) -> bool {
        self.0.options.reachable_check_ignore_start_tile
    }

    fn static_move_cost(&self, idx: usize) -> i64 {
        self.0.tiles[idx].move_cost()
    }

    fn dynamic_move_cost(&self, idx: usize) -> Result<i32, String> {
        crate::tile_path_cost::move_cost(&self.0.tiles[idx])
    }

    fn dynamic_obstacle_like(&self, idx: usize) -> Result<bool, String> {
        crate::tile_path_obstacle::is_obstacle_like(&self.0.tiles[idx])
    }
}

fn map_refusal(r: RouteRefusal) -> (Mech, String) {
    match r.kind {
        RouteRefusalKind::UnsupportedMotion => (
            Mech::FlyingMotion,
            format!("route motionMode {}", r.motion_mode.unwrap_or(0)),
        ),
        RouteRefusalKind::NoGridPath => {
            let from = r.from.unwrap_or_default();
            let to = r.to.unwrap_or_default();
            if r.flow_mode {
                (
                    Mech::RouteNoGridPath,
                    format!("native ({},{}) -> ({},{})", from.row, from.col, to.row, to.col),
                )
            } else {
                (
                    Mech::RouteNoGridPath,
                    format!("({},{}) -> ({},{})", from.row, from.col, to.row, to.col),
                )
            }
        }
        RouteRefusalKind::HazardTileOnPath => {
            if r.flow_mode {
                (Mech::SpecialTiles, "tile_hole on native grid path".into())
            } else {
                let from = r.from.unwrap_or_default();
                let to = r.to.unwrap_or_default();
                (
                    Mech::SpecialTiles,
                    format!(
                        "tile_hole on the only grid path ({},{}) -> ({},{})",
                        from.row, from.col, to.row, to.col
                    ),
                )
            }
        }
        RouteRefusalKind::UnsupportedCheckpoint => (
            Mech::CheckpointOther,
            format!("checkpoint type {}", r.checkpoint_type.unwrap_or(0)),
        ),
    }
}

pub(crate) fn find_path(level: &Level, from: Cell, to: Cell, diagonal: bool) -> Option<Vec<Cell>> {
    find_path_on(&LevelRouteView(level), from, to, diagonal)
}

pub fn compile(level: &Level, route: &Route) -> Result<RoutePlan, String> {
    compile_with(level, route, CompileOpts::default())
}

pub fn compile_with(level: &Level, route: &Route, opts: CompileOpts) -> Result<RoutePlan, String> {
    let core = compile_with_view(&LevelRouteView(level), route, opts)?;
    Ok(RoutePlan {
        start: core.start,
        steps: core.steps,
        refusals: core.refusals.into_iter().map(map_refusal).collect(),
        hole_cells: core.hole_cells,
        native: core.flow,
    })
}

pub(crate) fn token_route_reachable(level: &Level, route: &Route) -> Result<bool, String> {
    route_reachable_on(&LevelRouteView(level), route)
}

pub(crate) fn module_target_path(
    level: &Level,
    from: Cell,
    to: Cell,
    motion: i32,
    diagonal: bool,
) -> Result<Option<Vec<Cell>>, String> {
    target_path_on(&LevelRouteView(level), from, to, motion, diagonal)
}
