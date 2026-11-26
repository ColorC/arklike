//! T06a block 2: NoPreOneshotAnimation is a known class (its playback lives
//! in attack_timing.rs C17 #2, data/attack_timing.json `nopre`), so the
//! class away again (the census registry and the compile-side class check).

use crate::component::{class_info, compile_prefab, CompPlan};

fn plan_of(prefab: &str) -> CompPlan {
    let p = crate::prefab::get().enemy(prefab).expect("prefab in data/unit_prefabs.json");
    let mut plan = CompPlan::default();
    compile_prefab(None, &[], p, &|_| false, &mut plan, false);
    plan
}

fn listed() -> bool {
    crate::component::registry_json()["components"].as_array().unwrap()
        .iter().any(|r| r["name"] == "NoPreOneshotAnimation")
}

#[test]
fn the_class_is_registered_as_a_behaviour() {
    let ci = class_info("NoPreOneshotAnimation").expect("registered class");
    assert_eq!(ci.role, "behaviour");
    assert!(ci.basis.contains("0x06016f55") && ci.basis.contains("attack_timing"), "{}", ci.basis);
    assert!(listed());
}

#[test]
fn the_demon_combat_object_keeps_its_c17_nopre_timing() {
    // The class sits on the demon's normal-attack object; the timing record is
    // the C17 #2 `nopre` one (empty `_animKey`, no ability clip).
    for prefab in ["enemy_1010_demon", "enemy_1010_demon_2"] {
        let p = crate::prefab::get().enemy(prefab).expect("prefab");
        assert!(p.comps.iter().any(|c| c.class == "NoPreOneshotAnimation"), "{prefab}");
        let plan = plan_of(prefab);
        assert!(!plan.refused.iter().any(|r| r.contains("NoPreOneshotAnimation")),
            "{prefab}: {:?}", plan.refused);
    }
    let r = crate::attack_timing::lookup("enemy_1010_demon", "Default", "Combat").expect("demon record");
    assert!(r.nopre.is_some() && r.clip.is_none());
    let t = crate::attack_timing::compile(Some(r), false).expect("compiles");
    let n = t.nopre.expect("nopre playback");
    let (with_pre, no_pre) = (n.with_pre.expect("with pre"), n.no_pre.expect("no pre"));
    // First attack of a state entry: `_animWithPre`; later ones `_animNoPre`.
    assert_ne!(with_pre.1, no_pre.1);
    assert_eq!(t.times_first(crate::fp::Fp::from_int(2), true).1, with_pre.1.unwrap());
    assert_eq!(t.times_first(crate::fp::Fp::from_int(2), false).1, no_pre.1.unwrap());
}
