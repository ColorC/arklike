//! T10a block 4: an `EnemySkill` on its cooldown whose trigger casts a real
//! child ability (`EnemySkill.CastToTarget` ->
//! `AbilityStandard.CastToTarget` ): `_activeBuffs` + the damage
//! packet (projectile `_projectileKey` or a direct `_damageType` packet).
//!
//! Trigger: `SelectorTrigger.Search` finds at least `_minTargetNum`
//! candidates and passes the first to the cast; `AlwaysTrigger` casts without
//! a target.

use crate::battle::{ Battle, BattleOpts};
use crate::component::CRange;
use crate::enemy_skill::EnemySkillImpl;
use crate::event::NullSink;
use crate::fp::Fp;

fn level_enemies(level: &str, topic: &str, _unused_config: u32) -> Option<Vec<crate::data::EnemyTemplate>> {
    let d = crate::c10e_tests::data()?;
    let s = crate::c13_tests::level_snap(level, topic);

    let l = crate::data::Level::load(d, &s).ok()?;
    Some(l.enemies)
}

#[test]
fn the_rockman_stun_attack_is_a_cooldown_projectile_cast() {
    let Some(es) = level_enemies("Obt/Roguelike/RO1/level_rogue1_b-1", "rogue_1", 0) else { return };
    let t = es.iter().find(|t| t.key == "enemy_2003_rockman").expect("rockman");
    let Some(EnemySkillImpl::CooldownCast { trigger_selector, min_targets, ability_selector, buffs, damage, projectile, pre_delay, .. }) =
        t.skills.iter().find(|s| matches!(s, EnemySkillImpl::CooldownCast { .. }))
    else {
        panic!("rockman StunAttack must be a cooldown cast: {:?}", t.skill_refused);
    };
    let trig = trigger_selector.as_ref().expect("SelectorTrigger selector");
    assert!(matches!(trig.range, CRange::Circle(r) if r == Fp::from_data(2.5)), "{:?}", trig.range);
    assert_eq!(*min_targets, 1);
    assert!(ability_selector.is_none(), "source 2 = the trigger's target");
    assert_eq!(*damage, Some((crate::data::DamageType::Physical, Fp::from_data(0.7))), "blackboard atk_scale 0.7");
    assert_eq!(projectile.as_deref(), Some("projectile_enemy_rockman"));
    assert_eq!(*pre_delay, Fp::ZERO);
    let keys: Vec<&str> = buffs.iter().map(|b| b.key.as_str()).collect();
    assert_eq!(keys, ["stun"]);
    assert!(!t.skill_refused.iter().any(|r| r.contains("StunAttack")), "{:?}", t.skill_refused);
}

#[test]
fn a_skill_with_an_unhosted_cast_behaviour_stays_refused() {
    // enemy_1273_stmgun/Cannon carries BuffDuringCastingFixed, whose buff a
    // cooldown cast does not apply -> the whole skill refuses (before this
    // block it refused as attack_other through the Component path).
    let Some(es) = level_enemies("Obt/Roguelike/RO3/level_rogue3_2-6", "rogue_3", 0) else { return };
    let t = es.iter().find(|t| t.key == "enemy_1273_stmgun").expect("stmgun");
    assert!(!t.skills.iter().any(|s| matches!(s, EnemySkillImpl::CooldownCast { .. })), "{:?}", t.skills);
    assert!(t.skill_refused.iter().any(|r| r.contains("Cannon")), "{:?}", t.skill_refused);
}

#[test]
fn a_skill_row_without_a_prefab_object_is_disabled() {
    let Some(es) = level_enemies("Obt/Roguelike/RO2/level_rogue2_4-2", "rogue_2", 0) else { return };
    let t = es.iter().find(|t| t.key == "enemy_1174_duholy_2").expect("duholy");
    assert!(
        t.skills.iter().any(|s| matches!(s, EnemySkillImpl::Disabled { prefab_key } if prefab_key == "Flame")),
        "no EnemySkill object named Flame -> disabled in native: {:?} / {:?}", t.skills, t.skill_refused
    );
    assert!(!t.skill_refused.iter().any(|r| r.contains("Flame")), "{:?}", t.skill_refused);
}

#[test]
fn the_disabled_bit_keeps_no_prefab_skill_refused() {
    let Some(es) = level_enemies("Obt/Roguelike/RO2/level_rogue2_4-2", "rogue_2", 0) else { return };
    let t = es.iter().find(|t| t.key == "enemy_1174_duholy_2").expect("duholy");
    assert!(!t.skills.iter().any(|s| matches!(s, EnemySkillImpl::Disabled { .. })));
    assert!(t.skill_refused.iter().any(|r| r.contains("no_prefab_skill")), "{:?}", t.skill_refused);
}

#[test]
fn the_cooldown_cast_hits_its_trigger_target_with_the_projectile_and_buff() {
    let Some(d) = crate::c10e_tests::data() else { return };
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_b-1", "rogue_1");
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let t = b.level.enemies.iter().position(|t| t.key == "enemy_2003_rockman").expect("rockman template");
    let i = b.level.enemies[t].skills.iter().position(|s| matches!(s, EnemySkillImpl::CooldownCast { .. })).expect("cooldown cast");
    let mut spawn = None;
    for _ in 0..4000 {
        b.tick();
        if let Some(&u) = b.live_enemies.iter().find(|&&u| b.world.enemy[u as usize].is_some_and(|e| e.template as usize == t)) {
            spawn = Some(u);
            break;
        }
    }
    let u = spawn.expect("the level spawns rockman");
    let pos = b.world.pos[u as usize];
    // A durable ally probe on the same tile (inside the trigger's 2.5 radius).
    let probe = {
        use crate::attributes::{Attr, AttrSet, N_ATTR};
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1_000_000);
        raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
        raw[Attr::BaseAttackTime.idx()] = Fp::ONE;
        let uid = b.world.spawn(crate::event::Side::Ally, 0, pos, AttrSet::new(raw));
        b.buffs.ensure_owner(uid);
        b.live_ops.push(uid);
        uid
    };
    let hp = b.world.hp[probe as usize];
    // EnemySkill.CheckAvailable: the skill's cooldown is up.
    if b.world.enemy_skill_cd[u as usize].is_empty() {
        b.world.enemy_skill_cd[u as usize] = vec![(Fp::ZERO, 0); b.level.enemies[t].skills.len()];
    }
    b.world.enemy_skill_cd[u as usize][i] = (Fp::ZERO, 0);
    for _ in 0..180 {
        b.tick();
        if b.world.hp[probe as usize] < hp {
            break;
        }
    }
    assert!(
        b.world.hp[probe as usize] < hp,
        "the skill projectile settled: {} -> {:?}; refused {:?}",
        hp.to_f64(), b.world.hp[probe as usize].to_f64(), b.refused
    );
    assert!(
        b.buffs.insts.iter().any(|x| x.owner == probe && !x.finished && b.buffs.specs[x.spec as usize].key == "stun"),
        "the `_activeBuffs` stun row landed"
    );
}
