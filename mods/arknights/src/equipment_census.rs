//! Ordinary module compilation coverage. Reporting never executes battles.
use crate::{data::GameData, snapshot::SquadChar};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub fn table_ids(table: &Value) -> Result<Vec<String>, String> {
    let table = table
        .as_object()
        .ok_or("battle equipment table must be an object")?;
    if table.is_empty() {
        return Err("battle equipment table is empty".into());
    }
    Ok(table.keys().cloned().collect())
}

fn read(data: &GameData, name: &str) -> Result<Value, String> {
    data.read_table(&format!("excel/{name}"))
}

// Only level-dependent branches are candidate/unlock selection. Attributes
// interpolate between authored keyframes without introducing compile branches.
// Keep every authored boundary and its preceding level, plus both endpoints;
// skill levels and potentials are never collapsed to their endpoints.
fn boundaries(v: &Value, elite: i64, low: i64, high: i64, out: &mut BTreeSet<i64>) {
    match v {
        Value::Object(m) => {
            if v["phase"].as_i64() == Some(elite) {
                if let Some(n) = v["level"].as_i64() {
                    for n in [n - 1, n] {
                        if n >= low && n <= high {
                            out.insert(n);
                        }
                    }
                }
            }
            for x in m.values() {
                boundaries(x, elite, low, high, out);
            }
        }
        Value::Array(a) => {
            for x in a {
                boundaries(x, elite, low, high, out);
            }
        }
        _ => {}
    }
}

