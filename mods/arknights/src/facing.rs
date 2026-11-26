//! Unit facing geometry: four-way and left/right orientation kernels and state
//! transitions, decoupled from sprite/render clocks.

/// Returns true when the vector to a target exceeds the 0.2-tile turning threshold.
pub fn face_to_target_turns(v: (f32, f32)) -> bool {
    0.040_000_003_f32 < v.1 * v.1 + v.0 * v.0
}

/// Four-way integer direction code (`0 = Up, 1 = Right, 2 = Down, 3 = Left`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Direction {
    Up = 0,
    Right = 1,
    Down = 2,
    Left = 3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FacingError {
    NonFinite,
    InvalidDirection,
}

impl Direction {
    pub fn from_code(v: i32) -> Result<Self, FacingError> {
        match v {
            0 => Ok(Self::Up),
            1 => Ok(Self::Right),
            2 => Ok(Self::Down),
            3 => Ok(Self::Left),
            _ => Err(FacingError::InvalidDirection),
        }
    }

    #[inline]
    pub fn from_native(v: i32) -> Result<Self, FacingError> {
        Self::from_code(v)
    }

    pub fn vector(self) -> (f32, f32) {
        match self {
            Self::Up => (0.0, 1.0),
            Self::Right => (1.0, 0.0),
            Self::Down => (0.0, -1.0),
            Self::Left => (-1.0, 0.0),
        }
    }

    pub fn inverse(self) -> Self {
        match self {
            Self::Up => Self::Down,
            Self::Right => Self::Left,
            Self::Down => Self::Up,
            Self::Left => Self::Right,
        }
    }
}

/// Three-way sign with small-value deadzone (`~1e-5`).
pub fn int_sign(x: f32) -> Result<i32, FacingError> {
    if !x.is_finite() {
        return Err(FacingError::NonFinite);
    }
    let epsilon = f32::from_bits(0x3727c5ac);
    Ok(if x.abs() < epsilon {
        0
    } else if x <= 0.0 {
        -1
    } else {
        1
    })
}

