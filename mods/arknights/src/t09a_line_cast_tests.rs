//! T09a block 3: `sktok_ballis` -- CastSkill + a no-target RangedAttack
//! straight projectile.
//!
//! Original methods: CastSkill.DoCast -> AbilityStandard.CastDirectly
//! ; RangedAttack.DoCastOnTargets (no target, input
//! position); ApplyDamage.PreprocessForProjectile / get_cacheAtk
//!  (attack cached at launch); `projectile_ballis` data:
//! SimpleProjectile + FarthestPointMovement + HitBehaviour, speed 10, radius
//! 0.5, hit side 2 / category 1 / motion 3 / on_reach false.

use crate::battle::{ Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::c13_tests::level_snap;
use crate::event::{NullSink, Side};
use crate::fp::Fp;

const BALLIS_LEVEL: &str = "Obt/Roguelike/RO1/level_rogue1_5-5";

fn battle() -> Option<Battle<NullSink>> {
    let d = data()?;
    Some(Battle::new_with(d, &level_snap(BALLIS_LEVEL, "rogue_1"), NullSink, false, BattleOpts::default()).unwrap())
}

fn ballis_uid(b: &Battle<NullSink>) -> u32 {
    (0..b.world.len() as u32)
        .find(|&u| b.world.unit_meta[u as usize].id == "trap_007_ballis")
        .unwrap_or_else(|| panic!("trap_007_ballis: {:?}", b.refused))
}

#[test]
fn the_ballis_skill_binds_a_straight_projectile() {
    let Some(b) = battle() else { return };
    let uid = ballis_uid(&b);
    let t = b.world.op[uid as usize].as_ref().unwrap().template as usize;
    let def = b.ops[t].skill.as_ref().expect("ballis skill");
    let cast = def.prefab.as_ref().and_then(|p| p.cast.as_ref()).expect("token cast");
    let a = cast.attack.as_ref().expect("straight projectile");
    assert_eq!(a.projectile, "projectile_ballis");
    assert_eq!(a.speed, Fp::from_data(10.0));
    assert_eq!(a.radius, Fp::from_data(0.5));
    assert_eq!(a.side, 2);
    assert_eq!(a.category, 1);
    assert_eq!(a.motion, 3);
    assert_eq!(a.dtype, crate::data::DamageType::Physical);
}

#[test]
fn the_ballis_projectile_hits_the_first_opposite_unit() {
    let Some(mut b) = battle() else { return };
    let uid = ballis_uid(&b);
    let u = uid as usize;
    let t = b.world.op[u].as_ref().unwrap().template as usize;
    let sp_cost = b.ops[t].skill.as_ref().unwrap().sp_cost;
    let dir = b.world.op[u].as_ref().unwrap().range_dir;
    let start = b.world.pos[u];
    let (dx, dy) = match dir {
        crate::snapshot::Direction::Up => (0.0, 1.0),
        crate::snapshot::Direction::Down => (0.0, -1.0),
        crate::snapshot::Direction::Left => (-1.0, 0.0),
        crate::snapshot::Direction::Right => (1.0, 0.0),
    };
    // A synthetic ally in front of the ballista (the level has no squad).
    let attrs = b.world.attrs[u].clone();
    let target = b.world.spawn(Side::Ally, 0, (start.0 + Fp::from_data(dx).mul(Fp::from_int(3)), start.1 + Fp::from_data(dy).mul(Fp::from_int(3))), attrs);
    b.world.unit_meta[target as usize].id = "t09a_target".into();
    b.world.unit_meta[target as usize].category = 1;
    b.world.unit_meta[target as usize].actual_character = true;
    b.live_ops.push(target);
    b.world.op[u].as_mut().unwrap().skill.as_mut().unwrap().sp = sp_cost;
    let pre = b.world.hp[target as usize];
    assert!(b.cast_skill(uid, "auto"));
    for _ in 0..40 { b.tick(); }
    assert!(b.world.hp[target as usize] < pre, "ballis projectile damage: {} -> {}", pre.to_f64(), b.world.hp[target as usize].to_f64());
}

#[test]
fn the_ballis_rollback_bit_keeps_the_old_refusal() {
    let Some(d) = data() else { return };
    let s = level_snap(BALLIS_LEVEL, "rogue_1");
    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    assert!(b.refused.iter().any(|(m, dd)| *m == crate::backend::Mech::PredefinedToken && dd.starts_with("trap_007_ballis")), "{:?}", b.refused);
}
