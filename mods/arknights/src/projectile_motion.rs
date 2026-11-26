//! P3 D5 / D12: projectile flight in the original's 3-D map space
//! (rule-spec), float32 like the original Vector3 math.
//!
//! The shared base for both movements:
//! * start = the owner's mount point (`RangedAttack.CreateProjectile`
//!   , `_mountPointType`), trace target = the target's
//!   `Entity.get_hitMountPoint` (`RangedAttack.OnCastOnTarget`
//!    L213); both are read every tick through
//!   `MountPoint.get_mapPositionV3` (`BasicMovement.
//!   GetTraceTargetMapPosition` ). Map z points down: a
//!   MountPoint's height is `-mapPositionV3.z` (helper, case
//!   MountPoint: `Transform.position` -> `MapUtil.WorldToMapPosV3`
//!   -> negate z; an entity target uses `VisualObject.get_height` ).
//! * every tick the movement commits a position, then `DoCheckReached`
//!   (vslot) -> `DoCheckReachedInternal`: reached when
//!   `MathUtil.CheckDistance(targetPos, position, 0.1)`. The CheckDistance
//!   body is not in the spec (rule-spec `MathUtil__CheckDistance_3` is
//!   packed); this uses `|a - b| <= 0.1`. `AdvancedMovement`
//!   passes Vector3 refs (3-D distance); `ParacurveMovement`
//!   passes (x, y) by value, the Vector2 overload (horizontal distance).
//!
//! Movements ported:
//! * `AdvancedMovement` `_moveType` 1 (`OnTick` case 1): straight
//!   at the live target; `|target - pos| <= speed * dt` snaps onto it,
//!   otherwise one `speed * dt` step along the normalized difference.
//! * `ParacurveMovement` (`OnInit`, `OnTick`,
//!   `_CalculateNextPosition` ): horizontal like the above in map
//!   (x, y), vertical by a gravity integration whose gravity is solved at
//!   init and re-solved every tick after the apex.
//!
//! Mount points: data/mount_points.json (scripts/m1_mount_points.py), in
//! unit-prefab space, added as is to the unit's map position. Operator
//! skins sit under the charpack `Graphic`; a Spine BoneFollower muzzle
//! (operator or enemy) is the bone posed in the attack clip at the strike.
//! Enemy evidence (P3 trace 20261117-192616, enemy_1028_mocock at
//! (6.668, 4.4434) facing right throws `projectile_mocock` at 3129): the
//! flight starts at the owner + (0.3801, 0.4057), the Muzzle bone posed at
//! the Attack clip's OnAttack event (0.38008, 0.405687).
//!
//! Evidence (P3 trace 20261117-011511, PC rule-spec main_02-01, Ansel at (9, 2)
//! facing left healing Ardign at (8, 3)): `RangedHeal` creates
//! `projectile_ansel` at the strike frame 674, the first `Projectile.OnTick`
//! moves it at 675 and `DoCheckReachedInternal` returns true at 681, the heal
//! settling in that tick; the six logged positions match this module's
//! flight to 3e-5 tiles (`ansel_heal_flight_matches_the_device_trace`).

