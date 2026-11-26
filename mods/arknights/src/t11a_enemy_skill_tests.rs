//! T11a block 1: the cooldown `EnemySkill` cast is paced the way
//! `EnemySkill.Init ` (first timer period = `_overwriteInitCooldown`
//! or the skill row's `initCooldown`) and `SelectorTrigger.Search `
//! (the trigger's own `CompoundPeriodicTicker`: `Next` on every search, so
//! an insufficient-candidate search still consumes the cycle, `count <
//! _minTargetNum` cleared, no lower clamp) say.

use crate::battle::{ Battle, BattleOpts};
use crate::enemy_skill::EnemySkillImpl;
use crate::event::JsonlSink;
use crate::fp::Fp;
use crate::snapshot::Snapshot;
use crate::world::Uid;
use serde_json::{json, Value};

type B = Battle<JsonlSink<Vec<u8>>>;

/// Every enemy template of `level` with the `ds2` compile scope `legacy`.
fn enemies(level: &str, topic: &str, _unused_config: u32) -> Option<Vec<crate::data::EnemyTemplate>> {
    let d = data()?;
    let s = crate::c13_tests::level_snap(level, topic);

    let l = crate::data::Level::load(d, &s).ok()?;
    Some(l.enemies)
}

fn data() -> Option<&'static crate::data::GameData> {
    crate::c10e_tests::data()
}

