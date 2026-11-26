//! Source-backed buff-query fixtures; registration is owned by root.
//! /a2 and call enabled-only ContainsBuff overloads.
use crate::battle::Battle;
use crate::buff::{BuffSpec, SourceKind};
use crate::component::CRange;
use crate::event::{NullSink, Side};
use crate::fp::Fp;
use crate::prefab::{Comp, EnemyPrefab};
use crate::selector_runtime::{Secondary, SelectorSpec};
use crate::selector_source::TagBuffFilter;
use serde_json::{json, Value};

fn battle() -> (Battle<NullSink>, u32) {
    let (mut b, owner) = crate::c21_tests::battle_with_enemy().expect("gamedata + enemy required");
    for m in &mut b.world.unit_meta { m.category = 1; }
    (b, owner)
}
fn unit(b: &mut Battle<NullSink>, category: i64) -> u32 {
    let mut raw = [Fp::ZERO; crate::attributes::N_ATTR];
    raw[crate::attributes::Attr::MaxHp.idx()] = Fp::from_int(1000);
    let uid = b.world.spawn(Side::Ally, 0, (Fp::ZERO, Fp::ZERO), crate::attributes::AttrSet::new(raw));
    b.world.unit_meta[uid as usize].category = category;
    b.buffs.ensure_owner(uid);
    uid
}
fn buff(b: &mut Battle<NullSink>, owner: u32, key: &str, source: Option<u32>, enabled: bool) -> u32 {
    let mut spec = BuffSpec::simple(key, SourceKind::EnemyTalent, None, vec![]);
    if !enabled {
        let group = format!("fixture_suppression:{owner}:{key}");
        let mut blocker = BuffSpec::simple(format!("block:{key}"), SourceKind::EnemyTalent, None, vec![]);
        blocker.override_key = group.clone(); blocker.priority = 10;
        let sid = b.buffs.register(blocker); b.add_buff(sid, owner, source).unwrap();
        spec.override_key = group; spec.priority = 0;
    }
    let sid = b.buffs.register(spec);
    let uid = b.add_buff(sid, owner, source).unwrap();
    assert_eq!(b.buffs.insts[uid as usize].enabled, enabled, "real DEFAULT override group controls enabled");
    uid
}
fn spec() -> SelectorSpec {
    SelectorSpec { fixed_grid:None, class: "AdvancedSelectorWithTagAndBuffKey".into(), range: CRange::Global,
        range_path: "fixture".into(), self_only: false, host_only: false, tile_only: false,
        side: 3, motion: 3, category: 2, ignore_target_free: true,force_ignore_camouflage:false,target_free_exempt:0, ignore_ally_target_free: true,
        ignore_heal_free: false, ignore_motion: false, exclude_owner: false,
        filter: TagBuffFilter::default(), post: 0, max: 128, secondary: None, height: None, block_cnt_limit: None, post_class: None }
}
fn targets(b: &Battle<NullSink>, owner: u32, s: &SelectorSpec) -> Vec<u32> {
    b.find_selector_targets(owner, owner, s, &[]).unwrap()
}
fn secondary(kind: i64, pairs: Vec<(String, String)>) -> Secondary {
    Secondary { kind, tag: String::new(), buff: "mark".into(), without: false, source: false, pairs }
}
fn compile_secondary(kind: i64, pairs: Value) -> Result<SelectorSpec, String> {
    let selector = Comp { path: "fixture/selector".into(), kind: "selector".into(),
        class: "SecondaryFilterAdvancedSelector".into(),
        opts: json!({"_secondaryFilter":kind,"_buffKeyPairs":pairs,"_targetSide":3,"_targetMotion":3,"_targetCategory":2})
            .as_object().unwrap().iter().map(|(k,v)|(k.clone(),v.clone())).collect(), ..Default::default() };
    let range = Comp { path: selector.path.clone(), class: "GlobalRange".into(), kind: "other".into(), ..Default::default() };
    let p = EnemyPrefab { comps: vec![selector, range], ..Default::default() };
    let a = Comp { opts: json!({"_selector":{"$ref":"fixture/selector#SecondaryFilterAdvancedSelector"}})
        .as_object().unwrap().iter().map(|(k,v)|(k.clone(),v.clone())).collect(), ..Default::default() };
    crate::selector_runtime::compile_selector(&p, &a, &|_|None)
}

#[test]
fn single_key_requires_enabled_and_source_none_does_not_restrict_origin() {
    let (mut b, owner) = battle(); let other = unit(&mut b, 1);
    let no_source = unit(&mut b, 2); let own_source = unit(&mut b, 2);
    let foreign_source = unit(&mut b, 2); let suppressed = unit(&mut b, 2);
    buff(&mut b, no_source, "mark", None, true);
    buff(&mut b, own_source, "mark", Some(owner), true);
    buff(&mut b, foreign_source, "mark", Some(other), true);
    buff(&mut b, suppressed, "mark", Some(owner), false);
    let mut s = spec(); s.filter.buff = "mark".into();
    assert_eq!(targets(&b, owner, &s), [no_source, own_source, foreign_source]);
    s.filter.filter_buff_source = true;
    assert_eq!(targets(&b, owner, &s), [own_source]);
    s.filter.buff_excluded = true;
    assert_eq!(targets(&b, owner, &s), [no_source, foreign_source, suppressed]);
}

