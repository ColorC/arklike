//! Level sweep: every stage of the given roguelike topics, empty squad,
//! empty relics, seed 1 -- M1a "every level reaches a terminal state".

use crate::backend::Mech;
use crate::battle::Battle;
use crate::data::GameData;
use crate::event::NullSink;
#[path = "sweep_fullcheck.rs"]
pub mod fullcheck;
use crate::snapshot::{Snapshot, SCHEMA};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Debug, Default)]
pub struct SweepReport {
    pub levels: usize,
    pub outcomes: BTreeMap<String, u32>,
    pub errors: Vec<Value>,
    /// mechanism -> number of levels whose run met it
    pub refused: BTreeMap<String, u32>,
    /// enemy talent family -> number of levels whose run refused a key of it
    pub refused_talent_families: BTreeMap<String, u32>,
    /// C5: refused component class -> levels (detail `enemy:path:Class (why)`)
    pub refused_component_classes: BTreeMap<String, u32>,
    /// C5: levels meeting a refused talent object (EnemyTalent key, or a
    /// Component refusal under a `Talent` path) -- comparable with the C4
    /// EnemyTalent count; and levels meeting a refused non-talent object
    /// (C4 ignored these objects without a refusal).
    pub refused_talent_object_levels: u32,
    pub refused_non_talent_component_levels: u32,
    /// C5: refused component `Class (why)` -> levels
    pub refused_component_reasons: BTreeMap<String, u32>,
    pub total_ticks: u64,
    /// C6: levels whose run met no refused mechanism at all (sweep-run
    /// readiness), and levels with some refused mechanism that still ran the
    /// rest ("partial mechanisms missing"), by outcome -- a timeout there is
    /// a missing mechanism, not a regression.
    pub levels_without_refusal: u32,
    pub partial_by_outcome: BTreeMap<String, u32>,
    pub clean_by_outcome: BTreeMap<String, u32>,
    /// level -> sorted `Mech:detail` of its EnemyTalent / Component refusals,
    /// then `Outcome:<result>:<frames>`
    pub per_level: BTreeMap<String, Vec<String>>,
    /// C8: refusal item (`refusal_item`) -> levels whose only refused item
    /// it is (fixing it alone makes the level refusal-free), and -> levels
    /// meeting it at all.
    pub single_blocker: BTreeMap<String, u32>,
    pub item_levels: BTreeMap<String, u32>,
    /// C8 squad mode: levels where some squad member found no tile.
    pub deploy_short: u32,
    /// C8 squad mode: squad member -> its template refusals (met on deploy).
    pub squad_refusals: BTreeMap<String, BTreeSet<String>>,
}

/// (class, under a Talent path) of a Component refusal detail.
fn comp_detail(d: &str) -> (String, bool) {
    let head = d.split(" (").next().unwrap_or(d);
    let mut it = head.splitn(2, ':');
    let _enemy = it.next();
    let rest = it.next().unwrap_or("");
    let (path, class) = rest.rsplit_once(':').unwrap_or((rest, "?"));
    (class.to_string(), path.split('/').any(|s| s == "Talent" || s == "Talents"))
}

/// `Run:` detail tag of one runtime refusal: the mechanism, then the
/// object / key and the reason as the refusing host wrote them
/// (`Run:<Mech>:<object>(<reason>)`). `--per-level` carries these so a
/// `Partial:<Mech>` tag can be traced to the object that was refused; the
/// census (`m1_component_census.refusal_item`) turns each into the finer
/// gap `run:<Mech>:<object>` while keeping the per-mechanism aggregate.
///
/// The host writes its detail in one of two shapes: `<object> (<reason>)`
/// (PredefinedToken / Component / EnemySkill / EnemyTalent) or
/// `<object>: <reason>` (scheduler aliases, runes). `alias "key"` is the
/// scheduler's way of naming the device key, so the quotes are not part of
/// the object.
pub fn run_tag(m: Mech, d: &str) -> String {
    let (object, reason) = split_refusal_detail(d);
    let m = format!("{m:?}");
    match reason {
        Some(r) => format!("Run:{m}:{object}({r})"),
        None => format!("Run:{m}:{object}"),
    }
}

fn split_refusal_detail(d: &str) -> (String, Option<String>) {
    // Scheduler aliases: `alias "<key>": <reason>`; the reason may itself
    // contain a parenthesised tail, so the alias prefix wins.
    if let Some(rest) = d.strip_prefix("alias ") {
        if let Some((key, r)) = rest.split_once("\": ") {
            return (key.trim_matches('"').to_string(), Some(r.to_string()));
        }
    }
    if let Some((obj, rest)) = d.split_once(" (") {
        if let Some(r) = rest.strip_suffix(')') {
            return (obj.to_string(), Some(r.to_string()));
        }
    }
    if let Some((obj, r)) = d.split_once(": ") {
        let obj = obj.strip_prefix("alias ").map(|s| s.trim_matches('"')).unwrap_or(obj);
        return (obj.to_string(), Some(r.to_string()));
    }
    (d.to_string(), None)
}

