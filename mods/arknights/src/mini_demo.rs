//! Bundled copyright-neutral mini example dataset and live runner helpers for
//! `ak_rules`.
//!
//! Allows `ak_rules`, `td_cli --features ak-rules`, and `td_wasm --features ak-rules`
//! to run live battles, record deterministic replays, and verify hashes without
//! requiring any external game data directory.

use crate::data::GameData;
use crate::session::{Operation, Session};
use crate::snapshot::{BattleRoguelikeMeta, Direction, RoguelikeInput, Snapshot, SquadChar, SCHEMA};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::path::Path;

const RANGE_TABLE: &str = include_str!("../examples/mini/excel/range_table.json");
const CHARACTER_TABLE: &str = include_str!("../examples/mini/excel/character_table.json");
const SKILL_TABLE: &str = include_str!("../examples/mini/excel/skill_table.json");
const ENEMY_HANDBOOK: &str = include_str!("../examples/mini/excel/enemy_handbook_table.json");
const BUFF_TABLE: &str = include_str!("../examples/mini/buff_table.json");
const ENEMY_DB: &str = include_str!("../examples/mini/levels/enemydata/enemy_database.json");
const CUSTOM_PROFILES: &str = include_str!("../examples/mini/custom_profiles.json");
const LEVEL_OUTPOST: &str = include_str!("../examples/mini/levels/mini_outpost.json");
const LEVEL_CITADEL: &str = include_str!("../examples/mini/levels/mini_citadel.json");

pub const MINI_REPLAY_SCHEMA: &str = "ak_rules.mini-replay.v1";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MiniLevelInfo {
    pub id: String,
    pub name: String,
    pub description: String,
}

pub fn mini_levels() -> Vec<MiniLevelInfo> {
    vec![
        MiniLevelInfo {
            id: "mini_outpost".into(),
            name: "Outpost Choke".into(),
            description: "Single ground corridor with high platforms, aerial flankers, and the Iron Warden boss.".into(),
        },
        MiniLevelInfo {
            id: "mini_citadel".into(),
            name: "Citadel Fork".into(),
            description: "Dual-lane defense converging at a central choke with armored vanguards, sky drones, and the Iron Warden boss.".into(),
        },
    ]
}

pub fn mini_squad_ids() -> Vec<String> {
    vec![
        "unit_iron_bastion".into(),
        "unit_blade_striker".into(),
        "unit_sky_archer".into(),
        "unit_prism_caster".into(),
        "unit_lantern_medic".into(),
    ]
}

pub fn embedded_tables() -> Result<Map<String, Value>, String> {
    let mut m = Map::new();
    let entries = [
        ("excel/range_table.json", RANGE_TABLE),
        ("excel/character_table.json", CHARACTER_TABLE),
        ("excel/skill_table.json", SKILL_TABLE),
        ("excel/enemy_handbook_table.json", ENEMY_HANDBOOK),
        ("buff_table.json", BUFF_TABLE),
        ("levels/enemydata/enemy_database.json", ENEMY_DB),
        ("custom_profiles.json", CUSTOM_PROFILES),
        ("levels/mini_outpost.json", LEVEL_OUTPOST),
        ("levels/mini_citadel.json", LEVEL_CITADEL),
    ];
    for (k, raw) in entries {
        let v: Value = serde_json::from_str(raw).map_err(|e| format!("embedded {k}: {e}"))?;
        m.insert(k.to_string(), v);
    }
    Ok(m)
}

pub fn load_embedded_mini() -> Result<GameData, String> {
    GameData::from_tables(embedded_tables()?)
}

pub fn load_or_mini(path: Option<&Path>) -> Result<GameData, String> {
    match path {
        Some(p) => GameData::load(p),
        None => load_embedded_mini(),
    }
}

