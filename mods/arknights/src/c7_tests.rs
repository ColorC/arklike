//! C7 tests: predefined tokens refused at load (instead of silently absent)
//! and the client-specific BslimeTalent_1 death burst on a real roguelike
//! level (event levels are locked in tests/battle.rs).

use crate::attributes::{Attr, AttrSet, N_ATTR};
use crate::backend::{Backend, Mech};
use crate::battle::Battle;
use crate::component::{CBackend, CKind, CLASSES};
use crate::data::{DamageType, EnemyTemplate, GameData, Level};
use crate::event::{JsonlSink, Side};
use crate::fp::Fp;
use crate::snapshot::Snapshot;
use crate::world::Uid;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::OnceLock;

type B = Battle<JsonlSink<Vec<u8>>>;

fn data() -> Option<&'static GameData> {
    static D: OnceLock<Option<GameData>> = OnceLock::new();
    D.get_or_init(|| {
        let root = crate::default_gamedata(&crate::repo_root());
        root.join("excel/character_table.json").is_file().then(|| GameData::load(&root).expect("gamedata"))
    })
    .as_ref()
}

fn topic_table() -> Value {
    let root = crate::default_gamedata(&crate::repo_root());
    serde_json::from_str(&std::fs::read_to_string(root.join("excel/roguelike_topic_table.json")).unwrap()).unwrap()
}

fn snap(topic: &str, stage_id: &str, level_id: &Value) -> Snapshot {
    serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": stage_id, "levelId": level_id, "difficulty": "NORMAL",
        "roguelikeInput": {"shield":0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType":0, "topicId": topic, "seed": 1}},
        "squad": [], "deployScript": [], "maxTicks": 36000
    }))
    .unwrap()
}

/// First level (sweep order) with a template matching `pred` whose carrier
/// the scheduler spawns: (battle, template, owner uid).
fn carrier(pred: impl Fn(&EnemyTemplate) -> bool) -> Option<(B, usize, Uid)> {
    let data = data()?;
    let table = topic_table();
    let mut tried = 0;
    for (topic, d) in table["details"].as_object().unwrap() {
        for (stage_id, st) in d["stages"].as_object().into_iter().flatten() {
            let Ok(mut b) = Battle::new(data, &snap(topic, stage_id, &st["levelId"]), JsonlSink::new(Vec::new()), false) else { continue };
            let Some(t) = b.level.enemies.iter().position(&pred) else { continue };
            for _ in 0..36000 {
                b.tick();
                if let Some(u) = b.live_enemies.iter().copied().find(|&u| b.world.enemy[u as usize].map(|e| e.template as usize) == Some(t)) {
                    return Some((b, t, u));
                }
            }
            tried += 1;
            if tried == 12 {
                return None;
            }
        }
    }
    None
}

fn probe(b: &mut B, pos: (Fp, Fp)) -> Uid {
    let mut raw = [Fp::ZERO; N_ATTR];
    raw[Attr::MaxHp.idx()] = Fp::from_int(1_000_000);
    raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
    raw[Attr::BaseAttackTime.idx()] = Fp::ONE;
    raw[Attr::SpRecoveryPerSec.idx()] = Fp::ONE;
    let uid = b.world.spawn(Side::Ally, 0, pos, AttrSet::new(raw));
    b.live_ops.push(uid);
    uid
}

#[test]
fn predefined_tokens_on_the_field_are_refused_per_character_key() {
    let Some(data) = data() else { return };
    assert_eq!(Mech::PredefinedToken.info().backend, Backend::Refuse);
    let table = topic_table();
    let root = crate::default_gamedata(&crate::repo_root());
    let mut checked = 0;
    for (topic, d) in table["details"].as_object().unwrap() {
        for (stage_id, st) in d["stages"].as_object().into_iter().flatten() {
            let lid = st["levelId"].as_str().unwrap_or_default();
            if !lid.ends_with("level_rogue4_d-1") && !lid.ends_with("level_rogue1_1-1") {
                continue;
            }
            let raw: Value = serde_json::from_str(&std::fs::read_to_string(root.join("levels").join(lid.to_lowercase() + ".json")).unwrap()).unwrap();
            let mut want = BTreeSet::new();
            for k in ["tokenInsts", "characterInsts"] {
                for p in raw["predefines"][k].as_array().into_iter().flatten() {
                    if p["hidden"].as_bool() != Some(true) {
                        want.insert(p["inst"]["characterKey"].as_str().unwrap().to_string());
                    }
                }
            }
            let level = Level::load(data, &snap(topic, stage_id, &st["levelId"])).expect("level");
            let got: BTreeSet<String> = level.load_refusals.iter().filter(|(m, _)| *m == Mech::PredefinedToken).map(|(_, k)| k.clone()).collect();
            assert_eq!(got, want, "{lid}: one refusal per non-hidden predefined characterKey");
            if lid.ends_with("d-1") {
                assert!(got.contains("trap_767_duelcdt"), "{lid}: the duel countdown trap is on the field from the start");
            }
            checked += 1;
        }
    }
    assert!(checked >= 2, "both levels found in the topic table");
}

