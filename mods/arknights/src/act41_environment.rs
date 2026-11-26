//! PC rule-spec Act41SideManager and its gameplay executors.
//!
//! Source RVAs: manager 7b8290/7b84e0/7b8970/7b8bb0/7b8fa0/7b92c0;
//! InRangeTilesManager 7c0430..7c1310; view provider 788d50..789ea9;
//! tile-buff executor/listener 774fe0..775e30 / 786e50..787fc0.
//! Rendering, resources, pooling and audio are intentionally absent.
//! A Host error is propagated at the source call; it is never a visible tile,
//! empty range, successful registration or successful Buff application.
use crate::{data::Cell, fp::Fp, world::Uid};
use serde_json::Value;
use std::collections::BTreeMap;

pub const VIEW_BLOCK_TAG: &str = "HIT_RANGE_BLOCK_CHARACTER_VIEW";
pub const PROVIDER_ID: &str = "VIEW_HIT_RANGE_PROVIDER";
type Position = (Fp, Fp);

/// No source field defaults: compile the original component fields before Init.
#[derive(Clone, Debug)]
pub struct Config {
    pub interval: u32,
    pub buff_interval: i32,
    pub tile_radius: Fp,
    pub in_sight: String,
    pub out_of_sight: String,
    pub manager_tags: Vec<String>,
    pub provider_tags: Vec<String>,
    pub unviewed_buffs: Vec<String>,
    pub source_options: crate::level_globals::GlobalTarget,
    pub manager_options: crate::level_globals::GlobalTarget,
    pub buff_options: crate::level_globals::GlobalTarget,
    pub buffs: Vec<crate::buff::BuffSpec>,
}

fn field<'a>(v: &'a Value, k: &str) -> Result<&'a Value, String> {
    v.get(k)
        .ok_or_else(|| format!("Act41 original field {k} missing"))
}
fn text(v: &Value, k: &str) -> Result<String, String> {
    field(v, k)?
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("Act41 {k}: string missing"))
}
fn list(v: &Value, k: &str) -> Result<Vec<String>, String> {
    field(v, k)?
        .as_array()
        .ok_or_else(|| format!("Act41 {k}: array missing"))?
        .iter()
        .map(|s| {
            s.as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("Act41 {k}: string missing"))
        })
        .collect()
}
fn number(v: &Value, k: &str) -> Result<i64, String> {
    field(v, k)?
        .as_i64()
        .ok_or_else(|| format!("Act41 {k}: int missing"))
}
impl Config {
    /// Pass the three original `fields` objects. `interval_override` is the
    /// actual global Blackboard.GetIntOrDefault("times", authored)
    /// result, when a Rune supplied one; not a synthetic frame modulus.
    pub fn compile(
        manager: &Value,
        provider: &Value,
        buffer: &Value,
        source_index: i64,
        interval_override: Option<i32>,
    ) -> Result<Self, String> {
        let authored = number(manager, "_tickFrameCnt")?;
        let interval = match interval_override {
            Some(v) => v as u32,
            None => u32::try_from(authored)
                .map_err(|_| "Act41 _tickFrameCnt: uint missing".to_owned())?,
        };
        let buff_interval = i32::try_from(number(buffer, "_tickInterval")?)
            .map_err(|_| "Act41 _tickInterval: int32 overflow".to_owned())?;
        let radius = field(provider, "_tileViewRadius")?
            .as_f64()
            .filter(|r| r.is_finite())
            .ok_or("Act41 _tileViewRadius: original float missing")?;
        let in_sight = text(manager, "_inSight")?;
        let out_of_sight = text(manager, "_outOfSight")?;
        if text(buffer, "_attachStatus")? != in_sight
            || text(buffer, "_detachStatus")? != out_of_sight
        {
            return Err("Act41 executor status routing differs from manager: separate executor routing required".into());
        }
        let mut buffs = Vec::new();
        for raw in field(buffer, "_buffs")?
            .as_array()
            .ok_or("Act41 _buffs missing")?
        {
            // This is the supported original empty-template Buff branch.
            // Other templates need their own template Host, not a marker alias.
            if text(raw, "templateKey")? != "empty"
                || number(raw, "loadFromDB")? != 0
                || number(raw, "lifeTimeType")? != 2
                || !field(raw, "blackboard")?
                    .as_array()
                    .is_some_and(Vec::is_empty)
            {
                return Err(
                    "Act41 EnvEnableBuffToTargetsOnTile: nonempty/DB/timed Buff Host required"
                        .into(),
                );
            }
            let mut spec =
                crate::buff::spec_from_buff_table(raw, None, crate::buff::SourceKind::Tile)?;
            spec.native_ability_events_empty = true;
            // spec_from_buff_table's old bool-only reader does not accept
            // Unity's numeric serialized booleans; preserve these inputs here.
            let boolean = |k: &str| -> Result<bool, String> {
                match field(raw, k)? {
                    Value::Bool(v) => Ok(*v),
                    v if v.as_i64() == Some(0) => Ok(false),
                    v if v.as_i64() == Some(1) => Ok(true),
                    _ => Err(format!("Act41 Buff {k}: bool missing")),
                }
            };
            spec.refresh_when_stack_max = boolean("refreshRemainingTimeWhenStackMax")?;
            spec.clear_all_when_time_up = boolean("clearAllStackCntWhenTimeUp")?;
            spec.independent_source = boolean("independentCharacterSource")?;
            if boolean("disableOverride")? {
                spec.override_key.clear();
            }
            spec.max_valid_stack = i32::try_from(number(raw, "maxValidStackCnt")?)
                .map_err(|_| "Act41 maxValidStackCnt overflow")?;
            buffs.push(spec);
        }
        Ok(Self {
            interval,
            buff_interval,
            tile_radius: Fp::from_data(radius),
            in_sight,
            out_of_sight,
            manager_tags: list(manager, "_specialAllowedTag")?,
            provider_tags: list(provider, "_specialAllowedTag")?,
            unviewed_buffs: list(provider, "_specialUnviewedBuffKey")?,
            source_options: crate::level_globals::GlobalTarget::compile(
                field(provider, "_selectedSourceOptions")?,
                source_index,
                0,
            )?,
            manager_options: crate::level_globals::GlobalTarget::compile(
                field(manager, "_targetOptions")?,
                source_index,
                0,
            )?,
            buff_options: crate::level_globals::GlobalTarget::compile(
                field(buffer, "_targetOptions")?,
                source_index,
                0,
            )?,
            buffs,
        })
    }
}