use serde::Deserialize;
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Deserialize, Clone, Copy)]
struct Point { r: V3, l: V3 }
impl Point { fn side(&self, left: bool) -> V3 { if left { self.l } else { self.r } } }
/// A BoneFollower muzzle of one clip: `l` / `r` at the OnAttack event `t`,
/// `pose[k]` = `[l, r]` at t + k * POSE_STEP (scripts/m1_mount_points.py).
#[derive(Deserialize)]
struct AnimMuzzle { r: V3, l: V3, t: f32, #[serde(default)] pose: Vec<[V3; 2]> }
/// scripts/m1_mount_points.py POSE_STEP.
const POSE_STEP: f32 = 1.0 / 300.0;
impl AnimMuzzle {
    fn at(&self, left: bool, clip_time: Option<f32>) -> V3 {
        let p = clip_time.and_then(|ct| {
            let k = (ct - self.t) / POSE_STEP;
            let n = self.pose.len();
            if !(k >= 0.0) || n < 2 || k > (n - 1) as f32 { return None; }
            let i = (k.floor() as usize).min(n - 2);
            let f = k - i as f32;
            let side = if left { 0 } else { 1 };
            let (a, b) = (self.pose[i][side], self.pose[i + 1][side]);
            Some([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f])
        });
        p.unwrap_or(if left { self.l } else { self.r })
    }
}
/// The mount points of an operator face or of an enemy prefab.
#[derive(Deserialize, Default)]
struct Face { hit: Option<Point>, muzzle: Option<Point>, muzzle_bone: Option<String>,
    #[serde(default)] muzzle_anim: BTreeMap<String, AnimMuzzle>,
    /// `special<N>` / `special<N>_bone` / `special<N>_anim` (activeFace
    /// specialPoint<N>, CharacterAnimator.GetMountPoint 617da0).
    #[serde(flatten)] rest: BTreeMap<String, serde_json::Value> }
impl Face {
    /// A BoneFollower muzzle is posed by the playing clip `anim` at
    /// `clip_time`; a static one is the prefab position.
    fn muzzle_at(&self, left: bool, anim: Option<&str>, clip_time: Option<f32>) -> Option<V3> {
        if self.muzzle_bone.is_some() { self.muzzle_anim.get(anim?).map(|p| p.at(left, clip_time)) } else { self.muzzle.map(|p| p.side(left)) }
    }
}
#[derive(Deserialize)]
struct Graphic { rotation: [f32; 4] }
#[derive(Deserialize)]
struct OpMounts { #[serde(default)] front: Face, #[serde(default)] back: Face,
    graphic: Option<Graphic>,
    /// FaceSwitcher `_switchTime` (CharacterAnimator `_faceSwitcher`) and
    /// its transform's authored localPosition.x.
    switch_time: Option<f32>, switcher_x: Option<f32> }
#[derive(Deserialize)]
struct Mounts { operators: BTreeMap<String, OpMounts>, enemies: BTreeMap<String, Face> }

fn mounts() -> &'static Mounts {
    static M: OnceLock<Mounts> = OnceLock::new();
    M.get_or_init(|| serde_json::from_str(crate::rule_data_str!("mount_points.json")).expect("data/mount_points.json"))
}
fn op_face(id: &str, back: bool) -> Option<&'static Face> {
    mounts().operators.get(id).map(|m| if back { &m.back } else { &m.front })
}
/// A stationary timed projectile's `_lifeTime` (s): a SimpleProjectile with
/// no movement behaviour, `_lifeTimeType` 1 and `_alwaysHitTraceTargetInTheEnd`
/// but not `_alwaysReachInTheEnd` (data/projectile_lifetimes.json,
/// scripts/m1_projectile_lifetimes.py). Projectile.OnTick adds
/// dt to its currentTime and stops it at the lifetime; OnProjectileStop
///  then hits the trace target (_DealHitTraceTarget).
pub fn stationary_life(key: &str) -> Option<f64> {
    #[derive(Deserialize)]
    struct Life { life: f64, hit_at_end: bool, reach_at_end: bool }
    #[derive(Deserialize)]
    struct Lives { projectiles: BTreeMap<String, Life> }
    static L: OnceLock<Lives> = OnceLock::new();
    let l = L.get_or_init(|| serde_json::from_str(crate::rule_data_str!("projectile_lifetimes.json")).expect("data/projectile_lifetimes.json"))
        .projectiles.get(key)?;
    (l.hit_at_end && !l.reach_at_end).then_some(l.life)
}
/// FaceSwitcher `_switchTime` of an operator's skin.
pub fn operator_switch_time(id: &str) -> Option<f32> {
    mounts().operators.get(id)?.switch_time
}
fn qrot(q: [f32; 4], v: V3) -> V3 {
    let [x, y, z, w] = q;
    let t = [2.0 * (y * v[2] - z * v[1]), 2.0 * (z * v[0] - x * v[2]), 2.0 * (x * v[1] - y * v[0])];
    [v[0] + w * t[0] + (y * t[2] - z * t[1]), v[1] + w * t[1] + (z * t[0] - x * t[2]), v[2] + w * t[2] + (x * t[1] - y * t[0])]
}
/// Mount point `p` of the face side it was read for, yawed by the
/// FaceSwitcher by `yaw` radians; `other` is the same point on the mirrored
/// side (FlipSkeletonAnimation yaw 180). In the FaceSwitcher frame (the
/// charpack Graphic rotation `g` above it, DefaultSkin identity) the two
/// differ by 2 * (vx, 0, 0) for a point in the skeleton plane; the yaw
/// moves it by (vx (cos - 1), 0, -vx sin). A point off that plane: None.
/// c12 cammou specialPoint0 one tick into a turn: +(0.1538, 0.2129, 0.3687).
pub fn operator_face_yaw(id: &str, p: V3, other: V3, yaw: f32) -> Option<V3> {
    let m = mounts().operators.get(id)?;
    // SpineAnimator.DoUpdateFaceSign sets the FaceSwitcher x to
    // faceSign * its authored x; when it runs within a turn is not read, so
    // only a switcher at x 0 (cammou) is yawed.
    if m.switcher_x? != 0.0 { return None; }
    let g = m.graphic.as_ref()?.rotation;
    let gi = [-g[0], -g[1], -g[2], g[3]];
    let d = qrot(gi, [p[0] - other[0], p[1] - other[1], p[2] - other[2]]);
    if d[1].abs() > 1e-4 || d[2].abs() > 1e-4 { return None; }
    let vx = d[0] * 0.5;
    let m = qrot(g, [vx * (yaw.cos() - 1.0), 0.0, -vx * yaw.sin()]);
    Some([p[0] + m[0], p[1] + m[1], p[2] + m[2]])
}
#[cfg(all(test, feature = "repo-tests"))]
#[test]
fn cammou_special_point_one_tick_into_a_turn() {
    // c12 (P3 evidence c12-cammou-create.json): specialPoint0 at
    // (3.3338, -0.3485, -0.7916) unturned, (3.4876, -0.1356, -0.4229) with
    // the FaceSwitcher at (0, 0.3398, 0, 0.9405); cammou at x 4.
    assert_eq!(operator_switch_time("char_328_cammou"), Some(0.15));
    let p = [3.3338 - 4.0, -0.3485, -0.7916];
    let other = [4.0 - 3.3338, -0.3485, -0.7916];
    let yaw = 2.0 * 0.3398f32.atan2(0.9405);
    let q = operator_face_yaw("char_328_cammou", p, other, yaw).unwrap();
    for (a, b) in q.iter().zip([3.4876 - 4.0, -0.1356, -0.4229]) {
        assert!((a - b).abs() < 2e-3, "{q:?}");
    }
}
/// An operator's hit mount point offset (CharacterAnimator.get_hitTransform
///  of the active face; `left` = faceSign < 0).
pub fn operator_hit(id: &str, back: bool, left: bool) -> Option<V3> {
    op_face(id, back)?.hit.map(|p| p.side(left))
}
/// An operator's muzzle offset while playing `anim`
/// (CharacterAnimator.get_muzzleTransform ); a BoneFollower muzzle
/// needs the clip's pose at `clip_time` (the strike frame's clip time; the
/// OnAttack event pose when None or outside the sampled 0.1 s), a static
/// one is the prefab position.
pub fn operator_muzzle(id: &str, back: bool, left: bool, anim: &str, clip_time: Option<f32>) -> Option<V3> {
    op_face(id, back)?.muzzle_at(left, Some(anim), clip_time)
}
/// P3 mystic: an operator's specialPoint<n> offset (CharacterAnimator.
/// GetMountPoint 617da0, MountPointType 5 / 6 / 8 / 9 -> specialPoint0..3,
/// ChargeRangedAttack.CreateProjectile f443f0); a BoneFollower point is
/// posed as the muzzle by the playing clip `anim` at `clip_time`.
pub fn operator_special(id: &str, back: bool, left: bool, n: u8, anim: &str, clip_time: Option<f32>) -> Option<V3> {
    let f = op_face(id, back)?;
    if let Some(v) = f.rest.get(&format!("special{n}_anim")) {
        let a: AnimMuzzle = serde_json::from_value(v.get(anim)?.clone()).ok()?;
        return Some(a.at(left, clip_time));
    }
    let p: Point = serde_json::from_value(f.rest.get(&format!("special{n}"))?.clone()).ok()?;
    Some(p.side(left))
}
/// An enemy's muzzle offset (SingleSpineAnimator.GetMountPoint
/// `_muzzleTransform`): a BoneFollower muzzle posed by the cast clip `anim`
/// at `clip_time` as the operators' (None without the clip), else the
/// prefab position.
pub fn enemy_muzzle(prefab: &str, left: bool, anim: Option<&str>, clip_time: Option<f32>) -> Option<V3> {
    mounts().enemies.get(prefab)?.muzzle_at(left, anim, clip_time)
}
/// An enemy's hit mount point offset (SingleSpineAnimator.GetMountPoint
///  `_hitTransform`); None for a BoneFollower hit point.
pub fn enemy_hit(prefab: &str, left: bool) -> Option<V3> {
    mounts().enemies.get(prefab)?.hit.map(|p| p.side(left))
}