#[test]
fn bslime_death_burst_hits_the_other_side_in_radius_with_owner_atk_at_death() {
    if data().is_none() {
        return;
    }
    let cls = CLASSES.iter().find(|c| c.name == "BslimeTalent_1").expect("registered");
    assert_eq!(cls.backend, CBackend::Stub);
    assert!(cls.basis.contains("CLIENT-SPECIFIC"));
    let is = |k: &CKind| matches!(k, CKind::DeathBurst { damage: Some(_), filter, .. } if !filter.same_side && filter.motion & 1 != 0);
    let Some((mut b, t, u)) = carrier(|x| x.comp.abilities.iter().any(|a| is(&a.kind))) else {
        panic!("a level whose BslimeTalent_1 compiles with a damage packet");
    };
    let a = b.level.enemies[t].comp.abilities.iter().find(|a| is(&a.kind)).cloned().unwrap();
    let CKind::DeathBurst { damage: Some((dt, scale)), radius, .. } = a.kind else { unreachable!() };
    let p = b.world.pos[u as usize];
    let near = probe(&mut b, p);
    let far = probe(&mut b, (p.0 + radius + Fp::ONE, p.1));
    let atk = b.world.stats[u as usize].atk;
    let (h0, f0) = (b.world.hp[near as usize], b.world.hp[far as usize]);
    b.kill(u, None);
    // The burst projectile reaches when its lifetime ends (Projectile.OnTick ).
    for _ in 0..300 {
        if !b.projectiles.iter().any(|p| p.source == Some(u)) {
            break;
        }
        b.projectiles_tick();
    }
    let lost = h0 - b.world.hp[near as usize];
    if matches!(dt, DamageType::Physical | DamageType::Magical | DamageType::True) {
        assert_eq!(lost, atk.mul(scale), "def / res 0 probe takes atk x scale ({dt:?})");
    } else {
        assert!(lost != Fp::ZERO);
    }
    assert_eq!(b.world.hp[far as usize], f0, "outside the radius {radius:?}: untouched");
}

fn events(b: &B) -> Vec<Value> {
    String::from_utf8(b.sink.out.clone()).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

#[test]
fn reborn_talent_fake_dies_then_reborns_after_the_duration_once() {
    if data().is_none() {
        return;
    }
    assert_eq!(CLASSES.iter().find(|c| c.name == "RebornTalent").map(|c| c.backend), Some(CBackend::Stub));
    let is = |k: &CKind| matches!(k, CKind::Reborn { max: 1, .. });
    let Some((mut b, t, u)) = carrier(|x| x.comp.abilities.iter().any(|a| is(&a.kind))) else {
        panic!("a level whose RebornTalent compiles");
    };
    let a = b.level.enemies[t].comp.abilities.iter().find(|a| is(&a.kind)).cloned().unwrap();
    let CKind::Reborn { duration, hp_ratio, .. } = a.kind else { unreachable!() };
    let max_hp = b.world.stats[u as usize].max_hp;
    // The owner is the damage source (a probe operator would need the full
    // operator components once the battle ticks).
    let op = u;
    // Lethal hit -> fake death: still alive, out of the live list, invincible.
    b.deal_damage(op, u, max_hp + Fp::from_int(100_000), DamageType::True, Fp::ZERO, Fp::ZERO);
    assert!(b.world.alive[u as usize], "fake death, not death");
    assert!(b.reborning(u) && !b.live_enemies.contains(&u) && b.reborning_units == vec![u]);
    assert_eq!(b.killed, 0);
    let hp = b.world.hp[u as usize];
    b.deal_damage(op, u, Fp::from_int(1000), DamageType::True, Fp::ZERO, Fp::ZERO);
    assert_eq!(b.world.hp[u as usize], hp, "RebornState: INVINCIBLE");
    let pos = b.world.pos[u as usize];
    let mut ticks = 0;
    while b.reborning(u) {
        b.tick();
        ticks += 1;
        assert!(ticks < 100_000);
        if b.reborning(u) {
            assert_eq!(b.world.pos[u as usize], pos, "no movement while reborning");
        }
    }
    let want = duration.to_f64() / b.dt.to_f64();
    assert!((ticks as f64) >= want - 1.0 && (ticks as f64) <= want + 2.0, "reborn after {ticks} ticks, duration {duration:?}");
    assert_eq!(b.world.hp[u as usize], max_hp.mul(hp_ratio), "HP = maxHp x hp_ratio");
    assert!(b.live_enemies.contains(&u) && b.reborning_units.is_empty());
    let ev = events(&b);
    assert_eq!(ev.iter().filter(|e| e["kind"] == "fake_death").count(), 1);
    assert_eq!(ev.iter().filter(|e| e["kind"] == "reborn").count(), 1);
    // `_maxRespawnCnt` 1: the second HP 0 is a real death.
    b.deal_damage(op, u, b.world.hp[u as usize] + Fp::from_int(100_000), DamageType::True, Fp::ZERO, Fp::ZERO);
    assert!(!b.world.alive[u as usize] && b.killed == 1);
}
