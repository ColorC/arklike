//! DuoRangedAttack (A6 / A5 group 3): enemy_1517_xi Reborn mode and
//! enemy_10018_sgrobh. Native: DoCastOnTargets (f47410),
//! OnCastOnTarget (f477d0), CreateProjectile (f47180).
use crate::{
    attributes::{Attr, AttrSet, N_ATTR},
    battle::Battle,
    event::{NullSink, Side},
    fp::Fp,
    world::{Stats, Uid},
};
type B = Battle<NullSink>;

fn scene(topic: &str, stage: &str, level: &str, enemy: &str, mode: u8) -> (B, Uid) {
    let s = crate::c10e_tests::snap(topic, stage, &serde_json::json!(level));
    let mut b = Battle::new(crate::c10e_tests::data().unwrap(), &s, NullSink, false).unwrap();
    b.sched.done = true;
    let ti = b.level.enemies.iter().position(|t| t.key == enemy).unwrap();
    let route = b.plans.iter().position(Option::is_some).unwrap();
    let owner = b.world.len() as Uid;
    b.spawn_at(ti, route, (Fp::from_data(2.5), Fp::from_data(2.5)), 0, Fp::ZERO, Fp::ZERO, (usize::MAX, usize::MAX, usize::MAX), None);
    assert!(b.world.enemy[owner as usize].is_some());
    b.world.mover[owner as usize] = None;
    if mode != 0 {
        b.comp_switch_mode(owner, mode, "duo_test");
    }
    b.world.esm[owner as usize].cast_mode = mode;
    b.refused.clear();
    let u = owner as usize;
    b.world.attrs[u].raw[Attr::Atk.idx()] = Fp::from_int(100);
    b.world.attrs[u].recompute(std::iter::empty());
    b.world.stats[u] = Stats::from_attrs(&b.world.attrs[u]);
    (b, owner)
}

fn ally(b: &mut B) -> Uid {
    let mut a = [Fp::ZERO; N_ATTR];
    a[Attr::MaxHp.idx()] = Fp::from_int(100000);
    a[Attr::AttackSpeed.idx()] = Fp::from_int(100);
    let u = b.world.spawn(Side::Ally, 1, (Fp::from_data(2.6), Fp::from_data(2.5)), AttrSet::new(a));
    b.buffs.ensure_owner(u);
    b.live_ops.push(u);
    u
}

/// One `_attack` cast: the ability's target list, then every projectile it
/// emitted is flown to its reach. Returns (target list, projectiles emitted).
fn fire(b: &mut B, u: Uid, input: Uid) -> (Vec<Uid>, usize) {
    let m = b.world.esm[u as usize].cast_mode;
    b.world.esm[u as usize].casting = crate::enemy_sm::ATTACK;
    let slot = b.enemy_cast_receiver(u, m, false).unwrap().clone();
    let crate::enemy_sm::SlotKind::Ranged(key) = slot.kind else { panic!("DuoRangedAttack slot {:?}", slot.kind) };
    assert!(key.is_some(), "DuoRangedAttack projectile key");
    let targets = b.enemy_attack_payload_targets(u, input, m, false).unwrap();
    let specs = b.comp_normal_attack_buffs(u, &slot.path);
    let before = b.projectiles.len();
    b.enemy_strike_targets_with_buffs(u, &targets, 0, false, crate::data::DamageType::Magical, crate::systems::combat::EnemyProj::Key(key), false, Some(specs));
    let emitted = b.projectiles.len() - before;
    for _ in 0..300 {
        b.play_time += b.dt;
        b.projectiles_tick();
    }
    (targets, emitted)
}

fn lost(b: &B, u: Uid) -> Fp {
    Fp::from_int(100000) - b.world.hp[u as usize]
}

