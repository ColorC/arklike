//! C15 tests: the operator base layer -- BORN 7 after the deploy, COMBAT 3
//! only with a `_combat` -- and the enemy blockable gate on `_combat`
//! (`Enemy.CheckBlockableWithoutCheckRange` virtual hook = hasCombat), each

use crate::battle::{ Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::c13_tests::basic;
use crate::event::NullSink;
use crate::fp::Fp;
use crate::systems::combat::{OP_ATTACK, OP_BORN, OP_COMBAT, OP_IDLE};
use crate::world::Uid;
use std::collections::BTreeMap;

/// Per operator: (deploy frame, frames seen in BORN, frame of the first
/// ATTACK / COMBAT, SP at the deploy, SP at the locate).
fn born_trace(opts: BattleOpts) -> BTreeMap<Uid, (u32, u32, Option<u32>, Fp, Fp, Fp)> {
    let d = data().expect("gamedata");
    let mut b = Battle::new_with(d, &basic(), NullSink, false, opts).unwrap();
    let mut out: BTreeMap<Uid, (u32, u32, Option<u32>, Fp, Fp, Fp)> = BTreeMap::new();
    let sp = |b: &Battle<NullSink>, o: Uid| b.world.op[o as usize].as_ref().and_then(|x| x.skill).map(|s| s.sp).unwrap_or(Fp::ZERO);
    while b.outcome.is_none() && b.frame < 3000 {
        b.tick();
        for &o in &b.live_ops.clone() {
            let st = b.world.op_state[o as usize];
            let natural = b.world.op[o as usize].as_ref().and_then(|x|x.skill)
                .is_some_and(|s|b.ops[s.def as usize].skill.as_ref().unwrap().sp_type == 1);
            let e = out.entry(o).or_insert((b.frame, 0, None, sp(&b, o), Fp::ZERO, if natural {Fp::ONE} else {Fp::ZERO}));
            if st == OP_BORN {
                e.1 += 1;
                e.4 = sp(&b, o);
            }
            if e.2.is_none() && (st == OP_ATTACK || st == OP_COMBAT) {
                e.2 = Some(b.frame);
            }
        }
    }
    out
}

#[test]
fn operators_are_born_for_one_second_before_they_attack() {
    // BornState.OnEnter / OnTick: state+0x18 = the born
    // time (1 s: the born clip at speed = its own length), counted down from
    // the next frame; <= 0 -> _OnLocate -> IDLE, the attack from the frame
    // after. PC GlobalConsts FIXED_DELTA_TIME_FP is raw 143165440, so
    // BornState.OnTick a9b550's raw <= 0 test locates on update 31.
    if data().is_none() {
        return;
    }
    let t = born_trace(BattleOpts::default());
    assert!(!t.is_empty());
    for (o, (dep, born, first, _, _, _)) in &t {
        // The deploy frame itself (player input) plus 30 BORN updates.
        assert_eq!(*born, 31, "op {o}: BORN frames");
        if let Some(f) = first {
            assert!(*f > dep + 31, "op {o}: attack at {f}, deployed {dep}");
        }
    }
    // The controller runs in BORN, but native SP is a whole-period count.
    // SP's PrecisePeriodicTimer uses epsilon, unlike BornState's raw <= 0:
    // natural recovery completes its first period on BORN update 30.
    assert!(t.values().all(|x| x.4 == x.3 + x.5), "{t:?}");
}

#[test]
fn a_blocking_operator_without_combat_stays_in_attack() {
    // Character._FetchCombatTarget = hasCombat (virtual hook,
    // Character.get_hasCombat: the mode's `_combat` != null) &&
    // BlockManager.TryGetCombatTarget. The basic squad's
    // blockers have `_attack` only.
    let Some(d) = data() else { return };
    let run = |opts: BattleOpts| {
        let mut b = Battle::new_with(d, &basic(), NullSink, false, opts).unwrap();
        let (mut attack_blocking, mut combat) = (0u32, 0u32);
        while b.outcome.is_none() && b.frame < 6000 {
            b.tick();
            for &o in &b.live_ops {
                let blocking = b.live_enemies.iter().any(|&e| b.world.blocked_by[e as usize] == Some(o));
                match b.world.op_state[o as usize] {
                    OP_ATTACK if blocking => attack_blocking += 1,
                    OP_COMBAT => combat += 1,
                    _ => {}
                }
            }
        }
        (b, attack_blocking, combat)
    };
    let (b, ab, c) = run(BattleOpts::default());
    assert!(b.ops[..b.n_squad].iter().all(|t| !t.has_combat.0), "basic squad has no `_combat`");
    assert!(ab > 0 && c == 0, "ATTACK while blocking {ab}, COMBAT {c}");
}

#[test]
fn lord_has_combat_from_its_prefab_mode() {
    // UnitMode `_combat` MeleeAttack next to the ranged `_attack`.
    let Some(d) = data() else { return };
    let sc = |id: &str| crate::opcombo::entry(d, id, 0).expect("census entry");
    assert_eq!(d.operator(&sc("char_172_svrash")).unwrap().has_combat.0, true);
    assert_eq!(d.operator(&sc("char_133_mm")).unwrap().has_combat.0, false);
}

#[test]
fn an_enemy_mode_without_combat_cannot_be_blocked() {
    // Enemy.CheckBlockableWithoutCheckRange: get_alive (0x3c0),
    // then virtual hook = Enemy.get_hasCombat (Unit.get_hasCombat
    // -> UnitMode `_combat` != null && !DISABLE_COMBAT). Strip `_combat`.
    let Some(d) = data() else { return };
    let run = |opts: BattleOpts| {
        let mut b = Battle::new_with(d, &basic(), NullSink, false, opts).unwrap();
        for m in b.sm_modes.iter_mut().flatten() {
            m.combat_own = None;
        }
        let mut blocked = 0u32;
        while b.outcome.is_none() && b.frame < 6000 {
            b.tick();
            blocked += b.live_enemies.iter().filter(|&&e| b.world.blocked_by[e as usize].is_some()).count() as u32;
        }
        blocked
    };
    assert_eq!(run(BattleOpts::default()), 0);

}

#[test]
fn sleeping_mhshep_still_has_combat() {
    // virtual hook does not explain the device observation (a sleeping
    // mhshep is never blocked): its Sleep mode has a `_combat` (MeleeAttack,
    // no anim key) and its buffs carry DISARMED 11 / UNMOVABLE_PRIVATE 22,
    // not DISABLE_COMBAT 20.
    let m = crate::enemy_sm::modes_of("enemy_1303_mhshep");
    assert_eq!(m.len(), 2);
    assert!(m[0].combat_own.is_some() && m[0].self_disarmed);
    let n = crate::enemy_sm::data().values().flatten().filter(|x| x.as_ref().map(|x| x.combat.is_none()).unwrap_or(true)).count();
    assert_eq!(n, 735, "all serialized enemy modes without a combat slot");
    // restores subclass Unit._modes: the 1,841 original exact-Enemy
    // assets still contain the same 392 such modes; the 309 added assets
    // contribute 328 real modes whose serialized _combat field is null.

}

#[test]
fn real_born_time_operators_refuse() {
    // `_useRealBornTimeFromAnim` (+0x2d3): the born clip at speed 1.
    for k in ["char_1012_skadi2", "char_101_sora", "char_1048_orchd2", "char_4037_demetr", "char_4134_cetsyr", "char_4145_ulpia"] {
        assert!(crate::systems::deploy::born_real_anim_time(k), "{k}");
    }
    assert!(!crate::systems::deploy::born_real_anim_time("char_010_chen"));
    let _ = OP_IDLE;
}
