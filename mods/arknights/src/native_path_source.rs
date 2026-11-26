//! Reverse SPFA flow-field generation and Bresenham line-of-sight smoothing
//! over a rectangular grid.

use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    pub row: i32,
    pub col: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Request {
    pub target: Cell,
    pub motion: i32,
    pub diagonal: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Node<T: Copy> {
    pub pos: Cell,
    pub tile: Option<T>,
    pub next: Cell,
    pub has_next: bool,
    pub distance: i32,
    pub dist_to_final: i32,
    pub queued: bool,
}

impl<T: Copy> Default for Node<T> {
    fn default() -> Self {
        Self {
            pos: Cell::default(),
            tile: None,
            next: Cell::default(),
            has_next: false,
            distance: 0,
            dist_to_final: 0,
            queued: false,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error<E> {
    Host(E),
    Shape,
    Index,
    NullTile,
    NegativeCost,
    DistanceOverflow,
    Cycle,
}

#[derive(Clone, Debug)]
pub struct Map<T: Copy> {
    pub width: i32,
    pub height: i32,
    pub nodes: Vec<Node<T>>,
}

impl<T: Copy> Map<T> {
    pub fn new(width: i32, height: i32) -> Result<Self, Error<()>> {
        if width < 0 || height < 0 {
            return Err(Error::Shape);
        }
        let len = (width as usize).checked_mul(height as usize).ok_or(Error::Shape)?;
        let mut nodes = Vec::new();
        nodes.try_reserve_exact(len).map_err(|_| Error::Shape)?;
        nodes.resize(len, Node::default());
        Ok(Self { width, height, nodes })
    }

    pub fn valid_cell(&self, c: Cell) -> bool {
        c.row >= 0 && c.col >= 0 && c.row < self.height && c.col < self.width
    }

    pub fn index<E>(&self, c: Cell) -> Result<usize, Error<E>> {
        if !self.valid_cell(c) {
            Err(Error::Index)
        } else {
            Ok((c.row * self.width + c.col) as usize)
        }
    }
}

/// Callback boundary supplying tile passability, movement cost, and obstacle flags.
pub trait Host<T: Copy> {
    type Error;
    fn tile_at(&mut self, c: Cell) -> Result<Option<T>, Self::Error>;
    fn tile_valid(&mut self, t: Option<T>) -> Result<bool, Self::Error>;
    fn passable(&mut self, t: T, motion: i32) -> Result<bool, Self::Error>;
    fn goto(&mut self, t: T, request: Request, direction: i32) -> Result<bool, Self::Error>;
    fn move_cost(&mut self, t: T) -> Result<i32, Self::Error>;
    fn obstacle_like(&mut self, t: T) -> Result<bool, Self::Error>;
    fn node_goto_direction(&mut self, t: T, motion: i32, direction: i32) -> Result<bool, Self::Error>;
    fn node_goto_delta(&mut self, t: T, motion: i32, delta: Cell) -> Result<bool, Self::Error>;
}

fn valid<H: Host<T>, T: Copy>(h: &mut H, n: Node<T>) -> Result<bool, Error<H::Error>> {
    if n.distance < 0 {
        return Ok(false);
    }
    h.tile_valid(n.tile).map_err(Error::Host)
}

/// Propagate total remaining distance from `following` into `current`.
pub fn complement_final_distance<H: Host<T>, T: Copy>(
    h: &mut H,
    current: &mut Map<T>,
    following: Option<&Map<T>>,
    target: Cell,
    width: i32,
    height: i32,
) -> Result<(), Error<H::Error>> {
    let tail = if let Some(next) = following {
        let i = next.index(target)?;
        next.nodes.get(i).ok_or(Error::Index)?.dist_to_final
    } else {
        0
    };
    for row in 0..height {
        for col in 0..width {
            let i = current.index(Cell { row, col })?;
            let node = *current.nodes.get(i).ok_or(Error::Index)?;
            if valid(h, node)? {
                current.nodes[i].dist_to_final = node.distance.wrapping_add(tail);
            }
        }
    }
    Ok(())
}

/// Reverse four-neighbor FIFO SPFA relaxation from `r.target`.
pub fn generate<H: Host<T>, T: Copy>(
    h: &mut H,
    map: &mut Map<T>,
    r: Request,
    ways: [(Cell, i32); 4],
) -> Result<(), Error<H::Error>> {
    for row in 0..map.height {
        for col in 0..map.width {
            let c = Cell { row, col };
            let tile = h.tile_at(c).map_err(Error::Host)?;
            let i = map.index(c)?;
            map.nodes[i] = Node {
                pos: c,
                tile,
                next: c,
                has_next: false,
                distance: -1,
                dist_to_final: -1,
                queued: false,
            };
        }
    }
    let mut queue = VecDeque::new();
    let target = h.tile_at(r.target).map_err(Error::Host)?.ok_or(Error::NullTile)?;
    if h.passable(target, r.motion).map_err(Error::Host)? {
        let i = map.index(r.target)?;
        map.nodes[i].distance = 0;
        map.nodes[i].queued = true;
        queue.push_back(r.target);
    }
    while let Some(c) = queue.pop_front() {
        let i = map.index(c)?;
        map.nodes[i].queued = false;
        for (offset, direction) in ways {
            let n = Cell {
                row: c.row.wrapping_add(offset.row),
                col: c.col.wrapping_add(offset.col),
            };
            if !map.valid_cell(n) {
                continue;
            }
            let tile = h.tile_at(n).map_err(Error::Host)?.ok_or(Error::NullTile)?;
            if !h.goto(tile, r, direction).map_err(Error::Host)? {
                continue;
            }
            let cost = if r.motion == 1 {
                1
            } else {
                let tile = h.tile_at(n).map_err(Error::Host)?.ok_or(Error::NullTile)?;
                h.move_cost(tile).map_err(Error::Host)?
            };
            if cost < 0 {
                return Err(Error::NegativeCost);
            }
            let j = map.index(n)?;
            let is_valid = valid(h, map.nodes[j])?;
            let dist = map.nodes[i].distance.checked_add(cost).ok_or(Error::DistanceOverflow)?;
            if !is_valid || dist < map.nodes[j].distance {
                map.nodes[j].distance = dist;
                map.nodes[j].next = c;
                map.nodes[j].has_next = true;
                if !map.nodes[j].queued {
                    map.nodes[j].queued = true;
                    queue.push_back(n);
                }
            }
        }
    }
    Ok(())
}

/// Axis-aligned line-of-sight predicate (same row or same column).
pub fn segment(a: Cell, b: Cell) -> bool {
    a.row == b.row || a.col == b.col
}

fn obstacle<H: Host<T>, T: Copy>(h: &mut H, map: &Map<T>, c: Cell, motion: i32) -> Result<bool, Error<H::Error>> {
    let n = map.nodes[map.index(c)?];
    if !valid(h, n)? {
        return Ok(true);
    }
    if motion != 0 {
        return Ok(false);
    }
    h.obstacle_like(n.tile.ok_or(Error::NullTile)?).map_err(Error::Host)
}

fn node_direction<H: Host<T>, T: Copy>(
    h: &mut H,
    map: &Map<T>,
    c: Cell,
    motion: i32,
    direction: i32,
) -> Result<bool, Error<H::Error>> {
    let n = map.nodes[map.index(c)?];
    if !h.tile_valid(n.tile).map_err(Error::Host)? {
        return Ok(false);
    }
    h.node_goto_direction(n.tile.ok_or(Error::NullTile)?, motion, direction).map_err(Error::Host)
}

fn node_delta<H: Host<T>, T: Copy>(
    h: &mut H,
    map: &Map<T>,
    c: Cell,
    motion: i32,
    delta: Cell,
) -> Result<bool, Error<H::Error>> {
    let n = map.nodes[map.index(c)?];
    if !h.tile_valid(n.tile).map_err(Error::Host)? {
        return Ok(false);
    }
    h.node_goto_delta(n.tile.ok_or(Error::NullTile)?, motion, delta).map_err(Error::Host)
}

/// Inclusive bounding-rectangle obstacle check.
pub fn rectangle<H: Host<T>, T: Copy>(
    h: &mut H,
    map: &Map<T>,
    a: Cell,
    b: Cell,
    motion: i32,
) -> Result<bool, Error<H::Error>> {
    for row in a.row.min(b.row)..=a.row.max(b.row) {
        for col in a.col.min(b.col)..=a.col.max(b.col) {
            if obstacle(h, map, Cell { row, col }, motion)? {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// Bounded Bresenham grid raycast verifying corner flanks and directional barriers.
pub fn bresenham<H: Host<T>, T: Copy>(
    h: &mut H,
    map: &Map<T>,
    a: Cell,
    b: Cell,
    motion: i32,
) -> Result<bool, Error<H::Error>> {
    map.index(a)?;
    map.index(b)?;
    let steep = (b.col - a.col).abs() < (b.row - a.row).abs();
    let (mut x0, mut y0, mut x1, mut y1) = if steep {
        (a.row, a.col, b.row, b.col)
    } else {
        (a.col, a.row, b.col, b.row)
    };
    if x1 < x0 {
        std::mem::swap(&mut x0, &mut x1);
        std::mem::swap(&mut y0, &mut y1);
    }
    let dx = x1 - x0;
    let dy = (y1 - y0).abs();
    let step = if y0 < y1 { 1 } else { -1 };
    if dy < 2 && !rectangle(h, map, a, b, motion)? {
        return Ok(false);
    }
    let cell = |x, y| if steep { Cell { row: x, col: y } } else { Cell { row: y, col: x } };
    let major = if steep { 0 } else { 1 };
    let minor = if steep { Cell { row: 0, col: step } } else { Cell { row: step, col: 0 } };
    let mut error = -dx;
    let mut y = y0;
    for x in x0..=x1 {
        let c = cell(x, y);
        if obstacle(h, map, c, motion)? || !node_direction(h, map, c, motion, major)? {
            return Ok(false);
        }
        error += dy * 2;
        if error >= 0 && x < x1 {
            let minor_ahead = cell(x, y + step);
            let major_ahead = cell(x + 1, y);
            if obstacle(h, map, minor_ahead, motion)? || obstacle(h, map, major_ahead, motion)? {
                return Ok(false);
            }
            if !node_delta(h, map, c, motion, minor)? || !node_delta(h, map, major_ahead, motion, minor)? {
                return Ok(false);
            }
            y += step;
            if !node_direction(h, map, minor_ahead, motion, major)? {
                return Ok(false);
            }
            error -= dx * 2;
        }
    }
    Ok(true)
}

/// In-place row-major flow-field shortcut smoothing preserving original `dist_to_final`.
pub fn smooth<H: Host<T>, T: Copy>(h: &mut H, map: &mut Map<T>, r: Request) -> Result<(), Error<H::Error>> {
    for row in 0..map.height {
        for col in 0..map.width {
            let i = map.index(Cell { row, col })?;
            map.nodes[i].dist_to_final = map.nodes[i].distance;
            if !valid(h, map.nodes[i])? || !map.nodes[i].has_next {
                continue;
            }
            let mut n = map.nodes[i].next;
            let mut followed = 0;
            loop {
                let j = map.index(n)?;
                if !map.nodes[j].has_next {
                    break;
                }
                let next = map.nodes[j].next;
                let clear = if r.diagonal {
                    bresenham(h, map, map.nodes[i].pos, next, r.motion)?
                } else {
                    segment(map.nodes[i].pos, next)
                };
                if !clear {
                    break;
                }
                n = map.nodes[map.index(n)?].next;
                followed += 1;
                if followed > map.nodes.len() {
                    return Err(Error::Cycle);
                }
            }
            map.nodes[i].next = n;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: [(Cell, i32); 4] = [
        (Cell { row: 1, col: 0 }, 2),
        (Cell { row: 0, col: 1 }, 3),
        (Cell { row: -1, col: 0 }, 0),
        (Cell { row: 0, col: -1 }, 1),
    ];

    struct H {
        width: i32,
        costs: Vec<i32>,
        closed: Vec<usize>,
        obstacles: Vec<usize>,
        fail: Option<Cell>,
        ray_error: bool,
        ray_calls: usize,
    }

    impl H {
        fn new(w: i32, n: usize) -> Self {
            Self { width: w, costs: vec![1; n], closed: vec![], obstacles: vec![], fail: None, ray_error: false, ray_calls: 0 }
        }
    }

    impl Host<usize> for H {
        type Error = &'static str;
        fn tile_at(&mut self, c: Cell) -> Result<Option<usize>, Self::Error> {
            if self.fail == Some(c) {
                Err("tile missing")
            } else {
                Ok(Some((c.row * self.width + c.col) as usize))
            }
        }
        fn tile_valid(&mut self, t: Option<usize>) -> Result<bool, Self::Error> { Ok(t.is_some()) }
        fn passable(&mut self, t: usize, _: i32) -> Result<bool, Self::Error> { Ok(!self.closed.contains(&t)) }
        fn goto(&mut self, t: usize, r: Request, _: i32) -> Result<bool, Self::Error> { self.passable(t, r.motion) }
        fn move_cost(&mut self, t: usize) -> Result<i32, Self::Error> { Ok(self.costs[t]) }
        fn obstacle_like(&mut self, t: usize) -> Result<bool, Self::Error> { Ok(self.obstacles.contains(&t)) }
        fn node_goto_direction(&mut self, _: usize, _: i32, _: i32) -> Result<bool, Self::Error> {
            self.ray_calls += 1;
            if self.ray_error { Err("directional gap") } else { Ok(true) }
        }
        fn node_goto_delta(&mut self, t: usize, m: i32, _: Cell) -> Result<bool, Self::Error> {
            self.node_goto_direction(t, m, 0)
        }
    }

    #[test]
    fn fifo_ties_and_smoothing_work() {
        let mut h = H::new(4, 4);
        let mut m = Map::new(4, 1).unwrap();
        let r = Request { target: Cell { row: 0, col: 3 }, motion: 0, diagonal: false };
        generate(&mut h, &mut m, r, W).unwrap();
        smooth(&mut h, &mut m, r).unwrap();
        assert_eq!(m.nodes[0].next, r.target);
        assert_eq!(m.nodes[0].dist_to_final, 3);
    }
}
