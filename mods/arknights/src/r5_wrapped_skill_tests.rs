//! Review round 5: operator skills whose CastSkill casts a root
//! ActiveAbilityWrapper (data/operator_wrapped_skills.json) route through
//! the wrapped-skill host shared with predefined tokens
//! (trap_runtime::compile_operator_wrapped_skill; ActiveAbilityWrapper
//! DoSetData, OnSpellStart, OnCastEnd,
//! StopAffect, _GetLifeTime ).

use crate::backend::Mech;
use crate::data::GameData;
use serde_json::{json, Value};

fn owners(data: &GameData, sid: &str) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    for (cid, c) in data.character_table.as_object().into_iter().flatten() {
        for (i, s) in c["skills"].as_array().into_iter().flatten().enumerate() {
            if s["skillId"].as_str() == Some(sid) { out.push((cid.clone(), i)); }
        }
    }
    out
}

/// One row per (operator, wrapped skill): hosted, or the route's refusal.
pub(crate) fn census(data: &GameData) -> Vec<Value> {
    let mut rows = Vec::new();
    for sid in crate::operator_wrapped_skills::skill_ids() {
        for (cid, i) in owners(data, sid) {
            let Some(sc) = crate::opcombo::entry(data, &cid, i) else {
                rows.push(json!({"skill": sid, "char": cid, "status": "no census entry"}));
                continue;
            };
            let row = match data.operator(&sc) {
                Ok(t) => {
                    let hosted = t.skill.as_ref().and_then(|s| s.prefab.as_ref()).is_some_and(|p| !p.wrapped_indices.is_empty());
                    let why = t.refusals.iter().filter(|(m, _)| *m == Mech::SkillCastOther).map(|(_, d)| d.clone()).collect::<Vec<_>>();
                    json!({"skill": sid, "char": cid, "status": if hosted { "hosted" } else { "refused" }, "skill_refusals": why})
                }
                Err(e) => json!({"skill": sid, "char": cid, "status": "operator error", "error": e}),
            };
            rows.push(row);
        }
    }
    rows
}

#[test]
fn wrapped_skill_census_runs_and_reports_every_owner() {
    let Some(data) = crate::c10e_tests::data() else { return };
    let rows = census(data);
    assert!(rows.len() >= crate::operator_wrapped_skills::skill_ids().len());
    if let Ok(path) = std::env::var("R5_WRAPPED_CENSUS_OUT") {
        std::fs::write(path, serde_json::to_string_pretty(&rows).unwrap()).unwrap();
    }
    for r in &rows {
        // A hosted skill leaves no SkillCastOther refusal; a refused one
        // names the wrapper route's reason (or its text family when the
        // route was not reached).
        if r["status"] == "hosted" { assert!(r["skill_refusals"].as_array().unwrap().is_empty(), "{r}"); }
        println!("{}", r);
    }
}

/// The route itself hosts a root wrapper whose CastSkill carries only the
/// options the wrapper host reads: a reduced copy of skchr_mlynar_3 (the
/// mode-index options set to -1, the AuraAbility member and its range /
/// validator dropped, the wrapper's `_interruptAbilityOnDetach` 0, the PassiveBuffAbility member keeping its first,
/// template `empty`, buff; the level blackboard emptied). The wrapper
/// indices point at the member just appended to comp_talents, the
/// lifetime is the level duration (_GetLifeTime, `_durationKey`
/// duration), and the text-family SkillCastOther refusal is gone.
#[test]
fn a_reduced_root_wrapper_skill_is_hosted_by_the_operator_route() {
    let Some(data) = crate::c10e_tests::data() else { return };
    let raw = crate::operator_wrapped_skills::skill("skchr_mlynar_3").expect("mlynar S3 extracted").clone();
    let mut comps = Vec::new();
    for c in raw["components"].as_array().unwrap() {
        let mut c = c.clone();
        let path = c["go_path"].as_str().unwrap_or("").to_string();
        if path.ends_with("/Aura") { continue; }
        match c["class"].as_str().unwrap() {
            "CastSkill" => {
                c["fields"]["_attackBlackboardModeIndex"] = json!(-1);
                c["fields"]["_rangeIdModeIndex"] = json!(-1);
            }
            "ActiveAbilityWrapper" => {
                let keep: Vec<Value> = c["fields"]["_wrappedAbilities"].as_array().unwrap().iter().filter(|r| !r["$ref"].as_str().unwrap().contains("/Aura#")).cloned().collect();
                c["fields"]["_wrappedAbilities"] = Value::Array(keep);
                // `_interruptAbilityOnDetach` has no host on the wrapper
                // (the census refuses it on accast_2 / ascln_2).
                c["fields"]["_interruptAbilityOnDetach"] = json!(0);
            }
            "PassiveBuffAbility" => {
                let first = c["fields"]["_buffs"][0].clone();
                assert_eq!(first["templateKey"], "empty");
                c["fields"]["_buffs"] = json!([first]);
            }
            _ => {}
        }
        comps.push(c);
    }
    let raw = json!({"id": "skchr_mlynar_3", "components": comps});
    let sc = crate::opcombo::entry(data, "char_4064_mlynar", 2).expect("mlynar S3 entry");
    let mut t = data.operator(&sc).expect("mlynar template");
    assert!(t.skill.as_ref().is_some_and(|s|s.family.supported()), "the full literal skill is implemented");
    assert!(t.skill.as_ref().and_then(|s|s.prefab.as_ref()).is_some_and(|p|p.other_lz_attacks.is_some()));
    let base_talents = t.comp_talents.len();
    let mut lv = data.skill_table["skchr_mlynar_3"]["levels"][(sc.main_skill_lvl - 1) as usize].clone();
    lv["blackboard"] = json!([]);
    let r = crate::trap_runtime::compile_operator_wrapped_skill("skchr_mlynar_3", &lv, &mut t, &raw);
    if crate::opskill::sp_recovery_asset("skchr_mlynar_3").is_none() {
        assert!(r.is_err(), "no SP recovery asset refuses");
        return;
    }
    r.expect("the reduced wrapper is hosted");
    let s = t.skill.as_ref().expect("skill");
    let plan = s.prefab.as_ref().expect("prefab plan");
    assert_eq!(plan.wrapped_indices, vec![base_talents]);
    assert!(!plan.infinite);
    assert_eq!(s.duration, crate::fp::Fp::from_data(lv["duration"].as_f64().unwrap()));
    assert!(!t.refusals.iter().any(|(m, _)| *m == Mech::SkillCastOther));
}
