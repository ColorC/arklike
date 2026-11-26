//! T11a block 2 (`A-6207`): a projectile damage packet's attack value.
//!
//! `RangedAttack.NewDamageNode ` L45-49 picks the node type by
//! `_useCachedAtkOnly` (+0x242). The default (0) is the base
//! `ApplyDamage` node: `CreateDamageModifier ` ->
//! `BattleUtil.CalculateDamageBySource ` reads `Entity.get_atk`
//! **when the packet settles**. Only `=1` builds
//! `ApplyCacheAtkDamageFromProjectile` (ctor ), whose
//! `CreateDamageModifier ` ->
//! `CalculateCachedAtkDamageFromProjectile` uses the launch-time cache that
//! `PreprocessForProjectile ` wrote at node +0x28.

use crate::battle::{ Battle, BattleOpts};
use crate::event::Side;
use crate::fp::Fp;
use crate::systems::projectile::{PacketAtk, Payload};
use crate::world::Uid;

type B = Battle<crate::event::NullSink>;

/// rockman on `level_rogue1_b-1` with a durable ally probe ten tiles away
/// (outside its attack range, so only the packet under test can damage it).
fn setup(_unused_config: u32) -> Option<(B, Uid, Uid)> {
    let d = crate::c10e_tests::data()?;
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_b-1", "rogue_1");
    let mut b = Battle::new_with(d, &s, crate::event::NullSink, false, BattleOpts {  ..Default::default() }).ok()?;
    let t = b.level.enemies.iter().position(|t| t.key == "enemy_2003_rockman")?;
    let mut spawn = None;
    for _ in 0..4000 {
        b.tick();
        if let Some(&u) = b.live_enemies.iter().find(|&&u| b.world.enemy[u as usize].is_some_and(|e| e.template as usize == t)) {
            spawn = Some(u);
            break;
        }
        if b.outcome.is_some() {
            return None;
        }
    }
    let u = spawn?;
    let pos = b.world.pos[u as usize];
    use crate::attributes::{Attr, AttrSet, N_ATTR};
    let mut raw = [Fp::ZERO; N_ATTR];
    raw[Attr::MaxHp.idx()] = Fp::from_int(1_000_000);
    let far = (pos.0 + Fp::from_int(10), pos.1);
    let probe = b.world.spawn(Side::Ally, 0, far, AttrSet::new(raw));
    b.buffs.ensure_owner(probe);
    b.live_ops.push(probe);
    Some((b, u, probe))
}

/// Fire one `projectile_enemy_rockman` projectile at the probe with `scale`, keep
/// the source's atk at `x2` from the launch on, and return the probe's HP loss.
fn packet_damage_with_doubled_atk(_unused_config: u32) -> Option<(Fp, Fp)> {
    let (mut b, u, probe) = setup(0)?;
    let spec = b.projectile_spec("projectile_enemy_rockman")?;
    let atk0 = b.world.stats[u as usize].atk;
    assert!(atk0 > Fp::ZERO, "rockman has an atk");
    let pos = b.world.pos[u as usize];
    let payload = Payload::Packet { element: None,
        atk: b.packet_atk(Fp::ONE, atk0, false),
        dtype: crate::data::DamageType::Physical,
        penetrate_ratio: Fp::ZERO,
        penetrate_fixed: Fp::ZERO,
        heal: false,
        enemy_callbacks: false, own_buffs: None, attachment: false,
    };
    b.spawn_projectile(spec, Some(u), probe, pos, payload);
    let hp0 = b.world.hp[probe as usize];
    for _ in 0..120 {
        // The attribute chain changes during the flight; the probe has def 0,
        // so a physical packet's damage equals the attack it read.
        b.world.stats[u as usize].atk = atk0.mul(Fp::from_int(2));
        b.tick();
        if b.world.hp[probe as usize] < hp0 {
            break;
        }
    }
    let hp1 = b.world.hp[probe as usize];
    assert!(hp1 < hp0, "the projectile hit the probe");
    Some((atk0, hp0 - hp1))
}

#[test]
fn a_projectile_packet_reads_the_source_atk_at_the_hit() {
    // ApplyDamage.CreateDamageModifier -> CalculateDamageBySource
    //  reads Entity.get_atk when the packet settles.
    let Some((atk0, lost)) = packet_damage_with_doubled_atk(0) else { return };
    assert_eq!(lost, atk0.mul(Fp::from_int(2)), "the doubled hit-time atk reached the packet");
    assert_ne!(lost, atk0, "not the launch-time value");
}

#[test]
fn the_cached_flag_selects_the_launch_time_atk() {
    // `_useCachedAtkOnly` = 1 -> ApplyCacheAtkDamageFromProjectile.
    let Some((mut b, u, probe)) = setup(0) else { return };
    let spec = b.projectile_spec("projectile_enemy_rockman").expect("projectile_enemy_rockman");
    let atk0 = b.world.stats[u as usize].atk;
    let pos = b.world.pos[u as usize];
    let payload = Payload::Packet { element: None,
        atk: b.packet_atk(Fp::ONE, atk0, true),
        dtype: crate::data::DamageType::Physical,
        penetrate_ratio: Fp::ZERO,
        penetrate_fixed: Fp::ZERO,
        heal: false,
        enemy_callbacks: false, own_buffs: None, attachment: false,
    };
    b.spawn_projectile(spec, Some(u), probe, pos, payload);
    let hp0 = b.world.hp[probe as usize];
    for _ in 0..120 {
        b.world.stats[u as usize].atk = atk0.mul(Fp::from_int(2));
        b.tick();
        if b.world.hp[probe as usize] < hp0 {
            break;
        }
    }
    assert_eq!(hp0 - b.world.hp[probe as usize], atk0, "the cached node uses the launch value");
}

#[test]
fn packet_atk_resolves_both_forms() {
    let live = PacketAtk::Live { scale: Fp::from_int(2) };
    assert_eq!(live.resolve(Fp::from_int(5)), Fp::from_int(10));
    assert_eq!(PacketAtk::Cached(Fp::from_int(7)).resolve(Fp::from_int(5)), Fp::from_int(7));
}

#[test]
fn the_cooldown_cast_records_the_cached_flag_from_the_ability() {
    // rockman's StunAttack is a plain RangedAttack (`_useCachedAtkOnly` unset).
    let Some(es) = (|| {
        let d = crate::c10e_tests::data()?;
        let s = crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_b-1", "rogue_1");
        let l = crate::data::Level::load(d, &s).ok()?;
        Some(l.enemies)
    })() else { return };
    let t = es.iter().find(|t| t.key == "enemy_2003_rockman").expect("rockman");
    let Some(crate::enemy_skill::EnemySkillImpl::CooldownCast { cached_atk_only, .. }) =
        t.skills.iter().find(|s| matches!(s, crate::enemy_skill::EnemySkillImpl::CooldownCast { .. }))
    else {
        panic!("rockman StunAttack must be a cooldown cast: {:?}", t.skill_refused);
    };
    assert!(!*cached_atk_only, "the prefab does not set _useCachedAtkOnly");
}