/// Quantize a 2D direction vector into one of the four cardinal directions with
/// optional horizontal bias `lr_bias`.
pub fn parse_direction(v: (f32, f32), lr_bias: f32) -> Result<Direction, FacingError> {
    if !v.0.is_finite() || !v.1.is_finite() || !lr_bias.is_finite() {
        return Err(FacingError::NonFinite);
    }
    let len = (v.0 * v.0 + v.1 * v.1).sqrt();
    if !len.is_finite() {
        return Err(FacingError::NonFinite);
    }
    let n = if len <= 1e-5 { (0.0, 0.0) } else { (v.0 / len, v.1 / len) };
    let dirs = [Direction::Up, Direction::Right, Direction::Down, Direction::Left];
    let mut which = Direction::Up;
    let mut best = n.1;
    for (i, d) in dirs.into_iter().enumerate().skip(1) {
        let a = d.vector();
        let dot = n.0 * a.0 + n.1 * a.1 + (i as u32 & 1) as f32 * lr_bias;
        if dot > best {
            best = dot;
            which = d;
        }
    }
    Ok(which)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum FaceType {
    None = 0,
    Front = 1,
    Back = 2,
}

/// Test whether a source column/sign faces a target column plus facing offset.
pub fn grid_face(
    source: Option<(i32, i32)>,
    target: Option<(i32, (f32, f32))>,
    offset: f32,
    want: FaceType,
    same_column: FaceType,
) -> Result<bool, FacingError> {
    let (Some((source_col, source_face_sign)), Some((target_col, target_face_to))) = (source, target)
    else {
        return Ok(false);
    };
    if !offset.is_finite() {
        return Err(FacingError::NonFinite);
    }
    let dx = parse_direction(target_face_to, 0.0)?.vector().0;
    let shift = offset * dx;
    if !shift.is_finite() {
        return Err(FacingError::NonFinite);
    }
    let target_col = target_col.wrapping_add(shift as i32);
    let got = if target_col == source_col {
        same_column
    } else if (if target_col > source_col { 1 } else { -1 }) == source_face_sign {
        FaceType::Front
    } else {
        FaceType::Back
    };
    Ok(got == want)
}

/// Test whether a unit's movement direction aligns with (or opposes) its horizontal facing.
pub fn enemy_face_and_move(
    state: Option<(bool, (f32, f32), i32)>,
    opposite: bool,
) -> Result<bool, FacingError> {
    let Some((disabled, last, face_sign)) = state else {
        return Ok(false);
    };
    if !disabled {
        return Ok(false);
    }
    if !last.0.is_finite() || !last.1.is_finite() {
        return Err(FacingError::NonFinite);
    }
    if last.1.abs() > 0.992 {
        return Ok(false);
    }
    let scale = if opposite { -1 } else { 1 };
    Ok(int_sign(last.0)? * scale == face_sign)
}

/// Choose a new left/right facing when more targets lie behind the owner than in front.
pub fn more_targets_direction(
    owner_col: i32,
    target_cols: &[i32],
    face_sign: i32,
    face_l_or_r: Direction,
) -> Result<Option<Direction>, FacingError> {
    let epsilon = f32::from_bits(0x3727c5ac);
    let own = owner_col as f32;
    let mut less = 0i32;
    let mut greater = 0i32;
    for col in target_cols {
        let c = *col as f32;
        less = less.wrapping_add(i32::from(own < c - epsilon));
        greater = greater.wrapping_add(i32::from(own > c + epsilon));
    }
    let delta = less.wrapping_sub(greater);
    if delta == 0 {
        return Ok(None);
    }
    let sign = int_sign(delta as f32)?;
    Ok((sign != 0 && sign != face_sign).then(|| face_l_or_r.inverse()))
}

/// Host callback boundary for body/face direction updates.
pub trait DirectionHost {
    type Entity;
    type Target: Copy;
    type Error;
    fn action_target(&mut self, target: Self::Target) -> Result<Option<Self::Entity>, Self::Error>;
    fn blackboard_direction(&mut self, key: &str, default: i32) -> Result<i32, Self::Error>;
    fn body_direction(&mut self, source: &Self::Entity) -> Result<i32, Self::Error>;
    fn shared_direction_vector(&mut self, index: i32) -> Result<(f32, f32), Self::Error>;
    fn entity_face_to(&mut self, entity: &Self::Entity, vector: (f32, f32), force: bool, idle: bool) -> Result<(), Self::Error>;
    fn entity_set_body(&mut self, entity: &Self::Entity, vector: (f32, f32), force: bool) -> Result<(), Self::Error>;
    fn virtual_set_body_and_face(&mut self, entity: &Self::Entity, vector: (f32, f32), force: bool) -> Result<(), Self::Error>;
}

pub struct SetDirection<T> {
    pub target: T,
    pub direction: i32,
    pub include_face: bool,
    pub only_change_face: bool,
    pub source_direction: Option<T>,
    pub blackboard_key: Option<String>,
    pub force: bool,
}

pub fn set_body_direction<H: DirectionHost>(h: &mut H, p: &SetDirection<H::Target>) -> Result<bool, H::Error> {
    let Some(entity) = h.action_target(p.target)? else {
        return Ok(false);
    };
    let mut direction = match &p.blackboard_key {
        Some(key) => h.blackboard_direction(key, 3)?,
        None => p.direction,
    };
    if let Some(source) = p.source_direction {
        if let Some(source) = h.action_target(source)? {
            direction = h.body_direction(&source)?;
        }
    }
    let vector = h.shared_direction_vector(direction)?;
    if p.only_change_face {
        h.entity_face_to(&entity, vector, p.force, false)?;
    } else if p.include_face {
        h.virtual_set_body_and_face(&entity, vector, p.force)?;
    } else {
        h.entity_set_body(&entity, vector, p.force)?;
    }
    Ok(true)
}

pub trait DisableMoveFaceHost {
    type Enemy;
    type Target: Copy;
    type Error;
    fn action_target_enemy(&mut self, target: Self::Target) -> Result<Option<Self::Enemy>, Self::Error>;
    fn set_disabled(&mut self, enemy: &Self::Enemy, disabled: bool) -> Result<(), Self::Error>;
}

pub fn disable_enemy_switch_face_by_move<H: DisableMoveFaceHost>(
    h: &mut H,
    target: H::Target,
    disabled: bool,
) -> Result<bool, H::Error> {
    let Some(enemy) = h.action_target_enemy(target)? else {
        return Ok(false);
    };
    h.set_disabled(&enemy, disabled)?;
    Ok(true)
}

/// Recorded face-turn event for visual interpolation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceTurn {
    pub frame: u32,
    pub up_or_down: Direction,
    pub face_l_or_r: Direction,
    pub clockwise: bool,
    pub prev: Option<u32>,
}

/// Logical unit facing state tracked independently of presentation timers.
#[derive(Clone, Copy, Debug)]
pub struct UnitFacing {
    pub body_direction: Direction,
    pub face_to: (f32, f32),
    pub face_l_or_r: Direction,
    pub up_or_down: Direction,
    pub animator_sign: i32,
    pub first_touch: bool,
    pub has_switcher: bool,
    pub animator: u8,
    pub fixed_rotation: bool,
    pub body_direction_policy: i64,
    pub use_move_dir_as_face_dir: bool,
    pub dont_set_on_born: bool,
    pub last_move_dir: (f32, f32),
    pub disable_switch_face_by_move: bool,
    pub turn: Option<FaceTurn>,
    pub switched: Option<(Direction, Direction, bool)>,
}

pub type NativeFacing = UnitFacing;

