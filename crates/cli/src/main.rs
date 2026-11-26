//! `td-cli`: command-line runner and verifier for `td_core` content packs.

mod render;

use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;
use td_core::pack::ai::{autoplay, GreedyAi};
use td_core::pack::battle::LoggedCommand;
use td_core::pack::prelude::*;
use td_core::pack::replay::{self, ReplayError};

const USAGE: &str = "\
td-cli - run, record, and verify td_core content packs

USAGE:
  td-cli validate <pack-dir>
  td-cli list <pack-dir>
  td-cli run <pack-dir> --level <id> [--squad a,b,c] [--seed N]
             [--auto | --commands <file.json>] [--events] [--out <replay.json>]
  td-cli record <pack-dir> --level <id> [--squad a,b,c] [--seed N] --out <replay.json>
  td-cli record <pack-dir> --plan <plan.json> --out <replay.json>
  td-cli replay <pack-dir> <replay.json>... [--update]
  td-cli verify-all <pack-dir>            verify every replays/*.json of the pack
  td-cli watch <pack-dir> --level <id> [--squad a,b,c] [--seed N]
               [--replay <file>] [--every N] [--delay-ms N] [--no-clear]
  td-cli bundle <pack-dir> <out.json>     pack every file into one JSON document
  td-cli bench <pack-dir> [--level <id>] [--repeat N]
  td-cli rules-list [--data <dir>]        (ak-rules feature) list bundled mini or external rule-pack data
  td-cli rules-run [--data <dir>] [--level <id>] [--seed N] [--out <replay.json>]
  td-cli rules-verify [--data <dir>] <replay.json>...
";

type Res<T> = Result<T, String>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match real_main(&args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

struct Flags {
    positional: Vec<String>,
    named: BTreeMap<String, String>,
    switches: Vec<String>,
}

fn parse_flags(args: &[String], value_flags: &[&str]) -> Res<Flags> {
    let mut f = Flags {
        positional: Vec::new(),
        named: BTreeMap::new(),
        switches: Vec::new(),
    };
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if let Some(name) = a.strip_prefix("--") {
            if value_flags.contains(&name) {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or_else(|| format!("--{name} needs a value"))?;
                f.named.insert(name.to_string(), v.clone());
            } else {
                f.switches.push(name.to_string());
            }
        } else {
            f.positional.push(a.clone());
        }
        i += 1;
    }
    Ok(f)
}

impl Flags {
    fn has(&self, s: &str) -> bool {
        self.switches.iter().any(|x| x == s)
    }
    fn num<T: std::str::FromStr>(&self, name: &str, default: T) -> Res<T> {
        match self.named.get(name) {
            None => Ok(default),
            Some(v) => v.parse().map_err(|_| format!("--{name}: bad number `{v}`")),
        }
    }
}

fn collect_files(dir: &Path, base: &Path, out: &mut BTreeMap<String, String>) -> Res<()> {
    let rd = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            collect_files(&p, base, out)?;
        } else if p.extension().is_some_and(|e| e == "json") {
            let rel = p
                .strip_prefix(base)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            let text =
                std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            out.insert(rel, text);
        }
    }
    Ok(())
}

fn read_files(dir: &str) -> Res<BTreeMap<String, String>> {
    let base = Path::new(dir);
    let mut files = BTreeMap::new();
    collect_files(base, base, &mut files)?;
    Ok(files)
}

fn load_pack(dir: &str) -> Res<Arc<ContentPack>> {
    let files = read_files(dir)?;
    ContentPack::from_files(&files)
        .map(Arc::new)
        .map_err(|e| e.to_string())
}

fn squad_for(pack: &ContentPack, level: &str, f: &Flags) -> Res<Vec<String>> {
    if let Some(s) = f.named.get("squad") {
        return Ok(s.split(',').map(|x| x.trim().to_string()).collect());
    }
    let lvl = pack
        .level(level)
        .ok_or_else(|| format!("unknown level `{level}`"))?;
    if lvl.def.suggested_squad.is_empty() {
        return Err("the level has no suggested_squad; pass --squad".into());
    }
    Ok(lvl.def.suggested_squad.clone())
}

fn level_flag(f: &Flags) -> Res<&str> {
    f.named
        .get("level")
        .map(|s| s.as_str())
        .ok_or_else(|| "--level <id> is required".to_string())
}

fn real_main(args: &[String]) -> Res<ExitCode> {
    let Some(cmd) = args.first() else {
        print!("{USAGE}");
        return Ok(ExitCode::from(2));
    };
    let rest = &args[1..];
    let vf = [
        "level", "squad", "seed", "commands", "out", "replay", "every", "delay-ms", "repeat",
        "plan", "data",
    ];
    let f = parse_flags(rest, &vf)?;
    match cmd.as_str() {
        "-h" | "--help" | "help" => {
            print!("{USAGE}");
            Ok(ExitCode::SUCCESS)
        }
        "validate" => cmd_validate(&f),
        "list" => cmd_list(&f),
        "run" => cmd_run(&f),
        "record" => cmd_record(&f),
        "replay" => cmd_replay(&f),
        "verify-all" => cmd_verify_all(&f),
        "watch" => cmd_watch(&f),
        "bundle" => cmd_bundle(&f),
        "bench" => cmd_bench(&f),
        #[cfg(feature = "ak-rules")]
        "rules-list" => cmd_rules_list(&f),
        #[cfg(feature = "ak-rules")]
        "rules-run" => cmd_rules_run(&f),
        #[cfg(feature = "ak-rules")]
        "rules-verify" => cmd_rules_verify(&f),
        #[cfg(not(feature = "ak-rules"))]
        "rules-list" | "rules-run" | "rules-verify" => {
            Err("rebuild td-cli with `--features ak-rules` to use rule-pack commands".into())
        }
        other => Err(format!("unknown command `{other}`\n\n{USAGE}")),
    }
}

fn pack_arg(f: &Flags) -> Res<&str> {
    f.positional
        .first()
        .map(|s| s.as_str())
        .ok_or_else(|| "missing <pack-dir>".to_string())
}

fn cmd_validate(f: &Flags) -> Res<ExitCode> {
    let dir = pack_arg(f)?;
    let files = read_files(dir)?;
    match ContentPack::from_files(&files) {
        Ok(p) => {
            println!(
                "ok: pack `{}` v{}: {} tiles, {} enemies, {} units, {} skills, {} buffs, {} levels",
                p.manifest.id,
                p.manifest.version,
                p.tiles.len(),
                p.enemies.len(),
                p.units.len(),
                p.skills.len(),
                p.buffs.len(),
                p.levels.len()
            );
            if !p.custom_effect_names().is_empty() {
                println!(
                    "needs custom effect handlers: {:?}",
                    p.custom_effect_names()
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Err(e) => {
            eprint!("{e}");
            Ok(ExitCode::from(1))
        }
    }
}

fn cmd_list(f: &Flags) -> Res<ExitCode> {
    let p = load_pack(pack_arg(f)?)?;
    println!("pack {} ({})", p.manifest.id, p.manifest.name);
    println!("levels:");
    for l in &p.levels {
        println!("  {:<16} {}", l.def.id, l.def.name);
    }
    println!("units:");
    for u in &p.units {
        println!(
            "  {:<12} {} cost {:>2} {:?}",
            u.id,
            u.glyph.unwrap_or(' '),
            u.cost,
            u.deploy
        );
    }
    println!("enemies:");
    for e in &p.enemies {
        println!(
            "  {:<12} {} hp {} {:?}",
            e.id,
            e.glyph.unwrap_or(' '),
            e.stats.hp,
            e.move_kind
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn new_battle(pack: &Arc<ContentPack>, f: &Flags) -> Res<Battle> {
    let level = level_flag(f)?.to_string();
    let squad = squad_for(pack, &level, f)?;
    let seed: u64 = f.num("seed", 1)?;
    Battle::new(pack.clone(), BattleConfig { level, squad, seed }).map_err(|e| e.to_string())
}

fn report(b: &Battle) {
    let r = replay::result_of(b);
    println!(
        "outcome: {:?}  ticks: {} ({:.1}s)  lives left: {}  events: {}  event hash: {}",
        r.outcome,
        r.ticks,
        r.ticks as f64 / TICKS_PER_SECOND as f64,
        r.lives,
        r.event_count,
        r.event_hash
    );
}

fn write_json<T: serde::Serialize>(path: &str, v: &T) -> Res<()> {
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    std::fs::write(path, text + "\n").map_err(|e| format!("{path}: {e}"))
}

fn cmd_run(f: &Flags) -> Res<ExitCode> {
    let pack = load_pack(pack_arg(f)?)?;
    let mut b = new_battle(&pack, f)?;
    let max = replay::DEFAULT_MAX_TICKS;
    if f.has("auto") {
        autoplay(&mut b, 6, max);
    } else if let Some(path) = f.named.get("commands") {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let cmds: Vec<LoggedCommand> =
            serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
        let mut next = 0;
        loop {
            while next < cmds.len() && cmds[next].tick <= b.tick() {
                if let Err(r) = b.apply(cmds[next].command.clone()) {
                    return Err(format!("command #{next} rejected: {r:?}"));
                }
                next += 1;
            }
            if b.outcome() != Outcome::Running || b.tick() >= max {
                break;
            }
            b.step();
        }
    } else {
        return Err("pass --auto or --commands <file>".into());
    }
    if f.has("events") {
        for ev in b.take_events() {
            println!("{}", serde_json::to_string(&ev).map_err(|e| e.to_string())?);
        }
    }
    report(&b);
    if let Some(out) = f.named.get("out") {
        write_json(out, &replay::record(&b))?;
        println!("replay written to {out}");
    }
    Ok(if b.outcome() == Outcome::Won {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    level: String,
    squad: Vec<String>,
    #[serde(default = "one")]
    seed: u64,
    deploys: Vec<PlanDeploy>,
    #[serde(default)]
    retreats: Vec<PlanRetreat>,
    #[serde(default = "yes")]
    auto_skills: bool,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanDeploy {
    tick: u32,
    unit: String,
    at: [i32; 2],
    #[serde(default)]
    dir: Dir,
    #[serde(default)]
    optional: bool,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanRetreat {
    tick: u32,
    at: [i32; 2],
}

fn one() -> u64 {
    1
}
fn yes() -> bool {
    true
}

fn play_plan(pack: &Arc<ContentPack>, plan: &Plan) -> Res<Battle> {
    let mut b = Battle::new(
        pack.clone(),
        BattleConfig {
            level: plan.level.clone(),
            squad: plan.squad.clone(),
            seed: plan.seed,
        },
    )
    .map_err(|e| e.to_string())?;
    let mut deploys: Vec<&PlanDeploy> = plan.deploys.iter().collect();
    deploys.sort_by_key(|d| d.tick);
    let mut retreats: Vec<&PlanRetreat> = plan.retreats.iter().collect();
    retreats.sort_by_key(|r| r.tick);
    let (mut di, mut ri) = (0, 0);
    while b.outcome() == Outcome::Running && b.tick() < replay::DEFAULT_MAX_TICKS {
        while ri < retreats.len() && retreats[ri].tick <= b.tick() {
            b.apply(Command::Retreat {
                at: retreats[ri].at,
            })
            .map_err(|r| format!("retreat at tick {} rejected: {r:?}", b.tick()))?;
            ri += 1;
        }
        while di < deploys.len() && deploys[di].tick <= b.tick() {
            let d = deploys[di];
            let res = b.apply(Command::Deploy {
                unit: d.unit.clone(),
                at: d.at,
                dir: d.dir,
            });
            if let Err(r) = res {
                if !d.optional {
                    return Err(format!(
                        "deploy of `{}` at tick {} rejected: {r:?}",
                        d.unit,
                        b.tick()
                    ));
                }
            }
            di += 1;
        }
        if plan.auto_skills && b.tick() % 5 == 0 {
            let v = b.view();
            for e in v.entities.iter().filter(|e| e.team == Team::Player) {
                let Some(tile) = e.tile else { continue };
                for (slot, s) in e.skills.iter().enumerate() {
                    if s.ready {
                        let _ = b.apply(Command::Skill { at: tile, slot });
                        break;
                    }
                }
            }
        }
        b.step();
    }
    Ok(b)
}

fn cmd_record(f: &Flags) -> Res<ExitCode> {
    let pack = load_pack(pack_arg(f)?)?;
    let out = f
        .named
        .get("out")
        .ok_or_else(|| "--out <file> is required".to_string())?;
    let b = if let Some(p) = f.named.get("plan") {
        let text = std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))?;
        let plan: Plan = serde_json::from_str(&text).map_err(|e| format!("{p}: {e}"))?;
        play_plan(&pack, &plan)?
    } else {
        let mut b = new_battle(&pack, f)?;
        autoplay(&mut b, 6, replay::DEFAULT_MAX_TICKS);
        b
    };
    report(&b);
    write_json(out, &replay::record(&b))?;
    println!("replay written to {out}");
    Ok(ExitCode::SUCCESS)
}

fn load_replay(path: &str) -> Res<Replay> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))
}

fn verify_one(pack: &Arc<ContentPack>, path: &str, update: bool) -> Res<bool> {
    let mut rp = load_replay(path)?;
    match replay::verify(pack.clone(), &rp, Registry::new()) {
        Ok(res) => {
            println!(
                "ok   {path}: {:?} at tick {} hash {}",
                res.outcome, res.ticks, res.event_hash
            );
            Ok(true)
        }
        Err(ReplayError::Mismatch { actual, .. }) if update => {
            rp.result = Some(*actual.clone());
            write_json(path, &rp)?;
            println!("upd  {path}: result rewritten ({})", actual.event_hash);
            Ok(true)
        }
        Err(e) => {
            println!("FAIL {path}: {e}");
            Ok(false)
        }
    }
}

fn cmd_replay(f: &Flags) -> Res<ExitCode> {
    let pack = load_pack(pack_arg(f)?)?;
    let update = f.has("update");
    let mut ok = true;
    for p in f.positional.iter().skip(1) {
        if update {
            let mut rp = load_replay(p)?;
            if rp.result.is_none() {
                let b = replay::run(
                    pack.clone(),
                    &rp,
                    Registry::new(),
                    replay::DEFAULT_MAX_TICKS,
                )
                .map_err(|e| e.to_string())?;
                rp.result = Some(replay::result_of(&b));
                write_json(p, &rp)?;
            }
        }
        ok &= verify_one(&pack, p, update)?;
    }
    Ok(if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

fn cmd_verify_all(f: &Flags) -> Res<ExitCode> {
    let dir = pack_arg(f)?;
    let pack = load_pack(dir)?;
    let files = read_files(dir)?;
    let mut ok = true;
    let mut n = 0;
    for path in files.keys().filter(|k| k.starts_with("replays/")) {
        let full = Path::new(dir).join(path);
        ok &= verify_one(&pack, &full.to_string_lossy(), false)?;
        n += 1;
    }
    if n == 0 {
        return Err("the pack has no replays/*.json".into());
    }
    Ok(if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

fn cmd_watch(f: &Flags) -> Res<ExitCode> {
    let pack = load_pack(pack_arg(f)?)?;
    let every: u32 = f.num("every", 6)?;
    let delay: u64 = f.num("delay-ms", 60)?;
    let clear = !f.has("no-clear");
    let (mut b, cmds) = if let Some(p) = f.named.get("replay") {
        let rp = load_replay(p)?;
        let b = Battle::new(
            pack.clone(),
            BattleConfig {
                level: rp.level.clone(),
                squad: rp.squad.clone(),
                seed: rp.seed,
            },
        )
        .map_err(|e| e.to_string())?;
        (b, Some(rp.commands))
    } else {
        (new_battle(&pack, f)?, None)
    };
    let mut ai = GreedyAi::new();
    let mut next = 0;
    let max = replay::DEFAULT_MAX_TICKS;
    loop {
        if let Some(cmds) = &cmds {
            while next < cmds.len() && cmds[next].tick <= b.tick() {
                b.apply(cmds[next].command.clone())
                    .map_err(|r| format!("command #{next} rejected: {r:?}"))?;
                next += 1;
            }
        } else if b.tick() % 6 == 0 {
            for c in ai.decide(&b) {
                let _ = b.apply(c);
            }
        }
        if b.tick() % every == 0 || b.outcome() != Outcome::Running {
            if clear {
                print!("\x1b[2J\x1b[H");
            }
            println!("{}", render::frame(&b));
            if delay > 0 {
                std::thread::sleep(std::time::Duration::from_millis(delay));
            }
        }
        if b.outcome() != Outcome::Running || b.tick() >= max {
            break;
        }
        b.step();
    }
    report(&b);
    Ok(ExitCode::SUCCESS)
}

fn cmd_bundle(f: &Flags) -> Res<ExitCode> {
    let dir = pack_arg(f)?;
    let out = f
        .positional
        .get(1)
        .ok_or_else(|| "missing <out.json>".to_string())?;
    let files = read_files(dir)?;
    ContentPack::from_files(&files).map_err(|e| e.to_string())?;
    write_json(out, &json!({ "files": files }))?;
    println!("bundle written to {out}");
    Ok(ExitCode::SUCCESS)
}

fn cmd_bench(f: &Flags) -> Res<ExitCode> {
    let pack = load_pack(pack_arg(f)?)?;
    let repeat: u32 = f.num("repeat", 20)?;
    let levels: Vec<String> = match f.named.get("level") {
        Some(l) => vec![l.clone()],
        None => pack.levels.iter().map(|l| l.def.id.clone()).collect(),
    };
    for id in levels {
        let squad = squad_for(&pack, &id, f)?;
        let mut ticks = 0u64;
        let mut events = 0u64;
        let start = Instant::now();
        for seed in 0..repeat {
            let mut b = Battle::new(
                pack.clone(),
                BattleConfig {
                    level: id.clone(),
                    squad: squad.clone(),
                    seed: seed as u64,
                },
            )
            .map_err(|e| e.to_string())?;
            autoplay(&mut b, 6, replay::DEFAULT_MAX_TICKS);
            ticks += b.tick() as u64;
            events += b.event_count();
        }
        let secs = start.elapsed().as_secs_f64();
        println!(
            "{:<16} {:>9.0} ticks/s  ({} ticks, {} events in {:.2}s, {} battles)",
            id,
            ticks as f64 / secs,
            ticks,
            events,
            secs,
            repeat
        );
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(feature = "ak-rules")]
fn load_rules_data(f: &Flags) -> Res<ak_rules::data::GameData> {
    let path = f.named.get("data").map(Path::new);
    ak_rules::data::GameData::load_or_mini(path)
}

#[cfg(feature = "ak-rules")]
fn cmd_rules_list(f: &Flags) -> Res<ExitCode> {
    let data = load_rules_data(f)?;
    println!("rule-pack data root: {}", data.root.display());
    println!("example levels:");
    for lvl in ak_rules::mini_demo::mini_levels() {
        println!("  {:<16} {} — {}", lvl.id, lvl.name, lvl.description);
    }
    println!("default squad:");
    for id in ak_rules::mini_demo::mini_squad_ids() {
        let name = data.character_table[&id]["name"].as_str().unwrap_or(&id);
        let prof = data.character_table[&id]["profession"].as_str().unwrap_or("");
        println!("  {:<20} {:<12} {}", id, name, prof);
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(feature = "ak-rules")]
fn cmd_rules_run(f: &Flags) -> Res<ExitCode> {
    let data = load_rules_data(f)?;
    let level = f
        .named
        .get("level")
        .map(String::as_str)
        .unwrap_or("mini_outpost");
    let seed: i32 = f.num("seed", 1)?;
    let rec = ak_rules::mini_demo::run_mini_auto(&data, level, seed, true)?;
    println!(
        "outcome: {}  ticks: {} ({:.1}s)  lives: {}  killed: {}  escaped: {}  refusals: {}  event_sha256: {}",
        rec.outcome,
        rec.ticks,
        rec.ticks as f64 / 30.0,
        rec.life_point,
        rec.killed,
        rec.escaped,
        rec.refused_mechanisms,
        rec.event_sha256
    );
    if let Some(out) = f.named.get("out") {
        if let Some(parent) = Path::new(out).parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
            }
        }
        write_json(out, &rec)?;
        println!("replay written to {out}");
    }
    Ok(if rec.outcome == "win" && rec.refused_mechanisms == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

#[cfg(feature = "ak-rules")]
fn cmd_rules_verify(f: &Flags) -> Res<ExitCode> {
    if f.positional.is_empty() {
        return Err("missing <replay.json>".into());
    }
    let data = load_rules_data(f)?;
    let mut ok = true;
    for path in &f.positional {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let rp: ak_rules::mini_demo::MiniReplay =
            serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
        match ak_rules::mini_demo::verify_mini_replay(&data, &rp, true) {
            Ok(got) => {
                println!(
                    "ok   {path}: {} at tick {} hash {}",
                    got.outcome, got.ticks, got.event_sha256
                );
            }
            Err(e) => {
                println!("FAIL {path}: {e}");
                ok = false;
            }
        }
    }
    Ok(if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}
