//! option lifecycle regressions exercised through the battle buff host.
use crate::battle::{ Battle, BattleOpts};
use crate::buff::SourceKind;
use crate::component::{bind_buff, CBuff};
use crate::event::NullSink;
use crate::fp::Fp;
use crate::prefab::PrefabBuff;
use serde_json::json;

fn bound(life_type: i64, life: f64, duration: Option<f64>, _unused_config: u32) -> CBuff {

    let b: PrefabBuff = serde_json::from_value(json!({
        "override_on_event_priority": true, "on_event_priority": 0, "key":"g3d_lifetime", "template":"empty", "life_type":life_type,
        "life":life, "duration_key":"duration", "abnormal_flags":["0"]
    })).unwrap();
    bind_buff(&b, &|k| (k == "duration").then_some(duration).flatten(), true, false).unwrap().unwrap()
}

fn battle() -> Battle<NullSink> {
    let d = crate::c10e_tests::data().expect("gamedata is installed");
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-1", "rogue_3");
    Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap()
}

fn enemy(b: &mut Battle<NullSink>) -> u32 {
    loop {
        b.tick();
        if let Some(&u) = b.live_enemies.first() { return u; }
        assert!(b.frame < 3000 && b.outcome.is_none());
    }
}

fn install(b: &mut Battle<NullSink>, c: &CBuff) -> u32 {
    let s = crate::systems::components::spec_of(c, SourceKind::EnemyTalent, &mut b.programs);
    b.buffs.register(s)
}

#[test]
fn missing_duration_uses_serialized_lifetime_in_the_live_host() {
    let mut b = battle();
    let u = enemy(&mut b);
    let c = bound(1, 0.2, None, 0);
    let s = install(&mut b, &c);
    let uid = b.add_buff(s, u, Some(u)).unwrap();
    assert_eq!(b.buffs.insts[uid as usize].remaining, Some(Fp::from_data(0.2)));
    assert_ne!(b.world.abnormal[u as usize] & crate::buff::ABN_STUNNED, 0);
    for _ in 0..10 { b.tick(); }
    assert!(b.buffs.insts[uid as usize].finished);
    assert_eq!(b.world.abnormal[u as usize] & crate::buff::ABN_STUNNED, 0);
    }

#[test]
fn limited_zero_and_negative_follow_native_countdown_semantics() {
    let mut b = battle();
    let u = enemy(&mut b);
    let c = bound(1, 123.0, Some(0.0), 0);
    assert!(c.limited_zero, "LIMITED zero finishes on tick, not in add");
    let s = install(&mut b, &c);
    let uid = b.add_buff(s, u, Some(u)).unwrap();
    assert!(!b.buffs.insts[uid as usize].finished);
    b.tick();
    assert!(b.buffs.insts[uid as usize].finished);
    let mut c = bound(1, -1.0, None, 0);
    c.key = "g3d_negative".into();
    assert_eq!(c.life, None);
    let s = install(&mut b, &c);
    let uid = b.add_buff(s, u, Some(u)).unwrap();
    for _ in 0..60 { b.tick(); }
    assert!(!b.buffs.insts[uid as usize].finished);
}

#[test]
fn aura_without_range_uses_its_asset_collider_and_changes_live_buffs() {
    use crate::component::{CKind, CRange};
    let data = crate::c10e_tests::data().expect("gamedata is installed");
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_b-6-b", "rogue_3");
    let mut b = Battle::new_with(data, &snap, NullSink, false, BattleOpts::default()).unwrap();
    let ti = b.level.enemies.iter().position(|t| t.prefab == "enemy_1355_mrfly_2").unwrap();
    let path = "enemy_1355_mrfly_2/Talents/magdef_add";
    let i = b.level.enemies[ti].comp.abilities.iter().position(|a| a.path == path && matches!(a.kind, CKind::Aura { .. })).expect("serialized collider aura compiled");
    let CKind::Aura { range, .. } = b.level.enemies[ti].comp.abilities[i].kind else { unreachable!() };
    assert_eq!(range, CRange::Circle(Fp::from_data(2.5)));
    let owner = loop {
        b.tick();
        if let Some(&u) = b.live_enemies.iter().find(|&&u| b.world.enemy[u as usize].is_some_and(|e| e.template as usize == ti)) { break u; }
        assert!(b.frame < 36000 && b.outcome.is_none());
    };
    let target = *b.live_enemies.iter().find(|&&u| u != owner).expect("another real enemy");
    let key = "add_magicdef";
    let has = |b: &Battle<NullSink>| b.buffs.by_owner[target as usize].iter().any(|&uid| {
        let a = b.buffs.insts[uid as usize];
        !a.finished && a.source == Some(owner) && b.buffs.specs[a.spec as usize].key == key
    });
    b.world.pos[target as usize] = b.world.pos[owner as usize];
    b.comp_update(owner);
    assert!(has(&b), "in-range target receives the actual aura buff");
    let p = b.world.pos[owner as usize];
    b.world.pos[target as usize] = (p.0 + Fp::from_int(4), p.1);
    b.comp_update(owner);
    assert!(!has(&b), "leaving the circle removes the aura buff");
    let old = Battle::new_with(data, &snap, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    assert!(old.level.enemies[ti].comp.refused.iter().any(|r| r.contains(path) && r.contains("without range")));
    assert!(crate::aura_range::shape("not_a_serialized_collider").is_err());
}
