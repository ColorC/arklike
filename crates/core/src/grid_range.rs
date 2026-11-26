//! Rotatable grid range representation with unclipped coordinates and a compact
//! map-cell bitset projection.

use crate::data::{Cell, Direction};

/// Rotate a relative `(row_offset, col_offset)` defined facing RIGHT into `dir`.
#[inline]
pub fn rotate(dr: i32, dc: i32, dir: Direction) -> (i32, i32) {
    match dir {
        Direction::Right => (dr, dc),
        Direction::Left => (-dr, -dc),
        Direction::Up => (dc, -dr),
        Direction::Down => (-dc, dr),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GridRange {
    words: Vec<u64>,
    cells: Vec<Cell>,
    width: i32,
    height: i32,
}

impl std::ops::Deref for GridRange {
    type Target = [u64];
    fn deref(&self) -> &Self::Target {
        &self.words
    }
}

impl GridRange {
    pub fn new(width: i32, height: i32) -> Self {
        assert!(width >= 0 && height >= 0);
        Self {
            words: vec![0; ((width * height) as usize).div_ceil(64)],
            cells: Vec::new(),
            width,
            height,
        }
    }

    pub fn from_grid(
        width: i32,
        height: i32,
        origin: Cell,
        direction: Direction,
        grid: &[(i32, i32)],
    ) -> Self {
        let mut range = Self::new(width, height);
        for &(r, c) in grid {
            let (r, c) = rotate(r, c, direction);
            range.insert(Cell { row: origin.row + r, col: origin.col + c });
        }
        range
    }

    pub fn insert(&mut self, cell: Cell) {
        if !self.cells.contains(&cell) {
            self.cells.push(cell);
            self.cells.sort_by_key(|c| (c.row, c.col));
        }
        if cell.row >= 0 && cell.col >= 0 && cell.row < self.height && cell.col < self.width {
            let bit = (cell.row * self.width + cell.col) as usize;
            self.words[bit / 64] |= 1 << (bit % 64);
        }
    }

    pub fn contains_cell(&self, cell: Cell) -> bool {
        if cell.row < 0 || cell.col < 0 || cell.row >= self.height || cell.col >= self.width {
            return false;
        }
        let bit = (cell.row * self.width + cell.col) as usize;
        (self.words[bit / 64] >> (bit % 64)) & 1 != 0
    }

    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    pub fn clear(&mut self) {
        self.words.fill(0);
        self.cells.clear();
    }

    pub fn cover_map(&mut self) {
        self.clear();
        for row in 0..self.height {
            for col in 0..self.width {
                self.insert(Cell { row, col });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unclipped_cells_survive_projection_clone_and_extension() {
        let mut r = GridRange::from_grid(2, 2, Cell { row: 0, col: 0 }, Direction::Right, &[(0, -1), (0, 0), (0, 2)]);
        assert_eq!(r.cells().len(), 3);
        assert_eq!(r[0], 1);
        let saved = r.clone();
        r.insert(Cell { row: 1, col: 1 });
        assert_eq!(r[0], 9);
        assert_eq!(saved[0], 1);
        assert_eq!(saved.cells().len(), 3);
    }
}
