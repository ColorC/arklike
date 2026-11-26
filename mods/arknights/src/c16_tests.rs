//! C16 tests: the sleeping mhshep's wake chain (hp listener ->
//! TriggerAbility WakeUp -> AnimatedActionToTargetAbility SwitchMode on the
//! sleeping neighbours + BuffAfterAffecting switch_mode_no_restore on the
//! owner), the per-mode normal-attack `_atkScale`, and the TriggerAbility

use crate::battle::{ Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::c13_tests::level_snap;
use crate::component::CKind;
use crate::event::NullSink;
use crate::fp::Fp;
use crate::world::Uid;
use serde_json::json;

fn key_of(b: &Battle<NullSink>, u: Uid) -> String {
    b.world.enemy[u as usize].map(|e| b.level.enemies[e.template as usize].key.clone()).unwrap_or_default()
}

fn mode_of(b: &Battle<NullSink>, u: Uid) -> Option<u8> {
    b.world.comp[u as usize].as_ref().map(|s| s.mode)
}

fn has_buff(b: &Battle<NullSink>, u: Uid, key: &str) -> bool {
    b.buffs.by_owner.get(u as usize).is_some_and(|l| l.iter().any(|&x| !b.buffs.insts[x as usize].finished && b.buffs.specs[b.buffs.insts[x as usize].spec as usize].key == key))
}

#[test]
fn a_mode_attack_scale_is_carried_per_mode() {
    let Some(d) = data() else { return };
    let s = level_snap("Obt/Roguelike/RO5/level_rogue5_3-2", "rogue_5");
    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    let t = b.level.enemies.iter().find(|e| e.key == "enemy_1303_mhshep").expect("mhshep");
    // Sleep `_combat` _atkScale 0, Revive 1.
    assert_eq!(t.comp.attack_mode_scales, vec![Fp::ZERO, Fp::ONE]);
    assert!(t.comp.abilities.iter().any(|a| matches!(&a.kind, CKind::ActionToTarget { alias, switch_to: 1, .. } if alias == "WakeUp")));
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts {   ..Default::default() }).unwrap();
    while b.outcome.is_none() && !b.live_enemies.iter().any(|&u| key_of(&b, u).starts_with("enemy_1303_mhshep")) {
        b.tick();
    }
    let t = b.level.enemies.iter().find(|e| e.key == "enemy_1303_mhshep").expect("mhshep");
    assert!(t.comp.attack_mode_scales.is_empty());
    assert!(b.refused.iter().any(|(_, k)| k.contains("mhshep") && k.contains("_atkScale")), "{:?}", b.refused);
    // Every earlier baseline (an effective 63 / 7) switches C16 off.

}

#[test]
fn trigger_ability_compiles_only_cast_directly_in_enemy_buffs() {
    let node = |direct: bool, flag: bool| {
        json!({"eventToActions": {"ON_BUFF_TRIGGER": [{"$type": "Torappu.Battle.Action.Nodes+TriggerAbility, Assembly-CSharp", "_ownerType": "BUFF_OWNER", "_targetType": "BUFF_OWNER", "_abilityName": "WakeUp", "_checkCanUseAblityFlag": flag, "_castDirectly": direct, "_useFirstActiveAbility": false, "_useCastResult": false, "_triggerHostAbility": false, "_notInterruptAbilityIfCasting": false}]}})
    };
    let none = |_: &str| None;
    let bs = |_: &str| None;
    let ok = crate::nodes::with_owner_side(true, || crate::nodes::compile("t", &node(true, false), &none, &bs));
    let g = ok.expect("cast directly compiles");
    let mut names = Vec::new();
    g.trigger_names(&mut names);
    assert_eq!(names, vec!["WakeUp".to_string()]);
    assert!(crate::nodes::with_owner_side(true, || crate::nodes::compile("t", &node(false, false), &none, &bs)).is_err(), "CastToTarget");
    assert!(crate::nodes::with_owner_side(true, || crate::nodes::compile("t", &node(true, true), &none, &bs)).is_err(), "_checkCanUseAblityFlag");
    assert!(crate::nodes::with_owner_side(false, || crate::nodes::compile("t", &node(true, false), &none, &bs)).is_err(), "operator-owned");
}
