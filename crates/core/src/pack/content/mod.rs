//! Content packs: loading, validation and compilation of definitions.
//!
//! A pack is supplied as a map from relative file paths to file contents so the
//! library needs no file system access. See `docs/CONTENT_FORMAT.md`.

pub mod model;

use crate::fp::Fp;
use crate::pack::map::{build_route, Dir, Grid, RoutePath};
use model::*;
use serde::de::DeserializeOwned;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Simulation rate: ticks per simulated second.
pub const TICKS_PER_SECOND: i32 = 30;

/// Converts seconds to ticks, rounding to the nearest tick (never negative).
pub fn secs_to_ticks(s: Fp) -> u32 {
    (s.mul(Fp::from_int(TICKS_PER_SECOND as i64)).round_int() as i32).max(0) as u32
}

/// All problems found while loading a pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentError {
    /// Human readable problem descriptions, each starting with a file or
    /// definition context.
    pub problems: Vec<String>,
}

impl fmt::Display for ContentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "content pack has {} problem(s):", self.problems.len())?;
        for p in &self.problems {
            writeln!(f, "  - {p}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ContentError {}

/// An entry of the precomputed spawn schedule of a level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleKind {
    /// A wave begins.
    WaveStart {
        /// Wave index.
        wave: usize,
    },
    /// One enemy of a spawn action is due.
    Spawn {
        /// Wave index.
        wave: usize,
        /// Fragment index.
        fragment: usize,
        /// Action index.
        action: usize,
    },
}

/// A scheduled item with its due tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scheduled {
    /// Tick at which the item is due.
    pub tick: u32,
    /// What happens.
    pub kind: ScheduleKind,
}

/// A level together with everything derived from it at load time.
#[derive(Clone, Debug)]
pub struct Level {
    /// The raw definition.
    pub def: LevelDef,
    /// Tile kind grid.
    pub grid: Grid,
    /// Walkability per cell.
    pub walkable: Vec<bool>,
    /// Route geometry, ordered like `route_ids`.
    pub routes: Vec<RoutePath>,
    /// Route ids in sorted order.
    pub route_ids: Vec<Id>,
    /// Sorted spawn schedule.
    pub schedule: Vec<Scheduled>,
}

/// Range pattern of a unit pre-rotated for the four facings.
#[derive(Clone, Debug)]
pub struct UnitRange {
    /// Offsets per [`Dir`] index (right, down, left, up).
    pub by_dir: [Vec<(i32, i32)>; 4],
}

/// A loaded, validated and compiled content pack.
#[derive(Clone, Debug)]
pub struct ContentPack {
    /// Manifest.
    pub manifest: Manifest,
    /// Tile definitions.
    pub tiles: Vec<TileDef>,
    /// Enemy definitions.
    pub enemies: Vec<EnemyDef>,
    /// Unit definitions.
    pub units: Vec<UnitDef>,
    /// Skill definitions.
    pub skills: Vec<SkillDef>,
    /// Buff definitions.
    pub buffs: Vec<BuffDef>,
    /// Levels.
    pub levels: Vec<Level>,
    /// Pre-rotated unit ranges, parallel to `units`.
    pub unit_ranges: Vec<UnitRange>,
    tile_ix: BTreeMap<Id, usize>,
    enemy_ix: BTreeMap<Id, usize>,
    unit_ix: BTreeMap<Id, usize>,
    skill_ix: BTreeMap<Id, usize>,
    buff_ix: BTreeMap<Id, usize>,
    level_ix: BTreeMap<Id, usize>,
    custom_effects: BTreeSet<String>,
    custom_behaviors: BTreeSet<String>,
}

fn normalize(path: &str) -> String {
    let p = path.replace('\\', "/");
    p.trim_start_matches("./").to_string()
}

fn parse_many<T: DeserializeOwned>(
    files: &BTreeMap<String, String>,
    category: &str,
    problems: &mut Vec<String>,
) -> Vec<T> {
    let single = format!("{category}.json");
    let prefix = format!("{category}/");
    let mut out = Vec::new();
    for (path, text) in files {
        if *path != single && !(path.starts_with(&prefix) && path.ends_with(".json")) {
            continue;
        }
        let value: serde_json::Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(e) => {
                problems.push(format!("{path}: invalid JSON: {e}"));
                continue;
            }
        };
        let items = match value {
            serde_json::Value::Array(a) => a,
            other => vec![other],
        };
        for (i, item) in items.into_iter().enumerate() {
            match serde_json::from_value::<T>(item) {
                Ok(t) => out.push(t),
                Err(e) => problems.push(format!("{path}[{i}]: {e}")),
            }
        }
    }
    out
}