/// Actual fields/getters supplied by the existing Unit/Tile/Buff runtime.
/// `display_tiles` is Map.TryGetTiles(GetRangeOfMode(currentMode)), followed
/// by ALL extraRangesToShow, before Entity.IsTargetInHitRange filtering.
/// Never substitute an attack selector's approximate radius for this input.
pub trait ReadHost {
    fn valid(&self, entity: Uid) -> Result<bool, String>;
    fn character(&self, entity: Uid) -> Result<bool, String>;
    fn current_mode(&self, entity: Uid) -> Result<i32, String>;
    fn verify(
        &self,
        options: &crate::level_globals::GlobalTarget,
        entity: Uid,
    ) -> Result<bool, String>;
    fn has_tag(&self, entity: Uid, tag: &str) -> Result<bool, String>;
    fn has_buff(&self, entity: Uid, key: &str) -> Result<bool, String>;
    fn position(&self, entity: Uid) -> Result<Position, String>;
    fn root_tile(&self, entity: Uid) -> Result<Option<usize>, String>;
    fn tile_position(&self, tile: usize) -> Result<Position, String>;
    fn tile_at(&self, cell: Cell) -> Result<Option<usize>, String>;
    fn entities_on_tile(&self, tile: usize) -> Result<Vec<Uid>, String>;
}
pub trait Host: ReadHost {
    fn display_tiles(&mut self, entity: Uid) -> Result<Vec<usize>, String>;
    fn is_target_in_hit_range(&mut self, source: Uid, target: HitTarget) -> Result<bool, String>;
    fn add_buff(
        &mut self,
        target: Uid,
        spec: &crate::buff::BuffSpec,
    ) -> Result<Option<u32>, String>;
    fn remove_buff(&mut self, target: Uid, instance: u32) -> Result<(), String>;
}

#[derive(Clone, Copy, Debug)]
pub enum HitTarget {
    /// Unit target, including a Unit whose root Tile is currently null.
    Unit(Uid),
    Tile(usize),
    /// _CheckHitRangeWithView2Block's Entity->Unit cast fails, then throws
    /// when the null Tile is consumed. Keep it distinct from an absent target.
    OtherEntity(Uid),
    Missing,
}

/// Native Entity.HitRangeManager+10 Dictionary<string,IHitRangeProvider>.
/// Missing Entity ctor is distinct from a constructed empty dictionary.
/// Register @750c70 preserves an existing NONNULL provider; Unregister
/// @750e20 removes the key; Reset @750da0 clears the existing dictionary.
#[derive(Clone, Debug, Default)]
pub struct ProviderRegistry {
    entities: BTreeMap<Uid, Vec<(String, Option<Provider>)>>,
}
#[derive(Clone, Debug)]
enum Provider {
    View(Config),
    Unsupported(String),
}
impl ProviderRegistry {
    /// Call exactly at native Entity ctor / HitRangeManager ctor, before Born.
    pub fn construct_entity(&mut self, e: Uid) -> Result<(), String> {
        if self.entities.contains_key(&e) {
            return Err(format!("HitRangeManager ctor repeated for {e}"));
        }
        self.entities.insert(e, Vec::new());
        Ok(())
    }
    fn dictionary(&mut self, e: Uid) -> Result<&mut Vec<(String, Option<Provider>)>, String> {
        self.entities
            .get_mut(&e)
            .ok_or_else(|| format!("Entity {e} HitRangeManager ctor Host missing"))
    }
    pub fn reset(&mut self, e: Uid) -> Result<(), String> {
        self.dictionary(e)?.clear();
        Ok(())
    }
    fn register(&mut self, e: Uid, id: String, p: Option<Provider>) -> Result<(), String> {
        let dict = self.dictionary(e)?;
        if let Some((_, old)) = dict.iter_mut().find(|(k, _)| *k == id) {
            if old.is_none() {
                *old = p;
            }
        } else {
            dict.push((id, p));
        }
        Ok(())
    }
    pub fn register_view(&mut self, e: Uid, config: Config) -> Result<(), String> {
        self.register(e, PROVIDER_ID.into(), Some(Provider::View(config)))
    }
    /// Preserve a real unimplemented registration as an error-bearing entry.
    /// The caller must propagate this error; later queries also refuse it.
    pub fn register_unsupported(
        &mut self,
        e: Uid,
        id: String,
        class: String,
    ) -> Result<(), String> {
        let why = format!("native IHitRangeProvider {class} implementation Host missing");
        self.register(e, id, Some(Provider::Unsupported(why.clone())))?;
        Err(why)
    }
    /// A source-proven null provider has native skip semantics during query.
    pub fn register_null(&mut self, e: Uid, id: String) -> Result<(), String> {
        self.register(e, id, None)
    }
    pub fn unregister(&mut self, e: Uid, id: &str) -> Result<(), String> {
        self.dictionary(e)?.retain(|(key, _)| key != id);
        Ok(())
    }
    pub fn constructed(&self, e: Uid) -> bool {
        self.entities.contains_key(&e)
    }
    fn query<H: ReadHost>(
        &self,
        h: &H,
        owner: Uid,
        source: Option<Uid>,
        target: HitTarget,
    ) -> Result<bool, String> {
        let dict = self
            .entities
            .get(&owner)
            .ok_or_else(|| format!("Entity {owner} HitRangeManager ctor Host missing"))?;
        for (_, provider) in dict {
            match provider {
                None => {}
                Some(Provider::Unsupported(why)) => return Err(why.clone()),
                Some(Provider::View(config)) => {
                    if !check_view_hit_range(config, h, source, target)? {
                        return Ok(false);
                    }
                }
            }
        }
        // This true is proven by native Dictionary enumeration completion.
        Ok(true)
    }
    /// Entity.IsTargetInHitRange(source): use SOURCE provider dictionary.
    /// Act41 InRangeTilesManager and TileSelector.ValidateTile call this.
    pub fn is_target_in<H: ReadHost>(
        &self,
        h: &H,
        source: Uid,
        target: HitTarget,
    ) -> Result<bool, String> {
        self.query(h, source, Some(source), target)
    }
    /// Entity.IsInHitRange(target): native overwrites option.target with self.
    /// TargetSelector.ValidateTarget invokes this on TARGET after map layers.
    pub fn is_in_hit_range<H: ReadHost>(
        &self,
        h: &H,
        target: Uid,
        source: Option<Uid>,
    ) -> Result<bool, String> {
        self.query(h, target, source, HitTarget::Unit(target))
    }
}