pub type V3 = [f32; 3];

/// `MathUtil.CheckDistance(.., 0.1)` in `DoCheckReachedInternal`
/// (AdvancedMovement, ParacurveMovement ).
pub const REACH_DISTANCE: f32 = 0.1;

fn len3(v: V3) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}
fn len2(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}
fn reached(target: V3, pos: V3) -> bool {
    len3([target[0] - pos[0], target[1] - pos[1], target[2] - pos[2]]) <= REACH_DISTANCE
}
/// ParacurveMovement.DoCheckReachedInternal passes `m_targetPos`
/// and `get_position` as 8-byte values (x, y) to MathUtil.CheckDistance:
/// the Vector2 overload, so the height is not compared. AdvancedMovement
///  passes both Vector3 by reference (the Vector3 overload), except
/// `_moveType` 9. Device c11-ardign (20261118-160956): projectile_mocock
/// 3375 is 0.092 from Ansel's hit point in (x, y) but 0.15 below it after
/// the 3384 step, and hits at 3384.
fn reached_xy(target: V3, pos: V3) -> bool {
    len2(target[0] - pos[0], target[1] - pos[1]) <= REACH_DISTANCE
}
/// `MathUtil.GT(float, float)`: `b + 1e-5 < a`.
fn gt(a: f32, b: f32) -> bool {
    b + 1e-5 < a
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParacurveSpec {
    pub speed: f32,
    pub raise_height: f32,
    pub no_raise_threshold: f32,
    pub inverse: bool,
    pub use_random_height: bool,
    pub random_height_range: [f32; 2],
    pub random_inverse: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Spec {
    /// `AdvancedMovement` `_moveType` 1.
    Trace { speed: f32 },
    Paracurve(ParacurveSpec),
}

#[derive(Deserialize)]
struct Table {
    projectiles: BTreeMap<String, serde_json::Map<String, serde_json::Value>>,
    #[serde(default)]
    operator_ranged_heal: BTreeMap<String, String>,
}

/// The projectile key of an operator's Default-mode RangedHeal
/// (data/projectile_movements.json `operator_ranged_heal`).
pub fn operator_ranged_heal(id: &str) -> Option<&'static str> {
    table().operator_ranged_heal.get(id).map(String::as_str)
}

#[derive(Deserialize)]
struct MapHeights {
    levels: BTreeMap<String, f32>,
}

/// Height of a placed Character above the map plane on a tile of
/// `height_type` (Character._BuildAtInternal L287: Tile.get_locateHeight;
/// MapGraphic.GetTileHeight: LOWLAND 0, HIGHLAND the scene's
/// `_mapSettings.highlandHeight`, data/map_heights.json). None when the
/// level's scene bundle was not available to the generator.
pub fn tile_height(level_id: &str, height_type: i64) -> Option<f32> {
    static M: OnceLock<MapHeights> = OnceLock::new();
    match height_type {
        0 => Some(0.0),
        1 => M.get_or_init(|| serde_json::from_str(crate::rule_data_str!("map_heights.json")).expect("data/map_heights.json"))
            .levels.get(&level_id.to_lowercase()).copied(),
        _ => None,
    }
}

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| serde_json::from_str(crate::rule_data_str!("projectile_movements.json")).expect("data/projectile_movements.json"))
}