fn index_by_id<T>(
    items: &[T],
    id: impl Fn(&T) -> &str,
    what: &str,
    problems: &mut Vec<String>,
) -> BTreeMap<Id, usize> {
    let mut m = BTreeMap::new();
    for (i, it) in items.iter().enumerate() {
        if m.insert(id(it).to_string(), i).is_some() {
            problems.push(format!("duplicate {what} id `{}`", id(it)));
        }
        if id(it).is_empty() {
            problems.push(format!("{what} #{i} has an empty id"));
        }
    }
    m
}

impl ContentPack {
    /// Loads a pack from a map of relative paths to file contents.
    ///
    /// All problems are collected and returned together.
    pub fn from_files(files: &BTreeMap<String, String>) -> Result<ContentPack, ContentError> {
        let files: BTreeMap<String, String> = files
            .iter()
            .map(|(k, v)| (normalize(k), v.clone()))
            .collect();
        let mut problems: Vec<String> = Vec::new();

        let manifest: Option<Manifest> = match files.get("pack.json") {
            None => {
                problems.push("pack.json: missing manifest".into());
                None
            }
            Some(t) => match serde_json::from_str::<Manifest>(t) {
                Ok(m) => {
                    if m.format != 1 {
                        problems.push(format!(
                            "pack.json: unsupported format {} (this library reads format 1)",
                            m.format
                        ));
                    }
                    Some(m)
                }
                Err(e) => {
                    problems.push(format!("pack.json: {e}"));
                    None
                }
            },
        };

        let tiles: Vec<TileDef> = parse_many(&files, "tiles", &mut problems);
        let enemies: Vec<EnemyDef> = parse_many(&files, "enemies", &mut problems);
        let units: Vec<UnitDef> = parse_many(&files, "units", &mut problems);
        let skills: Vec<SkillDef> = parse_many(&files, "skills", &mut problems);
        let buffs: Vec<BuffDef> = parse_many(&files, "buffs", &mut problems);
        let level_defs: Vec<LevelDef> = parse_many(&files, "levels", &mut problems);

        let tile_ix = index_by_id(&tiles, |t| &t.id, "tile", &mut problems);
        let enemy_ix = index_by_id(&enemies, |t| &t.id, "enemy", &mut problems);
        let unit_ix = index_by_id(&units, |t| &t.id, "unit", &mut problems);
        let skill_ix = index_by_id(&skills, |t| &t.id, "skill", &mut problems);
        let buff_ix = index_by_id(&buffs, |t| &t.id, "buff", &mut problems);
        let level_ix = index_by_id(&level_defs, |t| &t.id, "level", &mut problems);

        let mut custom_effects = BTreeSet::new();
        let mut custom_behaviors = BTreeSet::new();

        let mut check_effects = |ctx: &str, effects: &[Effect], problems: &mut Vec<String>| {
            for e in effects {
                if let Effect::Summon { count, .. } | Effect::Spawn { count, .. } = e {
                    if *count > MAX_EFFECT_COUNT {
                        problems.push(format!("{ctx}: count must not exceed {MAX_EFFECT_COUNT}"));
                    }
                }
                match e {
                    Effect::Buff { id, .. } => {
                        if !buff_ix.contains_key(id) {
                            problems.push(format!("{ctx}: unknown buff `{id}`"));
                        }
                    }
                    Effect::RemoveBuff { id, tag, .. } => {
                        if id.is_none() && tag.is_none() {
                            problems.push(format!("{ctx}: remove_buff needs `id` or `tag`"));
                        }
                        if let Some(id) = id {
                            if !buff_ix.contains_key(id) {
                                problems.push(format!("{ctx}: unknown buff `{id}`"));
                            }
                        }
                    }
                    Effect::Summon { unit, .. } => match unit_ix.get(unit) {
                        None => problems.push(format!("{ctx}: unknown unit `{unit}`")),
                        Some(&i) => {
                            if units[i].deploy != Deploy::Summon {
                                problems.push(format!(
                                    "{ctx}: unit `{unit}` must have \"deploy\": \"summon\""
                                ));
                            }
                        }
                    },
                    Effect::Spawn { enemy, .. } => {
                        if !enemy_ix.contains_key(enemy) {
                            problems.push(format!("{ctx}: unknown enemy `{enemy}`"));
                        }
                    }
                    Effect::Custom { name, .. } => {
                        custom_effects.insert(name.clone());
                    }
                    _ => {}
                }
            }
        };

        for t in &tiles {
            if let Some(a) = &t.aura {
                if !buff_ix.contains_key(&a.buff) {
                    problems.push(format!("tile `{}`: unknown aura buff `{}`", t.id, a.buff));
                }
            }
        }
        for b in &buffs {
            let ctx = format!("buff `{}`", b.id);
            if b.duration < Fp::ZERO {
                problems.push(format!("{ctx}: negative duration"));
            }
            for p in &b.periodic {
                if p.every <= Fp::ZERO {
                    problems.push(format!("{ctx}: periodic `every` must be positive"));
                }
                check_effects(&ctx, &p.effects, &mut problems);
            }
            for o in &b.on {
                check_effects(&ctx, &o.effects, &mut problems);
            }
        }
        for s in &skills {
            let ctx = format!("skill `{}`", s.id);
            if s.sp.cost <= Fp::ZERO {
                problems.push(format!("{ctx}: sp.cost must be positive"));
            }
            check_effects(&ctx, &s.effects, &mut problems);
            check_effects(&ctx, &s.end_effects, &mut problems);
        }
        let mut check_actor = |ctx: String,
                               skills_l: &[Id],
                               passives: &[Id],
                               behavior: &Option<String>,
                               attack: &AttackDef,
                               problems: &mut Vec<String>| {
            for sk in skills_l {
                if !skill_ix.contains_key(sk) {
                    problems.push(format!("{ctx}: unknown skill `{sk}`"));
                }
            }
            for p in passives {
                if !buff_ix.contains_key(p) {
                    problems.push(format!("{ctx}: unknown passive buff `{p}`"));
                }
            }
            if let Some(b) = behavior {
                custom_behaviors.insert(b.clone());
            }
            check_effects(&ctx, &attack.on_hit, problems);
        };
        for u in &units {
            let ctx = format!("unit `{}`", u.id);
            if u.stats.hp <= Fp::ZERO {
                problems.push(format!("{ctx}: stats.hp must be positive"));
            }
            if u.attack_interval <= Fp::ZERO {
                problems.push(format!("{ctx}: attack_interval must be positive"));
            }
            if u.deploy == Deploy::None {
                problems.push(format!("{ctx}: deploy cannot be \"none\""));
            }
            if u.cost < 0 {
                problems.push(format!("{ctx}: negative cost"));
            }
            if let Some(msg) = range_problem(&u.range) {
                problems.push(format!("{ctx}: {msg}"));
            }
            check_actor(
                ctx,
                &u.skills,
                &u.passives,
                &u.behavior,
                &u.attack,
                &mut problems,
            );
        }
        for e in &enemies {
            let ctx = format!("enemy `{}`", e.id);
            if e.stats.hp <= Fp::ZERO {
                problems.push(format!("{ctx}: stats.hp must be positive"));
            }
            if e.speed <= Fp::ZERO {
                problems.push(format!("{ctx}: speed must be positive"));
            }
            if e.attack_interval <= Fp::ZERO {
                problems.push(format!("{ctx}: attack_interval must be positive"));
            }
            if e.attack.kind == AttackKind::Heal {
                problems.push(format!("{ctx}: enemies cannot have a heal attack"));
            }
            check_actor(
                ctx,
                &e.skills,
                &e.passives,
                &e.behavior,
                &e.attack,
                &mut problems,
            );
        }

        // Levels.
        let mut levels = Vec::new();
        for def in level_defs {
            if let Some(l) = compile_level(
                def,
                &tiles,
                &tile_ix,
                &enemies,
                &enemy_ix,
                &units,
                &unit_ix,
                &mut problems,
            ) {
                levels.push(l);
            }
        }

        let manifest = match manifest {
            Some(m) if problems.is_empty() => m,
            _ => return Err(ContentError { problems }),
        };
        let unit_ranges = units
            .iter()
            .map(|u| {
                let base = u.range.offsets();
                let by_dir = [Dir::Right, Dir::Down, Dir::Left, Dir::Up].map(|d| {
                    let mut v: Vec<(i32, i32)> =
                        base.iter().map(|&(x, y)| d.rotate(x, y)).collect();
                    v.sort();
                    v
                });
                UnitRange { by_dir }
            })
            .collect();

        Ok(ContentPack {
            manifest,
            tiles,
            enemies,
            units,
            skills,
            buffs,
            levels,
            unit_ranges,
            tile_ix,
            enemy_ix,
            unit_ix,
            skill_ix,
            buff_ix,
            level_ix,
            custom_effects,
            custom_behaviors,
        })
    }

