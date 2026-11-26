//! Review round 3b: the operator normal-attack selector's `_targetMotion`
//! (`data/attack_motion.json`, opprefab.rs `attack_motion`,
//! systems/combat.rs `attack_motion_passes`).

use crate::c10o_tests::{data, field, top, B};
use crate::world::Uid;

#[test]
fn attack_motion_leaf_reads_the_attack_trigger_selector() {
    use crate::opprefab::attack_motion;
    // Ground-only AdvancedSelector on Body/Attack/Selector (the
    // AbilityRandomGroup `_selector` names the same object).
    assert_eq!(attack_motion("char_1035_wisdel", "Default"), Some(1));
    assert_eq!(attack_motion("char_1035_wisdel", "S3"), Some(3));
    // Melee BlockedOrAdvancedSelector: ground only.
    assert_eq!(attack_motion("char_4116_blkkgt", "Default"), Some(1));
    // Ranged AdvancedSelector on Body/Attack/Trigger: both motions.
    assert_eq!(attack_motion("char_1046_sbell2", "Default"), Some(3));
    // EmptyRangeSelector carries no `_targetMotion`: not filtered.
    assert_eq!(attack_motion("char_1012_skadi2", "Default"), None);
    assert_eq!(attack_motion("char_no_such", "Default"), None);
    // No selector on the trigger object: the MeleeAttack's own `_selector`.
    assert_eq!(attack_motion("char_4064_mlynar", "Default"), Some(1));
    // Trigger 3 vs ability 2: refused, not filtered.
    assert_eq!(attack_motion("char_4213_skybx", "Default"), None);
    assert!(crate::opprefab::attack_motion_conflict("char_4213_skybx", "Default").is_some_and(|e| e.contains("vs ability")));
    assert_eq!(crate::opprefab::attack_motion_conflict("char_1035_wisdel", "Default"), None);
}

/// Put `e` on the first cell of `op`'s attack range and make it walk / fly.
fn place(b: &mut B, op: Uid, e: Uid, fly: bool) {
    let comp = b.world.op[op as usize].as_ref().unwrap();
    let w = b.level.width;
    let bit = (0..(w * b.level.height) as usize).find(|&i| comp.range_bits[i / 64] & (1u64 << (i % 64)) != 0).expect("range cell");
    let cell = crate::data::Cell { row: bit as i32 / w, col: bit as i32 % w };
    b.world.pos[e as usize] = crate::route::centre(cell);
    b.world.motion[e as usize].mode = i32::from(fly);
    b.world.enemy[e as usize].as_mut().unwrap().flying = fly;
}

fn target_with(b: &mut B, op: Uid, e: Uid, fly: bool) -> Option<Uid> {
    for &x in &b.live_enemies.clone() {
        if x != e {
            b.world.pos[x as usize] = (crate::fp::Fp::from_int(-50), crate::fp::Fp::from_int(-50));
        }
    }
    place(b, op, e, fly);
    b.select_operator_target(op).map(|t| t.0)
}

#[test]
fn a_ground_only_attack_selector_skips_an_aerial_enemy() {
    let Some(d) = data() else { return };
    let (mut b, op) = field(d, top(d, "char_1035_wisdel", 0), 1);
    let e = b.live_enemies[0];
    assert_eq!(target_with(&mut b, op, e, false), Some(e));
    assert_eq!(target_with(&mut b, op, e, true), None, "`_targetMotion` 1 has no FLY bit");
    assert_eq!(b.select_operator_targets(op, 4), Vec::<Uid>::new());

    assert_eq!(target_with(&mut b, op, e, true), Some(e));
    assert!(134217599 & 67108864 != 0);
}

#[test]
fn a_melee_blocked_or_advanced_selector_skips_an_aerial_enemy() {
    let Some(d) = data() else { return };
    let (mut b, op) = field(d, top(d, "char_4116_blkkgt", 0), 1);
    let e = b.live_enemies[0];
    assert_eq!(target_with(&mut b, op, e, false), Some(e));
    assert_eq!(target_with(&mut b, op, e, true), None);
}

#[test]
fn an_any_motion_attack_selector_keeps_an_aerial_enemy() {
    let Some(d) = data() else { return };
    let (mut b, op) = field(d, top(d, "char_1046_sbell2", 0), 1);
    let e = b.live_enemies[0];
    assert_eq!(target_with(&mut b, op, e, true), Some(e));
}