/// C8 refusal item of one `(Mech, detail)`: `Component:<Class>`,
/// `EnemyTalent:<family>`, else the mechanism -- the unit of the
/// "levels a fix would make refusal-free" ranking.
fn refusal_item(m: crate::backend::Mech, d: &str) -> String {
    match m {
        crate::backend::Mech::Component => format!("Component:{}", comp_detail(d).0),
        crate::backend::Mech::EnemyTalent => format!("EnemyTalent:{}", d.split_once(':').map(|x| x.1.split('.').next().unwrap_or("")).unwrap_or("")),
        _ => format!("{m:?}"),
    }
}

/// C8 standard-squad deploy rule (terrain only, no level ids): squad order
/// is deploy order, all at tick 0 (the FIFO queue waits for cost / slots).
/// Each member takes the free tile of its buildableType (melee 1, ranged 2)
/// minimising (no walkable tile in range, Manhattan distance to the nearest
/// tile_end, -walkable tiles in range, row, col); the direction is the one
/// of LEFT, RIGHT, UP, DOWN whose rotated range covers the most walkable
/// tiles (first on ties). Members without a tile are left out.
pub fn auto_deploy(level: &crate::data::Level, ops: &[crate::data::OperatorTemplate]) -> Vec<crate::snapshot::DeployOrder> {

    use crate::data::{Cell, TileKind};
    use crate::snapshot::Direction;
    let (w, h) = (level.width, level.height);
    let mut ends = Vec::new();
    for r in 0..h {
        for c in 0..w {
            if level.tile(Cell { row: r, col: c }).is_some_and(|t| t.kind == TileKind::End) {
                ends.push((r, c));
            }
        }
    }
    let dist = |r: i32, c: i32| ends.iter().map(|&(er, ec)| (r - er).abs() + (c - ec).abs()).min().unwrap_or(0);
    let walk = |r: i32, c: i32| level.tile(Cell { row: r, col: c }).is_some_and(|t| t.walkable() && t.buildable != 2);
    // C14: tiles of predefined tokens on the field are occupied.
    let mut used: BTreeSet<(i32, i32)> = level.predefined.iter().filter(|p| p.executed).map(|p| (p.cell.row, p.cell.col)).collect();
    let mut out = Vec::new();
    for op in ops.iter().filter(|o| !o.predefined) {
        let mut best: Option<((i32, i32, i32, i32, i32), Direction)> = None;
        for r in 0..h {
            for c in 0..w {
                if used.contains(&(r, c)) || !level.tile(Cell { row: r, col: c }).is_some_and(|t| t.permits_position(op.melee) && crate::tiles_extra::allows(&op.char_id,t).unwrap_or(false)) {
                    continue;
                }
                let mut dir = (Direction::Left, -1);
                for d in [Direction::Left, Direction::Right, Direction::Up, Direction::Down] {
                    let cover = op.range.iter().filter(|&&(dr, dc)| {
                        let (rr, cc) = crate::systems::deploy::rotate(dr, dc, d);
                        walk(r + rr, c + cc)
                    }).count() as i32;
                    if cover > dir.1 {
                        dir = (d, cover);
                    }
                }
                let key = ((dir.1 == 0) as i32, dist(r, c), -dir.1, r, c);
                if best.as_ref().is_none_or(|b| key < b.0) {
                    best = Some((key, dir.0));
                }
            }
        }
        if let Some(((_, _, _, r, c), d)) = best {
            used.insert((r, c));
            out.push(crate::snapshot::DeployOrder { tick: 0, char_id: op.char_id.clone(), row: r, col: c, direction: d });
        }
    }
    out
}

/// The stage opens a roguelike choose-stage game mode (duel / deify).
pub fn is_game_mode_stage(data: &GameData, snap: &Snapshot) -> bool {
    crate::roguelike_game_mode::mode_of(data, snap) != crate::roguelike_game_mode::Mode::Default
}

