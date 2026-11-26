//! T08a block 3a: the `enemy_sypult_summon` buff template body.
//!
//! `enemy_2023_sypult`'s normal-attack `RangedAttack._activeBuffs` names it;
//! the template is `SummonEnemyWithRuntimeRoute` only, and
//! `unit_prefabs.json` kept the kinds without the body (the extractor embeds
//! a body only when every kind is executable at extraction time).
//! `scripts/m1_fill_template_bodies.py` splices the game's own
//! `buff_template_data.json` body in; the binder then compiles the graph.
use crate::event::NullSink;
#[test]
fn the_summon_template_has_its_body() {
    let ti = crate::prefab::template_info("enemy_sypult_summon").expect("template entry");
    assert_eq!(ti.kinds, vec!["SummonEnemyWithRuntimeRoute".to_string()]);
    let body = ti.body.as_ref().expect("body embedded");
    let node = &body["eventToActions"]["ON_BUFF_START"][0];
    assert!(node["$type"].as_str().is_some_and(|t| t.contains("+SummonEnemyWithRuntimeRoute")), "{node}");
    // The source fields the host reads.
    assert_eq!(node["_enemyKey"].as_str(), Some("enemy_2024_synut"));
    assert_eq!(node["_motionMode"].as_str(), Some("WALK"));
    assert_eq!(node["_useSpecialHost"].as_bool(), Some(true));
}

#[test]
fn the_summon_template_binds_into_the_interpreter() {
    use crate::prefab::PrefabBuff;
    let b = PrefabBuff { key: "t08a_sypult_summon".into(), template: "enemy_sypult_summon".into(), life_type: 2, ..Default::default() };
    let cb = crate::component::bind_buff(&b, &|_| None, true, false).expect("body binds").expect("one buff");
    let g = cb.graph.as_ref().expect("SummonEnemyWithRuntimeRoute is an interpreter kind");
    assert!(g.ops(crate::nodes::Ev::BuffStart).is_some(), "the summon runs on ON_BUFF_START");
    let _ = std::marker::PhantomData::<NullSink>;
}