#[test]
fn and_or_lists_use_enabled_queries_and_source_filter_for_each_key() {
    let (mut b, owner) = battle(); let other = unit(&mut b, 1);
    let foreign_a = unit(&mut b, 2); let suppressed_b = unit(&mut b, 2);
    let owner_b = unit(&mut b, 2); let owner_both = unit(&mut b, 2);
    buff(&mut b, foreign_a, "a", Some(other), true);
    buff(&mut b, suppressed_b, "b", Some(owner), false);
    buff(&mut b, owner_b, "b", Some(owner), true);
    buff(&mut b, owner_both, "a", Some(owner), true); buff(&mut b, owner_both, "b", Some(owner), true);
    let mut s = spec(); s.filter.buffs = vec!["a".into(), "b".into()];
    assert_eq!(targets(&b, owner, &s), [owner_both]);
    s.filter.buffs_or = true;
    assert_eq!(targets(&b, owner, &s), [foreign_a, owner_b, owner_both]);
    s.filter.filter_buff_source = true;
    assert_eq!(targets(&b, owner, &s), [owner_b, owner_both]);
    s.filter.buffs_or = false;
    assert_eq!(targets(&b, owner, &s), [owner_both]);
    s.filter.buff_excluded = true;
    assert_eq!(targets(&b, owner, &s), [foreign_a, suppressed_b]);
}

#[test]
fn secondary_case3_filters_enabled_origin_then_applies_without_xor() {
    let (mut b, owner) = battle(); let other = unit(&mut b, 1);
    let foreign = unit(&mut b, 2); let suppressed = unit(&mut b, 2); let own = unit(&mut b, 2);
    buff(&mut b, foreign, "mark", Some(other), true);
    buff(&mut b, suppressed, "mark", Some(owner), false);
    buff(&mut b, own, "mark", Some(owner), true);
    let mut s = spec(); s.max = 1;
    let mut second = secondary(3, vec![]); second.source = true; s.secondary = Some(second);
    assert_eq!(targets(&b, owner, &s), [own]);
    s.secondary.as_mut().unwrap().without = true;
    assert_eq!(targets(&b, owner, &s), [foreign]);
    s.secondary.as_mut().unwrap().without = false;
    s.secondary.as_mut().unwrap().source = false;
    assert_eq!(targets(&b, owner, &s), [foreign]);
}

#[test]
fn secondary_case1_and_case5_test_the_apply_way_bits() {
    // _CheckSecondFilter: case 1 (applyWay >> 1) & 1, case 5
    // applyWay & 1. enemy_database applyWay: NONE 0, MELEE 1 (e.g.
    // enemy_1093_ccsbr), RANGED 2, ALL 3.
    let (mut b, owner) = battle();
    let ways: Vec<u32> = (0..4).map(|w| {
        let u = unit(&mut b, 2);
        b.world.enemy[u as usize] = Some(crate::world::EnemyComp { template: 0, block_cost: 1, apply_way: w, range_radius: Fp::ONE,
            life_point_reduce: 1, flying: false, unblockable: false, unharmful: false, always_count_as_killed: false });
        u
    }).collect();
    let mut s = spec(); s.max = 1;
    s.secondary = Some(secondary(1, vec![]));
    assert_eq!(targets(&b, owner, &s), [ways[2]], "RANGED first");
    s.secondary = Some(secondary(5, vec![]));
    assert_eq!(targets(&b, owner, &s), [ways[1]], "MELEE first");
}

#[test]
fn case4_uses_owner_target_string_pairs_and_ignores_case3_source_and_without() {
    let (mut b, owner) = battle(); let other = unit(&mut b, 1);
    let wrong = unit(&mut b, 2); let complementary = unit(&mut b, 2);
    buff(&mut b, owner, "buff_yin", Some(other), true);
    buff(&mut b, wrong, "buff_yin", Some(owner), true);
    buff(&mut b, complementary, "buff_yang", Some(other), true);
    let mut s = spec(); s.max = 1;
    let mut second = secondary(4, vec![("buff_yin".into(), "buff_yang".into()), ("buff_yang".into(), "buff_yin".into())]);
    second.source = true; second.without = true; s.secondary = Some(second);
    assert_eq!(targets(&b, owner, &s), [complementary], "case4 ContainsBuff does not restrict either key's source");
}