/// The movement of projectile prefab `key` (data/projectile_movements.json,
/// scripts/m1_projectile_movements.py). Fields outside the ported subset
/// refuse with their name instead of being ignored.
pub fn spec(key: &str) -> Result<Spec, String> {
    let r = table().projectiles.get(key).ok_or_else(|| format!("{key}: projectile movement not in data/projectile_movements.json"))?;
    let class = r.get("class").and_then(|v| v.as_str()).unwrap_or("?");
    let num = |f: &str| r.get(f).and_then(|v| v.as_f64()).map(|v| v as f32);
    let flag = |f: &str| r.get(f).and_then(|v| v.as_i64()).unwrap_or(0) != 0;
    let need = |f: &str| num(f).ok_or_else(|| format!("{key}: {class}.{f} missing"));
    let refuse_set = |fs: &[&str]| -> Result<(), String> {
        for f in fs {
            if r.get(*f).is_some_and(|v| v.as_f64().is_some_and(|x| x != 0.0) || v.as_bool() == Some(true)) {
                return Err(format!("{key}: {class}.{f} Host pending"));
            }
        }
        Ok(())
    };
    match class {
        "AdvancedMovement" => {
            let mt = num("_moveType").unwrap_or(-1.0);
            if mt != 1.0 {
                return Err(format!("{key}: AdvancedMovement._moveType {mt} Host pending"));
            }
            refuse_set(&["_distance", "_delayToStart", "_delayAfterReached", "_onlyReachedInTime", "_useDynamicSpeed",
                "_addInertia", "_comeBack", "_flyToTargetLocationOnly", "_flyToPredefinedLocation"])?;
            if let Some(o) = r.get("_randomOffset").and_then(|v| v.as_object()) {
                if o.values().any(|v| v.as_f64().is_some_and(|x| x != 0.0)) {
                    return Err(format!("{key}: AdvancedMovement._randomOffset Host pending"));
                }
            }
            Ok(Spec::Trace { speed: need("_speed")? })
        }
        "ParacurveMovement" => {
            refuse_set(&["_delayAfterReached", "_comeBack", "_flyToTargetLocationOnly", "_flyToPredefinedLocation"])?;
            let range = r.get("_randomHeightRange").and_then(|v| v.as_object());
            let rv = |k: &str| range.and_then(|o| o.get(k)).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            Ok(Spec::Paracurve(ParacurveSpec {
                speed: need("_speed")?,
                raise_height: need("_raiseHeight")?,
                no_raise_threshold: need("_noRaiseHeightThreshold")?,
                inverse: flag("_inverseParacurve"),
                use_random_height: flag("_useRandomHeight"),
                random_height_range: [rv("x"), rv("y")],
                random_inverse: flag("_randomInverseParacurve"),
            }))
        }
        other => Err(format!("{key}: {other} Host pending")),
    }
}

/// `AdvancedMovement` `_moveType` 1.
#[derive(Clone, Copy, Debug)]
pub struct Trace {
    pub pos: V3,
    pub speed: f32,
}

impl Trace {
    pub fn new(start: V3, speed: f32) -> Self {
        Trace { pos: start, speed }
    }
    /// One `OnTick` (case 1, then commit, then DoCheckReached):
    /// true when the projectile reached `target` this tick.
    pub fn tick(&mut self, target: V3, dt: f32) -> bool {
        let d = [target[0] - self.pos[0], target[1] - self.pos[1], target[2] - self.pos[2]];
        let dist = len3(d);
        if dist <= self.speed * dt {
            self.pos = target;
        } else {
            let k = 1.0 / dist;
            let dir = [d[0] * k, d[1] * k, d[2] * k];
            for (i, c) in dir.iter().enumerate() {
                self.pos[i] += c * dt * self.speed;
            }
        }
        reached(target, self.pos)
    }
}

