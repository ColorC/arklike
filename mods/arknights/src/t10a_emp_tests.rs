//! T10a block 3: a predefined token's `CastSkillWithCost` + `MeleeAttack`
//! skill (sktok_emp / trap_002_emp).
//!
//! Original methods: CastSkillWithCost.DoCast (CastSkill.DoCast
//! ) -> AbilityStandard.CastToTarget (source 1 = owner)
//! -> `_DoCast` waits `_preDelay` -> DoCastOnTargets (MeleeAttack
//! inherits it) -> OnCastOnTarget (buffs first,
//! DoApplyActionsOnTarget runs the damage node after) ->
//! ActionToOwner.OnEvent for ON_CAST_END 3 -> _RunActions
//!  with source = target = owner (Nodes.Withdraw ).

use crate::battle::{ Battle, BattleOpts};
use crate::event::NullSink;

fn emp_level(_unused_config: u32) -> Option<Battle<NullSink>> {
    let d = crate::c10e_tests::data()?;
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_4-4", "rogue_1");
    Some(Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap())
}

fn emp_uid(b: &Battle<NullSink>) -> Option<u32> {
    (0..b.world.len() as u32).find(|&u| b.world.unit_meta[u as usize].id.starts_with("trap_002_emp"))
}

#[test]
fn the_emp_skill_compiles_to_a_melee_cast_that_withdraws_its_owner() {
    let Some(b) = emp_level(0) else { return };
    let uid = emp_uid(&b).unwrap_or_else(|| panic!("the token compiles and spawns: refused {:?}", b.refused));
    let t = b.world.op[uid as usize].as_ref().unwrap().template as usize;
    let def = b.ops[t].skill.as_ref().expect("emp skill");
    assert_eq!(def.skill_type, crate::skill::SkillType::Manual, "skillType 1");
    assert_eq!(def.range_id.as_deref(), Some("x-4"));
    let plan = def.prefab.as_ref().expect("prefab plan");
    let cast = plan.cast.as_ref().expect("token cast");
    assert!(cast.melee.is_some(), "MeleeAttack damage packet");
    assert_eq!(cast.pre_delay, crate::fp::Fp::from_data(0.75));
    assert!(
        matches!(cast.on_cast_end.as_slice(), [crate::nodes::Op::Withdraw { switch_to_dead: true, force: true, .. }]),
        "{:?}",
        cast.on_cast_end
    );
    let keys: Vec<&str> = plan.buffs.iter().map(|b| b.key.as_str()).collect();
    assert_eq!(keys, ["stun"]);
    assert!(!b.refused.iter().any(|(_, d)| d.contains("sktok_emp")), "{:?}", b.refused);
}

#[test]
fn the_cast_damages_and_stuns_a_target_then_withdraws_the_trap() {
    let Some(mut b) = emp_level(0) else { return };
    let uid = emp_uid(&b).expect("emp token");
    // A live enemy moved onto the trap's tile (inside the x-4 skill range).
    let mut enemy = None;
    for _ in 0..1200 {
        if let Some(&e) = b.live_enemies.first() {
            enemy = Some(e);
            break;
        }
        b.tick();
    }
    let e = enemy.expect("the level spawns an enemy");
    let p = b.world.pos[uid as usize];
    b.world.pos[e as usize] = p;
    // Hold the enemy still inside the trap's range for the 0.75 s pre-delay.
    b.world.mover[e as usize] = None;
    let hp = b.world.hp[e as usize];
    let sp = b.ops[b.world.op[uid as usize].as_ref().unwrap().template as usize].skill.as_ref().unwrap().sp_cost;
    b.world.op[uid as usize].as_mut().unwrap().skill.as_mut().unwrap().sp = sp;
    assert!(b.cast_skill(uid, "manual"), "manual cast starts");
    // `_preDelay` 0.75 s, then DoCastOnTargets.
    let dt = b.dt.to_f64();
    for _ in 0..((0.75 / dt).ceil() as usize + 4) {
        b.tick();
    }
    assert!(b.world.hp[e as usize] < hp, "the MeleeAttack packet hit the target: {} -> {}; refused {:?}; pending {:?}; enemies {:?}",
        hp.to_f64(), b.world.hp[e as usize].to_f64(), b.refused, b.world.op_skill_cast[uid as usize],
        b.live_enemies);
    assert!(
        b.buffs.insts.iter().any(|i| i.owner == e && !i.finished && b.buffs.specs[i.spec as usize].key == "stun"),
        "the target carries sktok_emp's `stun` active buff: {:?}",
        b.buffs.insts.iter().filter(|i| i.owner == e).map(|i| (b.buffs.specs[i.spec as usize].key.clone(), i.finished)).collect::<Vec<_>>()
    );
    assert!(!b.world.alive[uid as usize], "ActionToOwner ON_CAST_END withdrew the trap");
    assert_eq!(b.world.finish_reason[uid as usize], crate::world::finish::DEADLIKE_WITHDRAW);
}