/// Standard player rule for the roguelike choose-stage game modes
/// (`roguelike_game_mode.rs`; terrain and squad order only, no level ids).
/// `b0` is the constructed battle (predefined units placed), `squad` the
/// `auto_deploy` orders. None for an ordinary level.
///
/// Duel: the first wall (in column order) inside the choose area, or the
/// first two walls at most one column apart in the 2v2 mode, each takes the
/// first squad member that may stand on it (tick 0); the start button is
/// pressed (tick 30, waiting until it is enabled); the chosen members are
/// then placed by `auto_deploy` inside the battle-stage columns
/// (`tile_col_begin_stage_2` / `tile_col_end_stage_2` of the level's
/// predefined blackboards). Without a member for a wall nobody is put on a
/// wall: the start button then lets the mode pick the opponent.
/// Deify: each overlap-enabled candle takes the first squad member that may
/// stand on it, the other members follow `auto_deploy` (tick 0); the start
/// button is pressed at tick 30.
pub fn game_mode_orders<S: crate::event::Sink>(b0: &Battle<S>, squad: &[crate::snapshot::DeployOrder]) -> Option<(Vec<crate::snapshot::DeployOrder>, Vec<crate::snapshot::UiOrder>)> {
    use crate::roguelike_game_mode::Mode;
    use crate::snapshot::{DeployOrder, Direction, UiOrder};
    let mode = b0.game_mode.mode;
    if mode == Mode::Default {
        return None;
    }
    let confirm = vec![UiOrder { tick: 30, action: "START_CONFIRM".into() }];
    let w = b0.level.width;
    let members: Vec<usize> = squad.iter().filter_map(|o| b0.ops.iter().position(|t| t.char_id == o.char_id)).collect();
    let fits = |ti: usize, idx: usize| {
        let t = &b0.level.tiles[idx];
        t.permits_position(b0.ops[ti].melee) && crate::tiles_extra::allows(&b0.ops[ti].char_id, t).unwrap_or(false)
    };
    // Trap tiles that take an operator on top, in (col, row) order.
    let mut tops: Vec<(i32, i32, usize)> = Vec::new();
    for p in b0.level.predefined.iter().filter(|p| p.executed && !p.hidden) {
        let idx = (p.cell.row * w + p.cell.col) as usize;
        if let Some(o) = b0.op_at_cell[idx] {
            if b0.game_mode_overlappable(o, idx) && b0.game_mode_buildable(p.cell) && !tops.iter().any(|t| t.2 == idx) {
                tops.push((p.cell.col, p.cell.row, idx));
            }
        }
    }
    tops.sort();
    let mut used: Vec<usize> = Vec::new();
    let pick = |idx: usize, used: &mut Vec<usize>| -> Option<usize> {
        let ti = members.iter().copied().find(|&ti| !used.contains(&ti) && fits(ti, idx))?;
        used.push(ti);
        Some(ti)
    };
    let order = |ti: usize, idx: usize| DeployOrder { tick: 0, char_id: b0.ops[ti].char_id.clone(), row: idx as i32 / w, col: idx as i32 % w, direction: Direction::Right };
    match mode {
        Mode::Duel => {
            let want = if b0.game_mode.double { 2 } else { 1 };
            let mut walls: Vec<(usize, usize)> = Vec::new();
            for (i, &(c0, _, i0)) in tops.iter().enumerate() {
                let mut trial = Vec::new();
                let Some(t0) = pick(i0, &mut trial) else { continue };
                let mut got = vec![(t0, i0)];
                if want == 2 {
                    let second = tops.iter().skip(i + 1).filter(|t| (t.0 - c0).abs() <= 1).find_map(|&(_, _, i1)| pick(i1, &mut trial).map(|t1| (t1, i1)));
                    match second { Some(s) => got.push(s), None => continue }
                }
                walls = got;
                used = trial;
                break;
            }
            let mut orders: Vec<DeployOrder> = walls.iter().map(|&(ti, idx)| order(ti, idx)).collect();
            // Battle-stage columns from the level's predefined blackboards.
            let bb = |k: &str| b0.level.predefined.iter().filter_map(|p| p.raw["overrideSkillBlackboard"].as_array())
                .flatten().find(|e| e["key"] == k).and_then(|e| e["value"].as_f64()).map(|v| v as i32);
            if !walls.is_empty() {
                let (lo, hi) = (bb("tile_col_begin_stage_2").unwrap_or(0), bb("tile_col_end_stage_2").unwrap_or(w - 1));
                let mut level = b0.level.clone();
                for r in 0..level.height {
                    for c in 0..w {
                        if c < lo || hi < c {
                            level.tiles[(r * w + c) as usize].buildable = 0;
                        }
                    }
                }
                let chosen: Vec<crate::data::OperatorTemplate> = used.iter().map(|&ti| b0.ops[ti].clone()).collect();
                orders.extend(auto_deploy(&level, &chosen).into_iter().map(|mut o| { o.tick = 30; o }));
            }
            Some((orders, confirm))
        }
        Mode::Deify => {
            let mut orders = Vec::new();
            for &(_, _, idx) in &tops {
                if let Some(ti) = pick(idx, &mut used) {
                    orders.push(order(ti, idx));
                }
            }
            orders.extend(squad.iter().filter(|o| !used.iter().any(|&ti| b0.ops[ti].char_id == o.char_id)).cloned());
            Some((orders, confirm))
        }
        Mode::Default => None,
    }
}