    /// Index of a tile definition.
    pub fn tile_index(&self, id: &str) -> Option<usize> {
        self.tile_ix.get(id).copied()
    }
    /// Index of an enemy definition.
    pub fn enemy_index(&self, id: &str) -> Option<usize> {
        self.enemy_ix.get(id).copied()
    }
    /// Index of a unit definition.
    pub fn unit_index(&self, id: &str) -> Option<usize> {
        self.unit_ix.get(id).copied()
    }
    /// Index of a skill definition.
    pub fn skill_index(&self, id: &str) -> Option<usize> {
        self.skill_ix.get(id).copied()
    }
    /// Index of a buff definition.
    pub fn buff_index(&self, id: &str) -> Option<usize> {
        self.buff_ix.get(id).copied()
    }
    /// Index of a level.
    pub fn level_index(&self, id: &str) -> Option<usize> {
        self.level_ix.get(id).copied()
    }
    /// Level by id.
    pub fn level(&self, id: &str) -> Option<&Level> {
        self.level_index(id).map(|i| &self.levels[i])
    }
    /// Names of `custom` effects the pack uses; the host must register a
    /// handler for each before starting a battle.
    pub fn custom_effect_names(&self) -> &BTreeSet<String> {
        &self.custom_effects
    }
    /// Names of custom behaviors the pack uses.
    pub fn custom_behavior_names(&self) -> &BTreeSet<String> {
        &self.custom_behaviors
    }
}