fn check_view_hit_range<H: ReadHost>(
    config: &Config,
    h: &H,
    source: Option<Uid>,
    target: HitTarget,
) -> Result<bool, String> {
    let Some(source) = source else {
        return Ok(true);
    };
    if !h.valid(source)? {
        return Ok(true);
    }
    if matches!(target, HitTarget::Missing) {
        return Ok(true);
    }
    if let HitTarget::Unit(e) | HitTarget::OtherEntity(e) = target {
        if !h.valid(e)? {
            return Ok(true);
        }
    }
    if !h.verify(&config.source_options, source)? {
        return Ok(true);
    }
    if one_tag(h, source, &config.provider_tags)? {
        return Ok(false);
    }
    for key in &config.unviewed_buffs {
        if h.has_buff(source, key)? {
            return Ok(false);
        }
    }
    let center = match target {
        HitTarget::Unit(e) => match h.root_tile(e)? {
            Some(tile) => h.tile_position(tile)?,
            None => return Ok(true),
        },
        HitTarget::Tile(tile) => h.tile_position(tile)?,
        HitTarget::OtherEntity(_) => {
            return Err("Act41 original target Entity->Unit cast null".into())
        }
        HitTarget::Missing => unreachable!(),
    };
    // Native passes TARGET ROOT TILE center, source position as gridCenter.
    let source_position = h.position(source)?;
    Ok(!grid_blocked(
        h,
        center,
        config.tile_radius,
        source_position,
    )?)
}