#[test]
// TEXT enemy_1517_xi "第二形态" Reborn mode attack: DuoRangedAttack
// `_lastTargetDuoAttack 1` -- a single target is struck twice.
fn xi_reborn_duo_attack_strikes_a_single_target_twice() {
    let (mut b, xi) = scene("rogue_5", "ro5_n_5_1", "Obt/Roguelike/RO5/level_rogue5_5-1", "enemy_1517_xi", 1);
    let a = ally(&mut b);
    let (targets, emitted) = fire(&mut b, xi, a);
    assert_eq!(targets, vec![a, a], "f47410: m_targetCount==1 casts the cached target again");
    assert_eq!(emitted, 2, "two projectiles");
    let once = lost(&b, a);
    assert!(once > Fp::ZERO, "duo projectiles reach and damage");
    // Same cast with the repeat removed: exactly half the damage.
    let (mut c, xi2) = scene("rogue_5", "ro5_n_5_1", "Obt/Roguelike/RO5/level_rogue5_5-1", "enemy_1517_xi", 1);
    let a2 = ally(&mut c);
    c.world.esm[xi2 as usize].casting = crate::enemy_sm::ATTACK;
    let slot = c.enemy_cast_receiver(xi2, 1, false).unwrap().clone();
    let crate::enemy_sm::SlotKind::Ranged(key) = slot.kind else { unreachable!() };
    let specs = c.comp_normal_attack_buffs(xi2, &slot.path);
    c.enemy_strike_targets_with_buffs(xi2, &[a2], 0, false, crate::data::DamageType::Magical, crate::systems::combat::EnemyProj::Key(key), false, Some(specs));
    for _ in 0..300 { c.play_time += c.dt; c.projectiles_tick(); }
    assert_eq!(lost(&c, a2).mul(Fp::from_int(2)), once, "each duo packet is one ordinary packet");
    assert!(b.refused.is_empty(), "{:?}", b.refused);
}

#[test]
// TEXT enemy_10018_sgrobh "同时攻击两个目标"
fn sgrobh_duo_attack_strikes_two_targets_once_each_and_one_target_once() {
    let (mut b, s) = scene("rogue_5", "ro5_fs_5_b", "Obt/Roguelike/RO5/level_rogue5_fs-5b", "enemy_10018_sgrobh", 0);
    let a = ally(&mut b);
    let c = ally(&mut b);
    let ti = b.world.enemy[s as usize].unwrap().template as usize;
    assert!(b.level.enemies[ti].comp.refused_attacks.is_empty(), "{:?}", b.level.enemies[ti].comp.refused_attacks);
    let (targets, emitted) = fire(&mut b, s, a);
    assert_eq!(targets.len(), 2, "{targets:?}");
    assert!(targets.contains(&a) && targets.contains(&c));
    assert_eq!(emitted, 2);
    assert!(lost(&b, a) > Fp::ZERO);
    assert_eq!(lost(&b, a), lost(&b, c), "one packet each");
    // `_lastTargetDuoAttack 0`: a lone target is not repeated.
    let (mut b, s) = scene("rogue_5", "ro5_fs_5_b", "Obt/Roguelike/RO5/level_rogue5_fs-5b", "enemy_10018_sgrobh", 0);
    let a = ally(&mut b);
    let (targets, emitted) = fire(&mut b, s, a);
    assert_eq!((targets, emitted), (vec![a], 1));
    assert!(b.refused.is_empty(), "{:?}", b.refused);
}

#[test]
fn every_authored_duo_ranged_attack_is_admitted_or_refused_by_its_own_fields() {
    let rows: std::collections::BTreeMap<String, serde_json::Value> =
        serde_json::from_str(crate::rule_data_str!("enemy_duo_ranged_attacks.json")).unwrap();
    assert_eq!(rows.len(), 18);
    for (path, row) in rows {
        let mut c = crate::prefab::Comp::default();
        c.class = "DuoRangedAttack".into();
        c.path = path.trim_end_matches("#DuoRangedAttack").into();
        let r = crate::enemy_mode_selectors::duo_repeat_last(&c);
        if row["_multiProjectilePerTarget"] != 0 || row["_duoProjectileKey"] != row["_projectileKey"] {
            assert!(r.is_err(), "{path}");
        } else {
            assert_eq!(r.unwrap(), row["_lastTargetDuoAttack"] == 1, "{path}");
        }
    }
}