/// Load user-supplied JSON files (e.g. from a browser directory picker) into rule-table
/// overrides (`data/*.json`) and/or an in-memory `GameData`, returning `(Option<GameData>,
/// discovered_level_ids, rule_tables_loaded)`.
pub fn load_user_files<I>(files: I) -> Result<(Option<GameData>, Vec<String>, usize), String>
where
    I: IntoIterator<Item = (String, String)>,
{
    let mut rule_pairs: Vec<(String, String)> = Vec::new();
    let mut tables = Map::new();
    let mut levels: Vec<String> = Vec::new();

    for (raw_path, text) in files {
        let norm = raw_path.replace('\\', "/");
        let norm = norm.trim_start_matches("./").trim_start_matches('/');
        if let Some(idx) = norm.find("/data/") {
            let fname = &norm[idx + 6..];
            if !fname.contains('/') && fname.ends_with(".json") {
                rule_pairs.push((fname.to_string(), text));
                continue;
            }
        } else if let Some(fname) = norm.strip_prefix("data/") {
            if !fname.contains('/') && fname.ends_with(".json") {
                rule_pairs.push((fname.to_string(), text));
                continue;
            }
        }

        let canonical = if let Some(i) = norm.find("levels/enemydata/enemy_database.json") {
            Some(norm[i..].to_string())
        } else if let Some(i) = norm.find("excel/") {
            Some(norm[i..].to_string())
        } else if norm.ends_with("/buff_table.json") || norm == "buff_table.json" {
            Some("buff_table.json".to_string())
        } else if norm.ends_with("/custom_profiles.json") || norm == "custom_profiles.json" {
            Some("custom_profiles.json".to_string())
        } else if let Some(i) = norm.find("levels/") {
            let sub = &norm[i..];
            if sub.ends_with(".json") && !sub.contains("enemydata/") {
                Some(sub.to_ascii_lowercase())
            } else {
                None
            }
        } else {
            None
        };

        let Some(key) = canonical else { continue };
        let parsed: Value =
            serde_json::from_str(&text).map_err(|e| format!("parse {raw_path}: {e}"))?;
        if let Some(stem) = key
            .strip_prefix("levels/")
            .and_then(|s| s.strip_suffix(".json"))
        {
            if !stem.contains("enemydata") {
                levels.push(stem.to_string());
            }
        }
        tables.insert(key, parsed);
    }

    let rule_loaded = if !rule_pairs.is_empty() {
        crate::rule_data::load_files(rule_pairs)
    } else {
        0
    };

    if tables.is_empty() {
        return Ok((None, Vec::new(), rule_loaded));
    }

    let data = GameData::from_tables(tables)?;
    levels.sort();
    levels.dedup();
    Ok((Some(data), levels, rule_loaded))
}