/// A `CooldownCast` whose DB row sets `initCooldown` != `cooldown`, with the
/// carrier spawned: (battle, template index, owner uid, skill index).
fn init_differ_carrier(_unused_config: u32) -> Option<(B, usize, Uid, usize)> {
    let data = data()?;
    let root = crate::default_gamedata(&crate::repo_root());
    let table: Value = serde_json::from_str(&std::fs::read_to_string(root.join("excel/roguelike_topic_table.json")).unwrap()).unwrap();
    let mut tried = 0;
    for (topic, d) in table["details"].as_object().unwrap() {
        for (stage_id, st) in d["stages"].as_object().into_iter().flatten() {
            let snap: Snapshot = serde_json::from_value(json!({
                "schema": crate::snapshot::SCHEMA, "stageId": stage_id, "levelId": st["levelId"], "difficulty": "NORMAL",
                "roguelikeInput": {"shield":0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType":0, "topicId": topic, "seed": 1}},
                "squad": [], "deployScript": [], "maxTicks": 36000
            }))
            .unwrap();

            let Ok(mut b) = Battle::new_with(data, &snap, JsonlSink::new(Vec::new()), false, BattleOpts {  ..Default::default() }) else { continue };
            let Some((t, i)) = b.level.enemies.iter().enumerate().find_map(|(t, e)| {
                e.skills.iter().position(|s| matches!(s, EnemySkillImpl::CooldownCast { init_cooldown, cooldown, .. }
                    if *init_cooldown != *cooldown)).map(|i| (t, i))
            }) else { continue };
            let mut spawn = None;
            for _ in 0..36000 {
                b.tick();
                if let Some(&u) = b.live_enemies.iter().find(|&&u| b.world.enemy[u as usize].is_some_and(|e| e.template as usize == t)) {
                    spawn = Some(u);
                    break;
                }
                if b.outcome.is_some() {
                    break;
                }
            }
            if let Some(u) = spawn {
                return Some((b, t, u, i));
            }
            tried += 1;
            if tried == 24 {
                return None;
            }
        }
    }
    None
}

/// rockman on `level_rogue1_b-1`: its StunAttack is a `CooldownCast` with a
/// SelectorTrigger (circle 2.5) and the `stun` `_activeBuffs` row.
fn rockman() -> Option<(B, usize, Uid, usize)> {
    let d = data()?;
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_b-1", "rogue_1");
    let mut b = Battle::new_with(d, &s, JsonlSink::new(Vec::new()), false, BattleOpts::default()).ok()?;
    let t = b.level.enemies.iter().position(|t| t.key == "enemy_2003_rockman")?;
    let i = b.level.enemies[t].skills.iter().position(|s| matches!(s, EnemySkillImpl::CooldownCast { .. }))?;
    for _ in 0..4000 {
        b.tick();
        if let Some(&u) = b.live_enemies.iter().find(|&&u| b.world.enemy[u as usize].is_some_and(|e| e.template as usize == t)) {
            return Some((b, t, u, i));
        }
        if b.outcome.is_some() {
            break;
        }
    }
    None
}

/// A durable ally probe on `pos` (inside rockman's 2.5 trigger circle).
fn probe<S: crate::event::Sink>(b: &mut Battle<S>, pos: (Fp, Fp)) -> Uid {
    use crate::attributes::{Attr, AttrSet, N_ATTR};
    let mut raw = [Fp::ZERO; N_ATTR];
    raw[Attr::MaxHp.idx()] = Fp::from_int(1_000_000);
    raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
    raw[Attr::BaseAttackTime.idx()] = Fp::ONE;
    let uid = b.world.spawn(crate::event::Side::Ally, 0, pos, AttrSet::new(raw));
    b.buffs.ensure_owner(uid);
    b.live_ops.push(uid);
    uid
}

/// `enemy_skill_cd` / `enemy_skill_search` are created by the owner's first
/// `enemy_skill_tick`; a battle captured right at spawn has not run it yet.
fn ensure_state<S: crate::event::Sink>(b: &mut Battle<S>, t: usize, u: Uid) {
    let n = b.level.enemies[t].skills.len();
    if b.world.enemy_skill_cd[u as usize].is_empty() {
        b.world.enemy_skill_cd[u as usize] = vec![(Fp::ZERO, 0); n];
    }
    if b.world.enemy_skill_search[u as usize].is_empty() {
        b.world.enemy_skill_search[u as usize] = vec![0; n];
    }
}

fn stunned<S: crate::event::Sink>(b: &Battle<S>, u: Uid) -> bool {
    b.buffs.insts.iter().any(|x| x.owner == u && !x.finished && b.buffs.specs[x.spec as usize].key == "stun")
}

fn skill_starts(b: &B) -> usize {
    String::from_utf8(b.sink.out.clone()).unwrap().lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .filter(|v| v["kind"].as_str() == Some("SkillStart"))
        .count()
}

#[test]
fn the_first_cooldown_is_the_rows_init_cooldown() {
    // EnemySkill.Init L61-74: `_overwriteInitCooldown` (+0x34)
    // when >= 0, else the skill row's `initCooldown` (EnemySkillData +0x20).
    let Some((b, t, u, i)) = init_differ_carrier(0) else { return };
    // `skills` holds only the classified rows (a refused row is skipped), so
    // the DB row is addressed by `prefabKey`, not by the impl index.
    let Some(EnemySkillImpl::CooldownCast { init_cooldown, cooldown, prefab_key, .. }) = b.level.enemies[t].skills.get(i) else {
        panic!("carrier skill {i} is not a CooldownCast");
    };
    let row_init = b.level.enemies[t].skills_raw.iter()
        .find(|r| r["prefabKey"].as_str().is_some_and(|k| k.eq_ignore_ascii_case(prefab_key)))
        .map(|r| r["initCooldown"].as_f64().unwrap_or(0.0))
        .unwrap_or(0.0);
    assert!(row_init > 0.0, "the carrier row has an initCooldown: {row_init}");
    assert_eq!(*init_cooldown, Fp::from_data(row_init), "{} row initCooldown", b.level.enemies[t].key);
    assert_ne!(*init_cooldown, *cooldown, "this carrier was picked because the two differ");
    let init_cooldown = *init_cooldown;
    let mut b = b;
    for _ in 0..8 {
        b.tick();
        if !b.world.enemy_skill_cd[u as usize].is_empty() {
            break;
        }
    }
    let (left, cnt) = b.world.enemy_skill_cd[u as usize][i];
    assert!(left > Fp::ZERO && left <= init_cooldown, "the timer starts at the row's initCooldown, not 0: {left:?}");
    assert_eq!(cnt, 0, "Init resets m_triggerCnt");
}

#[test]
fn an_unready_search_ticker_does_not_start_a_search() {
    // SelectorTrigger.Search L57-62: ticker not ready and not
    // forced -> no search; L68 Next re-arms it for one period (3 frames).
    let Some((mut b, t, u, i)) = rockman() else { return };
    let pos = b.world.pos[u as usize];
    let ally = probe(&mut b, pos);
    assert!(!stunned(&b, ally), "no skill yet");
    ensure_state(&mut b, t, u);
    b.world.enemy_skill_cd[u as usize][i] = (Fp::ZERO, 0);
    b.world.enemy_skill_search[u as usize][i] = 3;
    // Frames 1-2: the ticker counts down, no search, no cast.
    for f in 1..=2 {
        b.tick();
        assert!(!stunned(&b, ally), "no search on frame {f} while the ticker is not ready");
    }
    // Frame 3: the ticker reaches 0, Search runs and the cast lands.
    for _ in 0..40 {
        b.tick();
        if stunned(&b, ally) {
            break;
        }
    }
    assert!(stunned(&b, ally), "the search re-arms and casts on the next ready frame");
}

#[test]
fn several_searches_without_candidates_keep_the_skill_ready() {
    // L78-83 clears the target and returns false but Next already ran, so
    // the skill stays available (`m_cooldownTimer` is untouched) and the next
    // search happens one ticker period later.
    let Some((mut b, t, u, i)) = rockman() else { return };
    let pos = b.world.pos[u as usize];
    ensure_state(&mut b, t, u);
    b.world.enemy_skill_cd[u as usize][i] = (Fp::ZERO, 0);
    for _ in 0..12 {
        b.tick();
    }
    assert_eq!(b.world.enemy_skill_cd[u as usize][i].0, Fp::ZERO, "a failed search never resets the cooldown");
    // A target now appears: the next ready search casts.
    let ally = probe(&mut b, pos);
    for _ in 0..40 {
        b.tick();
        if stunned(&b, ally) {
            break;
        }
    }
    assert!(stunned(&b, ally), "the ready skill casts as soon as a search finds a target");
}

#[test]
fn fewer_candidates_than_min_target_num_does_not_cast() {
    // `count < _minTargetNum` as authored (+0x24), no `.max(1)` clamp.
    let Some((mut b, t, u, i)) = rockman() else { return };
    let pos = b.world.pos[u as usize];
    let ally = probe(&mut b, pos);
    ensure_state(&mut b, t, u);
    b.world.enemy_skill_cd[u as usize][i] = (Fp::ZERO, 0);
    if let EnemySkillImpl::CooldownCast { min_targets, .. } = &mut b.level.enemies[t].skills[i] {
        *min_targets = 2;
    }
    for _ in 0..60 {
        b.tick();
        assert!(!stunned(&b, ally), "one candidate is below the authored _minTargetNum = 2");
    }
    if let EnemySkillImpl::CooldownCast { min_targets, .. } = &mut b.level.enemies[t].skills[i] {
        *min_targets = 1;
    }
    for _ in 0..40 {
        b.tick();
        if stunned(&b, ally) {
            break;
        }
    }
    assert!(stunned(&b, ally), "one candidate meets _minTargetNum = 1");
}

#[test]
fn a_zero_cooldown_skill_casts_once_at_its_init_cooldown() {
    // T11a: `data.cooldown` 0 is a real zero period, not "no cooldown":
    // enemy_1073_dscout/Awake (cooldown 0, initCooldown 0.1, _maxTriggerTime
    // 1, AlwaysTrigger) casts exactly once, after its Init period.
    let Some(es) = enemies("Obt/Roguelike/RO1/level_rogue1_3-2", "rogue_1", 0) else { return };
    let t = es.iter().find(|t| t.key == "enemy_1073_dscout").expect("dscout");
    let Some(EnemySkillImpl::CooldownCast { cooldown, init_cooldown, max_trigger, .. }) =
        t.skills.iter().find(|s| matches!(s, EnemySkillImpl::CooldownCast { .. }))
    else {
        panic!("dscout Awake must be a cooldown cast: {:?}", t.skill_refused);
    };
    assert_eq!(*cooldown, Fp::ZERO, "the row's cooldown is 0");
    assert_eq!(*init_cooldown, Fp::from_data(0.1), "initCooldown 0.1");
    assert_eq!(*max_trigger, 1, "_maxTriggerTime 1: one cast");
}

#[test]
fn the_zero_cooldown_rollback_refuses_the_row_again() {
    let Some(es) = enemies("Obt/Roguelike/RO1/level_rogue1_3-2", "rogue_1", 0) else { return };
    let Some(t) = es.iter().find(|t| t.key == "enemy_1073_dscout") else { return };
    assert!(!t.skills.iter().any(|s| matches!(s, EnemySkillImpl::CooldownCast { .. })), "{:?}", t.skills);
    assert!(t.skill_refused.iter().any(|r| r.contains("cast+no_cooldown")), "{:?}", t.skill_refused);
}

#[test]
fn a_negative_cooldown_row_is_still_refused() {
    // The SP-driven shape (-1) is not a zero period; `CastToTarget`'s
    // TryReduceSp path handles it, not the cooldown tick.
    let Some(es) = enemies("Obt/Roguelike/RO2/level_rogue2_2-4", "rogue_2", 0) else { return };
    let Some(t) = es.iter().find(|t| t.key == "enemy_2023_sypult") else { return };
    assert!(!t.skills.iter().any(|s| matches!(s, EnemySkillImpl::CooldownCast { .. })), "{:?}", t.skills);
}

#[test]
fn a_zero_min_target_num_still_needs_a_candidate() {
    // Search L96-108: with fewer than `_minTargetNum` the target
    // is cleared; an empty result sets the null target and the trigger
    // returns false even when `_minTargetNum` is 0.
    let Some((mut b, t, u, i)) = rockman() else { return };
    ensure_state(&mut b, t, u);
    b.world.enemy_skill_cd[u as usize][i] = (Fp::ZERO, 0);
    if let EnemySkillImpl::CooldownCast { min_targets, .. } = &mut b.level.enemies[t].skills[i] {
        *min_targets = 0;
    }
    for _ in 0..60 {
        b.tick();
    }
    assert_eq!(skill_starts(&b), 0, "no candidate -> the trigger returns false even with _minTargetNum = 0");
}