fn check_entry(
    key: &str,
    meta: &Value,
    module: &Value,
    chars: &Value,
    skills: &Value,
    compile: &mut impl FnMut(&SquadChar, &Value) -> Vec<String>,
) -> Result<Value, String> {
    let id = meta["charId"].as_str().ok_or("module owner missing")?;
    let c = chars.get(id).ok_or("module owner asset missing")?;
    let phases = c["phases"].as_array().ok_or("owner phases missing")?;
    let unlock = meta["unlockEvolvePhase"]
        .as_u64()
        .ok_or("module unlock phase missing")? as usize;
    let unlock_level = meta["unlockLevel"]
        .as_i64()
        .ok_or("module unlock level missing")?;
    let max_potential = c["potentialRanks"]
        .as_array()
        .ok_or("owner potential ranks missing")?
        .len();
    let selected_skills = c["skills"].as_array().ok_or("owner skills missing")?;
    let module_phases = module["phases"]
        .as_array()
        .filter(|a| !a.is_empty())
        .ok_or("module phases missing/empty")?;
    let mut cases = 0usize;
    let mut seen_levels = BTreeSet::new();
    for ph in module_phases {
        let module_level = ph["equipLevel"]
            .as_i64()
            .filter(|n| *n > 0)
            .ok_or("module level invalid")?;
        if !seen_levels.insert(module_level) {
            return Err("duplicate module level".into());
        }
        let mut maps = vec![json!({"tags":[]})];
        let tags = ph["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p["validInMapTag"].as_str())
            .collect::<BTreeSet<_>>();
        maps.extend(tags.into_iter().map(|tag| json!({"tags":[tag]})));
        for elite in unlock..phases.len() {
            let max = phases[elite]["maxLevel"]
                .as_i64()
                .ok_or("owner max level missing")?;
            let min = unlock_level.max(1);
            if min > max {
                continue;
            }
            let mut levels = BTreeSet::from([min, max]);
            boundaries(c, elite as i64, min, max, &mut levels);
            boundaries(ph, elite as i64, min, max, &mut levels);
            for level in levels {
                for potential in 0..=max_potential {
                    for sk in 0..selected_skills.len().max(1) {
                        let s = &c["skills"][sk];
                        if s["unlockCond"]["phase"]
                            .as_u64()
                            .is_some_and(|n| n > elite as u64)
                            || s["unlockCond"]["phase"].as_u64() == Some(elite as u64)
                                && s["unlockCond"]["level"].as_i64().is_some_and(|n| n > level)
                        {
                            continue;
                        }
                        let rank_count = if selected_skills.is_empty() {
                            1
                        } else {
                            let sid = s["skillId"].as_str().ok_or("selected skill id missing")?;
                            let count = skills[sid]["levels"]
                                .as_array()
                                .filter(|a| !a.is_empty())
                                .ok_or("selected skill levels missing/empty")?
                                .len();
                            count.min(match elite {
                                0 => 4,
                                1 => 7,
                                _ => count,
                            })
                        };
                        for skill_level in 1..=rank_count {
                            // Mastery unlocks may include a level boundary.
                            if skill_level > 7 {
                                let cond = &s["levelUpCostCond"][skill_level - 8]["unlockCond"];
                                if cond["phase"].as_u64().is_some_and(|n| n > elite as u64)
                                    || cond["phase"].as_u64() == Some(elite as u64)
                                        && cond["level"].as_i64().is_some_and(|n| n > level)
                                {
                                    continue;
                                }
                            }
                            let sc: SquadChar = serde_json::from_value(json!({"charId":id,"evolvePhase":elite,"level":level,"potentialRank":potential,"skillIndex":sk,"mainSkillLvl":skill_level,"currentEquip":json!({"key":key,"level":module_level}).to_string()})).map_err(|e| e.to_string())?;
                            for map in &maps {
                                cases += 1;
                                let errors = compile(&sc, map);
                                if !errors.is_empty() {
                                    return Ok(
                                        json!({"owner":id,"covered":false,"complete":false,"cases_checked":cases,"refused_configuration":serde_json::to_value(&sc).map_err(|e|e.to_string())?,"refused_map_tags":map["tags"],"refused":errors}),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if cases == 0 {
        return Err("no legal module configurations".into());
    }
    Ok(json!({"owner":id,"covered":true,"complete":true,"cases_checked":cases,"refused":[]}))
}

fn run(
    meta: &Value,
    battle: &Value,
    chars: &Value,
    skills: &Value,
    ids: &[String],
    mut compile: impl FnMut(&SquadChar, &Value) -> Vec<String>,
) -> Result<Value, String> {
    let all = table_ids(battle)?;
    let mut entries = BTreeMap::new();
    for key in ids {
        if !all.contains(key) {
            return Err(format!("module key absent from battle table: {key}"));
        }
        if entries.contains_key(key) {
            return Err(format!("duplicate module key: {key}"));
        }
        let entry = check_entry(key, &meta["equipDict"][key], &battle[key], chars, skills, &mut compile)
            .unwrap_or_else(|e| json!({"covered":false,"complete":false,"cases_checked":0,"refused":[format!("{key}: {e}")]}));
        entries.insert(key.clone(), entry);
    }
    let covered = entries
        .values()
        .filter(|e| e["covered"] == true && e["complete"] == true)
        .count();
    Ok(
        json!({"schema":"ak_game.module-compile-coverage.v2","scope":"supplied module keys","game_tag":"roguelike","covered":covered,"total":ids.len(),"table_total":all.len(),"table_ids":all,"entries":entries}),
    )
}

pub fn census_ids(data: &GameData, ids: &[String]) -> Result<Value, String> {
    run(
        &read(data, "uniequip_table.json")?,
        &read(data, "battle_equip_table.json")?,
        &data.character_table,
        &data.skill_table,
        ids,
        |sc, map| match data.operator_with_equipment_context(sc, &[], Some(map), Some("roguelike"))
        {
            Err(e) => vec![e],
            Ok(t) => t
                .refusals
                .iter()
                .map(|(kind, e)| format!("{kind:?}: {e}"))
                .chain(t.talent_text_diffs.iter().cloned())
                .collect(),
        },
    )
}

// Each worker keeps the exact existing per-module configuration order.
// Only independent module keys run concurrently; no case is sampled away.
fn merge_reports(ids: &[String], parts: Vec<Value>) -> Result<Value, String> {
    let expected=ids.iter().cloned().collect::<BTreeSet<_>>();
    if expected.len()!=ids.len(){return Err("duplicate expected module key".into());}
    let mut report=None;
    let mut entries=BTreeMap::new();
    for part in parts {
        if part["schema"]!="ak_game.module-compile-coverage.v2" || part["table_ids"]!=json!(ids) || part["table_total"]!=json!(ids.len()) {
            return Err("worker module table differs from complete table".into());
        }
        for (key,value) in part["entries"].as_object().ok_or("worker module entries missing")? {
            if !expected.contains(key)||entries.insert(key.clone(),value.clone()).is_some(){return Err(format!("unexpected/duplicate worker module key: {key}"));}
        }
        if report.is_none(){report=Some(part);}
    }
    if entries.keys().cloned().collect::<BTreeSet<_>>()!=expected{return Err("worker module result is incomplete".into());}
    let mut report=report.ok_or("no worker module results")?;
    report["covered"]=json!(entries.values().filter(|e|e["covered"]==true&&e["complete"]==true).count());
    report["total"]=json!(ids.len());
    report["entries"]=json!(entries);
    Ok(report)
}

pub fn census(data: &GameData) -> Result<Value, String> {
    let started = std::time::Instant::now();
    let ids = table_ids(&read(data, "battle_equip_table.json")?)?;
    let workers=4usize;
    let chunk_size=(ids.len()+workers-1)/workers;
    let parts=std::thread::scope(|scope| {
        let handles=ids.chunks(chunk_size).map(|chunk|scope.spawn(move ||census_ids(data,chunk))).collect::<Vec<_>>();
        handles.into_iter().map(|handle|handle.join().map_err(|_|"module compiler worker panicked".to_string()).and_then(|result|result)).collect::<Result<Vec<_>,String>>()
    })?;
    let mut result = merge_reports(&ids,parts)?;
    result["compiler_workers"]=json!(workers);
    result["scope"] = json!("every battle_equip_table key; all legal compile branches");
    result["elapsed_ms"] = json!(started.elapsed().as_millis() as u64);
    let cases = result["entries"]
        .as_object()
        .ok_or("module entries missing")?
        .values()
        .try_fold(0u64, |sum, entry| {
            entry["cases_checked"]
                .as_u64()
                .map(|n| sum + n)
                .ok_or("module case count missing")
        })?;
    result["cases_checked"] = json!(cases);
    let previous: Vec<String> =
        serde_json::from_str(crate::rule_data_str!("module_runtime_ids.json"))
            .map_err(|e| e.to_string())?;
    let wave48: Vec<String> =
        serde_json::from_str(crate::rule_data_str!("module_runtime_wave48_ids.json"))
            .map_err(|e| e.to_string())?;
    for (name, members) in [("previous_357", previous), ("wave48_64", wave48)] {
        let covered = members
            .iter()
            .filter(|key| result["entries"][key.as_str()]["covered"] == true)
            .count();
        result["groups"][name] = json!({"covered":covered,"total":members.len()});
    }
    Ok(result)
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    fn sample() -> (Value, Value, Value, Value) {
        (
            json!({"equipDict":{"module":{"charId":"owner","unlockEvolvePhase":2,"unlockLevel":40}}}),
            json!({"module":{"phases":[{"equipLevel":1,"parts":[]}]}}),
            json!({"owner":{"phases":[{},{},{"maxLevel":60}],"potentialRanks":[],"talents":[{"candidates":[{"unlockCondition":{"phase":2,"level":50}}]}],"skills":[{"skillId":"skill","unlockCond":{"phase":0,"level":1}}]}}),
            json!({"skill":{"levels":[{},{},{}]}}),
        )
    }
    #[test]
    fn middle_candidate_and_skill_rank_refusals_are_not_covered() {
        let (u, b, c, s) = sample();
        let r = run(&u, &b, &c, &s, &["module".into()], |sc, _| {
            if sc.level == 50 && sc.main_skill_lvl == 2 {
                vec!["middle rank denied".into()]
            } else {
                vec![]
            }
        })
        .unwrap();
        assert_eq!(r["covered"], 0);
        assert_eq!(r["entries"]["module"]["refused_configuration"]["level"], 50);
        assert_eq!(
            r["entries"]["module"]["refused_configuration"]["mainSkillLvl"],
            2
        );
    }
    #[test]
    fn worker_reports_merge_every_entry_and_preserve_refusals() {
        let ids=vec!["a".to_string(),"b".to_string()];
        let part=|key:&str,covered:bool|json!({"schema":"ak_game.module-compile-coverage.v2","table_ids":ids,"table_total":2,"entries":{key:{"covered":covered,"complete":covered,"cases_checked":1,"refused":if covered{vec![]}else{vec!["middle rejected"]}}}});
        let result=merge_reports(&ids,vec![part("b",false),part("a",true)]).unwrap();
        assert_eq!(result["total"],2);assert_eq!(result["covered"],1);
        assert_eq!(result["entries"]["b"]["refused"][0],"middle rejected");
        assert!(merge_reports(&ids,vec![part("a",true)]).is_err());
        assert!(merge_reports(&ids,vec![part("a",true),part("a",true),part("b",false)]).is_err());
    }
    #[test]
    fn missing_empty_and_duplicate_inputs_never_succeed() {
        let (u, b, c, s) = sample();
        assert!(run(&u, &b, &c, &s, &["missing".into()], |_, _| vec![]).is_err());
        assert!(run(
            &u,
            &b,
            &c,
            &s,
            &["module".into(), "module".into()],
            |_, _| vec![]
        )
        .is_err());
        let mut broken = b.clone();
        broken["module"]["phases"] = json!([]);
        assert_eq!(
            run(&u, &broken, &c, &s, &["module".into()], |_, _| vec![]).unwrap()["covered"],
            0
        );
        assert!(table_ids(&json!({})).is_err());
    }
    #[test]
    fn reporting_keys_equal_the_complete_522_key_table_without_compiling_it() {
        let d = GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let table = read(&d, "battle_equip_table.json").unwrap();
        let ids = table_ids(&table).unwrap();
        // rule-spec gamedata (rel79.0): battle_equip_table 505 -> 522 rows.
        assert_eq!(ids.len(), 522);
        assert_eq!(
            ids.into_iter().collect::<BTreeSet<_>>(),
            table.as_object().unwrap().keys().cloned().collect()
        );
    }
}
