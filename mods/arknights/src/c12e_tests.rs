//! C12-E tests (enemy side): the enemy state machine (`enemy_sm.rs`,
//! `systems/enemy_fsm.rs`).

use crate::battle::{Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::enemy_sm::{self, SlotKind, ATTACK, COMBAT, MOVE, STUN};
use crate::event::NullSink;
use crate::fp::Fp;
use crate::snapshot::Snapshot;
use std::collections::BTreeMap;

#[test]
fn state_ids_are_the_register_state_arguments() {
    // Enemy.States.ConstructStateMachine.
    assert_eq!((MOVE, ATTACK, COMBAT, STUN, enemy_sm::DEAD, enemy_sm::BORN, enemy_sm::REACH_EXIT), (1, 2, 3, 4, 5, 6, 7));
    assert_eq!(enemy_sm::state_name(13), "FREEZE");
    assert_eq!(enemy_sm::state_name(16), "PALSY");
    assert_eq!(enemy_sm::EnemySm::default().state, MOVE);
    // MathUtil.IsZero.
    assert!(enemy_sm::is_zero(Fp::from_raw(42_949)));
    assert!(!enemy_sm::is_zero(Fp::from_raw(42_950)));
}

#[test]
fn mode_slots_follow_the_prefab_unit_modes() {
    // slime: no `_attackTrigger` -> ATTACK unreachable; `_combat` melee.
    let m = enemy_sm::modes_of("enemy_1007_slime");
    assert_eq!(m.len(), 1);
    assert!(m[0].attack.is_none());
    assert_eq!(m[0].combat.as_ref().unwrap().kind, SlotKind::Melee);
    // plkght: SelectorTrigger + RangedAttack (projectile), `_combat` melee.
    let m = enemy_sm::modes_of("enemy_1101_plkght");
    let a = m[0].attack.as_ref().unwrap();
    assert_eq!(a.kind, SlotKind::Ranged(Some("projectile_enemy_plkght")));
    assert_eq!(a.max_anim_scale, Fp::ONE);
    assert!(a.clip.is_some());
    assert_eq!(m[0].combat.as_ref().unwrap().kind, SlotKind::Melee);
    // mslime: no `_combat` -> the `_attack` ability in COMBAT too.
    let m = enemy_sm::modes_of("enemy_1004_mslime");
    assert_eq!(m[0].combat.as_ref().unwrap().kind, SlotKind::Ranged(Some("projectile_mslime")));
    // parrot: NeverTrigger + EmptyAnimatedAbility -> nothing to cast.
    let m = enemy_sm::modes_of("enemy_10045_parrot");
    assert!(m.iter().all(|x| x.attack.is_none() && x.combat.as_ref().is_none_or(|c| c.kind == SlotKind::None)));
    // csbot: an empty default mode, a melee combat mode.
    let m = enemy_sm::modes_of("enemy_2013_csbot");
    assert_eq!(m[0].combat.as_ref().unwrap().kind, SlotKind::None);
    assert_eq!(m[1].combat.as_ref().unwrap().kind, SlotKind::Melee);
    // No `_modes`.
    assert!(enemy_sm::modes_of("c12e_no_such_enemy").is_empty());
}

#[test]
fn cast_length_is_the_scaled_clip() {
    let f = |x: f64| Fp::from_data(x);
    // scale = min(max(period / clip, 0.1), max) -> 1.333 x 1.
    assert_eq!(enemy_sm::cast_length(f(2.0), f(4.0 / 3.0), Fp::ONE), f(4.0 / 3.0).mul(Fp::ONE));
    // short period: the clip shrinks to the period.
    let c = enemy_sm::cast_length(f(1.0), f(2.0), Fp::ONE);
    assert!((c - f(1.0)).raw().abs() < 1 << 18, "{c:?}");
    // floor 0.1.
    let c = enemy_sm::cast_length(f(0.1), f(2.0), Fp::ONE);
    assert!((c - f(0.2)).raw().abs() < 1 << 18, "{c:?}");
    // `_maxAnimScale` < 0: no cap.
    let c = enemy_sm::cast_length(f(3.0), f(1.0), f(-1.0));
    assert!((c - f(3.0)).raw().abs() < 1 << 18, "{c:?}");
}

fn basic() -> Snapshot {
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/ro1_n_1_1.basic-squad.snapshot.json");
    Snapshot::from_json(&std::fs::read_to_string(p).unwrap()).unwrap()
}

#[test]
fn transitions_follow_move_attack_combat() {
    let Some(d) = data() else { return };
    let mut b = Battle::new_with(d, &basic(), NullSink, false, BattleOpts::default()).unwrap();
    let mut seen: BTreeMap<(u8, u8), u32> = BTreeMap::new();
    // (a blocker may die later in the same tick, so COMBAT is not checked
    // against `blocked_by` after the tick)
    let mut attack_frames: BTreeMap<u32, u32> = BTreeMap::new();
    while b.outcome.is_none() && b.frame < 20_000 {
        // P3 D25: Enemy.RegisterBlocker -> _MoveToBlockPosition
        // tweens a blocked enemy to its block position over 0.2 s
        // (BattleTweenMgr, ticked by BattleController.OnTick whatever the
        // enemy's state; only ReleaseFromBlocker kills it). Device c6-tb10
        // (20261117-191817): gopro uid 20 is in COMBAT (3) from 986 and moves
        // 986 -> 992. A frame whose tick ran such a tween is not a walk.
        let before: Vec<(u32, u8, (Fp, Fp), Fp, bool, bool)> = b.live_enemies.iter().map(|&e| (e, b.world.esm[e as usize].state, b.world.pos[e as usize], b.world.esm[e as usize].cast_left, b.world.blocked_by[e as usize].is_some(), b.block_tween_ref.contains_key(&e))).collect();
        b.tick();
        for (e, s0, p0, _, blocked0, tween) in before {
            let p0 = if tween { b.world.pos[e as usize] } else { p0 };
            let u = e as usize;
            if !b.world.alive[u] {
                continue;
            }
            let s1 = b.world.esm[u].state;
            if s0 != s1 {
                *seen.entry((s0, s1)).or_default() += 1;
            }
            if s0 == MOVE && s1 == ATTACK {
                // OnEnter casts; the cast frame does not count down.
                let a = b.world.attack[u].unwrap();
                assert_eq!(a.timer.remaining, a.timer.period, "frame {}", b.frame);
                assert!(b.world.esm[u].cast_left > Fp::ZERO);
                attack_frames.insert(e, 1);
            }
            if s1 == ATTACK {
                // The ranged stop: no walking while casting. K1
                // (1): a caster blocked in this tick is put
                // at minBlockDistToTarget from its blocker.
                if blocked0 || b.world.blocked_by[u].is_none() {
                    assert_eq!(b.world.pos[u], p0, "enemy {e} walked in ATTACK at frame {}", b.frame);
                }
                if s0 == ATTACK {
                    *attack_frames.entry(e).or_default() += 1;
                }
            }
            if s0 == ATTACK && s1 == MOVE {
                // Back to MOVE without walking that frame.
                assert_eq!(b.world.pos[u], p0);
                assert!(enemy_sm::is_zero(b.world.esm[u].cast_left) || b.world.esm[u].cast_left <= Fp::ZERO);
            }
        }
    }
    for k in [(MOVE, ATTACK), (ATTACK, MOVE), (MOVE, COMBAT), (COMBAT, MOVE)] {
        assert!(seen.get(&k).copied().unwrap_or(0) > 0, "{k:?} not seen: {seen:?}");
    }
    assert!(!seen.contains_key(&(ATTACK, COMBAT)), "{seen:?}");
}

#[test]
fn stun_holds_the_timer_and_returns_to_move() {
    let Some(d) = data() else { return };
    // C12-E rule (C13: StunState keeps the cooldowns running, c13_tests).
    let mut b = Battle::new_with(d, &basic(), NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    let e = loop {
        b.tick();
        if let Some(&e) = b.live_enemies.first() {
            break e;
        }
        assert!(b.frame < 5000);
    };
    b.tick();
    let u = e as usize;
    assert_eq!(b.world.esm[u].state, MOVE);
    let spec = b.stun_spec(Fp::from_int(1));
    b.add_buff(spec, e, None);
    b.tick();
    assert_eq!(b.world.esm[u].state, STUN);
    let (pos, rem) = (b.world.pos[u], b.world.attack[u].unwrap().timer.remaining);
    for _ in 0..10 {
        b.tick();
        assert_eq!(b.world.esm[u].state, STUN);
        assert_eq!((b.world.pos[u], b.world.attack[u].unwrap().timer.remaining), (pos, rem));
    }
    for _ in 0..40 {
        b.tick();
    }
    assert_ne!(b.world.esm[u].state, STUN);
}

#[test]
fn load_from_db_merges_the_external_blackboard() {
    // BuffDBUtil.TryGetBuff (P1 report §4): Blackboard.MergeTo --
    // same key (ignore case) replaced in place, else appended; row keys stay.
    use crate::prefab::PrefabBuff;
    let none = |_: &str| None;
    // stun row (STUNNED, durationKey stun): an external `STUN` replaces
    // nothing in the (empty) row bb and is appended; the duration reads it.
    let ext: PrefabBuff = serde_json::from_value(serde_json::json!({"key": "stun", "load_from_db": true, "bb": [["stun", 3.0, null]]})).unwrap();
    let cb = crate::component::bind_buff(&ext, &none, true, true).unwrap().unwrap();
    assert_eq!(cb.life, Some(Fp::from_int(3)));
    // A row with its own bb (racing_mode_falldown_listener: falldown_protection
    // 5) now binds through to its template (the next refusal is a node).
    let row_bb: PrefabBuff = serde_json::from_value(serde_json::json!({"key": "racing_mode_falldown_listener", "load_from_db": true})).unwrap();
    let e = crate::component::bind_buff(&row_bb, &none, true, true).unwrap_err();
    assert!(!e.contains("externalBlackboard") && e.contains("RacingEnemyIsMine"), "{e}");
    // status_resistance[inf]: merged; C13 executes attributeType 26
    // (ONE_MINUS_STATUS_RESISTANCE), the external -0.5 is its modifier.
    let sr: PrefabBuff = serde_json::from_value(serde_json::json!({"key": "status_resistance[inf]", "load_from_db": true, "bb": [["one_minus_status_resistance", -0.5, null]]})).unwrap();
    let cb = crate::component::bind_buff(&sr, &none, true, true).unwrap().unwrap();
    assert!(cb.mods.iter().any(|m| m.0 == crate::attributes::Attr::OneMinusStatusResistance && m.2 == Fp::from_data(-0.5)), "{:?}", cb.mods);
}

#[test]
fn talent_blackboard_is_upserted_by_key() {
    // EnemyDatabase._ApplyBlackboardData (P1 report §2).
    use serde_json::json;
    let mut bb = Vec::new();
    crate::data::apply_talent_bb(&mut bb, Some(&json!([{"key": "a", "value": 1.0}, {"key": "b", "value": 2.0}, {"key": "c", "value": 3.0}])));
    // delta: `a` overridden (moves to the tail), `B` is another key (ordinal).
    crate::data::apply_talent_bb(&mut bb, Some(&json!([{"key": "a", "value": 9.0}, {"key": "B", "value": 5.0}])));
    let keys: Vec<(&str, f64)> = bb.iter().map(|x| (x.0.as_str(), x.1)).collect();
    assert_eq!(keys, vec![("b", 2.0), ("c", 3.0), ("a", 9.0), ("B", 5.0)]);
    // empty / null delta: unchanged; duplicate keys in a delta: the last wins.
    crate::data::apply_talent_bb(&mut bb, Some(&json!([])));
    crate::data::apply_talent_bb(&mut bb, None);
    crate::data::apply_talent_bb(&mut bb, Some(&json!([{"key": "c", "value": 4.0}, {"key": "c", "value": 6.0}])));
    assert_eq!(bb.len(), 4);
    assert_eq!(bb.last().map(|x| (x.0.as_str(), x.1)), Some(("c", 6.0)));
    // dmgswd: a level delta that names only some keys keeps the DB's
    // revive.* keys (C1-C11 dropped them).
    if data().is_none() {
        return;
    }
    if let Some(t) = crate::c10e_tests::template(|t| t.key == "enemy_1075_dmgswd") {
        assert!(t.talent_bb.iter().any(|x| x.0 == "revive.hp_ratio"), "{:?}", t.talent_bb);
    }
}