impl Default for UnitFacing {
    fn default() -> Self {
        Self {
            body_direction: Direction::Left,
            face_to: (-1.0, 0.0),
            face_l_or_r: Direction::Left,
            up_or_down: Direction::Down,
            animator_sign: 1,
            first_touch: true,
            has_switcher: true,
            animator: 0,
            fixed_rotation: false,
            body_direction_policy: 0,
            use_move_dir_as_face_dir: false,
            dont_set_on_born: false,
            last_move_dir: (0.0, 0.0),
            disable_switch_face_by_move: false,
            turn: None,
            switched: None,
        }
    }
}

impl UnitFacing {
    pub fn face_sign(&self) -> i32 {
        if self.has_switcher {
            if self.face_l_or_r == Direction::Right { 1 } else { -1 }
        } else {
            self.animator_sign
        }
    }

    fn start_switch(&mut self, lr: Direction, four: Direction, immediate: bool, idle: bool) {
        if self.first_touch || immediate {
            self.first_touch = false;
            self.up_or_down = if four == Direction::Up { Direction::Up } else { Direction::Down };
            self.face_l_or_r = lr;
            self.turn = None;
            self.switched = None;
        } else {
            let (old_ud, old_lr) = (self.up_or_down, self.face_l_or_r);
            if (four == Direction::Up && self.up_or_down == Direction::Down)
                || (four == Direction::Down && !idle && self.up_or_down == Direction::Up)
                || (idle && self.up_or_down == Direction::Up)
            {
                self.up_or_down = if four == Direction::Up { Direction::Up } else { Direction::Down };
            }
            self.face_l_or_r = lr;
            if self.up_or_down != old_ud || self.face_l_or_r != old_lr {
                let (a, b) = (old_ud.vector(), four.vector());
                self.switched = Some((old_ud, old_lr, b.1 * a.0 - b.0 * a.1 <= 0.0));
            }
        }
        self.animator_sign = if lr == Direction::Right { 1 } else { -1 };
    }

    pub fn on_face_changed(&mut self, v: (f32, f32), force: bool, idle: bool) -> Result<(), FacingError> {
        if self.animator == 2 {
            return Ok(());
        }
        let mut lr = parse_direction(v, 0.0)?;
        if self.animator == 1 {
            if !matches!(lr, Direction::Left | Direction::Right) {
                let eps = f32::from_bits(0x3727c5ac);
                lr = if v.0 < -0.2 - eps {
                    Direction::Left
                } else if v.0 > 0.2 + eps {
                    Direction::Right
                } else {
                    self.face_l_or_r
                };
            }
            let four = parse_direction(v, 0.25)?;
            self.start_switch(lr, four, force, idle);
        } else {
            if !matches!(lr, Direction::Left | Direction::Right) {
                lr = if v.0 < -0.05 {
                    Direction::Left
                } else if v.0 > 0.05 {
                    Direction::Right
                } else {
                    return Ok(());
                };
            }
            self.start_switch(lr, lr, force, idle);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn face_to_target_needs_more_than_a_fifth_of_a_tile() {
        assert!(!face_to_target_turns((0.2, 0.0)));
        assert!(!face_to_target_turns((0.12, -0.16)));
        assert!(!face_to_target_turns((0.0, 0.0)));
        assert!(face_to_target_turns((0.0, -0.2001)));
        assert!(face_to_target_turns((0.15, 0.14)));
    }

    #[test]
    fn direction_vectors_and_strict_ties() {
        assert_eq!(Direction::from_code(1).unwrap().vector(), (1.0, 0.0));
        assert!(Direction::from_code(4).is_err());
        assert_eq!(Direction::Left.inverse(), Direction::Right);
        assert_eq!(parse_direction((0.0, 0.0), 0.0), Ok(Direction::Up));
        assert_eq!(parse_direction((1.0, 1.0), 0.0), Ok(Direction::Up));
        assert_eq!(parse_direction((1.0, -1.0), 0.0), Ok(Direction::Right));
        assert_eq!(parse_direction((-1.0, -1.0), 0.0), Ok(Direction::Down));
        assert_eq!(parse_direction((-1.0, 1.0), 0.0), Ok(Direction::Up));
        assert_eq!(parse_direction((1.0, 1.0), 0.1), Ok(Direction::Right));
        assert_eq!(parse_direction((f32::NAN, 0.0), 0.0), Err(FacingError::NonFinite));
    }

    #[test]
    fn grid_face_and_move_face() {
        let s = Some((4, 1));
        let target = Some((4, (1.0, 0.0)));
        assert_eq!(grid_face(s, target, 0.75, FaceType::None, FaceType::None), Ok(true));
        assert_eq!(grid_face(s, target, 1.1, FaceType::Front, FaceType::Back), Ok(true));
        assert_eq!(enemy_face_and_move(Some((true, (1.0, 0.0), 1)), false), Ok(true));
        assert_eq!(enemy_face_and_move(Some((true, (0.1, 0.993), 1)), false), Ok(false));
        assert_eq!(more_targets_direction(4, &[5, 6], -1, Direction::Left), Ok(Some(Direction::Right)));
    }
}