pub fn build_mini_snapshot(level_id: &str, seed: i32, squad_ids: Option<&[String]>) -> Snapshot {
    let ids: Vec<String> = match squad_ids {
        Some(list) if !list.is_empty() => list.to_vec(),
        _ => mini_squad_ids(),
    };
    let squad = ids
        .into_iter()
        .map(|char_id| SquadChar {
            char_id,
            evolve_phase: 0,
            level: 40,
            main_skill_lvl: 1,
            skill_index: 0,
            potential_rank: 0,
            favor_point: 0,
            current_equip: None,
            battle_attributes: None,
        })
        .collect();
    Snapshot {
        schema: SCHEMA.into(),
        stage_id: level_id.into(),
        level_id: level_id.into(),
        replace_level_id: None,
        difficulty: "NORMAL".into(),
        roguelike_input: RoguelikeInput {
            outer_buffs: Vec::new(),
            relic_buffs: Vec::new(),
            extra_buffs: Vec::new(),
            hp: 3,
            max_hp: 3,
            shield: None,
            meta: BattleRoguelikeMeta {
                topic_id: String::new(),
                seed,
                box_info: None,
                box_info_order: None,
                rest: Map::new(),
            },
        },
        squad,
        deploy_script: Vec::new(),
        initialization_deploy_script: None,
        operation_targets: Vec::new(),
        skill_script: Vec::new(),
        extra_skills: Vec::new(),
        extra_skill_script: Vec::new(),
        devices: Vec::new(),
        device_script: Vec::new(),
        unit_rules: Vec::new(),
        finish_rules: Vec::new(),
        operator_buffs: Vec::new(),
        battle_stats: false,
        hidden_groups: Vec::new(),
        retreat_script: Vec::new(),
        ui_script: Vec::new(),
        random_group_picks: Vec::new(),
        game_mode_type: Some(0),
        max_ticks: 30 * 60 * 5,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MiniCommand {
    pub tick: u32,
    pub op: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub col: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uid: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MiniReplay {
    pub schema: String,
    pub level: String,
    pub seed: i32,
    pub squad: Vec<String>,
    pub commands: Vec<MiniCommand>,
    pub outcome: String,
    pub ticks: u32,
    pub life_point: i64,
    pub killed: u32,
    pub escaped: u32,
    pub refused_mechanisms: usize,
    pub event_sha256: String,
}

/// Deterministic scripted/greedy deployment & skill AI for live mini-data runs.
#[derive(Clone, Debug, Default)]
pub struct MiniAi {
    plan_index: usize,
    deployed_cards: BTreeSet<String>,
}

impl MiniAi {
    pub fn new() -> Self {
        Self::default()
    }

    fn plan_for(level_id: &str) -> &'static [(&'static str, i32, i32, &'static str)] {
        match level_id {
            "mini_citadel" => &[
                // Defender at the choke junction, Sniper & Caster & Medic on overlooking high tiles, Guard behind/flank
                ("unit_iron_bastion", 5, 2, "LEFT"),
                ("unit_sky_archer", 5, 3, "LEFT"),
                ("unit_lantern_medic", 6, 3, "LEFT"),
                ("unit_prism_caster", 6, 1, "LEFT"),
                ("unit_blade_striker", 4, 2, "LEFT"),
            ],
            _ => &[
                // mini_outpost: Defender at central choke (5,2), Sniper (5,3), Medic (6,3), Caster (5,1), Guard (6,2)
                ("unit_iron_bastion", 5, 2, "LEFT"),
                ("unit_sky_archer", 5, 3, "LEFT"),
                ("unit_lantern_medic", 6, 3, "LEFT"),
                ("unit_prism_caster", 5, 1, "LEFT"),
                ("unit_blade_striker", 6, 2, "LEFT"),
            ],
        }
    }

    /// Issue at most one deploy or any ready manual skills on the current frame,
    /// returning the commands queued so they can be logged into a replay.
    pub fn step(&mut self, session: &mut Session) -> Vec<MiniCommand> {
        let mut issued = Vec::new();
        if session.battle.outcome.is_some() {
            return issued;
        }
        let frame = session.battle.frame;
        let level_id = session.battle.level.level_id.clone();
        let plan = Self::plan_for(&level_id);
        while self.plan_index < plan.len() {
            let (card, col, row, dir) = plan[self.plan_index];
            if self.deployed_cards.contains(card) {
                self.plan_index += 1;
                continue;
            }
            let Some(ti) = (0..session.battle.n_squad)
                .find(|&i| session.battle.ops[i].char_id == card)
            else {
                self.plan_index += 1;
                continue;
            };
            if session.battle.cards[ti].on_field.is_some() {
                self.deployed_cards.insert(card.to_string());
                self.plan_index += 1;
                continue;
            }
            let order = crate::snapshot::DeployOrder {
                tick: frame,
                char_id: card.into(),
                row,
                col,
                direction: match dir {
                    "UP" => Direction::Up,
                    "DOWN" => Direction::Down,
                    "LEFT" => Direction::Left,
                    _ => Direction::Right,
                },
            };
            if session.battle.session_deploy_check(&order).is_ok() {
                let r = session.push_op(Operation::Deploy {
                    card: card.into(),
                    col,
                    row,
                    dir: dir.into(),
                });
                if r["queued"] == true {
                    issued.push(MiniCommand {
                        tick: frame,
                        op: "deploy".into(),
                        card: Some(card.into()),
                        col: Some(col),
                        row: Some(row),
                        dir: Some(dir.into()),
                        uid: None,
                    });
                    self.deployed_cards.insert(card.to_string());
                    self.plan_index += 1;
                }
            }
            break;
        }

        // Trigger ready manual skills when at least one enemy is alive on the field.
        if !session.battle.live_enemies.is_empty() {
            let ready: Vec<(u32, String)> = session
                .battle
                .live_ops
                .iter()
                .copied()
                .filter_map(|uid| {
                    let op = session.battle.world.op[uid as usize].as_ref()?;
                    let tpl = &session.battle.ops[op.template as usize];
                    let sk = tpl.skill.as_ref()?;
                    if sk.skill_type == crate::skill::SkillType::Manual
                        && session.battle.skill_ready(uid)
                    {
                        Some((uid, tpl.char_id.clone()))
                    } else {
                        None
                    }
                })
                .collect();
            for (uid, card) in ready {
                let r = session.push_op(Operation::Skill { uid, slot: None });
                if r["queued"] == true {
                    issued.push(MiniCommand {
                        tick: frame,
                        op: "skill".into(),
                        card: Some(card),
                        col: None,
                        row: None,
                        dir: None,
                        uid: Some(uid),
                    });
                }
            }
        }
        issued
    }
}

pub fn apply_mini_command(session: &mut Session, cmd: &MiniCommand) -> Result<(), String> {
    let op = match cmd.op.as_str() {
        "deploy" => Operation::Deploy {
            card: cmd.card.clone().ok_or("deploy missing card")?,
            col: cmd.col.ok_or("deploy missing col")?,
            row: cmd.row.ok_or("deploy missing row")?,
            dir: cmd.dir.clone().unwrap_or_else(|| "RIGHT".into()),
        },
        "skill" => Operation::Skill {
            uid: cmd.uid.ok_or("skill missing uid")?,
            slot: None,
        },
        "retreat" => Operation::Retreat {
            uid: cmd.uid.ok_or("retreat missing uid")?,
        },
        other => return Err(format!("unknown mini command op `{other}`")),
    };
    let r = session.push_op(op);
    if r["queued"] != true {
        return Err(format!("command rejected: {r}"));
    }
    Ok(())
}

pub fn run_mini_auto(
    data: &GameData,
    level_id: &str,
    seed: i32,
    strict: bool,
) -> Result<MiniReplay, String> {
    let snap = build_mini_snapshot(level_id, seed, None);
    let mut session = Session::new(data, &snap, &json!({ "strict": strict, "events": "core" }))?;
    let mut ai = MiniAi::new();
    let mut commands = Vec::new();
    while session.battle.outcome.is_none() && session.battle.frame < snap.max_ticks {
        if session.battle.frame % 6 == 0 {
            commands.extend(ai.step(&mut session));
        }
        session.step(1)?;
    }
    let summary = session.summary();
    Ok(MiniReplay {
        schema: MINI_REPLAY_SCHEMA.into(),
        level: level_id.into(),
        seed,
        squad: snap.squad.iter().map(|s| s.char_id.clone()).collect(),
        commands,
        outcome: summary["outcome"].as_str().unwrap_or("running").into(),
        ticks: summary["ticks"].as_u64().unwrap_or(0) as u32,
        life_point: summary["life_point"].as_i64().unwrap_or(0),
        killed: summary["killed"].as_u64().unwrap_or(0) as u32,
        escaped: summary["escaped"].as_u64().unwrap_or(0) as u32,
        refused_mechanisms: summary["refused_mechanisms"].as_u64().unwrap_or(0) as usize,
        event_sha256: summary["event_sha256"].as_str().unwrap_or("").into(),
    })
}

pub fn verify_mini_replay(
    data: &GameData,
    replay: &MiniReplay,
    strict: bool,
) -> Result<MiniReplay, String> {
    let snap = build_mini_snapshot(&replay.level, replay.seed, Some(&replay.squad));
    let mut session = Session::new(data, &snap, &json!({ "strict": strict, "events": "core" }))?;
    let mut idx = 0usize;
    while session.battle.outcome.is_none() && session.battle.frame < snap.max_ticks {
        while idx < replay.commands.len() && replay.commands[idx].tick <= session.battle.frame {
            apply_mini_command(&mut session, &replay.commands[idx])?;
            idx += 1;
        }
        session.step(1)?;
    }
    let summary = session.summary();
    let got = MiniReplay {
        schema: MINI_REPLAY_SCHEMA.into(),
        level: replay.level.clone(),
        seed: replay.seed,
        squad: replay.squad.clone(),
        commands: replay.commands.clone(),
        outcome: summary["outcome"].as_str().unwrap_or("running").into(),
        ticks: summary["ticks"].as_u64().unwrap_or(0) as u32,
        life_point: summary["life_point"].as_i64().unwrap_or(0),
        killed: summary["killed"].as_u64().unwrap_or(0) as u32,
        escaped: summary["escaped"].as_u64().unwrap_or(0) as u32,
        refused_mechanisms: summary["refused_mechanisms"].as_u64().unwrap_or(0) as usize,
        event_sha256: summary["event_sha256"].as_str().unwrap_or("").into(),
    };
    if got.outcome != replay.outcome
        || got.ticks != replay.ticks
        || got.event_sha256 != replay.event_sha256
    {
        return Err(format!(
            "replay mismatch on {}: expected {}@{} ({}), got {}@{} ({})",
            replay.level,
            replay.outcome,
            replay.ticks,
            replay.event_sha256,
            got.outcome,
            got.ticks,
            got.event_sha256
        ));
    }
    Ok(got)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_mini_outpost_and_citadel_clear_strict_and_reproduce() {
        let data = load_embedded_mini().expect("load embedded mini gamedata");
        let disk_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/mini");
        let disk_data = load_or_mini(Some(&disk_path)).expect("load disk mini gamedata");
        for lvl in mini_levels() {
            let rec = run_mini_auto(&data, &lvl.id, 1, true)
                .unwrap_or_else(|e| panic!("{} failed under strict: {e}", lvl.id));
            assert_eq!(rec.refused_mechanisms, 0, "{} had refusals", lvl.id);
            assert_eq!(rec.outcome, "win", "{} did not win (life={}, killed={}, escaped={})", lvl.id, rec.life_point, rec.killed, rec.escaped);
            assert!(rec.killed > 0, "{} killed count was 0", lvl.id);
            assert!(!rec.commands.is_empty(), "{} issued no commands", lvl.id);
            assert!(!rec.event_sha256.is_empty());
            let verified = verify_mini_replay(&data, &rec, true).expect("verify embedded replay");
            assert_eq!(verified.event_sha256, rec.event_sha256);
            let disk_verified = verify_mini_replay(&disk_data, &rec, true).expect("verify disk replay");
            assert_eq!(disk_verified.event_sha256, rec.event_sha256);
        }
    }
}
