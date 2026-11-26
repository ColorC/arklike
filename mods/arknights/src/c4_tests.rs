//! C4 subsystem tests against real roguelike levels: the first level whose
//! compiled enemy templates carry the shape under test is loaded, the
//! carrier is spawned by the scheduler, and the subsystem entry point is
//! driven directly (a probe ally unit stands next to the carrier where the
//! effect needs an opposite-side target).

use crate::attributes::{Attr, AttrSet, N_ATTR};
use crate::battle::Battle;
use crate::data::GameData;
use crate::enemy_skill::EnemySkillImpl;
use crate::event::{JsonlSink, Side};
use crate::fp::Fp;
use crate::snapshot::Snapshot;
use crate::systems::talent::TalentImpl;
use crate::world::Uid;
use serde_json::{json, Value};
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

/// First roguelike level (sweep order) with a template matching `pred`;
/// returns the battle and the template index.
fn find(pred: impl Fn(&crate::data::EnemyTemplate) -> bool) -> Option<(B, usize)> {
    find_n(pred, 1).pop()
}

/// Up to `n` levels (sweep order) with a template matching `pred`.
fn find_n(pred: impl Fn(&crate::data::EnemyTemplate) -> bool, n: usize) -> Vec<(B, usize)> {
    find_n_with(pred, n, crate::battle::BattleOpts::default())
}