pub fn run(data: &GameData, gamedata: &Path, topics: Option<&[String]>) -> Result<SweepReport, String> {
    run_with(data, gamedata, topics, None)
}

/// `run` with an optional C8 standard squad file
/// (`{"name", "topics": {topicId: [SquadChar]}, "default": [SquadChar]}`):
/// each level gets its topic's squad and the `auto_deploy` script.
fn sweep_opts() -> crate::battle::BattleOpts {
    crate::battle::BattleOpts {

        ..Default::default()
    }
}

pub fn run_with(data: &GameData, gamedata: &Path, topics: Option<&[String]>, squad: Option<&Value>) -> Result<SweepReport, String> {
    let text = std::fs::read_to_string(gamedata.join("excel/roguelike_topic_table.json")).map_err(|e| e.to_string())?;
    let table: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let details = table["details"].as_object().ok_or("roguelike_topic_table.details")?;
    // A repair replay selects only the affected levels from the original
    // milestone run; it never changes the default all-level sweep.
    let selected = fullcheck::level_selection()?;
    let mut rep = SweepReport::default();
    let mut seen = BTreeSet::new();
    for (topic, d) in details {
        if let Some(ts) = topics {
            if !ts.iter().any(|t| t == topic) {
                continue;
            }
        }
        for (stage_id, st) in d["stages"].as_object().into_iter().flatten() {
            let level_id = st["levelId"].as_str().unwrap_or("").to_string();
            if selected.as_ref().is_some_and(|levels| !levels.contains(&level_id)) { continue; }
            if !seen.insert(level_id.clone()) {
                continue;
            }
            let members = squad.map(|s| if s["topics"][topic.as_str()].is_array() { s["topics"][topic.as_str()].clone() } else { s["default"].clone() }).unwrap_or_else(|| json!([]));
            let mut snap: Snapshot = serde_json::from_value(json!({
                "schema": SCHEMA, "stageId": stage_id, "levelId": level_id, "difficulty": "NORMAL",
                "roguelikeInput": {"shield":0, "hp": 10, "maxHp": 10, "meta": {"zoneType":0, "topicId": topic, "seed": 1}},
                "squad": members, "deployScript": [], "maxTicks": 100000
            }))
            .map_err(|e| e.to_string())?;
            let level_raw: Value = serde_json::from_str(&std::fs::read_to_string(data.level_path(&level_id)).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
            snap.max_ticks = fullcheck::tick_limit(&level_raw)?;
            let mut deploy_tags = Vec::new();
            if squad.is_some() {
                // Build once without a script to read the map and the
                // squad templates, then deploy by the terrain rule.
                {
                    let b0 = Battle::new_with(data, &snap, NullSink, false, sweep_opts())?;
                    snap.deploy_script = auto_deploy(&b0.level, &b0.ops);
                    for o in &b0.ops[..b0.n_squad] {
                        let e = rep.squad_refusals.entry(o.char_id.clone()).or_default();
                        for (m, d) in &o.refusals {
                            e.insert(format!("{m:?}:{d}"));
                        }
                    }
                    for o in &snap.deploy_script {
                        deploy_tags.push(format!("Deploy:{}@{},{}:{:?}", o.char_id, o.row, o.col, o.direction));
                    }
                    if snap.deploy_script.len() < b0.n_squad {
                        rep.deploy_short += 1;
                    }
                }
            }
            let output = fullcheck::prepare_output(&snap)?;
            eprintln!("sweep begin {topic} {stage_id} {level_id}");
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                match &output {
                    Some(dir) => run_level(data, &snap, &mut rep, fullcheck::file_sink(dir)?, Some(dir)),
                    None => run_level(data, &snap, &mut rep, NullSink, None),
                }
            }));
            let error = match &r {
                Ok(Err(e)) => Some(e.clone()),
                Err(p) => Some(p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "panic".into())),
                _ => None,
            };
            if let (Some(dir), Some(error)) = (&output, &error) {
                fullcheck::write_json(&dir.join("error.json"), &json!({"topic":topic,"stage":stage_id,"level":level_id,"error":error,"partial":true}))?;
            }
            eprintln!("sweep end {level_id} {}", error.as_deref().unwrap_or("complete"));
            match r {
                Ok(Ok((o, frames, (mechs, objs, partial), fams, comps, runs))) => {
                    if partial {
                        *rep.partial_by_outcome.entry(o.name().to_string()).or_default() += 1;
                    } else {
                        rep.levels_without_refusal += 1;
                        *rep.clean_by_outcome.entry(o.name().to_string()).or_default() += 1;
                    }
                    let classes: BTreeSet<&String> = comps.iter().map(|(c, _)| c).collect();
                    for c in classes {
                        *rep.refused_component_classes.entry(c.clone()).or_default() += 1;
                    }
                    if mechs.contains("EnemyTalent") || comps.iter().any(|x| x.1) {
                        rep.refused_talent_object_levels += 1;
                    }
                    if comps.iter().any(|x| !x.1) {
                        rep.refused_non_talent_component_levels += 1;
                    }
                    *rep.outcomes.entry(o.name().to_string()).or_default() += 1;
                    rep.total_ticks += frames as u64;
                    let mut lv: Vec<String> = objs.into_iter().collect();
                    lv.extend(runs);
                    if partial {
                        lv.push(format!("Partial:{}", mechs.iter().cloned().collect::<Vec<_>>().join(",")));
                    }
                    lv.extend(deploy_tags.iter().cloned());
                    lv.push(format!("Outcome:{}:{frames}", o.name()));
                    rep.per_level.insert(level_id.clone(), lv);
                    for m in mechs {
                        *rep.refused.entry(m).or_default() += 1;
                    }
                    for f in fams {
                        *rep.refused_talent_families.entry(f).or_default() += 1;
                    }
                }
                Ok(Err(e)) => rep.errors.push(json!({"topic": topic, "stage": stage_id, "level": level_id, "error": e})),
                Err(_) => rep.errors.push(json!({"topic": topic, "stage": stage_id, "level": level_id, "error": "panic"})),
            }
        }
    }
    rep.levels = seen.len();
    if let Some(selected) = selected {
        let missing: Vec<_> = selected.difference(&seen).collect();
        if !missing.is_empty() { return Err(format!("unknown or excluded repair levels: {missing:?}")); }
    }
    Ok(rep)
}


