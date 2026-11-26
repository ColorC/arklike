//! Review round 4: MeleeAttack `_selectTargetSource` 3 INPUT_POINT area
//! normal attacks (area_melee.rs; data/area_melee_attacks.json,
//! data/prefab_range_colliders.json `operator_entities`). char_121_lava:
//! Default/Body/Attack MeleeAttack, `_selector` on Attack/Selector
//! (PhysicsRange + AdvancedSelector `_limitTargetNum` 0 + CircleCollider2D
//! radius 1.1), `_alwaysIncludeTarget` 1; trait 「攻击造成群体法术伤害」.

use crate::battle::{Battle, BattleOpts};
use crate::event::NullSink;
use crate::fp::Fp;
use crate::world::Uid;

const SNAP: &str = "fixtures/005144-rogue_3-1793119295-002/snapshot.json";

#[test]
fn lava_default_attack_binds_the_selector_circle() {
    let a = crate::area_melee::default_attack("char_121_lava").expect("hosted").expect("area attack");
    assert!((a.radius.to_f64() - 1.1).abs() < 1e-6);
    assert!(!a.filter.same_side && !a.filter.side_any && a.filter.tf);
    assert_eq!((a.filter.motion, a.filter.category), (3, 1));
    assert!(a.include_input);
    // A plain single-target operator has none; a single-spell
    // MultiMeleeAttack (dusk, `_additionalTimes` 0) binds like a MeleeAttack.
    assert_eq!(crate::area_melee::default_attack("char_002_amiya"), Ok(None));
    let d = crate::area_melee::default_attack("char_2015_dusk").expect("hosted").expect("area attack");
    assert!((d.radius.to_f64() - 1.1).abs() < 1e-6 && d.include_input);
}

fn lava(b: &Battle<NullSink>) -> Option<Uid> {
    b.live_ops.iter().copied().find(|&u| b.ops[b.world.op[u as usize].as_ref().unwrap().template as usize].char_id == "char_121_lava")
}

#[test]
fn lava_hits_every_enemy_around_the_input_target() {
    let Some(data) = crate::c10e_tests::data() else { return };
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAP);
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    let snap = crate::snapshot::Snapshot::from_json(&text).expect("snapshot");
    let mut b = Battle::new_with(data, &snap, NullSink, false, BattleOpts::default()).expect("battle");
    let mut diag = String::new();
    let (op, t, e) = loop {
        b.tick();
        assert!(b.frame < 20000 && b.outcome.is_none(), "lava and three selectable enemies: {diag}");
        if let Some(u) = lava(&b) {
            let t = b.ops[b.world.op[u as usize].as_ref().unwrap().template as usize].area_melee.clone().expect("template area");
            let e: Vec<Uid> = b.live_enemies.iter().copied().filter(|&x| b.passes(u, x, t.filter)).collect();
            if diag.is_empty() && !b.live_enemies.is_empty() {
                diag = b.live_enemies.iter().map(|&x| format!("{x}: abn {:#x} disappeared {} side {:?} pass {}", b.world.abnormal[x as usize], b.world.disappeared[x as usize], b.world.side[x as usize], b.passes(u, x, t.filter))).collect::<Vec<_>>().join("; ");
            }
            if e.len() >= 3 {
                break (u, t, e);
            }
        }
    };
    assert!(!b.refused.iter().any(|(_, d)| d.contains("char_121_lava: area trait") || d.contains("char_121_lava: area normal attack") || d == "char_121_lava"), "{:?}", b.refused);
    let (a, near, far) = (e[0], e[1], e[2]);
    let p = b.world.pos[a as usize];
    b.world.pos[near as usize] = (p.0 + Fp::from_ratio(1, 2), p.1);
    b.world.pos[far as usize] = (p.0 + Fp::from_int(2), p.1);
    let v = b.area_melee_targets(op, a, &t);
    assert!(v.contains(&a) && v.contains(&near) && !v.contains(&far), "{v:?}");
    // Centred on `far`: neither `a` nor `near` (2 and 1.5 tiles away).
    let v = b.area_melee_targets(op, far, &t);
    assert!(v.contains(&far) && !v.contains(&a) && !v.contains(&near), "{v:?}");
}
