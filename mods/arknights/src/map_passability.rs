//! Dual-mode (ground / aerial) map passability bit planes.

use crate::data::Cell;

/// Test whether `mask` allows movement mode `motion` (bit index `motion & 31`).
pub fn is_passable(mask: i32, motion: i32) -> bool {
    (mask & 1i32.wrapping_shl((motion as u32) & 31)) > 0
}

/// Short-circuiting check: impassable cells fail immediately; aerial mode skips
/// ground obstacle queries.
pub fn obstacle_or_unpassable<E>(
    motion: i32,
    mut passable: impl FnMut() -> Result<bool, E>,
    mut obstacle: impl FnMut() -> Result<bool, E>,
) -> Result<bool, E> {
    if !passable()? {
        return Ok(true);
    }
    if motion != 0 {
        return Ok(false);
    }
    obstacle()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plane {
    pub width: i32,
    pub height: i32,
    pub values: Vec<bool>,
}

impl Plane {
    fn new(width: i32, height: i32) -> Result<Self, String> {
        if width < 0 || height < 0 {
            return Err("map passable array negative dimension".into());
        }
        let len = (width as usize)
            .checked_mul(height as usize)
            .ok_or("map passable array shape overflow")?;
        let mut values = Vec::new();
        values.try_reserve_exact(len).map_err(|_| "map passable array allocation")?;
        values.resize(len, false);
        Ok(Self { width, height, values })
    }

    fn index(&self, cell: Cell) -> Result<usize, String> {
        if cell.row < 0 || cell.col < 0 || cell.row >= self.height || cell.col >= self.width {
            return Err("map passable array row/col index out of range".into());
        }
        let i = (cell.row as usize)
            .checked_mul(self.width as usize)
            .and_then(|i| i.checked_add(cell.col as usize))
            .ok_or("map passable array index overflow")?;
        if self.values.len()
            != (self.width as usize)
                .checked_mul(self.height as usize)
                .ok_or("map passable array shape overflow")?
        {
            return Err("map passable array shape mismatch".into());
        }
        Ok(i)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Maps {
    pub width: i32,
    pub height: i32,
    pub planes: Option<Vec<Option<Plane>>>,
}

impl Maps {
    pub fn uninitialized(width: i32, height: i32) -> Self {
        Self { width, height, planes: Some(vec![None, None]) }
    }

    pub fn initialize(&mut self, mut read: impl FnMut(Cell) -> Result<i32, String>) -> Result<(), String> {
        for motion in 0..2 {
            let mut plane = Plane::new(self.width, self.height)?;
            for row in 0..self.height {
                for col in 0..self.width {
                    let cell = Cell { row, col };
                    let mask = read(cell)?;
                    let i = plane.index(cell)?;
                    plane.values[i] = is_passable(mask, motion);
                }
            }
            let outer = self.planes.as_mut().ok_or("map passable outer array null")?;
            let entry = outer.get_mut(motion as usize).ok_or("map passable motion index out of range")?;
            *entry = Some(plane);
        }
        Ok(())
    }

    /// Build both planes from a flat row-major slice of per-cell passability masks.
    pub fn from_masks(width: i32, height: i32, masks: &[i64]) -> Result<Self, String> {
        if width < 0
            || height < 0
            || (width as usize).checked_mul(height as usize) != Some(masks.len())
        {
            return Err("map tile grid shape mismatch".into());
        }
        let mut maps = Self::uninitialized(width, height);
        maps.initialize(|cell| {
            let idx = (cell.row * width + cell.col) as usize;
            i32::try_from(masks[idx]).map_err(|_| "tile passable mask out of i32 range".into())
        })?;
        Ok(maps)
    }

    pub fn get(&self, motion: i32) -> Result<Option<&Plane>, String> {
        let outer = self.planes.as_ref().ok_or("map passable outer array null")?;
        let i = usize::try_from(motion).map_err(|_| "map passable motion index out of range")?;
        Ok(outer.get(i).ok_or("map passable motion index out of range")?.as_ref())
    }

    pub fn plane(&self, motion: i32) -> Result<&Plane, String> {
        self.get(motion)?.ok_or_else(|| "map passable inner array null".into())
    }

    pub fn valid(&self, cell: Cell) -> bool {
        cell.row >= 0 && cell.col >= 0 && cell.row < self.height && cell.col < self.width
    }

    pub fn check(&self, motion: i32, cell: Cell) -> Result<bool, String> {
        if !self.valid(cell) {
            return Ok(false);
        }
        let p = self.plane(motion)?;
        Ok(p.values[p.index(cell)?])
    }

    pub fn validate_update(&self, cell: Cell) -> Result<(), String> {
        for motion in 0..2 {
            self.plane(motion)?.index(cell)?;
        }
        Ok(())
    }

    pub fn update(&mut self, cell: Cell, mask: i32) -> Result<(), String> {
        for motion in 0..2 {
            let outer = self.planes.as_mut().ok_or("map passable outer array null")?;
            let p = outer
                .get_mut(motion)
                .ok_or("map passable motion index out of range")?
                .as_mut()
                .ok_or("map passable inner array null")?;
            let value = is_passable(mask, motion as i32);
            let i = p.index(cell)?;
            p.values[i] = value;
        }
        Ok(())
    }
}

use crate::data::Level;

pub(crate) fn from_level(level: &Level) -> Result<Maps, String> {
    if level.width < 0
        || level.height < 0
        || (level.width as usize).checked_mul(level.height as usize) != Some(level.tiles.len())
    {
        return Err("Map actual Tiles2D shape unavailable".into());
    }
    let mut maps = Maps::uninitialized(level.width, level.height);
    maps.initialize(|cell| {
        let tile = level
            .tile(cell)
            .ok_or("Map initialization actual Tile missing")?;
        i32::try_from(tile.passable_mask)
            .map_err(|_| "Tile.passableMask native int32 unavailable".into())
    })?;
    Ok(maps)
}