type RunResult = (crate::battle::Outcome, u32, (BTreeSet<String>, BTreeSet<String>, bool), BTreeSet<String>, Vec<(String, bool)>, BTreeSet<String>);
fn run_level<S: fullcheck::SweepSink>(data: &GameData, snap: &Snapshot, rep: &mut SweepReport, sink: S, output: Option<&Path>) -> Result<RunResult, String> {
                Battle::new_with(data, snap, sink, false, sweep_opts()).and_then(|mut b| {
                    let t = std::time::Instant::now();
                    let o = b.run()?;
                    b.sink.finish()?;
                    if let Some(dir) = output {
                        fullcheck::write_summary(dir, &b, o, t.elapsed().as_secs_f64())?;
                    }
                    let items: BTreeSet<String> = b.refused.iter().map(|(m, d)| refusal_item(*m, d)).collect();
                    if items.len() == 1 {
                        *rep.single_blocker.entry(items.iter().next().unwrap().clone()).or_default() += 1;
                    }
                    for it in &items {
                        *rep.item_levels.entry(it.clone()).or_default() += 1;
                    }
                    let mechs: BTreeSet<String> = b.refused.iter().map(|(m, _)| format!("{m:?}")).collect();
                    let runs: BTreeSet<String> = b.refused.iter().map(|(m, d)| run_tag(*m, d)).collect();
                    let partial = !b.refused.is_empty();
                    let mut objs: BTreeSet<String> = b.refused.iter().filter(|(m, _)| matches!(format!("{m:?}").as_str(), "EnemyTalent" | "Component" | "EnemyStateMachine")).map(|(m, d)| format!("{m:?}:{d}")).collect();
                    // C13: HoleTile falls (not a refusal; listed per level).
                    if b.fell > 0 {
                        objs.insert(format!("FallDown:{}", b.fell));
                    }
                    let fams: BTreeSet<String> = b
                        .refused
                        .iter()
                        .filter(|(m, _)| *m == crate::backend::Mech::EnemyTalent)
                        .filter_map(|(_, d)| d.split_once(':').map(|x| x.1.split('.').next().unwrap_or("").to_string()))
                        .collect();
                    let comps: Vec<(String, bool)> = b.refused.iter().filter(|(m, _)| *m == crate::backend::Mech::Component).map(|(_, d)| comp_detail(d)).collect();
                    let why: BTreeSet<String> = b
                        .refused
                        .iter()
                        .filter(|(m, _)| *m == crate::backend::Mech::Component)
                        .map(|(_, d)| format!("{} ({}", comp_detail(d).0, d.split_once(" (").map(|x| x.1).unwrap_or(")")))
                        .collect();
                    for w in why {
                        *rep.refused_component_reasons.entry(w).or_default() += 1;
                    }
                    Ok((o, b.frame, (mechs, objs, partial), fams, comps, runs))
                })
}

