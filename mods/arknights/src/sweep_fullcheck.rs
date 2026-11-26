//! Optional milestone evidence, using the ordinary event schema and battle path.
use crate::{
    battle::{Battle, Outcome},
    event::{JsonlSink, NullSink, Sink},
    snapshot::Snapshot,
};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs::{File, OpenOptions},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

pub fn parse_level_selection(text: &str) -> Result<BTreeSet<String>, String> {
    let rows: Vec<String> =
        serde_json::from_str(text).map_err(|e| format!("repair levels: {e}"))?;
    let set: BTreeSet<_> = rows.iter().cloned().collect();
    if set.is_empty() || set.len() != rows.len() || set.iter().any(|s| s.trim().is_empty()) {
        return Err("repair levels must be distinct nonempty level IDs".into());
    }
    Ok(set)
}

pub fn level_selection() -> Result<Option<BTreeSet<String>>, String> {
    std::env::var_os("AK_SWEEP_LEVELS_FILE")
        .map(|path| {
            let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            parse_level_selection(&text)
        })
        .transpose()
}

/// Milestone execution budget, not an implementation of a timed mission's
/// success rule. Reaching it without a natural terminal remains a timeout.
pub fn tick_limit(level: &Value) -> Result<u32, String> {
    let seconds = level["options"]["maxPlayTime"]
        .as_f64()
        .ok_or("level options.maxPlayTime missing")?;
    Ok(if seconds < 0.0 {
        100000
    } else {
        (seconds * 30.0).ceil().clamp(1.0, 100000.0) as u32
    })
}

pub trait SweepSink: Sink {
    fn finish(&mut self) -> Result<(), String>;
}
impl SweepSink for NullSink {
    fn finish(&mut self) -> Result<(), String> {
        Ok(())
    }
}
impl SweepSink for JsonlSink<BufWriter<File>> {
    fn finish(&mut self) -> Result<(), String> {
        self.out.flush().map_err(|e| e.to_string())
    }
}

pub fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::to_writer_pretty(&mut file, value).map_err(|e| e.to_string())
}

pub fn prepare_output(snap: &Snapshot) -> Result<Option<PathBuf>, String> {
    let Some(root) = std::env::var_os("AK_SWEEP_OUTPUT_DIR") else {
        return Ok(None);
    };
    let path = Path::new(&root).join(&snap.stage_id);
    std::fs::create_dir(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    write_json(
        &path.join("snapshot.json"),
        &serde_json::to_value(snap).map_err(|e| e.to_string())?,
    )?;
    Ok(Some(path))
}

pub fn file_sink(dir: &Path) -> Result<JsonlSink<BufWriter<File>>, String> {
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join("battle.events.jsonl"))
        .map_err(|e| e.to_string())?;
    Ok(JsonlSink::new(BufWriter::new(file)))
}

pub fn write_summary<S: Sink>(
    dir: &Path,
    b: &Battle<S>,
    o: Outcome,
    seconds: f64,
) -> Result<(), String> {
    let spawned: std::collections::BTreeSet<usize> = b
        .level
        .waves
        .iter()
        .flat_map(|w| &w.fragments)
        .flat_map(|f| &f.actions)
        .filter(|a| a.ty == 0 && a.hidden.is_none())
        .filter_map(|a| a.enemy)
        .collect();
    let enemies: Vec<Value> = spawned.iter().map(|&i| &b.level.enemies[i]).map(|e|json!({
        "key":e.key,"prefab":e.prefab,"name":e.name,"talent_bb":e.talent_bb,
        "skills":e.skills_raw,"talent_refused":e.talent_refused,"skill_refused":e.skill_refused,
        "component_refused":e.comp.refused,
    })).collect();
    write_json(
        &dir.join("summary.json"),
        &json!({
            "outcome":o.name(),"natural_terminal":matches!(o,Outcome::Win|Outcome::Lose),
            "ticks":b.frame,"wall_seconds":seconds,"life_point":b.life,"spawned":b.spawned,
            "killed":b.killed,"escaped":b.escaped,"enemies":enemies,
            "refused":b.refused.iter().map(|(m,d)|json!({"mechanism":format!("{m:?}"),"detail":d})).collect::<Vec<_>>(),
        }),
    )
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use crate as ak_game;
    include!("../../ak_game/tests/text_sweep_fullcheck.rs");
}
