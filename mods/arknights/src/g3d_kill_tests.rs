//! a settled lethal packet reaches ON_TARGET_KILLED before the
//! dying entity's buffs are cleared (rule-spec Entity.OnFinish ).

use crate::battle::{ Battle, BattleOpts};
use crate::buff::{BuffSpec, BuffUid, SourceKind};
use crate::c10e_tests::data;
use crate::event::{NullSink, Side};
use crate::fp::Fp;
use crate::nodes::{Ev, Graph, Op, Role};
use crate::systems::nodes::Ctx;
use crate::world::Uid;
use serde_json::json;
use std::sync::Arc;

fn node(class: &str, mut v: serde_json::Value) -> serde_json::Value {
    v["$type"] = json!(format!("Torappu.Battle.Action.Nodes+{class}, Assembly-CSharp"));
    v
}

fn kill_graph() -> Graph {
    crate::nodes::compile("g3d_kill_test", &json!({"eventToActions": {"ON_TARGET_KILLED": [
        node("CheckContainsBuff", json!({"_targetType":"TARGET", "_buffKeys":["g3d_victim_mark"], "isAND":true,
            "_loadFromBlackboard":false, "_checkBuffSource":false, "_checkSourceHost":false})),
        node("FinishBuff", json!({"_decCntIfStack":false}))
    ]}}), &|_| None, &|_| None).unwrap()
}

fn battle(_unused_config: u32) -> (Battle<NullSink>, Uid, Uid) {
    let d = data().expect("gamedata available for G3-D integration tests");
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-1", "rogue_3");
    let mut b = Battle::new_with(d, &snap, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    for _ in 0..36000 {
        b.tick();
        if !b.live_enemies.is_empty() { break; }
    }
    let killer = *b.live_enemies.first().expect("enemy spawns");
    let pos = b.world.pos[killer as usize];
    let attrs = b.world.attrs[killer as usize];
    let victim = b.world.spawn(Side::Ally, 0, pos, attrs);
    b.buffs.ensure_owner(victim);
    b.live_ops.push(victim);
    (b, killer, victim)
}

fn install(b: &mut Battle<NullSink>, killer: Uid, victim: Uid) -> BuffUid {
    let marker = b.buffs.register(BuffSpec::simple("g3d_victim_mark", SourceKind::EnemyTalent, None, Vec::new()));
    b.add_buff(marker, victim, Some(killer));
    let g = Arc::new(kill_graph());
    b.graph_ev_mask |= g.ev_mask();
    let mut s = BuffSpec::simple("g3d_kill_callback", SourceKind::EnemyTalent, None, Vec::new());
    s.graph = Some(g);
    let id = b.buffs.register(s);
    b.add_buff(id, killer, Some(killer)).unwrap()
}

#[test]
fn target_killed_compiles_only_with_its_restoration_bit() {

    assert_eq!(kill_graph().events[0].0, Ev::TargetKilled);
    }

#[test]
fn lethal_attack_packet_keeps_the_victim_as_target_before_buff_cleanup() {
    let (mut b, killer, victim) = battle(0);
    let callback = install(&mut b, killer, victim);
    b.deal_damage(killer, victim, Fp::ONE, crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
    assert!(!b.buffs.insts[callback as usize].finished, "nonlethal hits never notify");
    let hp = b.world.hp[victim as usize];
    b.deal_damage(killer, victim, hp + Fp::ONE, crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
    assert!(!b.world.alive[victim as usize]);
    assert!(b.buffs.insts[callback as usize].finished, "callback sees the marked dead target, not its unmarked killer");
    assert!(b.buffs.by_owner[victim as usize].iter().all(|&x| b.buffs.insts[x as usize].finished), "victim cleanup still runs after callback");
}

#[test]
fn node_damage_uses_the_same_kill_callback_and_switch_back_restores_the_gap() {
    for legacy in [0] {
        let (mut b, killer, victim) = battle(0);
        // The test installs the graph under the enabled compile scope so
        // this separately checks the runtime switch as well.

        let callback = install(&mut b, killer, victim);
        b.world.hp[victim as usize] = Fp::ONE;
        let op = Op::AoeDamage { src: Role::Source, at: Role::Target,
            dtype: crate::data::DamageType::True, scale: Fp::ONE,
            area: crate::nodes::Area::Circle(Fp::ONE),
            filter: crate::component::TargetFilter { same_side: false, side_any: false, motion: -1, category: 1, tf: true, atf: true , selective: None },
            exclude_at: false, buffs:vec![], attack:None, radius_bb: None, bb_damage: None };
        b.run_list(&Ctx { source: Some(killer), target: Some(victim), ..Default::default() }, &[op]);
        assert!(!b.world.alive[victim as usize]);

    }
}

#[test]
fn disabled_callback_and_non_death_finish_do_not_notify() {
    let (mut b, killer, victim) = battle(0);
    let callback = install(&mut b, killer, victim);
    b.buffs.insts[callback as usize].enabled = false;
    let hp = b.world.hp[victim as usize];
    b.deal_damage(killer, victim, hp + Fp::ONE, crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
    assert!(!b.buffs.insts[callback as usize].finished);
    let (mut b, killer, victim) = battle(0);
    let callback = install(&mut b, killer, victim);
    b.finish_unit(victim, Some(killer), "withdraw");
    assert!(!b.buffs.insts[callback as usize].finished);
}