/// Enemy talent census over the same level set as `run`: for every
/// talentBlackboard key, the number of levels in which a non-hidden SPAWN
/// action brings an enemy carrying it, and whether ak_game executes it.
#[derive(Debug, Default, serde::Serialize)]
pub struct TalentCensus {
    pub levels: usize,
    pub levels_with_talent: usize,
    pub levels_with_refused_talent: usize,
    pub keys_total: usize,
    pub keys_covered: usize,
    /// (key, levels met, levels where some carrier refuses it), most levels first.
    pub keys: Vec<(String, u32, u32)>,
    /// family -> (levels met, levels where some key of it is refused)
    pub families: BTreeMap<String, (u32, u32)>,
    /// Spawned enemy units (sum of spawn-action counts) carrying talents,
    /// and those of them with at least one refused key.
    pub carrier_spawns: i64,
    pub carrier_spawns_refused: i64,
    /// Distinct (level, enemy template) pairs carrying talents / refused.
    pub carrier_pairs: usize,
    pub carrier_pairs_refused: usize,
    /// Refused family -> spawned units carrying it.
    pub refused_family_spawns: BTreeMap<String, i64>,
    /// C4 enemy skills (`enemy_skill.rs`), same three measures: levels,
    /// (level, template) pairs, spawned units; C3 refused every one.
    pub skill_levels: usize,
    pub skill_levels_refused: usize,
    pub skill_pairs: usize,
    pub skill_pairs_refused: usize,
    pub skill_spawns: i64,
    pub skill_spawns_refused: i64,
    /// skills entries by family label (executed) / census label (refused), spawned units.
    pub skill_executed_spawns: BTreeMap<String, i64>,
    pub skill_refused_spawns: BTreeMap<String, i64>,
    /// Same-call original object/configuration outcomes, including a lost
    /// binding which would otherwise remove the old path from refusal labels.
    pub skill_object_outcomes: BTreeMap<String, BTreeMap<String, Vec<Value>>>,
    /// C5 component pass (`component.rs`), per spawned (level, template)
    /// pair: any refused prefab object / one under a `Talent(s)` path.
    pub comp_pairs: usize,
    pub comp_pairs_refused: usize,
    pub comp_talent_pairs_refused: usize,
    pub comp_levels_refused: usize,
    pub comp_spawns_refused: i64,
    /// refused component class -> (level, template) pairs
    pub comp_refused_classes: BTreeMap<String, u32>,
    /// refused `Class (why)` (buff keys folded) -> (level, template) pairs
    pub comp_refused_reasons: BTreeMap<String, u32>,
    /// Original paths retained by the same talent response, so a renamed
    /// refusal cannot count as recovery of a fixed (level, enemy) member.
    pub comp_refused_objects: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    /// Talent objects either way (refused talentBlackboard key or refused
    /// talent object): comparable with the C4 talent measures, which saw
    /// only talentBlackboard keys.
    pub talent_object_pairs: usize,
    pub talent_object_pairs_refused: usize,
    pub talent_object_levels_refused: usize,
    pub talent_object_spawns_refused: i64,
    /// Levels where no spawned enemy template has a refused talent key,
    /// skill or component object (enemy-definition readiness; level
    /// mechanisms such as Steering / SpecialTiles are not part of it).
    pub levels_enemy_clean: usize,
    /// level -> enemy-definition refusal tags (`EnemyTalent:<family>`,
    /// `EnemySkill:<label>`, `Component:<Class (why)>` with buff keys folded)
    pub level_refusals: BTreeMap<String, Vec<String>>,
}

fn comp_reason(r: &str) -> String {
    let w = r.split_once(" (").map(|x| x.1.trim_end_matches(')')).unwrap_or("");
    let w = match w.strip_prefix("buff ").and_then(|x| x.split_once(':')) {
        Some((_, rest)) => format!("buff *:{rest}"),
        None => w.to_string(),
    };
    format!("{} ({w})", plan_refusal(r).0)
}

/// (class, under a Talent path) of a `CompPlan::refused` entry `path:Class (why)`.
fn plan_refusal(r: &str) -> (String, bool) {
    let head = r.split(" (").next().unwrap_or(r);
    let (path, class) = head.rsplit_once(':').unwrap_or((head, "?"));
    (class.to_string(), path.split('/').any(|s| s.trim() == "Talent" || s.trim() == "Talents"))
}

