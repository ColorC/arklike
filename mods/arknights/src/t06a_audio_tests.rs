//! T06a block 5: TriggerAudioSignalBehaviour (-83) in a
//! projectile's `hit.classes` -- an audio-only behaviour of the BslimeTalent_1

use crate::component::{compile_prefab, is_presentation, projectile_hit_class_ok, CompPlan};

fn plan_of(prefab: &str) -> CompPlan {
    let p = crate::prefab::get().enemy(prefab).expect("prefab in data/unit_prefabs.json");
    let mut plan = CompPlan::default();
    compile_prefab(None, &[], p, &|_| false, &mut plan, false);
    plan
}

#[test]
fn the_behaviour_is_presentation_and_rides_the_projectile_hit() {
    assert!(is_presentation("TriggerAudioSignalBehaviour"));
    for c in ["SimpleProjectile", "HitBehaviour", "EffectBehaviour", "TriggerAudioSignalBehaviour"] {
        assert!(projectile_hit_class_ok(c), "{c}");
    }
    assert!(!projectile_hit_class_ok("SelectorHitBehaviour"));
    // enemy_2012_csbln's death projectile hit lists it.
    let p = crate::prefab::get().projectiles.get("projectile_enemy_csbln").expect("projectile");
    let hit = p.hit.as_ref().expect("hit");
    assert!(hit.classes.iter().any(|c| c == "TriggerAudioSignalBehaviour"));
    assert!(hit.on_reach);
}

#[test]
fn the_cold_slime_prefab_compiles_its_projectile() {
    let plan = plan_of("enemy_2012_csbln");
    assert!(!plan.refused.iter().any(|r| r.contains("projectile_enemy_csbln")), "{:?}", plan.refused);
}
