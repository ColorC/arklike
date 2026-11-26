//! C13 tests: the base layer per the rule-spec bodies -- enemy COMBAT / STUN
//! (`systems/enemy_fsm.rs`), and the C13 rule groups behind

use crate::battle::{ Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::enemy_sm::{self, SlotKind, ATTACK, COMBAT, MOVE, STUN};
use crate::event::NullSink;
use crate::fp::Fp;
use crate::snapshot::Snapshot;

pub(crate) fn basic() -> Snapshot {
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/ro1_n_1_1.basic-squad.snapshot.json");
    Snapshot::from_json(&std::fs::read_to_string(p).unwrap()).unwrap()
}

#[test]
fn combat_slot_is_combat_only() {
    // Unit.get_combat: no fallback to `_attack`.
    let m = enemy_sm::modes_of("enemy_10064_ftyzss");
    assert!(m.iter().any(|x| x.combat_own.is_none() && x.combat.is_some()), "ftyzss has `_attack` without `_combat`");
    let m = enemy_sm::modes_of("enemy_1101_plkght");
    assert_eq!(m[0].combat_own.as_ref().unwrap().kind, SlotKind::Melee);
    // `_escapeTime` (AbstractAnimatedAbility.get_escapeTime ).
    let m = enemy_sm::modes_of("enemy_1500_skulsr");
    let e = m.iter().filter_map(|x| x.combat_own.as_ref()).map(|s| s.escape_time).max().unwrap();
    assert!((e - Fp::from_data(0.33333)).raw().abs() < 1 << 20, "{e:?}");
    assert_eq!(enemy_sm::modes_of("enemy_1007_slime")[0].combat_own.as_ref().unwrap().escape_time, Fp::ZERO);
}

/// One basic-fixture run with per-tick checks of every live enemy.
fn run_checked(opts: BattleOpts, mut f: impl FnMut(&Battle<NullSink>, u32, u8, u8, Fp, (Fp, Fp))) -> Battle<NullSink> {
    let d = data().unwrap();
    let mut b = Battle::new_with(d, &basic(), NullSink, false, opts).unwrap();
    while b.outcome.is_none() && b.frame < 20_000 {
        // P3 D25: Enemy.RegisterBlocker -> _MoveToBlockPosition
        // tweens a blocked enemy to its block position over 0.2 s
        // (BattleTweenMgr, ticked by BattleController.OnTick whatever the
        // enemy's state; only ReleaseFromBlocker kills it). Device c6-tb10
        // (20261117-191817): gopro uid 20 is in COMBAT (3) from 986 and moves
        // 986 -> 992. A frame whose tick ran such a tween is not a walk.
        let before: Vec<(u32, u8, Fp, (Fp, Fp), bool)> = b.live_enemies.iter().map(|&e| (e, b.world.esm[e as usize].state, b.world.esm[e as usize].combat_cd, b.world.pos[e as usize], b.block_tween_ref.contains_key(&e))).collect();
        b.tick();
        for (e, s0, cd0, p0, tween) in before {
            if b.world.alive[e as usize] {
                let p0 = if tween { b.world.pos[e as usize] } else { p0 };
                f(&b, e, s0, b.world.esm[e as usize].state, cd0, p0);
            }
        }
    }
    b
}

#[test]
fn combat_casts_combat_with_its_own_cooldown() {
    if data().is_none() {
        return;
    }
    let mut casts = 0;
    let mut exits = 0;
    run_checked(BattleOpts::default(), |b, e, s0, s1, cd0, p0| {
        let u = e as usize;
        let sm = b.world.esm[u];
        // A `_combat` cast restarts `combat_cd` (not the `_attack` timer).
        if s1 == COMBAT && sm.casting == COMBAT && sm.combat_cd == b.world.attack[u].unwrap().timer.period && cd0 != sm.combat_cd {
            casts += 1;
        }
        // CombatState.OnTick: no exit while the `_combat` cast runs, and
        // only once fixedPlayTime >= escape_end; MOVE does not walk then.
        if s0 == COMBAT && s1 == MOVE {
            exits += 1;
            assert_eq!(sm.casting, 0, "enemy {e} left COMBAT mid-cast at frame {}", b.frame);
            assert!(b.play_time >= sm.escape_end);
            assert_eq!(b.world.pos[u], p0);
        }
        // (the block frame itself may move it: MapUtil.ExtendToMinLength
        // puts a blockee 0.5 from its blocker, `block_offset_to_min_dist`)
        if s0 == COMBAT && s1 == COMBAT {
            assert_eq!(b.world.pos[u], p0, "enemy {e} walked in COMBAT");
        }
    });
    assert!(casts > 0 && exits > 0, "casts {casts} exits {exits}");
}

#[test]
fn blocked_enemy_without_combat_stands() {
    // A mode with `_attack` and no `_combat` (102 modes): isValid is false,
    // COMBAT never casts. Strip `_combat` from every template. C15
    // (`4`): such a mode cannot be blocked at all, so
    // the C13 rule is checked with that bit switched back.
    let Some(d) = data() else { return };
    let mut b = Battle::new_with(d, &basic(), NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    for m in b.sm_modes.iter_mut().flatten() {
        m.combat_own = None;
    }
    let mut blocked_frames = 0;
    while b.outcome.is_none() && b.frame < 6000 {
        let cds: Vec<(u32, Fp)> = b.live_enemies.iter().map(|&e| (e, b.world.esm[e as usize].combat_cd)).collect();
        b.tick();
        for (e, _) in cds {
            let u = e as usize;
            if b.world.alive[u] && b.world.esm[u].state == COMBAT {
                blocked_frames += 1;
                assert_eq!(b.world.esm[u].casting, 0);
                assert_eq!(b.world.esm[u].combat_cd, Fp::ZERO);
            }
        }
    }
    assert!(blocked_frames > 0);
}

#[test]
fn stun_keeps_cooldowns_running_and_exits_to_move() {
    let Some(d) = data() else { return };
    let mut b = Battle::new_with(d, &basic(), NullSink, false, BattleOpts::default()).unwrap();
    // Run to the first COMBAT cast, then stun that enemy.
    let e = loop {
        b.tick();
        if let Some(&e) = b.live_enemies.iter().find(|&&e| b.world.esm[e as usize].casting == COMBAT) {
            break e;
        }
        assert!(b.frame < 8000);
    };
    let u = e as usize;
    let cd = b.world.esm[u].combat_cd;
    assert!(cd > Fp::ZERO);
    let spec = b.stun_spec(Fp::from_int(1));
    b.add_buff(spec, e, None);
    b.tick();
    // CombatState.OnTick -> 4; OnExit interrupts the cast, keeps the cooldown.
    assert_eq!(b.world.esm[u].state, STUN);
    assert_eq!(b.world.esm[u].casting, 0);
    let mut pos = b.world.pos[u];
    let mut prev = b.world.esm[u].combat_cd;
    let mut counted = false;
    let mut left_frame = None;
    for _ in 0..60 {
        // (a block tween still running moves it: see `run_checked`)
        let tween = b.block_tween_ref.contains_key(&e);
        b.tick();
        if !b.world.alive[u] {
            return;
        }
        if tween { pos = b.world.pos[u]; }
        let s = b.world.esm[u].state;
        if s == STUN {
            assert_eq!(b.world.pos[u], pos);
            // Entity.OnTick's ability loop has no stun gate.
            if prev > Fp::ZERO {
                assert!(b.world.esm[u].combat_cd < prev);
                counted = true;
            }
            prev = b.world.esm[u].combat_cd;
        } else if left_frame.is_none() {
            // StunState.OnTick -> SwitchState(0) = MOVE, no walk that frame.
            assert_eq!(s, MOVE);
            assert_eq!(b.world.pos[u], pos);
            left_frame = Some(b.frame);
        }
    }
    assert!(counted && left_frame.is_some());
}

#[test]
fn combat_pick_draws_among_charged_skills() {
    // CombatWrapper._PickAbility: one randomImp draw per COMBAT
    // cast with a charged family-1 skill (next_attack_stun in M1). The
    // tile-entry block rule (4 legacy) keeps the probe enemy's
    // fight with one blocker; the stun it deals would otherwise free it
    // (ClearAllBlockees of a stunned blocker) -- not what is tested here.
    let Some(d) = data() else { return };
    let mut b = Battle::new_with(d, &basic(), NullSink, false, BattleOpts {  ..BattleOpts::default() }).unwrap();
    let e = loop {
        b.tick();
        if let Some(&e) = b.live_enemies.iter().find(|&&e| b.world.esm[e as usize].state == MOVE && b.world.blocked_by[e as usize].is_none()) {
            break e;
        }
        assert!(b.frame < 8000);
    };
    let t = b.world.enemy[e as usize].unwrap().template as usize;
    b.level.enemies[t].skills.push(crate::enemy_skill::EnemySkillImpl::NextAttackStun { prefab_key: "c13_probe".into(), sp_cost: Fp::from_int(1000), stun: Fp::ONE, anim: String::new() });
    // not charged: no draw
    assert_eq!(b.enemy_charged_next_attack_skills(e), 0);
    b.world.enemy_sp[e as usize] = Fp::from_int(1000);
    assert_eq!(b.enemy_charged_next_attack_skills(e), 1);
    let rolls0 = b.rng_rolls;
    let mut cast = false;
    while b.outcome.is_none() && b.frame < 20_000 && b.world.alive[e as usize] {
        let before = b.world.esm[e as usize].combat_cd;
        let r0 = b.rng_rolls;
        b.world.enemy_sp[e as usize] = Fp::from_int(1000);
        b.tick();
        let sm = b.world.esm[e as usize];
        if sm.state == COMBAT && sm.combat_cd != before && sm.combat_cd == b.world.attack[e as usize].unwrap().timer.period {
            assert!(b.rng_rolls > r0);
            cast = true;
            break;
        }
    }
    assert!(cast && b.rng_rolls > rolls0);
}

#[test]
fn roll_index_stays_in_range() {
    let Some(d) = data() else { return };
    let mut b = Battle::new_with(d, &basic(), NullSink, false, BattleOpts::default()).unwrap();
    let r0 = b.rng_rolls;
    for n in 1..20 {
        assert!(b.roll_index(n) < n);
    }
    assert_eq!(b.rng_rolls - r0, 19);
}

pub(crate) fn level_snap(level_id: &str, topic: &str) -> Snapshot {
    serde_json::from_value(serde_json::json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "c13", "levelId": level_id, "difficulty": "NORMAL",
        "roguelikeInput": {"shield":0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType":0, "topicId": topic, "seed": 1}},
        "squad": [], "deployScript": [], "maxTicks": 36000
    }))
    .unwrap()
}

#[test]
fn holes_weight_the_route_and_are_not_corner_cut() {
    // Tile.get_moveCost / HoleTile.get_moveCost;
    // SPFA._GenerateNextMapImpl adds the moveCost of the tile
    // left; HoleTile.get_isObstacleLike (no corner cutting).
    let Some(d) = data() else { return };
    let s = level_snap("Obt/Roguelike/RO1/level_rogue1_4-2", "rogue_1");
    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let hole = crate::data::Cell { row: 3, col: 2 };
    let t = b.level.tile(hole).unwrap();
    assert_eq!((t.key.as_str(), t.kind, t.move_cost()), ("tile_hole", crate::data::TileKind::Hole, 1_000_000));
    assert!(!b.level.load_refusals.iter().any(|(m, k)| *m == crate::backend::Mech::SpecialTiles && k == "tile_hole"));
    for p in b.plans.iter().flatten() {
        for st in &p.steps {
            if let crate::route::Step::MoveTo { x, y, fallback: false, .. } = st {
                assert_ne!(crate::world::World::cell_of((*x, *y)), hole, "a route steps on the hole");
            }
        }
    }
    // HOLE switched back: Unsupported + SpecialTiles, as C12.
    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    assert_eq!(b.level.tile(hole).unwrap().kind, crate::data::TileKind::Unsupported);
    assert!(b.level.load_refusals.iter().any(|(m, k)| *m == crate::backend::Mech::SpecialTiles && k == "tile_hole"));
}

#[test]
fn ground_enemy_entering_a_hole_falls() {
    // HoleTile.OnEnemyEnter -> Enemy.FallDown
    // (motionMode WALK) -> FALL_DOWN, finished; the empty run never falls.
    let Some(d) = data() else { return };
    let s = level_snap("Obt/Roguelike/RO1/level_rogue1_4-2", "rogue_1");
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let e = loop {
        b.tick();
        if let Some(&e) = b.live_enemies.iter().find(|&&e| !b.world.enemy[e as usize].unwrap().flying) {
            break e;
        }
        assert!(b.frame < 8000);
    };
    let u = e as usize;
    let killed = b.killed;
    // staying on a tile is no entry
    b.world.pos[u] = (Fp::from_int(2), Fp::from_int(3));
    assert!(!b.hole_fall(e, crate::data::Cell { row: 3, col: 2 }));
    assert!(b.world.alive[u]);
    assert!(b.hole_fall(e, crate::data::Cell { row: 3, col: 1 }));
    assert!(!b.world.alive[u]);
    assert_eq!((b.fell, b.killed), (1, killed + 1));
    assert_eq!(b.world.esm[u].state, enemy_sm::FALL_DOWN);
    // The empty run used to assert no fall. Since the scheduler queue uses
    // LegacySortUtil.LegacySort (A6 S2-3, device-backed spawn order) the
    // spawn-offset draws shift and one route-38 bslime waits at x 1.0008,
    // then walks straight onto the hole and falls (frame 5740). Native
    // walkers can enter a passable Hole (see hole_fall); whether this run
    // falls natively has no device evidence, so only the count is bounded.
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    b.run().unwrap();
    assert!(b.fell <= 1, "fell {}", b.fell);
}

#[test]
fn status_resistance_shortens_resistable_buffs() {
    // Buff._PreprocessDeltaTime: dt / max(0.001,
    // oneMinusStatusResistance x (1 - r)), r = 0 in M1; the stun row is
    // statusResistable AUTOMATIC with STUNNED -> resistable.
    use crate::attributes::{Attr, FormulaItem};
    let Some(d) = data() else { return };
    let mut lives = Vec::new();
    for legacy in [0] {
        let mut b = Battle::new_with(d, &basic(), NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
        let e = loop {
            b.tick();
            if let Some(&e) = b.live_enemies.first() {
                break e;
            }
            assert!(b.frame < 5000);
        };
        assert_eq!(b.world.attrs[e as usize].get(Attr::OneMinusStatusResistance), Fp::ONE);
        let half = b.buffs.register(crate::buff::BuffSpec::simple("c13_sr", crate::buff::SourceKind::EnemyTalent, None, vec![(Attr::OneMinusStatusResistance, FormulaItem::Addition, Fp::from_data(-0.5))]));
        b.add_buff(half, e, None);
        assert_eq!(b.world.attrs[e as usize].get(Attr::OneMinusStatusResistance), Fp::from_data(0.5));
        let stun = b.stun_spec(Fp::from_int(2));
        assert!(b.buffs.specs[stun as usize].status_resistable);
        assert!(!b.buffs.specs[half as usize].status_resistable);
        b.add_buff(stun, e, None);
        let mut n = 0;
        while b.world.alive[e as usize] && b.world.abnormal[e as usize] & crate::buff::ABN_STUNNED != 0 && n < 200 {
            b.tick();
            n += 1;
        }
        lives.push(n);
    }
    // 2 s = 60 frames; at 0.5 the stun runs at double speed.
    assert!((29..=31).contains(&lives[0]), "{lives:?}");
    assert!((59..=61).contains(&lives[1]), "{lives:?}");
}

/// First frame with an idle ground blocker and two live, unblocked ground
/// enemies; the enemies are parked (no mover) for the block checks.
fn block_probe(opts: BattleOpts) -> (Battle<NullSink>, u32, u32, u32) {
    let d = data().unwrap();
    let mut b = Battle::new_with(d, &basic(), NullSink, false, opts).unwrap();
    loop {
        b.tick();
        let op = b.live_ops.iter().copied().find(|&o| b.world.blocker[o as usize].is_some_and(|x| x.used == 0 && x.capacity > 0));
        let es: Vec<u32> = b.live_enemies.iter().copied().filter(|&e| b.world.blocked_by[e as usize].is_none() && !b.world.enemy[e as usize].unwrap().flying && !b.world.enemy[e as usize].unwrap().unblockable).collect();
        if let (Some(op), [e1, e2, ..]) = (op, es.as_slice()) {
            for &e in [e1, e2] {
                b.world.mover[e as usize] = None;
            }
            return (b, op, *e1, *e2);
        }
        assert!(b.frame < 8000, "no blocker with two enemies");
    }
}

#[test]
fn blocker_searches_its_circle_every_third_tick() {
    // BlockManager.SearchBlockee via Character.OnTick: the
    // blocker's PeriodicTicker(3) search, circle dx^2+dy^2 <= 0.5.
    if data().is_none() {
        return;
    }
    let (mut b, op, e, far) = block_probe(BattleOpts::default());
    let (px, py) = b.world.pos[op as usize];
    // 0.6 right of the blocker: in the circle, outside its rounded tile.
    b.world.pos[e as usize] = (px + Fp::from_f32(0.6), py);
    b.world.pos[far as usize] = (px + Fp::from_f32(0.75), py);
    let t0 = b.world.block_ticker[op as usize];
    let mut n = 0;
    while b.world.blocked_by[e as usize].is_none() {
        b.tick();
        n += 1;
        assert!(n <= 3, "searched within one period");
    }
    assert_eq!(b.world.blocked_by[e as usize], Some(op));
    assert_eq!(b.world.block_ticker[op as usize], 3, "Next re-arms on the search frame");
    // t0 counted down by one per tick until 0 -> search on tick t0 (or 1).
    assert_eq!(n, u32::from(t0.max(1)));
    assert!(b.world.blocked_by[far as usize].is_none(), "0.75 > 0.7071 stays free");
    // the C12 tile-entry rule does not block the 0.6 enemy (other tile).
    let (mut l, lop, le, _) = block_probe(BattleOpts {  ..BattleOpts::default() });
    let (lx, ly) = l.world.pos[lop as usize];
    l.world.pos[le as usize] = (lx + Fp::from_f32(0.6), ly);
    for _ in 0..4 {
        l.tick();
    }
    assert_ne!(l.world.blocked_by[le as usize], Some(lop));
}

#[test]
fn blocker_fills_nearest_first_and_stun_clears() {
    if data().is_none() {
        return;
    }
    let (mut b, op, e1, e2) = block_probe(BattleOpts::default());
    let o = op as usize;
    let (px, py) = b.world.pos[o];
    b.world.pos[e1 as usize] = (px, py + Fp::from_f32(0.5));
    b.world.pos[e2 as usize] = (px + Fp::from_f32(0.2), py);
    let mut bl = b.world.blocker[o].unwrap();
    let cost2 = b.world.enemy[e2 as usize].unwrap().block_cost;
    bl.capacity = bl.used + cost2;
    b.world.blocker[o] = Some(bl);
    b.world.block_ticker[o] = 0;
    b.operator_block_tick(op);
    assert_eq!(b.world.blocked_by[e2 as usize], Some(op), "nearer first");
    assert!(b.world.blocked_by[e1 as usize].is_none(), "volume full");
    // stunned blocker: ClearAllBlockees, and no search while stunned.
    b.world.abnormal[o] |= crate::buff::ABN_STUNNED;
    b.world.block_ticker[o] = 0;
    b.operator_block_tick(op);
    assert!(b.world.blocked_by[e2 as usize].is_none() && b.world.blocked_by[e1 as usize].is_none());
    assert_eq!(b.world.blocker[o].unwrap().used, 0);
    assert_eq!(b.world.block_ticker[o], 3, "the ticker is re-armed even when the search is skipped");
}

/// Smallest gap (frames) between two normal attacks of any operator in the
/// basic run (an attack = the timer re-armed to its period).
fn min_operator_attack_gap(opts: BattleOpts) -> (u32, Fp) {
    let d = data().unwrap();
    let mut b = Battle::new_with(d, &basic(), NullSink, false, opts).unwrap();
    let mut last: std::collections::HashMap<u32, (u32, Fp)> = Default::default();
    let mut best: Option<(u32, Fp)> = None;
    while b.outcome.is_none() && b.frame < 20_000 {
        let before: Vec<(u32, Fp)> = b.live_ops.iter().map(|&o| (o, b.world.attack[o as usize].map(|a| a.timer.remaining).unwrap_or(Fp::ZERO))).collect();
        b.tick();
        for (o, r0) in before {
            let Some(a) = b.world.attack[o as usize] else { continue };
            if a.timer.period > Fp::ZERO && a.timer.remaining == a.timer.period && r0 != a.timer.period {
                if let Some((f0, p)) = last.get(&o).copied() {
                    if p == a.timer.period && best.is_none_or(|(g, _)| b.frame - f0 < g) {
                        best = Some((b.frame - f0, p));
                    }
                }
                last.insert(o, (b.frame, a.timer.period));
            }
        }
    }
    best.expect("an operator attacked twice")
}

#[test]
fn operator_ready_check_precedes_the_cooldown_count() {
    // Entity.OnTick: the state (ATTACK.OnTick `attack.isReady`)
    // before the ability loop; the cast ability skips its first frame ->
    // one frame more per cycle than the C12 update-then-check timer.
    if data().is_none() {
        return;
    }
    let ceil = |p: Fp| {
        let dt = Fp::from_ratio(1, 30);
        let mut k = 0u32;
        let mut r = p;
        while r > Fp::ZERO {
            r -= dt;
            k += 1;
        }
        k
    };
    // Q14 L41-53 -> L29-33: native readiness on
    // this nonnegative timer uses raw<42950, not the Update raw<=0 clamp.
    // The old non-FSM path below deliberately keeps its raw-zero ceiling.
    let ready_ticks = |p: Fp| {
        let dt = Fp::from_ratio(1, 30);
        let (mut r, mut k) = (p, 0u32);
        while r >= Fp::from_raw(42_950) {
            r = (r - dt).max(Fp::ZERO);
            k += 1;
        }
        k
    };
    // (C17 `1` chains the next cast in the finish
    // callback: switched back here, see c17_tests.)
    let (g, p) = min_operator_attack_gap(BattleOpts {   ..BattleOpts::default() });
    assert_eq!(g, ready_ticks(p) + 1, "C13 gap {g} for period {p:?}");
    let (g, p) = min_operator_attack_gap(BattleOpts {   ..BattleOpts::default() });
    assert_eq!(g, ceil(p), "C12 gap {g} for period {p:?}");
}

#[test]
fn operator_stun_runs_the_cooldown_and_exits_to_idle() {
    use crate::systems::combat::{OP_IDLE, OP_STUN};
    let Some(d) = data() else { return };
    let mut b = Battle::new_with(d, &basic(), NullSink, false, BattleOpts::default()).unwrap();
    let op = loop {
        b.tick();
        if let Some(&o) = b.live_ops.iter().find(|&&o| b.world.attack[o as usize].is_some_and(|a| a.timer.remaining == a.timer.period && a.timer.period > Fp::from_int(1))) {
            break o;
        }
        assert!(b.frame < 8000);
    };
    let u = op as usize;
    let spec = b.stun_spec(Fp::from_int(1));
    b.add_buff(spec, op, None);
    b.tick();
    assert_eq!(b.world.op_state[u], OP_STUN);
    let r0 = b.world.attack[u].unwrap().timer.remaining;
    b.tick();
    assert!(b.world.attack[u].unwrap().timer.remaining < r0, "cooldown runs while stunned");
    let mut exit = None;
    for _ in 0..60 {
        let r = b.world.attack[u].unwrap().timer.remaining;
        b.tick();
        if b.world.op_state[u] != OP_STUN {
            exit = Some(r);
            break;
        }
    }
    let r = exit.expect("left STUN");
    assert_eq!(b.world.op_state[u], OP_IDLE, "StunState.OnTick -> IDLE");
    let a = b.world.attack[u].unwrap().timer;
    // no attack on the exit frame: the timer only counted down
    assert!(a.remaining <= r && (a.remaining != a.period || r == a.period), "no attack on the exit frame");
}

#[test]
fn a_hole_on_the_only_path_is_refused_and_walked() {
    // rogue6 t-10: the exit (4,9) is reached only over the hole (6,9); the
    // SPFA would lead the walker in, Enemy.FallDown's gate is not read ->
    // SpecialTiles refusal, the steering lets it on, no fall, the run ends
    // as before C13 (the escape).
    let Some(d) = data() else { return };
    let s = level_snap("Obt/Roguelike/RO6/level_rogue6_t-10", "rogue_6");
    // C14 replaced this rule (4); kept behind its bit.
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts {   ..Default::default() }).unwrap();
    let hole = crate::data::Cell { row: 6, col: 9 };
    assert_eq!(b.level.tile(hole).unwrap().kind, crate::data::TileKind::Hole);
    let p = b.plans.iter().flatten().find(|p| !p.hole_cells.is_empty()).expect("a route over the hole");
    assert!(p.hole_cells.contains(&hole));
    assert!(p.refusals.iter().any(|(m, k)| *m == crate::backend::Mech::SpecialTiles && k.starts_with("tile_hole on the only grid path")));
    assert!(b.pass_ground[(hole.row * b.level.width + hole.col) as usize]);
    while b.outcome.is_none() {
        b.tick();
    }
    assert_eq!((b.fell, b.escaped), (0, 1));
}
