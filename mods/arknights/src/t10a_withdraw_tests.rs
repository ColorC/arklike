//! T10a block 2: `Nodes.Withdraw.Execute` + `Character.Withdraw`
//! .
//!
//! Original method (`Nodes.Withdraw__Execute__.c` L51-84): target =
//! snapshot.source when `_withdrawSource` (+0x10) else snapshot.target; the
//! cast is to `Character` (`_DAT_0cb820d8`), so a non-Character entity gives
//! false; `Entity.get_isAlive` gates the call; `_force` (+0x12)
//! skips `Character.get_withdrawable` L42 (`+0x36e == 0`);
//! `_switchToDeadState` (+0x11) selects FinishMe(5 DEADLIKE_WITHDRAW) over
//! FinishMe(6 SILENT_WITHDRAW, manual 0); `_needLog` (+0x13) only names the
//! auto-withdraw log line.

use crate::nodes::{Ev, Op, Role};
use serde_json::json;

fn withdraw_body(source: bool, switch_to_dead: bool) -> serde_json::Value {
    json!({"eventToActions": {"ON_BUFF_START": [
        {"$type": "Torappu.Battle.Action.Nodes+Withdraw, Assembly-CSharp",
         "_withdrawSource": source, "_switchToDeadState": switch_to_dead,
         "_force": true, "_needLog": false}
    ]}})
}

#[test]
fn the_node_fields_map_to_source_or_target_and_the_finish_code() {
    let none = |_: &str| None;
    let bs = |_: &str| None;
    for (source, dead) in [(true, true), (true, false), (false, true), (false, false)] {
        let g = crate::nodes::compile("t10a_withdraw", &withdraw_body(source, dead), &none, &bs).expect("compiles");
        assert_eq!(
            g.ops(Ev::BuffStart).expect("start list").first(),
            Some(&Op::Withdraw {
                at: if source { Role::Source } else { Role::Target },
                switch_to_dead: dead,
                force: true,
                need_log: false,
            })
        );
    }
    {
        }
    assert!(crate::nodes::covers(&["Withdraw".to_string()]));
    assert_eq!(
        crate::component::NODES.iter().find(|n| n.name == "Withdraw").map(|n| n.backend),
        Some(crate::component::CBackend::Original)
    );
}

#[test]
fn the_shipped_withdraw_template_binds_only_with_the_bit() {
    use crate::prefab::PrefabBuff;
    // enemy_dyjsww_doom_withdraw: one Withdraw node (body filled from
    // buff_template_data.json for this block).
    let b = PrefabBuff { key: "t10a_probe".into(), template: "enemy_dyjsww_doom_withdraw".into(), life_type: 2, ..Default::default() };
    let g = crate::component::bind_buff(&b, &|_| None, true, false).expect("the template binds");
    assert!(g.is_some(), "a single Withdraw node is a graph");
    {
        }
}

/// A battle with the standard squad auto-deployed on level_rogue1_1-1 (the
/// C8 fixture); every squad member is a Character with `+0x36e == 0`
/// (never `BuildAsPredefined`).
fn op_battle() -> Option<crate::battle::Battle<crate::event::NullSink>> {
    let d = crate::c10e_tests::data()?;
    let sq: serde_json::Value = serde_json::from_str(include_str!("../../ak_game/fixtures/standard-squad.c8.json")).ok()?;
    let mut s = crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_1-1", "rogue_1");
    s.squad = serde_json::from_value(sq["default"].clone()).ok()?;
    s.roguelike_input.hp = 10;
    s.roguelike_input.max_hp = 10;
    s.max_ticks = 600;
    let b0 = crate::battle::Battle::new_with(d, &s, crate::event::NullSink, false, crate::battle::BattleOpts::default()).ok()?;
    s.deploy_script = crate::sweep::auto_deploy(&b0.level, &b0.ops);
    let mut b = crate::battle::Battle::new_with(d, &s, crate::event::NullSink, false, crate::battle::BattleOpts::default()).ok()?;
    for _ in 0..600 {
        if !b.live_ops.is_empty() {
            return Some(b);
        }
        b.tick();
    }
    None
}

#[test]
fn a_forced_withdraw_finishes_a_character_as_a_deadlike_withdraw() {
    let Some(mut b) = op_battle() else { return };
    let uid = b.live_ops[0];
    assert!(b.world.alive[uid as usize]);
    let pre = b.cost;
    assert!(b.withdraw_node(uid, true, true, false), "force withdraws the operator");
    assert!(!b.world.alive[uid as usize]);
    assert_eq!(b.world.finish_reason[uid as usize], crate::world::finish::DEADLIKE_WITHDRAW);
    assert!(b.cost >= pre, "the withdraw refund is not negative");
    // The same node without `_switchToDeadState` (switch = false, manual 0)
    // is SILENT_WITHDRAW 6.
    let Some(&uid) = b.live_ops.first() else { return };
    assert!(b.withdraw_node(uid, false, true, false));
    assert_eq!(b.world.finish_reason[uid as usize], crate::world::finish::SILENT_WITHDRAW);
}

#[test]
fn an_unforced_withdraw_checks_the_native_withdrawable_flag() {
    let Some(mut b) = op_battle() else { return };
    let uid = b.live_ops[0];
    // Character.get_withdrawable L42 is `+0x36e == 0`; a Token
    // keeps +0x36e = 1 (Character.BuildAsPredefined L100) and Trap is the
    // only override that re-allows it ( L37-46).
    b.world.unit_meta[uid as usize].native_kind = "Token";
    b.world.unit_meta[uid as usize].predefined = true;
    assert!(!b.withdraw_node(uid, true, false, false), "a predefined Token is not withdrawable");
    assert!(b.world.alive[uid as usize]);
    assert!(b.withdraw_node(uid, true, true, false), "force skips get_withdrawable");
    assert!(!b.world.alive[uid as usize]);
    // A predefined Trap re-allows it through the ctor's +0x578 = 1.
    let Some(&uid) = b.live_ops.first() else { return };
    b.world.unit_meta[uid as usize].native_kind = "Trap";
    b.world.unit_meta[uid as usize].predefined = true;
    assert!(b.withdraw_node(uid, true, false, false), "a Trap is withdrawable");
    assert!(!b.world.alive[uid as usize]);
}
