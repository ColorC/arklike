//! C10-O operator x skill combination census (`m1run --operator-combos`).
//!
//! Every playable operator (character_table `char_*`, profession not TOKEN /
//! TRAP, `isNotObtainable` false) at its top phase and that phase's max
//! level, potential 0, no module, once per skill. The skill level is the
//! top level the phase allows: E2 -> the skill's last level (mastery 3 when
//! the skill has 10 levels), E1 -> at most 7, E0 -> at most 4 (game rule:
//! skill levels 5-7 need E1, masteries need E2).
//!
//! A combination is *fully executable* when `GameData::operator` gives no
//! refusal for it -- the same compile the battle uses, so the census and
//! the run cannot disagree. Each refusal is listed with its mechanism and
//! detail; `scripts/m1_operator_census.py` turns them into curve items.

use crate::data::GameData;
use crate::snapshot::SquadChar;
use serde_json::{json, Value};

/// Stars (1..6) from character_table `rarity` (0-based int or `TIER_n`).
pub fn stars(c: &Value) -> i64 {
    match &c["rarity"] {
        Value::Number(n) => n.as_i64().unwrap_or(0) + 1,
        Value::String(s) => s.trim_start_matches("TIER_").parse().unwrap_or(0),
        _ => 0,
    }
}

pub fn playable(id: &str, c: &Value) -> bool {
    id.starts_with("char_") && !matches!(c["profession"].as_str(), Some("TOKEN") | Some("TRAP")) && !c["isNotObtainable"].as_bool().unwrap_or(false)
}

/// The census squad entry of one operator x skill.
pub fn entry(data: &GameData, char_id: &str, skill_index: usize) -> Option<SquadChar> {
    let c = &data.character_table[char_id];
    let phases = c["phases"].as_array()?;
    let phase = phases.len().checked_sub(1)?;
    let level = phases[phase]["maxLevel"].as_i64().unwrap_or(1);
    // An operator without skills: one entry, skill level 1.
    let n = match c["skills"][skill_index]["skillId"].as_str() {
        Some(sid) => data.skill_table[sid]["levels"].as_array().map(|a| a.len()).unwrap_or(1).max(1),
        None if skill_index == 0 && c["skills"].as_array().map_or(true, |a| a.is_empty()) => 1,
        None => return None,
    };
    let cap = match phase {
        0 => 4,
        1 => 7,
        _ => n,
    };
    Some(SquadChar { char_id: char_id.to_string(), evolve_phase: phase, level, main_skill_lvl: n.min(cap), skill_index, potential_rank: 0, favor_point: 0, current_equip: None, battle_attributes: None })
}

pub fn combos(data: &GameData) -> Value {
    let mut rows = Vec::new();
    let mut ops = 0usize;
    let mut full = 0usize;
    let (mut skills_ok, mut skills_n) = (0usize, 0usize);
    let (mut talents_ok, mut talents_n) = (0usize, 0usize);
    let (mut traits_ok, mut traits_n) = (0usize, 0usize);
    let mut ids: Vec<&String> = data.character_table.as_object().map(|o| o.keys().collect()).unwrap_or_default();
    ids.sort();
    for id in ids {
        let c = &data.character_table[id.as_str()];
        if !playable(id, c) {
            continue;
        }
        ops += 1;
        let n_sk = c["skills"].as_array().map(|a| a.len()).unwrap_or(0);
        let mut op_rows = Vec::new();
        // One squad entry per skill (an operator without skills: one row).
        for si in 0..n_sk.max(1) {
            let Some(sc) = entry(data, id, si) else { continue };
            let t = match data.operator(&sc) {
                Ok(t) => t,
                Err(e) => {
                    op_rows.push(json!({"char": id, "skill_index": si, "error": e}));
                    continue;
                }
            };
            let refusals: Vec<Value> = t.refusals.iter().map(|(m, d)| json!({"mech": format!("{m:?}"), "detail": d})).collect();
            let skill_ok = t.skill.as_ref().map(|s| s.family.supported());
            op_rows.push(json!({
                "char": id, "name": t.name, "stars": stars(c), "profession": t.profession, "sub_profession": t.sub_profession,
                "phase": sc.evolve_phase, "level": sc.level, "skill_index": si, "skill_lvl": sc.main_skill_lvl,
                "skill": t.skill.as_ref().map(|s| s.skill_id.clone()),
                "skill_family": t.skill.as_ref().map(|s| s.family.label()),
                "skill_ok": skill_ok,
                "trait_ok": !t.refusals.iter().any(|(m, _)| matches!(m, crate::backend::Mech::OperatorTrait | crate::backend::Mech::MedicHealOther | crate::backend::Mech::SplashOrMultiTarget)),
                "talents_refused": t.refusals.iter().filter(|(m, _)| *m == crate::backend::Mech::OperatorTalent).count(),
                "refusals": refusals,
                "full": t.refusals.is_empty(),
                "talents_prefab": t.comp_talent_idx,
                // The C3 / C4 / C10-O shape family of each unlocked talent
                // (what it was before the prefab path; migration audit).
                "talents_shape": c["talents"].as_array().into_iter().flatten().enumerate().filter_map(|(ti, tl)| crate::optalent::active_candidate(tl, sc.evolve_phase as i64, sc.level, sc.potential_rank as i64).map(|cand| json!([ti, crate::optalent::classify(cand).0.label(), match crate::opcomp::compile_talent(cand, id, ti, t.skill_switch.as_ref().map(|(m, n)| (*m, n.as_str()))) { Some(Ok(_)) => "ok".to_string(), Some(Err(e)) => crate::opcomp::refusal_label(&e), None => "no_prefab_object".to_string() }]))).collect::<Vec<_>>(),
                "talent_text_diffs": t.talent_text_diffs,
                // C12-O: skill prefab text assertion differences (column added).
                "skill_text_diffs": t.skill_text_diffs,
            }));
        }
        // Operator-level tallies (talents / trait counted once per operator).
        if let Some(r) = op_rows.iter().find(|r| r.get("error").is_none()) {
            let unlocked = c["talents"].as_array().map(|a| a.iter().filter(|t| crate::optalent::active_candidate(t, r["phase"].as_i64().unwrap_or(0), r["level"].as_i64().unwrap_or(1), 0).is_some()).count()).unwrap_or(0);
            talents_n += unlocked;
            talents_ok += unlocked.saturating_sub(r["talents_refused"].as_u64().unwrap_or(0) as usize);
            traits_n += 1;
            traits_ok += usize::from(r["trait_ok"].as_bool() == Some(true));
        }
        for r in &op_rows {
            if r["skill"].is_string() {
                skills_n += 1;
                skills_ok += usize::from(r["skill_ok"].as_bool() == Some(true));
            }
            full += usize::from(r["full"].as_bool() == Some(true));
        }
        rows.extend(op_rows);
    }
    json!({
        "schema": "ak_game.operator-combos.v1",
        "rule": "top phase, its max level, potential 0, no module; skill level = top level the phase allows (E0 4, E1 7, E2 last); full = GameData::operator gives no refusal",
        "operators": ops, "combos": rows.len(), "full": full,
        "skills": {"executable": skills_ok, "total": skills_n},
        "talents_unlocked": {"executable": talents_ok, "total": talents_n},
        "traits": {"executable": traits_ok, "total": traits_n},
        "rows": rows,
    })
}