/// `ParacurveMovement`.
#[derive(Clone, Copy, Debug)]
pub struct Paracurve {
    pub pos: V3,
    pub speed: f32,
    pub gravity: f32,
    pub velocity_n: f32,
    pub reached_top: bool,
    pub inverse: bool,
}

impl Paracurve {
    /// `Init` (`m_speed = _speed`) + `OnInit`.
    /// `dice` / `range` are the battle random draws in the original order:
    /// `randomImp.Dice(0.5)` only for `_randomInverseParacurve`, then
    /// `randomImp.Range(x, y)` only for `_useRandomHeight`.
    /// `start_height` / `target_height`: the locatables' heights (see the
    /// module doc; a MountPoint's is `-mapPositionV3.z`).
    pub fn new(s: &ParacurveSpec, origin: V3, target: V3, start_height: f32, target_height: f32,
               dice: impl FnOnce() -> bool, range: impl FnOnce(f32, f32) -> f32) -> Self {
        let inverse = if s.random_inverse { dice() } else { s.inverse };
        let hdist = len2(target[0] - origin[0], target[1] - origin[1]);
        let mut h = if s.use_random_height { range(s.random_height_range[0], s.random_height_range[1]) } else { s.raise_height };
        if !gt(hdist, s.no_raise_threshold) {
            h = 0.0;
        }
        let mut drop = (start_height + h) - target_height;
        if drop < 0.0 {
            drop = 0.0;
        }
        let t = hdist / s.speed;
        let mut gravity = 0.0f32;
        if 0.05 <= t {
            let k = (drop * h).sqrt();
            let a = k + k + drop + h;
            gravity = (a + a) / (t * t);
        }
        let mut velocity_n = ((h + h) * gravity).sqrt();
        if inverse {
            velocity_n -= t * gravity;
            gravity = -gravity;
        }
        Paracurve { pos: origin, speed: s.speed, gravity, velocity_n, reached_top: false, inverse }
    }

    /// One `OnTick`: `_CalculateNextPosition`, commit,
    /// `m_velocityN -= dt * m_gravity`, then DoCheckReached.
    pub fn tick(&mut self, target: V3, dt: f32) -> bool {
        let (px, py, pz) = (self.pos[0], self.pos[1], self.pos[2]);
        let (hx, hy) = (target[0] - px, target[1] - py);
        let hd = len2(hx, hy);
        let (x, y) = if hd <= dt * self.speed {
            (target[0], target[1])
        } else {
            let k = 1.0 / hd;
            (hx * k * dt * self.speed + px, hy * k * dt * self.speed + py)
        };
        let mut z = pz + 0.0;
        if !self.reached_top {
            let top = if !self.inverse { self.velocity_n <= 0.0 } else { 0.0 <= self.velocity_n };
            if top {
                self.reached_top = true;
            }
        }
        if self.reached_top && (target[2] - z).abs() <= (dt * self.velocity_n).abs() {
            z = target[2];
        } else {
            z -= dt * self.velocity_n;
        }
        if self.reached_top {
            let rest = len2(target[0] - x, target[1] - y);
            let t = (rest / self.speed).max(0.01);
            let a = (target[2] - z) + t * self.velocity_n;
            self.gravity = (a + a) / (t * t);
        }
        self.pos = [x, y, z];
        self.velocity_n -= dt * self.gravity;
        reached_xy(target, self.pos)
    }
}

/// A projectile in flight.
#[derive(Clone, Copy, Debug)]
pub enum Flight {
    Trace(Trace),
    Paracurve(Paracurve),
}