pub fn talent_census(data: &GameData, gamedata: &Path) -> Result<TalentCensus, String> {
    #[derive(Default)]
    struct SkillAcc {
        levels: BTreeSet<String>,
        levels_refused: BTreeSet<String>,
        pairs: usize,
        pairs_refused: usize,
        spawns: i64,
        spawns_refused: i64,
        executed: BTreeMap<String, i64>,
        refused: BTreeMap<String, i64>,
    }
    let mut skill = SkillAcc::default();
    let text = std::fs::read_to_string(gamedata.join("excel/roguelike_topic_table.json")).map_err(|e| e.to_string())?;
    let table: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let details = table["details"].as_object().ok_or("roguelike_topic_table.details")?;
    let mut seen = BTreeSet::new();
    let mut key_levels: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut refused_levels: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut lv_talent = BTreeSet::new();
    let mut lv_refused = BTreeSet::new();
    let mut refused_family_spawns: BTreeMap<String, i64> = BTreeMap::new();
    let (mut carrier_spawns, mut carrier_spawns_refused, mut carrier_pairs, mut carrier_pairs_refused) = (0i64, 0i64, 0usize, 0usize);
    let mut comp = TalentCensus::default();
    let mut comp_lv = BTreeSet::new();
    let mut tobj_lv = BTreeSet::new();
    let mut unclean = 0usize;
    for (topic, d) in details {
        for (stage_id, st) in d["stages"].as_object().into_iter().flatten() {
            let level_id = st["levelId"].as_str().unwrap_or("").to_string();
            if !seen.insert(level_id.clone()) {
                continue;
            }
            let snap: Snapshot = serde_json::from_value(json!({
                "schema": SCHEMA, "stageId": stage_id, "levelId": level_id, "difficulty": "NORMAL",
                "roguelikeInput": {"shield":0, "hp": 10, "maxHp": 10, "meta": {"zoneType":0, "topicId": topic, "seed": 1}},
                "squad": [], "deployScript": []
            }))
            .map_err(|e| e.to_string())?;
            let level = crate::data::Level::load(data, &snap)?;
            let mut spawned = BTreeSet::new();
            for w in &level.waves {
                for f in &w.fragments {
                    for a in &f.actions {
                        if a.ty == 0 && a.hidden.is_none() {
                            if let Some(e) = a.enemy {
                                spawned.insert(e);
                                let t = &level.enemies[e];
                                if !t.skills_raw.is_empty() {
                                    let n = a.count.max(1);
                                    skill.spawns += n;
                                    if !t.skill_refused.is_empty() {
                                        skill.spawns_refused += n;
                                    }
                                    for s in &t.skills {
                                        *skill.executed.entry(s.label().to_string()).or_insert(0) += n;
                                    }
                                    for r in &t.skill_refused {
                                        let l = r.rsplit_once('(').map(|x| x.1.trim_end_matches(')')).unwrap_or(r);
                                        *skill.refused.entry(l.to_string()).or_insert(0) += n;
                                    }
                                }
                                let n = a.count.max(1);
                                let ctal = t.comp.refused.iter().any(|r| plan_refusal(r).1);
                                if !t.comp.refused.is_empty() {
                                    comp.comp_spawns_refused += n;
                                }
                                if !t.talent_refused.is_empty() || ctal {
                                    comp.talent_object_spawns_refused += n;
                                }
                                if !t.talent_bb.is_empty() {
                                    carrier_spawns += a.count.max(1);
                                    if !t.talent_refused.is_empty() {
                                        carrier_spawns_refused += a.count.max(1);
                                    }
                                    let fams: BTreeSet<&str> = t.talent_refused.iter().map(|k| k.split_once('.').map(|x| x.0).unwrap_or(k)).collect();
                                    for f in fams {
                                        *refused_family_spawns.entry(f.to_string()).or_insert(0) += a.count.max(1);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            for &e in &spawned {
                let t = &level.enemies[e];
                if !t.skill_objects.is_empty() {
                    let objects=t.skill_objects.iter().map(|b|json!({"path":b.object.path,"path_id":b.object.path_id,"row_index":b.row_index,"refusal":b.refusal,
                        "literal_cast_host":t.skills.iter().any(|s|matches!(s,crate::enemy_skill::EnemySkillImpl::CastingBuff{plan} if plan.path==b.object.path))})).collect();
                    comp.skill_object_outcomes.entry(level_id.clone()).or_default().insert(t.key.clone(),objects);
                }
                if !t.skills_raw.is_empty() {
                    skill.pairs += 1;
                    skill.levels.insert(level_id.clone());
                    if !t.skill_refused.is_empty() {
                        skill.pairs_refused += 1;
                        skill.levels_refused.insert(level_id.clone());
                    }
                }
            }
            let mut clean = true;
            let mut tags: BTreeSet<String> = BTreeSet::new();
            for &e in &spawned {
                let t = &level.enemies[e];
                for k in &t.talent_refused {
                    tags.insert(format!("EnemyTalent:{}", k.split_once('.').map(|x| x.0).unwrap_or(k).to_ascii_lowercase()));
                }
                for r in &t.skill_refused {
                    tags.insert(format!("EnemySkill:{}", r.rsplit_once('(').map(|x| x.1.trim_end_matches(')')).unwrap_or(r)));
                }
                for r in &t.comp.refused {
                    tags.insert(format!("Component:{}", comp_reason(r)));
                }
                let ctal = t.comp.refused.iter().any(|r| plan_refusal(r).1);
                let has_tobj = !t.talent_bb.is_empty() || t.comp.abilities.iter().any(|a| a.talent) || ctal;
                if t.comp.has_component_hosts() {
                    comp.comp_pairs += 1;
                }
                if !t.comp.refused.is_empty() {
                    comp.comp_pairs_refused += 1;
                    comp.comp_refused_objects.entry(level_id.clone()).or_default().insert(t.key.clone(),t.comp.refused.clone());
                    comp_lv.insert(level_id.clone());
                    let cls: BTreeSet<String> = t.comp.refused.iter().map(|r| plan_refusal(r).0).collect();
                    for c in cls {
                        *comp.comp_refused_classes.entry(c).or_default() += 1;
                    }
                    let why: BTreeSet<String> = t.comp.refused.iter().map(|r| comp_reason(r)).collect();
                    for w in why {
                        *comp.comp_refused_reasons.entry(w).or_default() += 1;
                    }
                }
                comp.comp_talent_pairs_refused += usize::from(ctal);
                if has_tobj {
                    comp.talent_object_pairs += 1;
                }
                if !t.talent_refused.is_empty() || ctal {
                    comp.talent_object_pairs_refused += 1;
                    tobj_lv.insert(level_id.clone());
                }
                if !t.talent_refused.is_empty() || !t.skill_refused.is_empty() || !t.comp.refused.is_empty() {
                    clean = false;
                }
            }
            unclean += usize::from(!clean);
            comp.level_refusals.insert(level_id.clone(), tags.into_iter().collect());
            for e in spawned {
                let t = &level.enemies[e];
                if !t.talent_bb.is_empty() {
                    carrier_pairs += 1;
                    carrier_pairs_refused += usize::from(!t.talent_refused.is_empty());
                }
                for (k, _, _) in &t.talent_bb {
                    key_levels.entry(k.clone()).or_default().insert(level_id.clone());
                    lv_talent.insert(level_id.clone());
                }
                for k in &t.talent_refused {
                    refused_levels.entry(k.clone()).or_default().insert(level_id.clone());
                    lv_refused.insert(level_id.clone());
                }
            }
        }
    }
    let mut out = TalentCensus {
        levels: seen.len(),
        levels_with_talent: lv_talent.len(),
        levels_with_refused_talent: lv_refused.len(),
        carrier_spawns,
        carrier_spawns_refused,
        carrier_pairs,
        carrier_pairs_refused,
        refused_family_spawns,
        skill_levels: skill.levels.len(),
        skill_levels_refused: skill.levels_refused.len(),
        skill_pairs: skill.pairs,
        skill_pairs_refused: skill.pairs_refused,
        skill_spawns: skill.spawns,
        skill_spawns_refused: skill.spawns_refused,
        skill_executed_spawns: skill.executed,
        skill_refused_spawns: skill.refused,
        skill_object_outcomes: comp.skill_object_outcomes,
        comp_pairs: comp.comp_pairs,
        comp_pairs_refused: comp.comp_pairs_refused,
        comp_talent_pairs_refused: comp.comp_talent_pairs_refused,
        comp_levels_refused: comp_lv.len(),
        comp_spawns_refused: comp.comp_spawns_refused,
        comp_refused_classes: comp.comp_refused_classes,
        comp_refused_reasons: comp.comp_refused_reasons,
        comp_refused_objects: comp.comp_refused_objects,
        talent_object_pairs: comp.talent_object_pairs,
        talent_object_pairs_refused: comp.talent_object_pairs_refused,
        talent_object_levels_refused: tobj_lv.len(),
        talent_object_spawns_refused: comp.talent_object_spawns_refused,
        levels_enemy_clean: seen.len() - unclean,
        level_refusals: std::mem::take(&mut comp.level_refusals),
        ..Default::default()
    };
    let mut fam_levels: BTreeMap<String, (BTreeSet<String>, BTreeSet<String>)> = BTreeMap::new();
    let empty = BTreeSet::new();
    for (k, lv) in &key_levels {
        let rl = refused_levels.get(k).unwrap_or(&empty);
        out.keys.push((k.clone(), lv.len() as u32, rl.len() as u32));
        let fam = k.split_once('.').map(|x| x.0).unwrap_or(k).to_string();
        let e = fam_levels.entry(fam).or_default();
        e.0.extend(lv.iter().cloned());
        e.1.extend(rl.iter().cloned());
    }
    for (f, (a, b)) in fam_levels {
        out.families.insert(f, (a.len() as u32, b.len() as u32));
    }
    out.keys.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    out.keys_total = out.keys.len();
    // A key counts as covered when no carrier in any level refuses it.
    out.keys_covered = out.keys.iter().filter(|k| k.2 == 0).count();
    Ok(out)
}