/// Largest value of `count` accepted for one spawn action.
const MAX_SPAWN_COUNT: u32 = 10_000;
/// Largest `count` accepted for a `summon` or `spawn` effect.
const MAX_EFFECT_COUNT: u32 = 64;
/// Largest range extent (in tiles) accepted for a unit.
const MAX_RANGE_EXTENT: i32 = 32;

fn range_problem(r: &RangeDef) -> Option<String> {
    let limit = Fp::from_int(MAX_RANGE_EXTENT as i64);
    let bad = match r {
        RangeDef::Circle(v) => *v < Fp::ZERO || *v > limit,
        RangeDef::Tiles(t) => t
            .iter()
            .any(|o| o[0].abs() > MAX_RANGE_EXTENT || o[1].abs() > MAX_RANGE_EXTENT),
        RangeDef::Rect {
            front,
            back,
            half_width,
        } => [front, back, half_width]
            .iter()
            .any(|v| **v < 0 || **v > MAX_RANGE_EXTENT),
    };
    bad.then(|| format!("range extents must lie between 0 and {MAX_RANGE_EXTENT} tiles"))
}

fn check_spawn(
    actx: &str,
    enemy: &str,
    route: &str,
    enemies: &[EnemyDef],
    enemy_ix: &BTreeMap<Id, usize>,
    routes: &BTreeMap<Id, RouteDef>,
    problems: &mut Vec<String>,
) {
    let e = match enemy_ix.get(enemy) {
        Some(&i) => &enemies[i],
        None => {
            problems.push(format!("{actx}: unknown enemy `{enemy}`"));
            return;
        }
    };
    match routes.get(route) {
        None => problems.push(format!("{actx}: unknown route `{route}`")),
        Some(r) => {
            if r.move_kind != e.move_kind {
                problems.push(format!(
                    "{actx}: enemy `{enemy}` moves {:?} but route `{route}` is {:?}",
                    e.move_kind, r.move_kind
                ));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn compile_level(
    def: LevelDef,
    tiles: &[TileDef],
    tile_ix: &BTreeMap<Id, usize>,
    enemies: &[EnemyDef],
    enemy_ix: &BTreeMap<Id, usize>,
    units: &[UnitDef],
    unit_ix: &BTreeMap<Id, usize>,
    problems: &mut Vec<String>,
) -> Option<Level> {
    let ctx = format!("level `{}`", def.id);
    let before = problems.len();

    // Legend.
    let mut legend: BTreeMap<char, usize> = BTreeMap::new();
    for (k, v) in &def.map.legend {
        let mut it = k.chars();
        match (it.next(), it.next()) {
            (Some(c), None) => match tile_ix.get(v) {
                Some(&i) => {
                    legend.insert(c, i);
                }
                None => problems.push(format!("{ctx}: legend `{k}` uses unknown tile `{v}`")),
            },
            _ => problems.push(format!(
                "{ctx}: legend key `{k}` must be exactly one character"
            )),
        }
    }
    if def.map.rows.is_empty() {
        problems.push(format!("{ctx}: map has no rows"));
        return None;
    }
    let w = def.map.rows[0].chars().count() as i32;
    let h = def.map.rows.len() as i32;
    let mut cells = Vec::with_capacity((w * h) as usize);
    for (y, row) in def.map.rows.iter().enumerate() {
        if row.chars().count() as i32 != w {
            problems.push(format!(
                "{ctx}: row {y} has {} columns, expected {w}",
                row.chars().count()
            ));
            continue;
        }
        for (x, c) in row.chars().enumerate() {
            match legend.get(&c) {
                Some(&i) => cells.push(i as u16),
                None => {
                    problems.push(format!(
                        "{ctx}: character `{c}` at ({x}, {y}) is not in the legend"
                    ));
                    cells.push(0);
                }
            }
        }
    }
    if problems.len() > before {
        return None;
    }
    let grid = Grid { w, h, cells };
    let walkable: Vec<bool> = grid
        .cells
        .iter()
        .map(|&c| tiles[c as usize].walkable)
        .collect();
    let walk = |x: i32, y: i32| walkable[(y * w + x) as usize];

    for t in &def.map.teleports {
        for (label, p) in [("from", t.from), ("to", t.to)] {
            if !grid.contains(p[0], p[1]) || !walk(p[0], p[1]) {
                problems.push(format!(
                    "{ctx}: teleport `{label}` {p:?} must be a walkable tile on the map"
                ));
            }
        }
    }

    let mut routes = Vec::new();
    let mut route_ids = Vec::new();
    for (rid, r) in &def.routes {
        match build_route(&grid, &walk, &def.map.teleports, r, TICKS_PER_SECOND) {
            Ok(p) => {
                routes.push(p);
                route_ids.push(rid.clone());
            }
            Err(e) => problems.push(format!("{ctx}: route `{rid}`: {e}")),
        }
    }

    if def.waves.is_empty() {
        problems.push(format!("{ctx}: no waves"));
    }
    if def.life_points == 0 {
        problems.push(format!("{ctx}: life_points must be at least 1"));
    }
    for s in &def.suggested_squad {
        match unit_ix.get(s) {
            None => problems.push(format!("{ctx}: suggested_squad: unknown unit `{s}`")),
            Some(&i) => {
                if units[i].deploy == Deploy::Summon {
                    problems.push(format!("{ctx}: suggested_squad: `{s}` is summon-only"));
                }
            }
        }
    }

    // Schedule.
    let mut schedule: Vec<Scheduled> = Vec::new();
    let mut wave_start = Fp::ZERO;
    for (wi, wave) in def.waves.iter().enumerate() {
        wave_start += wave.delay;
        schedule.push(Scheduled {
            tick: secs_to_ticks(wave_start),
            kind: ScheduleKind::WaveStart { wave: wi },
        });
        for (fi, frag) in wave.fragments.iter().enumerate() {
            for (ai, act) in frag.actions.iter().enumerate() {
                let actx = format!("{ctx}: wave {wi} fragment {fi} action {ai}");
                if act.choose.is_empty() {
                    match (&act.enemy, &act.route) {
                        (Some(e), Some(r)) => {
                            check_spawn(&actx, e, r, enemies, enemy_ix, &def.routes, problems)
                        }
                        _ => problems.push(format!(
                            "{actx}: needs `enemy` and `route`, or a `choose` list"
                        )),
                    }
                } else {
                    if act.enemy.is_some() || act.route.is_some() {
                        problems.push(format!(
                            "{actx}: `choose` cannot be combined with `enemy` / `route`"
                        ));
                    }
                    for c in &act.choose {
                        check_spawn(
                            &actx,
                            &c.enemy,
                            &c.route,
                            enemies,
                            enemy_ix,
                            &def.routes,
                            problems,
                        );
                        if c.weight == 0 {
                            problems.push(format!("{actx}: choose weight must be positive"));
                        }
                    }
                }
                if act.count == 0 || act.count > MAX_SPAWN_COUNT {
                    problems.push(format!(
                        "{actx}: count must be between 1 and {MAX_SPAWN_COUNT}"
                    ));
                    continue;
                }
                let base = wave_start + frag.delay + act.delay;
                for k in 0..act.count {
                    let t = base + act.interval.mul(Fp::from_int(k as i64));
                    schedule.push(Scheduled {
                        tick: secs_to_ticks(t),
                        kind: ScheduleKind::Spawn {
                            wave: wi,
                            fragment: fi,
                            action: ai,
                        },
                    });
                }
            }
        }
    }
    schedule.sort_by_key(|s| s.tick);

    if problems.len() > before {
        return None;
    }
    Some(Level {
        def,
        grid,
        walkable,
        routes,
        route_ids,
        schedule,
    })
}

impl Level {
    /// Index of a route by id.
    pub fn route_index(&self, id: &str) -> Option<usize> {
        self.route_ids.iter().position(|r| r == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    const MANIFEST: &str = r#"{"id":"t","format":1}"#;

    #[test]
    fn missing_manifest_reported() {
        let e = ContentPack::from_files(&files(&[])).unwrap_err();
        assert!(e.problems[0].contains("pack.json"));
    }

    #[test]
    fn unknown_field_reported_with_context() {
        let e = ContentPack::from_files(&files(&[
            ("pack.json", MANIFEST),
            ("tiles.json", r#"[{"id":"a","wat":1}]"#),
        ]))
        .unwrap_err();
        assert!(e.problems.iter().any(|p| p.contains("tiles.json[0]")));
    }

    #[test]
    fn cross_references_checked() {
        let e = ContentPack::from_files(&files(&[
            ("pack.json", MANIFEST),
            (
                "skills.json",
                r#"[{"id":"s","sp":{"cost":3},"effects":[{"do":"buff","id":"nope"}]}]"#,
            ),
        ]))
        .unwrap_err();
        assert!(e.problems.iter().any(|p| p.contains("unknown buff `nope`")));
    }

    #[test]
    fn empty_pack_loads() {
        let p = ContentPack::from_files(&files(&[("pack.json", MANIFEST)])).unwrap();
        assert!(p.levels.is_empty());
    }

    #[test]
    fn selector_shorthand_and_amount_forms() {
        let e: Effect =
            serde_json::from_str(r#"{"do":"damage","amount":{"atk":1.5,"flat":3},"to":"target"}"#)
                .unwrap();
        match e {
            Effect::Damage { amount, to, .. } => {
                assert_eq!(amount.atk, Fp::from_f64(1.5));
                assert_eq!(to.scope, Scope::Target);
            }
            _ => panic!(),
        }
        let e: Effect = serde_json::from_str(r#"{"do":"heal","amount":12}"#).unwrap();
        match e {
            Effect::Heal { amount, .. } => assert_eq!(amount.flat, Fp::from_int(12)),
            _ => panic!(),
        }
    }

    #[test]
    fn range_offsets() {
        let r = RangeDef::Rect {
            front: 2,
            back: 0,
            half_width: 0,
        };
        assert_eq!(r.offsets(), vec![(0, 0), (1, 0), (2, 0)]);
        let c = RangeDef::Circle(Fp::ONE);
        assert_eq!(c.offsets().len(), 5);
    }
}