impl Flight {
    /// The movement's OnInit from `origin` (the owner's mount point) at
    /// `target` (the trace target's mount point); heights are `-z`. None
    /// when the spec draws battle random numbers (`Battle::roll` is still a
    /// stub, A-9801).
    pub fn launch(spec: &Spec, origin: V3, target: V3) -> Option<Flight> {
        match spec {
            Spec::Trace { speed } => Some(Flight::Trace(Trace::new(origin, *speed))),
            Spec::Paracurve(s) if !s.random_inverse && !s.use_random_height => Some(Flight::Paracurve(
                Paracurve::new(s, origin, target, -origin[2], -target[2], || unreachable!(), |_, _| unreachable!()))),
            Spec::Paracurve(_) => None,
        }
    }
    pub fn tick(&mut self, target: V3, dt: f32) -> bool {
        match self { Flight::Trace(t) => t.tick(target, dt), Flight::Paracurve(p) => p.tick(target, dt) }
    }
    pub fn pos(&self) -> V3 {
        match self { Flight::Trace(t) => t.pos, Flight::Paracurve(p) => p.pos }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    const DT: f32 = 1.0 / 30.0;

    fn run_trace(dist: f32) -> usize {
        let mut t = Trace::new([0.0, 0.0, 0.0], 10.0);
        (1..=60).find(|_| t.tick([dist, 0.0, 0.0], DT)).unwrap()
    }

    #[test]
    fn movement_specs_come_from_the_prefab_table() {
        assert_eq!(spec("projectile_crossbow").unwrap(), Spec::Trace { speed: 10.0 });
        let Spec::Paracurve(p) = spec("projectile_ansel").unwrap() else { panic!("ansel is a ParacurveMovement") };
        assert_eq!((p.speed, p.raise_height, p.no_raise_threshold), (5.0, 0.3, 1.3));
        assert!(!p.inverse && !p.use_random_height && !p.random_inverse);
        assert!(spec("projectile_not_a_key").is_err());
        let harpoon = table().projectiles.iter().find(|(_, r)| r["class"] == "HarpoonMovement").map(|(k, _)| k.clone()).unwrap();
        assert!(spec(&harpoon).unwrap_err().contains("HarpoonMovement Host pending"));
    }

    #[test]
    fn trace_reaches_inside_the_check_distance_or_by_snapping() {
        // speed 10, dt 1/30: one step is 1/3 tile.
        assert_eq!(run_trace(1.05), 3, "0.05 left after 3 steps <= 0.1");
        assert_eq!(run_trace(1.2), 4, "0.2 left after 3 steps: the 4th snaps");
        assert_eq!(run_trace(0.3), 1, "inside one step: snap");
        // A target moving away keeps the projectile one step behind.
        let mut t = Trace::new([0.0, 0.0, 0.0], 10.0);
        let hit = (1..=60).find(|&k| t.tick([0.5 + 0.2 * k as f32 + 0.05 * k as f32, 0.0, 0.0], DT)).unwrap();
        assert_eq!(hit, 5, "0.167 left after 4 steps, 0.083 after the 5th");
    }

    #[test]
    fn a_paracurve_reaches_by_its_horizontal_distance() {
        // P3 c11-ardign (20261118-160956): enemy_1028_mocock's projectile
        // born 3375 at the highland Ansel (9,2); mapPositionV3 per tick
        // 3376..3383, hit at 3384 (c6-ardign has the same shot).
        let device = [(8.375200272, 3.513700008, -0.6032000184), (8.448200226, 3.363899946, -0.7592999935),
            (8.521300316, 3.214099884, -0.8779000044), (8.59430027, 3.06430006, -0.959100008),
            (8.667300224, 2.914499998, -1.002799988), (8.740400314, 2.764699936, -1.00909996),
            (8.813400269, 2.614900112, -0.9779000282), (8.886500359, 2.46510005, -0.8398000002)];
        let h = operator_hit("char_212_ansel", false, true).expect("ansel hit");
        let lift = tile_height("Obt/Main/level_main_02-01", 1).expect("main_02-01 highland");
        let target = [9.0 + h[0], 2.0 + h[1], h[2] - lift];
        let origin = [8.302200317, 3.663500071, -0.4097000062];
        let mut f = Flight::launch(&spec("projectile_mocock").unwrap(), origin, target).unwrap();
        let dt = 0.033_333_3_f32;
        for (i, &(x, y, z)) in device.iter().enumerate() {
            assert!(!f.tick(target, dt), "reached early at tick {}", i + 1);
            let p = f.pos();
            assert!((p[0] - x).abs() < 2e-4 && (p[1] - y).abs() < 2e-4 && (p[2] - z).abs() < 2e-3, "tick {}: {p:?} vs ({x}, {y}, {z})", i + 1);
        }
        assert!(f.tick(target, dt), "the 9th tick (frame 3384) reaches");
    }

    #[test]
    fn ansel_heal_flight_matches_the_device_trace() {
        // P3 trace 20261117-011511: projectile_tick mapPosition, frames 675..680
        // (uid 23), reached at 681. dt = FP(1/30) as float (the logged arg).
        let device = [(8.50949955, 2.301100016), (8.429499626, 2.447299957), (8.349499702, 2.593499899),
            (8.269499779, 2.739700079), (8.189499855, 2.885900021), (8.109499931, 3.032099962)];
        let m = operator_muzzle("char_212_ansel", false, true, "Attack", Some(11.0 / 30.0)).expect("ansel muzzle");
        let h = operator_hit("char_209_ardign", false, true).expect("ardign hit");
        // Ansel stands on the highland tile (9,2): the scene's highlandHeight.
        let lift = tile_height("Obt/Main/level_main_02-01", 1).expect("main_02-01 highland");
        assert_eq!(lift, 0.3);
        let origin = [9.0 + m[0], 2.0 + m[1], m[2] - lift];
        let target = [8.0 + h[0], 3.0 + h[1], h[2]];
        let mut f = Flight::launch(&spec("projectile_ansel").unwrap(), origin, target).unwrap();
        let dt = 0.033_333_3_f32;
        for (i, &(x, y)) in device.iter().enumerate() {
            assert!(!f.tick(target, dt), "reached early at tick {}", i + 1);
            let p = f.pos();
            assert!((p[0] - x).abs() < 1e-4 && (p[1] - y).abs() < 1e-4, "tick {}: {p:?} vs ({x}, {y})", i + 1);
        }
        assert!(f.tick(target, dt), "the 7th tick (frame 681) reaches");
    }

    #[test]
    fn andreana_bolt_from_the_highland_matches_the_device_trace() {
        // P3 trace 20261117-104449 (main_02-01): Andreana on the highland
        // tile (9,2) facing left creates the crossbow bolt at 511 at gopro
        // uid 16; projectile_tick mapPosition 512..514, the hit lands at 515.
        // The target is the gopro's snapshot position of the same frame.
        let gopro = [(7.668799877, 3.313800097), (7.690899849, 3.291199923), (7.712999821, 3.268599987),
            (7.735099792, 3.246000051)];
        let device = [(8.337499619, 2.492300034), (8.151200294, 2.760699987), (7.967000008, 3.029900074)];
        let m = operator_muzzle("char_211_adnach", false, true, "Attack", Some(10.0 / 30.0)).expect("adnach muzzle");
        let h = enemy_hit("enemy_1000_gopro", true).expect("gopro hit");
        let lift = tile_height("obt/main/level_main_02-01", 1).unwrap();
        let at = |i: usize| [gopro[i].0 + h[0], gopro[i].1 + h[1], h[2]];
        let origin = [9.0 + m[0], 2.0 + m[1], m[2] - lift];
        let mut f = Flight::launch(&spec("projectile_crossbow").unwrap(), origin, at(0)).unwrap();
        let dt = 0.033_333_3_f32;
        for (i, &(x, y)) in device.iter().enumerate() {
            assert!(!f.tick(at(i), dt), "reached early at tick {}", i + 1);
            let p = f.pos();
            assert!((p[0] - x).abs() < 2e-4 && (p[1] - y).abs() < 2e-4, "tick {}: {p:?} vs ({x}, {y})", i + 1);
        }
        assert!(f.tick(at(3), dt), "the 4th tick (frame 515) reaches");
    }

    /// A bolt from the highland tile (9,2) facing left at gopro uid 16 on
    /// main_02-01: per-tick positions within `tol`, reached on the next tick.
    fn highland_bolt(id: &str, proj: &str, clip_time: f32, tol: f32, gopro: &[(f32, f32)], device: &[(f32, f32)]) {
        let m = operator_muzzle(id, false, true, "Attack", Some(clip_time)).expect("muzzle");
        let h = enemy_hit("enemy_1000_gopro", true).expect("gopro hit");
        let lift = tile_height("obt/main/level_main_02-01", 1).unwrap();
        let at = |i: usize| [gopro[i].0 + h[0], gopro[i].1 + h[1], h[2]];
        let mut f = Flight::launch(&spec(proj).unwrap(), [9.0 + m[0], 2.0 + m[1], m[2] - lift], at(0)).unwrap();
        for (i, &(x, y)) in device.iter().enumerate() {
            assert!(!f.tick(at(i), 0.033_333_3), "{id}: reached early at tick {}", i + 1);
            let p = f.pos();
            assert!((p[0] - x).abs() < tol && (p[1] - y).abs() < tol, "{id} tick {}: {p:?} vs ({x}, {y})", i + 1);
        }
        assert!(f.tick(at(device.len()), 0.033_333_3), "{id}: reaches on tick {}", device.len() + 1);
    }

    #[test]
    fn ranged_bolts_leave_the_muzzle_bone_posed_at_the_strike_frame() {
        // P3 trace 20261117-110815: Kroos creates the bolt at 515, ticks
        // 516..518, hit at 519. Clip 0.9333 s, period 1.0 s: animScale
        // 1/0.9333, the strike waits 14 frames, so F_Muzzle is read at clip
        // time 14 / 30 / animScale = 0.43556 (the OnAttack event is 0.43333).
        highland_bolt("char_124_kroos", "projectile_crossbow", 14.0 / 30.0 * (0.933_333_3 / 1.0), 2e-4,
            &[(7.757199764, 3.223400116), (7.779300213, 3.200799942), (7.801400185, 3.178100109), (7.823500156, 3.155499935)],
            &[(8.203700066, 2.652800083), (8.037199974, 2.919800043), (7.875899792, 3.187200069)]);
        // P3 trace 20261117-114931: Orchid's Muzzle bone carries a translate
        // key in Attack (setup (0, -74.26) -> (285.8, 139.2) at 17/30 s);
        // created at 519, ticks 520..522, hit at 523.
        highland_bolt("char_278_orchid", "projectile_orchid", 18.0 / 30.0, 2e-4,
            &[(7.845600128, 3.1329), (7.8677001, 3.110300064), (7.889800072, 3.08769989), (7.911900043, 3.065000057)],
            &[(8.12349987, 2.446199894), (8.023799896, 2.756799936), (7.933400154, 3.069400072)]);
        // P3 trace 20261117-114343: Durin's F_Muzzle hangs under the transform
        // constraint TC_F_Weapon (m1_spine38_pose). Cast 501, strike 24
        // frames later (event 23/30 s, animScale 1): created at 525, ticks
        // 526..527, hit at 528.
        highland_bolt("char_501_durin", "projectile_magic_ball", 24.0 / 30.0, 2e-4,
            &[(7.9782, 2.9972), (8.0003, 2.9746), (8.0224, 2.9519)],
            &[(8.542099953, 2.809000015), (8.293299675, 2.945899963)]);
        // P3 trace 20261117-110815: Kroos S1 (MultiRangedAttack, _triggerDelta
        // 0.05). Cast 744; the first bolt at the strike 758 (clip 14 frames),
        // ticks 759..760, hit 761; the second at 760, two frames further into
        // the clip (16 / 30 / animScale), tick 761, hit 762. Each tick
        // chases the gopro's position of that tick's frame (759..762).
        highland_bolt("char_124_kroos", "projectile_crossbow", 14.0 / 30.0 * 0.933_333_3, 2e-4,
            &[(8.593999863, 2.888900042), (8.625499725, 2.891700029), (8.656999588, 2.894500017)],
            &[(8.468000412, 2.659100056), (8.583499908, 2.926800013)]);
        highland_bolt("char_124_kroos", "projectile_crossbow", 16.0 / 30.0 * 0.933_333_3, 2e-4,
            &[(8.656999588, 2.894500017), (8.688500404, 2.897599936)],
            &[(8.623900414, 2.83739996)]);
    }

    fn flat(speed: f32, raise: f32) -> ParacurveSpec {
        ParacurveSpec { speed, raise_height: raise, no_raise_threshold: 1.3, inverse: false, use_random_height: false,
            random_height_range: [0.0, 0.0], random_inverse: false }
    }

    #[test]
    fn paracurve_below_the_threshold_drops_straight_and_lands_with_the_horizontal_step() {
        // Ansel's numbers: speed 5, no raise inside 1.3 tiles. Start
        // height 0.256, target height 0.25: gravity only covers the drop.
        let s = flat(5.0, 0.3);
        let (o, tg) = ([0.0, 0.0, -0.256], [1.0, 0.0, -0.25]);
        let mut p = Paracurve::new(&s, o, tg, 0.256, 0.25, || unreachable!(), |_, _| unreachable!());
        assert_eq!(p.velocity_n, 0.0);
        let t = 1.0f32 / 5.0;
        assert!((p.gravity - 2.0 * 0.006 / (t * t)).abs() < 1e-4);
        let hit = (1..=60).find(|_| p.tick(tg, DT)).unwrap();
        // 1/6 tile per tick: 0.1667 left after 5 ticks, the 6th snaps.
        assert_eq!(hit, 6);
        assert!((p.pos[2] - tg[2]).abs() <= 1e-4, "lands on the target height: {:?}", p.pos);
    }

    #[test]
    fn paracurve_above_the_threshold_rises_by_the_raise_height_and_lands_on_time() {
        let s = flat(5.0, 0.3);
        let (o, tg) = ([0.0, 0.0, -0.25], [2.0, 0.0, -0.25]);
        let mut p = Paracurve::new(&s, o, tg, 0.25, 0.25, || unreachable!(), |_, _| unreachable!());
        assert!(p.velocity_n > 0.0);
        let mut top = f32::MAX;
        let hit = (1..=90).find(|_| { let r = p.tick(tg, DT); top = top.min(p.pos[2]); r }).unwrap();
        // 12 horizontal steps of 1/6. g = 15, v = 3: the position moves
        // before the velocity update, so six ticks to the apex climb
        // dt * (6 * 3 - 15 * dt * 15) = 0.35, not the continuous 0.3.
        assert_eq!(hit, 12);
        assert!((top - (-0.25 - 0.35)).abs() < 1e-3, "apex z {top}");
        assert!((p.pos[2] - tg[2]).abs() < REACH_DISTANCE);
        // MathUtil.GT keeps a 1e-5 margin: exactly at the threshold, no raise.
        let at = Paracurve::new(&s, [0.0; 3], [1.3, 0.0, 0.0], 0.0, 0.0, || unreachable!(), |_, _| unreachable!());
        assert_eq!(at.velocity_n, 0.0);
    }

    #[test]
    fn paracurve_draws_dice_before_range_and_inverse_flips_the_arc() {
        let mut s = flat(5.0, 0.3);
        s.random_inverse = true;
        s.use_random_height = true;
        s.random_height_range = [0.2, 0.6];
        let order = std::cell::RefCell::new(Vec::new());
        let p = Paracurve::new(&s, [0.0; 3], [2.0, 0.0, 0.0], 0.0, 0.0,
            || { order.borrow_mut().push("dice"); true },
            |a, b| { order.borrow_mut().push("range"); assert_eq!((a, b), (0.2, 0.6)); 0.4 });
        assert_eq!(*order.borrow(), ["dice", "range"]);
        assert!(p.inverse && p.gravity < 0.0);
        // h = 0.4, drop = 0.4, T = 2 / 5: g = 2 (2 sqrt(0.16) + 0.8) / 0.16 = 20,
        // v = sqrt(2 h g) = 4; inverse: v - T g = -4, gravity -20.
        assert!((p.gravity + 20.0).abs() < 1e-3 && (p.velocity_n + 4.0).abs() < 1e-3, "{p:?}");
    }
}