#[test]
fn case4_empty_keys_owner_only_and_target_only_keep_native_or_semantics() {
    for owner_enabled in [false, true] {
        let (mut b, owner) = battle(); let first = unit(&mut b, 2); let second = unit(&mut b, 2);
        buff(&mut b, owner, "owner_key", None, owner_enabled);
        buff(&mut b, second, "target_key", None, true);
        let mut s = spec(); s.max = 1;
        s.secondary = Some(secondary(4, vec![("owner_key".into(), String::new()), (String::new(), "target_key".into())]));
        assert_eq!(targets(&b, owner, &s), [if owner_enabled {first} else {second}]);
        s.secondary.as_mut().unwrap().pairs = vec![("owner_key".into(), "target_key".into())];
        assert_eq!(targets(&b, owner, &s), [if owner_enabled {second} else {first}], "both keys require enabled owner AND target; no preferred match retains fallback");
        s.secondary.as_mut().unwrap().pairs = vec![(String::new(), "target_key".into()), (String::new(), String::new())];
        assert_eq!(targets(&b, owner, &s), [first], "both empty is true and ORs with target-only pair");
        s.secondary.as_mut().unwrap().pairs.clear();
        assert_eq!(targets(&b, owner, &s), [first], "empty pair list is false, so native secondary fallback remains");
    }
}

#[test]
fn case4_compiles_real_pair_fields_and_rejects_legacy_bool_or_bad_shapes() {
    for id in ["enemy_1124_spbow", "enemy_1124_spbow_2"] {
        let p = crate::prefab::get().enemy(id).expect("real serialized prefab");
        let selector = p.comps.iter().find(|c|c.class=="SecondaryFilterAdvancedSelector" && c.opt_i64("_secondaryFilter")==4).unwrap();
        // Isolate the actual string-pair sub-contract; the real prefab's
        // independent final taunt ordering is now hosted too.
        let s = compile_secondary(4, selector.opts["_buffKeyPairs"].clone()).unwrap();
        assert_eq!(s.secondary.unwrap().pairs, [("buff_yin".into(),"buff_yang".into()), ("buff_yang".into(),"buff_yin".into())]);
        let ability = Comp { opts: json!({"_selector":{"$ref":format!("{}#SecondaryFilterAdvancedSelector",selector.path)}})
            .as_object().unwrap().iter().map(|(k,v)|(k.clone(),v.clone())).collect(), ..Default::default() };
        let compiled=crate::selector_runtime::compile_selector(p, &ability, &|_|None).unwrap();
        assert!(crate::enemy_target_range_selector_hosts::target_rules(compiled.post_class.as_ref()).unwrap().taunt_last);
    }
    assert_eq!(compile_secondary(4, json!([{ "ownerBuffKey":null,"targetBuffKey":"" }])).unwrap().secondary.unwrap().pairs, [(String::new(),String::new())]);
    assert!(compile_secondary(4, Value::Null).unwrap().secondary.unwrap().pairs.is_empty());
    for bad in [json!([{"buffKey":"mark","withoutThisBuff":false}]), json!([{"ownerBuffKey":false,"targetBuffKey":"x"}]), json!([{"ownerBuffKey":"x"}]), json!({"ownerBuffKey":"x","targetBuffKey":"y"})] {
        assert!(compile_secondary(4, bad).is_err());
    }
    // Native case3 never reads the unrelated pair array.
    assert!(compile_secondary(3, json!([{"buffKey":"old","withoutThisBuff":false}])).is_ok());
}

/// Compile the fixture selector with extra serialized options.
fn compile_extra(extra: Value) -> Result<SelectorSpec, String> {
    let mut opts: std::collections::BTreeMap<String, Value> = json!({"_secondaryFilter":3,"_targetSide":3,"_targetMotion":3,"_targetCategory":2,"_buffKey":"mark"})
        .as_object().unwrap().iter().map(|(k,v)|(k.clone(),v.clone())).collect();
    for (k, v) in extra.as_object().unwrap() { opts.insert(k.clone(), v.clone()); }
    let selector = Comp { path: "fixture/selector".into(), kind: "selector".into(),
        class: "SecondaryFilterAdvancedSelector".into(), opts, ..Default::default() };
    let range = Comp { path: selector.path.clone(), class: "GlobalRange".into(), kind: "other".into(), ..Default::default() };
    let p = EnemyPrefab { comps: vec![selector, range], ..Default::default() };
    let a = Comp { opts: json!({"_selector":{"$ref":"fixture/selector#SecondaryFilterAdvancedSelector"}})
        .as_object().unwrap().iter().map(|(k,v)|(k.clone(),v.clone())).collect(), ..Default::default() };
    crate::selector_runtime::compile_selector(&p, &a, &|_|None)
}

#[test]
fn root_tile_exclusion_is_a_string_flag_and_refuses_the_unhosted_branch() {
    //  L61-79 opens on String.IsNullOrEmpty(+0x138); ctor
    // stores the empty string. Our old integer read saw 0 for every string,
    // so a non-empty id neither excluded nor refused.
    assert!(compile_extra(json!({"_excludeEnemyInRootTileAtFirst":""})).is_ok());
    assert!(compile_extra(json!({"unrelated":1})).is_ok());
    for value in [json!("enemy_1526_sfsui"), json!(7)] {
        let e = compile_extra(json!({"_excludeEnemyInRootTileAtFirst":value})).unwrap_err();
        assert!(e.contains("_excludeEnemyInRootTileAtFirst"), "{e}");
        assert!(e.contains("root-tile exclusion"), "{e}");
    }
}