fn one_tag<H: ReadHost>(h: &H, e: Uid, tags: &[String]) -> Result<bool, String> {
    for tag in tags {
        if h.has_tag(e, tag)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Native FP.Sqrt @695d2b0 rounds the integer square root to nearest:
/// after both restoring-division passes, add one iff remainder > root.
/// This intentionally does not call the old floor-only Fp::sqrt helper.
pub fn native_sqrt(v: Fp) -> Result<Fp, String> {
    if v < Fp::ZERO {
        return Err("FP.Sqrt: negative original operand".into());
    }
    let n = (v.raw() as u128) << 32;
    let mut remaining = n;
    let mut root = 0u128;
    let mut bit = 1u128 << 126;
    while bit > remaining {
        bit >>= 2;
    }
    while bit != 0 {
        if remaining >= root + bit {
            remaining -= root + bit;
            root = (root >> 1) + bit;
        } else {
            root >>= 1;
        }
        bit >>= 2;
    }
    if remaining > root {
        root += 1;
    }
    i64::try_from(root)
        .map(Fp::from_raw)
        .map_err(|_| "FP.Sqrt original overflow".into())
}
fn magnitude(v: Position) -> Result<Fp, String> {
    native_sqrt(v.0.mul(v.0) + v.1.mul(v.1))
}
fn scale(v: Position, s: Fp) -> Position {
    (v.0.mul(s), v.1.mul(s))
}
fn normalize(v: Position) -> Result<Position, String> {
    let inverse = Fp::ONE
        .checked_div(magnitude(v)?)
        .ok_or("TSVector2.Normalize: original zero division")?;
    Ok(scale(v, inverse))
}
fn add(a: Position, b: Position) -> Position {
    (a.0 + b.0, a.1 + b.1)
}
fn sub(a: Position, b: Position) -> Position {
    (a.0 - b.0, a.1 - b.1)
}

/// GridPosition.FromVectorPosition @214cb40 crosses FP.AsFloat, then
/// MathUtil.RoundToInt @52eb60: exact halves to EVEN, including negative cells.
pub fn grid_of(v: Position) -> Result<Cell, String> {
    fn rounded(v: Fp) -> Result<i32, String> {
        let f = v.as_f32() as f64;
        // 52ebbf..52ebde / 52ec0b..52ec2e explicitly test fractional
        // +/-0.5, then the truncated integer's low bit before +/-1.
        let integral = f.trunc();
        let fraction = f - integral;
        let n = if fraction.abs() == 0.5 {
            if (integral as i64) & 1 == 0 {
                integral
            } else {
                integral + fraction.signum()
            }
        } else if f >= 0.0 {
            (f + 0.5).floor()
        } else {
            (f - 0.5).ceil()
        };
        if n < i32::MIN as f64 || n > i32::MAX as f64 {
            return Err("GridPosition.FromVectorPosition: int32 overflow".into());
        }
        Ok(n as i32)
    }
    Ok(Cell {
        row: rounded(v.1)?,
        col: rounded(v.0)?,
    })
}

/// _GetGridsOnLine @7892b0: sample at 0,.5, 1,... <= magnitude,
/// globally de-duplicate in insertion order; do not append a final endpoint.
pub fn grids_on_line(start: Position, end: Position, grids: &mut Vec<Cell>) -> Result<(), String> {
    let delta = sub(end, start);
    let distance = magnitude(delta)?;
    let direction = normalize(delta)?;
    let mut value = 0.0f32;
    while Fp::from_f32(value) <= distance {
        let grid = grid_of(add(start, scale(direction, Fp::from_f32(value))))?;
        if !grids.contains(&grid) {
            grids.push(grid);
        }
        let next = value + 0.5;
        if next == value {
            return Err("_GetGridsOnLine original float step overflow".into());
        }
        value = next;
    }
    Ok(())
}

/// _IsGridBlockedByView2Block @7895a0. The slightly unusual axis formula
/// below is literal: radius² / |delta|, then multiply the full delta.
/// The x64 arguments at789837..789939 establish both missing FastMul args.
pub fn grid_blocked<H: ReadHost>(
    h: &H,
    center: Position,
    radius: Fp,
    grid_center: Position,
) -> Result<bool, String> {
    let source_grid = grid_of(center)?;
    if grid_of(grid_center)? == source_grid {
        return Ok(false);
    }
    let delta = sub(grid_center, center);
    let radius_sq = radius.mul(radius);
    let a = radius_sq
        .checked_div(magnitude(delta)?)
        .ok_or("Act41 view axis division failed")?;
    let axis = add(center, scale(delta, a));
    let perpendicular = normalize((-delta.1, delta.0))?;
    let remain = radius_sq - a.mul(a);
    // MathUtil.LE(remain,0), not primitive <=: source logs and blocks.
    if crate::nodes::Cmp::Le.test_source(remain, Fp::ZERO, true) {
        return Ok(true);
    }
    let side = scale(perpendicular, native_sqrt(remain)?);
    let mut grids = Vec::new();
    grids_on_line(add(axis, side), grid_center, &mut grids)?;
    grids_on_line(sub(axis, side), grid_center, &mut grids)?;
    grids_on_line(center, grid_center, &mut grids)?;
    for grid in grids {
        let Some(tile) = h.tile_at(grid)? else {
            continue;
        };
        if grid == source_grid {
            continue;
        }
        for entity in h.entities_on_tile(tile)? {
            // 789ce7 invokes virtual slot101 CheckHasFilterTag(string).
            // metadata188af46d0 -> stringLiteral2c9d -> VIEW_BLOCK_TAG.
            // 0x65 is NOT an AbnormalFlag index.
            if h.valid(entity)? && h.has_tag(entity, VIEW_BLOCK_TAG)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

#[derive(Clone, Debug, Default)]
pub struct TileListener {
    pub tile: usize,
    /// Retains an empty list after detach/target-options failure, as native.
    pub targets: Vec<(Uid, Vec<Option<u32>>)>,
    pub attached: Vec<Uid>,
}
impl TileListener {
    fn ensure(&mut self, e: Uid) -> usize {
        if let Some(i) = self.targets.iter().position(|(u, _)| *u == e) {
            i
        } else {
            self.targets.push((e, Vec::new()));
            self.targets.len() - 1
        }
    }
    fn remove<H: Host>(&mut self, h: &mut H, e: Uid) -> Result<(), String> {
        let Some(i) = self.targets.iter().position(|(u, _)| *u == e) else {
            return Ok(());
        };
        for id in self.targets[i].1.clone().into_iter().flatten() {
            h.remove_buff(e, id)?;
        }
        self.targets[i].1.clear();
        self.attached.retain(|u| *u != e);
        Ok(())
    }
    fn add<H: Host>(&mut self, h: &mut H, c: &Config, e: Uid) -> Result<(), String> {
        let i = self.ensure(e);
        for buff in &c.buffs {
            self.targets[i].1.push(h.add_buff(e, buff)?);
        }
        // Even AddBuff returning a null ObjectPtr marks this target attached.
        if !self.attached.contains(&e) {
            self.attached.push(e);
        }
        Ok(())
    }
    /// SetEnabled(true) synchronously attaches to existing tile occupants.
    fn enable<H: Host>(&mut self, h: &mut H, c: &Config) -> Result<(), String> {
        for e in h.entities_on_tile(self.tile)? {
            if !h.valid(e)? {
                continue;
            }
            self.ensure(e);
            if h.verify(&c.buff_options, e)? {
                self.add(h, c, e)?;
            }
        }
        Ok(())
    }
    fn disable<H: Host>(&mut self, h: &mut H) -> Result<(), String> {
        for e in h.entities_on_tile(self.tile)? {
            if h.valid(e)? {
                self.remove(h, e)?;
            }
        }
        self.targets.clear();
        self.attached.clear();
        Ok(())
    }
    pub fn enter<H: Host>(&mut self, h: &mut H, c: &Config, e: Uid) -> Result<(), String> {
        self.ensure(e);
        self.remove(h, e)?;
        if h.verify(&c.buff_options, e)? {
            self.add(h, c, e)?;
        }
        Ok(())
    }
    pub fn leave<H: Host>(&mut self, h: &mut H, e: Uid) -> Result<(), String> {
        self.remove(h, e)?;
        self.targets.retain(|(u, _)| *u != e);
        Ok(())
    }
    fn tick<H: Host>(&mut self, h: &mut H, c: &Config) -> Result<(), String> {
        for e in self.targets.iter().map(|(e, _)| *e).collect::<Vec<_>>() {
            if !h.valid(e)? {
                continue;
            }
            // Source verifies twice; preserve calls and their short circuits.
            if !h.verify(&c.buff_options, e)? && self.attached.contains(&e) {
                self.remove(h, e)?;
                continue;
            }
            if h.verify(&c.buff_options, e)? && !self.attached.contains(&e) {
                self.add(h, c, e)?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct Act41Environment {
    pub config: Config,
    pub registered_providers: Vec<Uid>,
    pub mode_cache: Vec<(Uid, i32)>,
    pub dirty: Vec<Uid>,
    pub unit_tiles: Vec<(Uid, Vec<usize>)>,
    pub in_view: Vec<usize>,
    pub cached_in_view: Vec<usize>,
    pub listeners: Vec<TileListener>,
    pub last_updated_frame: u32,
    pub buff_ticker: Option<i32>,
}
impl Act41Environment {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            registered_providers: Vec::new(),
            mode_cache: Vec::new(),
            dirty: Vec::new(),
            unit_tiles: Vec::new(),
            in_view: Vec::new(),
            cached_in_view: Vec::new(),
            listeners: Vec::new(),
            last_updated_frame: 0,
            buff_ticker: None,
        }
    }
    pub fn is_valid_character<H: ReadHost>(&self, h: &H, e: Uid) -> Result<bool, String> {
        if !h.character(e)? {
            return Ok(false);
        }
        if one_tag(h, e, &self.config.manager_tags)? {
            return Ok(false);
        }
        h.verify(&self.config.manager_options, e)
    }
    /// UnitBornFinishManager born also registers the provider on ENEMIES;
    /// the provider internally filters `source_options`, never its owner.
    pub fn born<H: ReadHost>(&mut self, h: &H, e: Uid) -> Result<(), String> {
        if !self.registered_providers.contains(&e) {
            self.registered_providers.push(e);
        }
        if self.is_valid_character(h, e)? && !self.mode_cache.iter().any(|(u, _)| *u == e) {
            self.mode_cache.push((e, -1));
            self.unit_tiles.push((e, Vec::new()));
            self.mark_dirty(e);
        }
        Ok(())
    }
    /// GlobalEnvSystem event fan-out in authored component order: register
    /// executor first, then Act41SideManager. Entity ctor must precede this.
    pub fn born_with_registry<H: ReadHost>(
        &mut self,
        h: &H,
        registry: &mut ProviderRegistry,
        e: Uid,
    ) -> Result<(), String> {
        registry.register_view(e, self.config.clone())?;
        self.born(h, e)
    }
    pub fn finish_with_registry(
        &mut self,
        registry: &mut ProviderRegistry,
        e: Uid,
    ) -> Result<(), String> {
        registry.unregister(e, PROVIDER_ID)?;
        self.finish(e);
        Ok(())
    }
    pub fn finish(&mut self, e: Uid) {
        self.registered_providers.retain(|u| *u != e);
        self.mode_cache.retain(|(u, _)| *u != e);
        self.unit_tiles.retain(|(u, _)| *u != e);
        self.dirty.retain(|u| *u != e);
    }
    /// Range/direction callbacks reach manager._MarkDirty only for cached units.
    pub fn mark_dirty(&mut self, e: Uid) {
        if self.unit_tiles.iter().any(|(u, _)| *u == e) && !self.dirty.contains(&e) {
            self.dirty.push(e);
        }
    }
    /// Call from a registered provider in both Entity.IsTargetInHitRange and
    /// Entity.IsInHitRange; caller ANDs this with every other provider.
    pub fn check_hit_range<H: ReadHost>(
        &self,
        h: &H,
        source: Option<Uid>,
        target: HitTarget,
    ) -> Result<bool, String> {
        check_view_hit_range(&self.config, h, source, target)
    }

    fn append_tiles<H: Host>(&self, h: &mut H, e: Uid) -> Result<Vec<usize>, String> {
        let mut out = Vec::new();
        for tile in h.display_tiles(e)? {
            let target = HitTarget::Tile(tile);
            if h.is_target_in_hit_range(e, target)? && !out.contains(&tile) {
                out.push(tile);
            }
        }
        Ok(out)
    }
    /// OnTick: modes first, then the interval guard, per-unit caches, then
    /// tile set differences (out before in). No dirty clear exists in7c09e0.
    pub fn tick_manager<H: Host>(&mut self, h: &mut H, frame: u32) -> Result<bool, String> {
        for i in 0..self.mode_cache.len() {
            let (e, old) = self.mode_cache[i];
            if !h.valid(e)? {
                continue;
            }
            let mode = h.current_mode(e)?;
            if mode != old {
                self.mode_cache[i].1 = mode;
                self.mark_dirty(e);
            }
        }
        if self.last_updated_frame.wrapping_add(self.config.interval) > frame {
            return Ok(false);
        }
        self.last_updated_frame = frame;
        for &e in &self.dirty {
            if h.valid(e)? && !self.unit_tiles.iter().any(|(u, _)| *u == e) {
                self.unit_tiles.push((e, Vec::new()));
            }
        }
        self.in_view.clear();
        for i in 0..self.unit_tiles.len() {
            let e = self.unit_tiles[i].0;
            if !h.valid(e)? {
                continue;
            }
            if self.dirty.contains(&e) {
                self.unit_tiles[i].1 = self.append_tiles(h, e)?;
            }
            for &tile in &self.unit_tiles[i].1 {
                if !self.in_view.contains(&tile) {
                    self.in_view.push(tile);
                }
            }
        }
        if self.in_view.len() == self.cached_in_view.len()
            && self.in_view.iter().all(|t| self.cached_in_view.contains(t))
        {
            return Ok(true);
        }
        for tile in self.cached_in_view.clone() {
            if !self.in_view.contains(&tile) {
                if let Some(i) = self.listeners.iter().position(|l| l.tile == tile) {
                    self.listeners[i].disable(h)?;
                    self.listeners.remove(i);
                }
            }
        }
        for &tile in &self.in_view {
            if !self.cached_in_view.contains(&tile)
                && !self.listeners.iter().any(|l| l.tile == tile)
            {
                let mut listener = TileListener {
                    tile,
                    ..Default::default()
                };
                listener.enable(h, &self.config)?;
                self.listeners.push(listener);
            }
        }
        self.cached_in_view = self.in_view.clone();
        Ok(true)
    }
    /// EnvEnableBuffToTargetsOnTile uses its own lazy PeriodicTicker(period,
    /// false), starting on the FIRST tick with any listener, not fixedFrame%N.
    pub fn tick_buffs<H: Host>(&mut self, h: &mut H) -> Result<(), String> {
        if self.config.buff_interval < 1 || self.listeners.is_empty() {
            return Ok(());
        }
        let left = self.buff_ticker.get_or_insert(0);
        if *left > 0 {
            *left = left.wrapping_sub(1);
        }
        if *left != 0 {
            return Ok(());
        }
        *left = self.config.buff_interval;
        for listener in &mut self.listeners {
            listener.tick(h, &self.config)?;
        }
        Ok(())
    }
    /// Native tile listeners are synchronous; call these at the actual tile
    /// enter/leave boundary, including births/deaths, not only manager ticks.
    pub fn tile_enter<H: Host>(&mut self, h: &mut H, tile: usize, e: Uid) -> Result<(), String> {
        if let Some(listener) = self.listeners.iter_mut().find(|l| l.tile == tile) {
            listener.enter(h, &self.config, e)?;
        }
        Ok(())
    }
    pub fn tile_leave<H: Host>(&mut self, h: &mut H, tile: usize, e: Uid) -> Result<(), String> {
        if let Some(listener) = self.listeners.iter_mut().find(|l| l.tile == tile) {
            listener.leave(h, e)?;
        }
        Ok(())
    }
    pub fn destroy<H: Host>(&mut self, h: &mut H) -> Result<(), String> {
        for listener in &mut self.listeners {
            listener.disable(h)?;
        }
        self.listeners.clear();
        self.registered_providers.clear();
        Ok(())
    }
    pub fn unregister_all(&self, registry: &mut ProviderRegistry) -> Result<(), String> {
        for &entity in &self.registered_providers {
            registry.unregister(entity, PROVIDER_ID)?;
        }
        Ok(())
    }
}

/// Concrete game adapter over actual UnitMode fields and ordered Tile membership.
pub struct BattleHost<'a, S: crate::event::Sink> {
    pub battle: &'a mut crate::battle::Battle<S>,
    /// Entity.HitRangeManager dictionaries, created by actual Entity ctor.
    pub registry: &'a ProviderRegistry,
}
pub struct BattleReader<'a, S: crate::event::Sink> {
    pub battle: &'a crate::battle::Battle<S>,
}

impl<S: crate::event::Sink> crate::battle::Battle<S> {
    /// Read-only TargetSelector.ValidateTarget's target.IsInHitRange branch.
    /// The integration wrapper may bind `registry` to the Battle field; keeping
    /// it explicit here avoids inventing or silently initializing that field.
    pub(crate) fn act41_target_in_hit_range(
        &self,
        registry: &ProviderRegistry,
        owner: Uid,
        target: Uid,
    ) -> Result<bool, String> {
        registry.is_in_hit_range(&BattleReader { battle: self }, target, Some(owner))
    }
    /// Source-side query used by TileSelector/Map range visual validation.
    pub(crate) fn act41_source_hit_range(
        &self,
        registry: &ProviderRegistry,
        owner: Uid,
        target: HitTarget,
    ) -> Result<bool, String> {
        registry.is_target_in(&BattleReader { battle: self }, owner, target)
    }
}
impl<S: crate::event::Sink> ReadHost for BattleReader<'_, S> {
    fn valid(&self, e: Uid) -> Result<bool, String> {
        self.battle.unit_is_valid(e)
    }
    fn character(&self, e: Uid) -> Result<bool, String> {
        Ok(self
            .battle
            .world
            .unit_meta
            .get(e as usize)
            .ok_or("Act41 Character cast: allocation missing")?
            .actual_character)
    }
    fn current_mode(&self, e: Uid) -> Result<i32, String> {
        let c = self
            .battle
            .world
            .comp
            .get(e as usize)
            .and_then(Option::as_ref)
            .ok_or("Act41 Unit.currentMode missing")?;
        if !c.mode_known {
            return Err("Act41 Unit.currentMode unknown".into());
        }
        Ok(if c.mode_present {
            i32::from(c.mode)
        } else {
            -1
        })
    }
    fn verify(&self, o: &crate::level_globals::GlobalTarget, e: Uid) -> Result<bool, String> {
        o.verify(self.battle, e)
    }
    fn has_tag(&self, e: Uid, t: &str) -> Result<bool, String> {
        Ok(self
            .battle
            .world
            .unit_meta
            .get(e as usize)
            .ok_or("Act41 filter tag allocation missing")?
            .filter_tags
            .iter()
            .any(|s| s == t))
    }
    fn has_buff(&self, e: Uid, k: &str) -> Result<bool, String> {
        Ok(self.battle.buffs.contains_enabled(e, k, None))
    }
    fn position(&self, e: Uid) -> Result<Position, String> {
        let position = self
            .battle
            .world
            .pos
            .get(e as usize)
            .copied()
            .ok_or("Act41 mapPosition allocation missing")?;
        // _CheckHitRangeWithView2Block reads VisualObject.mapPosition
        // (Unity Vector2), then TSVector2.op_Implicit(float2).
        Ok((
            Fp::from_f32(position.0.as_f32()),
            Fp::from_f32(position.1.as_f32()),
        ))
    }
    fn root_tile(&self, e: Uid) -> Result<Option<usize>, String> {
        self.battle
            .environments
            .entities
            .entities
            .get(&e)
            .map(|r| r.tile)
            .ok_or_else(|| format!("Act41 native root tile record {e} missing"))
    }
    fn tile_position(&self, t: usize) -> Result<Position, String> {
        if t >= self.battle.level.tiles.len() {
            return Err("Act41 Tile allocation missing".into());
        }
        let w = self.battle.level.width as usize;
        Ok((Fp::from_int((t % w) as i64), Fp::from_int((t / w) as i64)))
    }
    fn tile_at(&self, c: Cell) -> Result<Option<usize>, String> {
        Ok(self
            .battle
            .level
            .tile(c)
            .map(|_| (c.row * self.battle.level.width + c.col) as usize))
    }
    fn entities_on_tile(&self, t: usize) -> Result<Vec<Uid>, String> {
        if t >= self.battle.level.tiles.len() {
            return Err("Act41 Tile.GetEntities allocation missing".into());
        }
        Ok(self
            .battle
            .environments
            .entities
            .on_tile
            .get(&t)
            .cloned()
            .unwrap_or_default())
    }
}
impl<S: crate::event::Sink> ReadHost for BattleHost<'_, S> {
    fn valid(&self, e: Uid) -> Result<bool, String> {
        BattleReader {
            battle: self.battle,
        }
        .valid(e)
    }
    fn character(&self, e: Uid) -> Result<bool, String> {
        BattleReader {
            battle: self.battle,
        }
        .character(e)
    }
    fn current_mode(&self, e: Uid) -> Result<i32, String> {
        BattleReader {
            battle: self.battle,
        }
        .current_mode(e)
    }
    fn verify(&self, o: &crate::level_globals::GlobalTarget, e: Uid) -> Result<bool, String> {
        BattleReader {
            battle: self.battle,
        }
        .verify(o, e)
    }
    fn has_tag(&self, e: Uid, t: &str) -> Result<bool, String> {
        BattleReader {
            battle: self.battle,
        }
        .has_tag(e, t)
    }
    fn has_buff(&self, e: Uid, k: &str) -> Result<bool, String> {
        BattleReader {
            battle: self.battle,
        }
        .has_buff(e, k)
    }
    fn position(&self, e: Uid) -> Result<Position, String> {
        BattleReader {
            battle: self.battle,
        }
        .position(e)
    }
    fn root_tile(&self, e: Uid) -> Result<Option<usize>, String> {
        BattleReader {
            battle: self.battle,
        }
        .root_tile(e)
    }
    fn tile_position(&self, t: usize) -> Result<Position, String> {
        BattleReader {
            battle: self.battle,
        }
        .tile_position(t)
    }
    fn tile_at(&self, c: Cell) -> Result<Option<usize>, String> {
        BattleReader {
            battle: self.battle,
        }
        .tile_at(c)
    }
    fn entities_on_tile(&self, t: usize) -> Result<Vec<Uid>, String> {
        BattleReader {
            battle: self.battle,
        }
        .entities_on_tile(t)
    }
}
impl<S: crate::event::Sink> Host for BattleHost<'_, S> {
    fn display_tiles(&mut self, e: Uid) -> Result<Vec<usize>, String> {
        self.battle.native_act41_display_tiles(e)
    }
    fn is_target_in_hit_range(&mut self, e: Uid, t: HitTarget) -> Result<bool, String> {
        let registry = self.registry;
        registry.is_target_in(self, e, t)
    }
    fn add_buff(&mut self, e: Uid, s: &crate::buff::BuffSpec) -> Result<Option<u32>, String> {
        let spec = self.battle.buffs.register(s.clone());
        let before = self.battle.node_refusal_epoch;
        let result = self.battle.add_buff(spec, e, None);
        if self.battle.node_refusal_epoch != before {
            return Err("Act41 native AddBuff callback refused".into());
        }
        Ok(result)
    }
    fn remove_buff(&mut self, _e: Uid, id: u32) -> Result<(), String> {
        if self
            .battle
            .buffs
            .insts
            .get(id as usize)
            .is_some_and(|i| !i.finished)
        {
            self.battle.remove_buff(id, "Act41 tile listener detach");
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn original_sqrt_rounding_and_negative_grid_boundary() {
        assert_eq!(native_sqrt(Fp::from_int(2)).unwrap().raw(), 6_074_001_000);
        assert_eq!(native_sqrt(Fp::from_raw(1)).unwrap().raw(), 65_536);
        assert!(native_sqrt(Fp::from_raw(-1)).is_err());
        assert_eq!(
            grid_of((Fp::from_f32(-0.5), Fp::from_f32(0.5))).unwrap(),
            Cell { row: 0, col: 0 }
        );
        assert_eq!(
            grid_of((Fp::from_f32(-1.5), Fp::from_f32(1.5))).unwrap(),
            Cell { row: 2, col: -2 }
        );
    }
    #[test]
    fn line_half_steps_deduplicate_without_synthetic_endpoint() {
        let mut cells = Vec::new();
        grids_on_line(
            (Fp::ZERO, Fp::ZERO),
            (Fp::from_f32(1.2), Fp::ZERO),
            &mut cells,
        )
        .unwrap();
        assert_eq!(
            cells,
            vec![Cell { row: 0, col: 0 }, Cell { row: 0, col: 1 }]
        );
        grids_on_line((Fp::ZERO, Fp::ZERO), (Fp::ONE, Fp::ZERO), &mut cells).unwrap();
        assert_eq!(cells.len(), 2);
    }
    struct TestHost {
        tiles: Vec<usize>,
        occupants: BTreeMap<usize, Vec<Uid>>,
        tags: BTreeMap<Uid, Vec<String>>,
        roots: BTreeMap<Uid, usize>,
        adds: Vec<Uid>,
        removes: Vec<(Uid, u32)>,
        queries: usize,
    }
    impl TestHost {
        fn new() -> Self {
            Self {
                tiles: vec![0, 1, 2, 3],
                occupants: BTreeMap::from([(0, vec![0]), (3, vec![1])]),
                tags: BTreeMap::new(),
                roots: BTreeMap::from([(0, 0), (1, 3)]),
                adds: Vec::new(),
                removes: Vec::new(),
                queries: 0,
            }
        }
    }
    impl ReadHost for TestHost {
        fn valid(&self, _: Uid) -> Result<bool, String> {
            Ok(true)
        }
        fn character(&self, e: Uid) -> Result<bool, String> {
            Ok(e == 0)
        }
        fn current_mode(&self, _: Uid) -> Result<i32, String> {
            Ok(0)
        }
        fn verify(&self, o: &crate::level_globals::GlobalTarget, e: Uid) -> Result<bool, String> {
            Ok(o.side_mask & if e == 0 { 1 } else { 2 } != 0)
        }
        fn has_tag(&self, e: Uid, t: &str) -> Result<bool, String> {
            Ok(self
                .tags
                .get(&e)
                .is_some_and(|tags| tags.iter().any(|s| s == t)))
        }
        fn has_buff(&self, _: Uid, _: &str) -> Result<bool, String> {
            Ok(false)
        }
        fn position(&self, e: Uid) -> Result<Position, String> {
            Ok((Fp::from_int(if e == 0 { 0 } else { 3 }), Fp::ZERO))
        }
        fn root_tile(&self, e: Uid) -> Result<Option<usize>, String> {
            Ok(self.roots.get(&e).copied())
        }
        fn tile_position(&self, t: usize) -> Result<Position, String> {
            Ok((Fp::from_int(t as i64), Fp::ZERO))
        }
        fn tile_at(&self, c: Cell) -> Result<Option<usize>, String> {
            Ok((c.row == 0 && (0..5).contains(&c.col)).then_some(c.col as usize))
        }
        fn entities_on_tile(&self, t: usize) -> Result<Vec<Uid>, String> {
            Ok(self.occupants.get(&t).cloned().unwrap_or_default())
        }
    }
    impl Host for TestHost {
        fn display_tiles(&mut self, _: Uid) -> Result<Vec<usize>, String> {
            self.queries += 1;
            Ok(self.tiles.clone())
        }
        fn is_target_in_hit_range(
            &mut self,
            source: Uid,
            target: HitTarget,
        ) -> Result<bool, String> {
            let mut registry = ProviderRegistry::default();
            registry.construct_entity(source)?;
            registry.register_view(source, config())?;
            registry.is_target_in(self, source, target)
        }
        fn add_buff(&mut self, e: Uid, _: &crate::buff::BuffSpec) -> Result<Option<u32>, String> {
            self.adds.push(e);
            Ok(Some(self.adds.len() as u32))
        }
        fn remove_buff(&mut self, e: Uid, id: u32) -> Result<(), String> {
            self.removes.push((e, id));
            Ok(())
        }
    }
    fn config() -> Config {
        let raw: Value =
            serde_json::from_str(crate::rule_data_str!("env_system_assets.json")).unwrap();
        let comps = raw["entities"]["env_026_act41side"]["components"]
            .as_array()
            .unwrap();
        let at = |k: &str| &comps.iter().find(|c| c["class"] == k).unwrap()["fields"];
        Config::compile(
            at("Act41SideManager"),
            at("EnvRegisterViewHitRange"),
            at("EnvEnableBuffToTargetsOnTile"),
            0,
            None,
        )
        .unwrap()
    }
    #[test]
    fn native_tag_blocks_lines_but_the_target_root_tile_is_excluded() {
        let mut h = TestHost::new();
        h.tags.insert(2, vec![VIEW_BLOCK_TAG.into()]);
        h.occupants.insert(1, vec![2]);
        let r = Fp::from_f32(0.2);
        assert!(
            grid_blocked(&mut h, (Fp::ZERO, Fp::ZERO), r, (Fp::from_int(3), Fp::ZERO)).unwrap()
        );
        h.occupants.remove(&1);
        h.occupants.insert(0, vec![0, 2]);
        assert!(
            !grid_blocked(&mut h, (Fp::ZERO, Fp::ZERO), r, (Fp::from_int(3), Fp::ZERO)).unwrap()
        );
    }
    #[test]
    fn source_interval_cached_dirty_and_synchronous_tile_buff_events() {
        let mut e = Act41Environment::new(config());
        let mut h = TestHost::new();
        e.born(&mut h, 0).unwrap();
        e.born(&mut h, 1).unwrap();
        assert!(!e.tick_manager(&mut h, 2).unwrap());
        assert_eq!(h.queries, 0);
        assert!(e.tick_manager(&mut h, 3).unwrap());
        assert_eq!(h.adds, vec![1]);
        e.tick_buffs(&mut h).unwrap();
        assert_eq!(h.adds, vec![1]);
        assert_eq!(e.dirty, vec![0]); // Original Tick never clears it.
        assert!(!e.tick_manager(&mut h, 4).unwrap());
        assert!(e.tick_manager(&mut h, 7).unwrap());
        assert_eq!(h.queries, 2);
        assert!(!e.tick_manager(&mut h, 9).unwrap()); // 7+3, not frame%3.
        e.tile_leave(&mut h, 3, 1).unwrap();
        assert_eq!(h.removes, vec![(1, 1)]);
        e.tile_enter(&mut h, 3, 1).unwrap();
        assert_eq!(h.adds, vec![1, 1]);
        e.finish(0);
        assert!(e.mode_cache.is_empty());
        assert!(e.dirty.is_empty());
    }
    #[test]
    fn provider_uses_target_root_and_keeps_missing_host_as_error() {
        let e = Act41Environment::new(config());
        let mut h = TestHost::new();
        h.roots.remove(&1);
        assert!(e
            .check_hit_range(&mut h, Some(0), HitTarget::Unit(1))
            .unwrap());
        assert!(e
            .check_hit_range(&mut h, Some(0), HitTarget::OtherEntity(1))
            .is_err());
        assert!(e
            .check_hit_range(&mut h, None, HitTarget::OtherEntity(1))
            .unwrap());
        h.tags.insert(0, vec![VIEW_BLOCK_TAG.into()]);
        assert!(!e.is_valid_character(&mut h, 0).unwrap());
        assert!(!e
            .check_hit_range(&mut h, Some(0), HitTarget::Tile(1))
            .unwrap());
    }
    #[test]
    fn registry_proves_empty_ctor_and_preserves_nonnull_registration() {
        let h = TestHost::new();
        let mut registry = ProviderRegistry::default();
        assert!(registry.is_in_hit_range(&h, 1, Some(0)).is_err());
        registry.construct_entity(1).unwrap();
        assert!(registry.is_in_hit_range(&h, 1, Some(0)).unwrap());
        registry.register_null(1, PROVIDER_ID.into()).unwrap();
        registry.register_view(1, config()).unwrap();
        // A repeated nonnull registration is ignored by original Register.
        registry.register_null(1, PROVIDER_ID.into()).unwrap();
        assert!(registry.is_in_hit_range(&h, 1, Some(0)).unwrap());
        registry
            .register_unsupported(1, "other".into(), "UnreadProvider".into())
            .unwrap_err();
        assert!(registry.is_in_hit_range(&h, 1, Some(0)).is_err());
        registry.unregister(1, "other").unwrap();
        registry.reset(1).unwrap();
        assert!(registry.is_in_hit_range(&h, 1, Some(0)).unwrap());
    }
}
