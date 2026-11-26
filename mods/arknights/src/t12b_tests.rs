//! T12b block 1a: refuse the former same-frame substitutions. These tests
//! verify the refusal boundary, not a completed native behaviour Host.
use crate::battle::{ Battle, BattleOpts};
use crate::component::{after_affecting_host_refusal, CompPlan};
use crate::event::NullSink;
use crate::prefab::{Comp, EnemyPrefab};
use serde_json::json;

#[test]
fn after_affecting_both_native_branches_require_their_own_host_even_without_buffs() {

    //  L44-80: false -> pending + isAffecting + behaviour Tick.
    //  L43-66: true -> StopAffect, independent of pending/cast end.
    for (flag, expected) in [(json!(0), "OnTick"), (json!(false), "OnTick"),
        (json!(1), "OnStopAffect"), (json!(true), "OnStopAffect")] {
        let mut c = Comp { class: "BuffAfterAffecting".into(), ..Default::default() };
        c.opts.insert("_onlyCheckOnStopAffect".into(), flag);
        assert!(after_affecting_host_refusal(&c).unwrap().contains(expected));
        }
    let other = Comp { class: "BuffDuringCastingFixed".into(), ..Default::default() };
    assert_eq!(after_affecting_host_refusal(&other), None, "06016fbe is another class");

    }

#[test]
fn all_after_affecting_assets_are_accounted_for_and_operator_skills_refuse() {

    let mut count = 0;
    let mut stop_only = 0;
    for p in crate::prefab::get().enemies.values() {
        let behaviours: Vec<_> = p.comps.iter().filter(|c| c.class == "BuffAfterAffecting").collect();
        if behaviours.is_empty() { continue; }
        let mut plan = CompPlan::default();
        crate::component::compile_prefab(None, &[], p, &|_| false, &mut plan, false);
        for c in behaviours {
            count += 1;
            let reason = after_affecting_host_refusal(c).expect("unhosted behaviour");
            stop_only += usize::from(reason.contains("OnStopAffect"));
            assert!(plan.refused.iter().any(|r| r.contains(&c.path) && r.contains(reason)), "{}", c.path);
            assert!(!plan.abilities.iter().any(|a| a.path == c.path), "unhosted behaviour must not leave a partly compiled ability: {}", c.path);
        }
    }
    assert_eq!(count, 119, "full shipped unit-prefab class census");
    assert!(stop_only > 0);
    let mut skills = 0;
    for (key, comps) in &crate::opcomp::data().skills {
        if comps.iter().any(|c| c.class == "BuffAfterAffecting") {
            skills += 1;
            // Refusal precedes blackboard/buff compilation, so no benign or
            // empty buff list can bypass a missing lifecycle producer.
            let error = crate::opskill::compile(None, key, &json!({})).unwrap().unwrap_err();
            assert!(error.contains("BuffAfterAffecting OnTick host"), "{key}: {error}");
        }
    }
    assert_eq!(skills, 7);
}

#[test]
fn after_affecting_on_a_normal_attack_refuses_the_owning_attack() {

    let mut unit = Comp { kind: "unit".into(), path: "unit".into(), ..Default::default() };
    unit.opts.insert("_modes".into(), json!([{"$ref":"unit/default#UnitMode"}]));
    let mut mode = Comp { kind: "mode".into(), path: "unit/default".into(), ..Default::default() };
    mode.opts.insert("_attack".into(), json!({"$ref":"unit/default/attack#MeleeAttack"}));
    let p = EnemyPrefab { comps: vec![unit, mode,
        Comp { kind: "ability".into(), path: "unit/default/attack".into(), class: "MeleeAttack".into(), ..Default::default() },
        Comp { path: "unit/default/attack".into(), class: "BuffAfterAffecting".into(), ..Default::default() },
    ], ..Default::default() };
    let mut plan = CompPlan::default();
    crate::component::compile_prefab(None, &[], &p, &|_| false, &mut plan, false);
    assert!(plan.refused_attacks["unit/default/attack"].contains("BuffAfterAffecting"));
}

#[test]
fn bombd_and_wakeup_have_explicit_audited_refusals() {

    let Some(data) = crate::c10e_tests::data() else { return; };
    for (topic, level, prefab) in [
        ("rogue_2", "Obt/Roguelike/RO2/level_rogue2_4-3", "enemy_1040_bombd"),
        ("rogue_5", "Obt/Roguelike/RO5/level_rogue5_3-2", "enemy_1303_mhshep"),
    ] {
        let snap = crate::c13_tests::level_snap(level, topic);
        let b = Battle::new_with(data, &snap, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
        let t = b.level.enemies.iter().find(|t| t.prefab == prefab).unwrap();
        assert!(t.comp.refused.iter().any(|r| r.contains("BuffAfterAffecting OnTick host")));
        assert!(!t.comp.abilities.iter().any(|a| matches!(a.kind, crate::component::CKind::ActionToTarget { .. })));
        assert!(!t.skills.iter().any(|s| matches!(s, crate::enemy_skill::EnemySkillImpl::CooldownSelfBuff { .. }
            | crate::enemy_skill::EnemySkillImpl::CooldownCast { .. })));
    }
}

#[test]
fn all_enemy_skill_after_behaviours_and_dynamic_attack_types_refuse_before_classification() {

    let Some(data) = crate::c10e_tests::data() else { return; };
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO2/level_rogue2_4-3", "rogue_2");
    let b = Battle::new_with(data, &snap, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    let mut template = b.level.enemies[0].clone();
    template.comp = CompPlan::default();
    let (mut after, mut dynamic) = (0, 0);
    for (prefab, p) in &crate::prefab::get().enemies {
        template.prefab = prefab.clone();
        for skill in p.comps.iter().filter(|c| c.class == "EnemySkill") {
            let key = skill.path.rsplit('/').next().unwrap();
            if p.skill(key).is_none() { continue; }
            let members: Vec<_> = p.comps.iter().filter(|c| c.path == skill.path
                || c.path.starts_with(&format!("{}/", skill.path))).collect();
            let has_after = members.iter().any(|c| c.class == "BuffAfterAffecting");
            let has_dynamic = members.iter().any(|c| c.kind == "ability"
                && c.opts.get("_useDynamicAttackType").is_some_and(|v| v.as_bool().unwrap_or_else(|| v.as_f64() != Some(0.0))));
            if !has_after && !has_dynamic { continue; }
            let row = json!({"prefabKey":key,"cooldown":2,"spCost":0,"blackboard":[]});
            let error = crate::enemy_skill::classify(&template, &row).unwrap_err();
            if has_after {
                after += 1;
                assert!(error.contains("BuffAfterAffecting"), "{prefab}/{key}: {error}");
            } else {
                dynamic += 1;
                assert!(error.contains("dynamic_attack_type_host"), "{prefab}/{key}: {error}");
            }
        }
    }
    assert!(after >= 30, "all skill placements, including the earlier CooldownSelfBuff family: {after}");
    assert!(dynamic > 0, "dynamic attackType must refuse even without BuffAfterAffecting");
}