/// `find_n` with the battle options given (C23: the C4 DeadSpawn family
fn find_n_with(pred: impl Fn(&crate::data::EnemyTemplate) -> bool, n: usize, opts: crate::battle::BattleOpts) -> Vec<(B, usize)> {
    let mut out = Vec::new();
    let Some(data) = data() else { return out };
    let root = crate::default_gamedata(&crate::repo_root());
    let table: Value = serde_json::from_str(&std::fs::read_to_string(root.join("excel/roguelike_topic_table.json")).unwrap()).unwrap();
    for (topic, d) in table["details"].as_object().unwrap() {
        for (stage_id, st) in d["stages"].as_object().into_iter().flatten() {
            let snap: Snapshot = serde_json::from_value(json!({
                "schema": crate::snapshot::SCHEMA, "stageId": stage_id, "levelId": st["levelId"], "difficulty": "NORMAL",
                "roguelikeInput": {"shield":0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType":0, "topicId": topic, "seed": 1}},
                "squad": [], "deployScript": [], "maxTicks": 36000
            }))
            .unwrap();
            let Ok(b) = Battle::new_with(data, &snap, JsonlSink::new(Vec::new()), false, opts) else { continue };
            if let Some(t) = b.level.enemies.iter().position(&pred) {
                out.push((b, t));
                if out.len() == n {
                    return out;
                }
            }
        }
    }
    out
}

/// Tick until an enemy of template `t` is alive (and past its spawn tick).
fn spawn_of(b: &mut B, t: usize) -> Option<Uid> {
    for _ in 0..36000 {
        b.tick();
        if let Some(u) = b.live_enemies.iter().copied().find(|&u| b.world.enemy[u as usize].map(|e| e.template as usize) == Some(t)) {
            return Some(u);
        }
    }
    None
}

/// A probe ally unit at `pos` (no operator component: no SP, no attack).
fn probe(b: &mut B, pos: (Fp, Fp), hp: i64) -> Uid {
    let mut raw = [Fp::ZERO; N_ATTR];
    raw[Attr::MaxHp.idx()] = Fp::from_int(hp);
    raw[Attr::Def.idx()] = Fp::ZERO;
    raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
    raw[Attr::BaseAttackTime.idx()] = Fp::ONE;
    raw[Attr::SpRecoveryPerSec.idx()] = Fp::ONE;
    let uid = b.world.spawn(Side::Ally, 0, pos, AttrSet::new(raw));
    b.live_ops.push(uid);
    uid
}

fn events(b: &B) -> Vec<Value> {
    String::from_utf8(b.sink.out.clone()).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

#[test]
fn dead_spawn_summons_follow_the_carrier() {
    if data().is_none() {
        return;
    }
    // The first matches may be templates only reached as summons: take the
    // first level whose carrier the scheduler spawns.
    // C23: the C4 family runs only with `2` switched back (on,
    // the object's enemy_dead_spawn template runs on the node: c23_tests).
    let legacy = crate::battle::BattleOpts {  ..Default::default() };
    let (mut b, t, u) = find_n_with(|x| x.talents.iter().any(|i| matches!(i, TalentImpl::DeadSpawn { enemy, .. } if *enemy != usize::MAX)), 12, legacy)
        .into_iter()
        .find_map(|(mut b, t)| spawn_of(&mut b, t).map(|u| (b, t, u)))
        .expect("a level whose dead-spawn carrier spawns");
    let (cnt, child) = b.level.enemies[t].talents.iter().find_map(|i| if let TalentImpl::DeadSpawn { cnt, enemy, .. } = i { Some((*cnt, *enemy)) } else { None }).unwrap();
    let live = b.sched.wave_live;
    let rolls = b.rng_rolls;
    b.kill(u, None);
    assert_eq!(b.rng_rolls, rolls + 3 * cnt as u64, "SummonRandom: 3 draws per unit");
    assert_eq!(b.sched.wave_live, live - 1 + cnt, "summons counted in the wave");
    for _ in 0..30 {
        b.tick();
    }
    let ev = events(&b);
    let spawned: Vec<&Value> = ev.iter().filter(|e| e["kind"] == "spawn" && e["logic"]["summoner"] == json!(u)).collect();
    assert_eq!(spawned.len(), cnt as usize);
    assert!(spawned.iter().all(|e| e["src"]["class"] == json!(b.level.enemies[child].key)));
}

/// C7: the C4 boom family is now the BslimeTalent_1 component
/// (CKind::DeathBurst); same rule, same assertions.
#[test]
fn boom_hits_opposite_side_units_in_radius() {
    if data().is_none() {
        return;
    }
    use crate::component::CKind;
    let burst = |k: &CKind| matches!(k, CKind::DeathBurst { damage: Some(_), buffs, .. } if buffs.is_empty());
    let (mut b, t) = find(|x| x.comp.abilities.iter().any(|a| burst(&a.kind))).expect("a level with the shape");
    let (scale, radius) = b.level.enemies[t].comp.abilities.iter().find_map(|a| if let CKind::DeathBurst { damage: Some((_, s)), radius, buffs, .. } = &a.kind { buffs.is_empty().then_some((*s, *radius)) } else { None }).unwrap();
    let u = spawn_of(&mut b, t).expect("carrier spawns");
    let p = b.world.pos[u as usize];
    let near = probe(&mut b, p, 1_000_000);
    let far = probe(&mut b, (p.0 + radius + Fp::ONE, p.1), 1_000_000);
    let atk = b.world.stats[u as usize].atk;
    b.kill(u, None);
    // The burst projectile reaches when its lifetime ends (Projectile.OnTick ).
    for _ in 0..300 {
        if !b.projectiles.iter().any(|p| p.source == Some(u)) {
            break;
        }
        b.projectiles_tick();
    }
    let ev = events(&b);
    let hits: Vec<&Value> = ev.iter().filter(|e| e["kind"] == "damage_settle" && [json!(near), json!(far)].contains(&e["dst"]["uid"])).collect();
    assert_eq!(hits.len(), 1, "only the unit inside the radius");
    assert_eq!(hits[0]["dst"]["uid"], json!(near));
    // The carrier is dead: Projectile.get_source is null (device
    // 06-08 projectile_snslime hits carry m_source null), a sourceless hit.
    assert!(hits[0]["src"].is_null(), "{}", hits[0]);
    assert!((hits[0]["logic"]["atk"].as_f64().unwrap() - atk.mul(scale).to_f64()).abs() < 1e-3);
    assert_eq!(b.world.hp[far as usize], Fp::from_int(1_000_000));
}

#[test]
fn element_damage_fills_the_bar_and_bursts() {
    if data().is_none() {
        return;
    }
    let (mut b, t) = find(|x| x.talents.iter().any(|i| matches!(i, TalentImpl::ElementOnAttack { element: 1, .. }))).expect("a level with the shape");
    let ratio = b.level.enemies[t].talents.iter().find_map(|i| if let TalentImpl::ElementOnAttack { ratio, .. } = i { Some(*ratio) } else { None }).unwrap();
    let u = spawn_of(&mut b, t).expect("carrier spawns");
    let p = b.world.pos[u as usize];
    let op = probe(&mut b, p, 1_000_000);
    let per = crate::systems::element::element_formula(b.world.stats[u as usize].atk.mul(ratio), Fp::ZERO);
    let need = (1000.0 / per.to_f64()).ceil() as usize;
    for _ in 0..need {
        b.talent_on_attack_hit(u, op);
    }
    let ev = events(&b);
    assert_eq!(ev.iter().filter(|e| e["kind"] == "ep_damage").count(), need);
    let burst = ev.iter().find(|e| e["kind"] == "ep_burst").expect("neural burst at 1000");
    assert_eq!(burst["dst"]["uid"], json!(op));
    // 神经: 1000 TRUE damage, stun
    assert!(ev.iter().any(|e| e["kind"] == "damage_settle" && e["dst"]["uid"] == json!(op) && e["logic"]["damage_type"].as_str().unwrap_or("").eq_ignore_ascii_case("true") && (e["logic"]["atk"].as_f64().unwrap() - 1000.0).abs() < 1e-6));
    assert_ne!(b.world.abnormal[op as usize] & crate::buff::ABN_STUNNED, 0);
    assert!(ev.iter().any(|e| e["kind"] == "abnormal_change" && e["src"]["uid"] == json!(op) && e["logic"]["added"] == json!(["stun"])));
}

#[test]
fn the_ep_damage_ratio_key_binds_under_any_talent_prefix() {
    // enemy_2009_csaudc: the prefab talent object is `Talents/Combat`, so the
    // talentBlackboard key is `combat.attack@ep_damage_ratio`; the attack
    // ability reads `ep_damage_ratio` (prefab `_elementDamageType` 1) and the
    // handbook line 攻击额外造成神经损伤. The prefix is not the mechanism.
    let Some(d) = data() else { return };
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_5-7", "rogue_1");
    let b = Battle::new_with(d, &s, JsonlSink::new(Vec::new()), false, crate::battle::BattleOpts::default()).unwrap();
    let t = b.level.enemies.iter().position(|x| x.key == "enemy_2009_csaudc").expect("csaudc in rogue_1 5-7");
    let tpl = &b.level.enemies[t];
    assert!(!tpl.talent_refused.iter().any(|k| k.contains("ep_damage_ratio")), "{:?}", tpl.talent_refused);
    assert!(tpl.talents.iter().any(|i| matches!(i, TalentImpl::ElementOnAttack { element: 1, ratio } if *ratio > Fp::ZERO)),
        "{:?}", tpl.talents.iter().map(|i| format!("{i:?}")).collect::<Vec<_>>());
    // A line that names an area attack keeps the key refused.
    let mut area = tpl.clone();
    area.abilities = vec!["攻击额外造成周围神经损伤".into()];
    crate::systems::talent::compile(&mut area);
    assert!(area.talent_refused.iter().any(|k| k.contains("ep_damage_ratio")), "{:?}", area.talent_refused);

    {
        }
}

#[test]
fn enemy_next_attack_buff_skill_binds_the_non_stun_row() {
    // enemy_1068_snmage (rogue_2 2-2): RangedAttack whose only `_activeBuffs`
    // row is `e2c_cold` (loadFromDB, durationKey `freeze`), spCost 2,
    // handbook 攻击2次后，下一次攻击会对目标施加寒冷效果. The charged attack
    // applies that row, not the historical stun spec.
    let Some(d) = data() else { return };
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO2/level_rogue2_2-2", "rogue_2");
    let mut b = Battle::new_with(d, &s, JsonlSink::new(Vec::new()), false, crate::battle::BattleOpts::default()).unwrap();
    let t = b.level.enemies.iter().position(|x| x.key == "enemy_1068_snmage").expect("snmage in rogue_2 2-2");
    let (sp_cost, life) = b.level.enemies[t].skills.iter().find_map(|s| if let EnemySkillImpl::NextAttackBuff { sp_cost, buff, .. } = s {
        assert_eq!(buff.key, "e2c_cold");
        assert!(buff.abnormal & crate::buff::ABN_COLD != 0);
        Some((*sp_cost, buff.life))
    } else { None }).expect("the cold next-attack skill");
    assert_eq!(life, Some(Fp::from_data(10.0)), "bb freeze 10");
    let u = spawn_of(&mut b, t).expect("carrier spawns");
    for i in 0..sp_cost.to_f64() as usize {
        assert!(b.enemy_skill_before_attack(u).is_none(), "attack {i} charges");
    }
    match b.enemy_skill_before_attack(u) {
        Some(crate::enemy_skill::Charged::Buff(cb)) => assert_eq!(cb.key, "e2c_cold"),
        other => panic!("attack {} must be the skill attack: {other:?}", sp_cost.to_f64()),
    }
    assert_eq!(b.world.enemy_sp[u as usize], Fp::ZERO);
}

#[test]
fn next_attack_buff_rollback_keeps_the_exact_stun_sentence() {
    let Some(d) = data() else { return };
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO2/level_rogue2_2-2", "rogue_2");
    let load = |_unused_config: u32| {
        Battle::new_with(d, &s, JsonlSink::new(Vec::new()), false,
            crate::battle::BattleOpts {  ..Default::default() }).unwrap()
    };
    let b = load(0);
    let t = b.level.enemies.iter().position(|x| x.key == "enemy_1068_snmage").unwrap();
    assert!(b.level.enemies[t].skills.iter().any(|x| matches!(x, EnemySkillImpl::NextAttackBuff { .. })));
    let b = load(0);
    let t = b.level.enemies.iter().position(|x| x.key == "enemy_1068_snmage").unwrap();
    assert!(!b.level.enemies[t].skills.iter().any(|x| matches!(x, EnemySkillImpl::NextAttackBuff { .. })));
    assert!(b.level.enemies[t].skill_refused.iter().any(|r| r.contains("attack_other")), "{:?}", b.level.enemies[t].skill_refused);
}

#[test]
fn enemy_next_attack_stun_skill_charges_on_attacks() {
    if data().is_none() {
        return;
    }
    let (mut b, t) = find(|x| x.skills.iter().any(|s| matches!(s, EnemySkillImpl::NextAttackStun { .. }))).expect("a level with the shape");
    let (sp_cost, stun) = b.level.enemies[t].skills.iter().find_map(|s| if let EnemySkillImpl::NextAttackStun { sp_cost, stun, .. } = s { Some((*sp_cost, *stun)) } else { None }).unwrap();
    let u = spawn_of(&mut b, t).expect("carrier spawns");
    let n = sp_cost.to_f64() as usize;
    for i in 0..n {
        assert!(b.enemy_skill_before_attack(u).is_none(), "attack {i} charges");
    }
    assert!(matches!(b.enemy_skill_before_attack(u), Some(crate::enemy_skill::Charged::Stun(d)) if d == stun), "attack {n} is the skill attack");
    assert_eq!(b.world.enemy_sp[u as usize], Fp::ZERO);
    let ev = events(&b);
    let s = ev.iter().find(|e| e["kind"] == "skill_start" && e["src"]["uid"] == json!(u)).expect("skill_start");
    assert_eq!(s["logic"]["family"], "enemy_next_attack_stun");
    assert_eq!(s["logic"]["cast_ticks"], 0);
}
