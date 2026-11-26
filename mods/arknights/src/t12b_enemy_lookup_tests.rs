//! TryFindFirstEnabledEnemySkill's checkActivate=false subchain only.
use crate::battle::{ Battle, BattleOpts};
use crate::component::CKind;
use crate::enemy_skill_objects::{bind, catalog, lookup_component, unique_enabled};
use crate::event::NullSink;
use crate::world::Uid;
use serde_json::json;

type B = Battle<NullSink>;

fn fixture(mask: u32) -> (B, Uid, usize) {
    let d = crate::c10e_tests::data().expect("production data");
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO5/level_rogue5_t-7", "rogue_5");
    let mut b = Battle::new_with(d, &s, NullSink, false,
        BattleOpts {  ..Default::default() }).unwrap();
    let uid = (0..40000).find_map(|_| {
        b.tick();
        b.live_enemies.iter().copied().find(|&u| b.world.unit_meta[u as usize].id.starts_with("enemy_1151_dslntc"))
    }).expect("native Scheduler spawns dslntc");
    let t = b.world.enemy[uid as usize].unwrap().template as usize;
    let i = b.level.enemies[t].comp.abilities.iter().position(|a|
        matches!(&a.kind, CKind::SkillCast { alias, .. } if alias == "Awake")).unwrap();
    (b, uid, i)
}

#[test]
fn lookup_equality_is_distinct_from_assign_data_case_folding() {
    let mut object = catalog().enemies["enemy_1504_cqbw"][0].clone();
    object.skill_key = "Wake".into();
    let b = bind(&[object.clone()], &[json!({"prefabKey":"wake","initCooldown":0})]).unwrap();
    assert_eq!(unique_enabled(&b, "Wake").unwrap().unwrap().row_index, Some(0));
    for key in ["wake", "WAKE", "Wake ", "Missing", ""] {
        assert!(unique_enabled(&b, key).unwrap().is_none(), "{key}");
    }
    // The lookup itself has no culture/case/normalization transform.
    object.skill_key = "É😀".into();
    let b = bind(&[object], &[json!({"prefabKey":"É😀","initCooldown":0})]).unwrap();
    assert!(unique_enabled(&b, "É😀").unwrap().is_some());
    assert!(unique_enabled(&b, "é😀").unwrap().is_none());
    assert!(unique_enabled(&b, "E\u{301}😀").unwrap().is_none());
}

#[test]
fn missing_rows_disable_objects_and_ambiguous_native_order_refuses() {
    let objects = &catalog().enemies["enemy_1504_cqbw"];
    let b = bind(objects, &[]).unwrap();
    assert!(unique_enabled(&b, "C4").unwrap().is_none());
    let b = bind(objects, &[json!({"prefabKey":"C4","initCooldown":0})]).unwrap();
    assert!(unique_enabled(&b, "C4").unwrap_err().contains("priority_order_host"));
    assert!(unique_enabled(&b, "c4").unwrap().is_none());
    // A data-disabled same-name component is not a candidate.
    let mut b = b;
    b[1].row_index = None;
    assert_eq!(unique_enabled(&b, "C4").unwrap().unwrap().object.path_id, objects[0].path_id);
}

#[test]
fn production_lookup_skips_activity_only_when_the_node_does_not_request_it() {
    for mask in [131072, 131072 | 2097152,
                 131072 | 524288] {
        let (mut b, uid, i) = fixture(mask);
        assert_eq!(b.comp_enemy_skill(uid, "Awake"), Some(i));
        assert_eq!(b.comp_enemy_skill(uid, "awake"), None);
        b.world.comp[uid as usize].as_mut().unwrap().mode = 1;
        assert_eq!(b.comp_enemy_skill(uid, "Awake"), Some(i), "checkActivate=false, mask={mask}");
    }
    let (mut b, uid, i) = fixture(131072 | 4194304);
    assert_eq!(b.comp_enemy_skill(uid, "awake"), Some(i), "historical case folding");
    b.world.comp[uid as usize].as_mut().unwrap().mode = 1;
    assert_eq!(b.comp_enemy_skill(uid, "Awake"), None, "historical mode filter");

}

#[test]
fn compiled_casts_cannot_manufacture_an_enabled_skill_or_replace_missing_identity() {
    let (mut b, uid, _) = fixture(131072);
    let t = b.world.enemy[uid as usize].unwrap().template as usize;
    let original = b.level.enemies[t].clone();
    b.level.enemies[t].skills_raw.clear();
    assert!(lookup_component(&b.level.enemies[t], "Awake").unwrap().is_none());
    b.level.enemies[t] = original.clone();
    b.level.enemies[t].comp.abilities.retain(|a| !matches!(a.kind, CKind::SkillCast { .. }));
    assert!(lookup_component(&b.level.enemies[t], "Awake").unwrap_err().contains("cast_host"));
    assert_eq!(b.comp_enemy_skill(uid, "Awake"), None);
    assert!(b.refused.iter().any(|(_, why)| why.contains("Awake: lookup+cast_host")), "must propagate");
    let mut missing = original;
    missing.prefab = "not_in_original_assets".into();
    assert!(lookup_component(&missing, "Awake").unwrap_err().contains("objects_missing"));
}

fn trigger_node(b: &mut B, uid: Uid, name: &str) {
    let node = json!({"$type":"Torappu.Battle.Action.Nodes+TriggerEnemySkill, Assembly-CSharp",
        "_ownerType":"BUFF_OWNER", "_targetType":"BUFF_OWNER", "_skillName":name,
        "_interruptCurAbility":true, "_interruptCurAbilityUnlessItIsExpectedAbility":false,
        "_tryCastDirectlyWhenNoTarget":false, "_checkSkillActive":false,
        "_checkSkillReady":false, "_assignCombatAbility":false,
        "_forceFindTargetBySkillSelector":false, "_clearPalsyingBuffBeforeTrigger":false});
    let graph = crate::nodes::with_owner_side(true, || crate::nodes::compile("lookup_probe",
        &json!({"eventToActions":{"ON_BUFF_START":[node]}}), &|_| None, &|_| None)).unwrap();
    let mut spec = crate::buff::BuffSpec::simple(name, crate::buff::SourceKind::EnemyTalent, None, vec![]);
    b.graph_ev_mask |= graph.ev_mask();
    spec.graph = Some(std::sync::Arc::new(graph));
    let id = b.buffs.register(spec);
    b.add_buff(id, uid, Some(uid)).unwrap();
}

#[test]
fn actual_buff_node_rejects_wrong_case_before_interrupt_or_cast() {
    let (mut b, uid, i) = fixture(131072);
    assert!(b.world.esm[uid as usize].skill.is_none());
    trigger_node(&mut b, uid, "awake");
    assert!(b.world.esm[uid as usize].skill.is_none());
    trigger_node(&mut b, uid, "Awake");
    assert_eq!(b.world.esm[uid as usize].skill, Some(i as u16));
    let before = b.world.esm[uid as usize].cast_left;
    trigger_node(&mut b, uid, "AWAKE");
    assert_eq!(b.world.esm[uid as usize].skill, Some(i as u16));
    assert_eq!(b.world.esm[uid as usize].cast_left, before);
}
