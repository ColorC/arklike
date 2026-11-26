//! Review round 3: AdvancedSelectorWithAbnormalFlag /
//! AdvancedSelectorWithEnemyOptions post filters and the
//! `_postFilter` 3 HP_RATIO_NOT_FULL_ASC order (selector_runtime.rs).

use crate::battle::Battle;
use crate::buff::{BuffSpec, SourceKind};
use crate::component::CRange;
use crate::event::{NullSink, Side};
use crate::fp::Fp;
use crate::selector_runtime::{PostClass, SelectorSpec};
use crate::selector_source::TagBuffFilter;

fn battle() -> (Battle<NullSink>, u32) {
    crate::c21_tests::battle_with_enemy().expect("gamedata+enemy required")
}

fn ally(b: &mut Battle<NullSink>, x: i64, hp: i64) -> u32 {
    let mut raw = [Fp::ZERO; crate::attributes::N_ATTR];
    raw[crate::attributes::Attr::MaxHp.idx()] = Fp::from_int(1000);
    let u = b.world.spawn(Side::Ally, 0, (Fp::from_int(x), Fp::ZERO), crate::attributes::AttrSet::new(raw));
    b.buffs.ensure_owner(u);
    b.world.unit_meta[u as usize].category = 1;
    b.world.hp[u as usize] = Fp::from_int(hp);
    u
}

fn spec(side: i64, post: i64, max: usize, post_class: Option<PostClass>) -> SelectorSpec {
    SelectorSpec {
        fixed_grid:None, class: "fixture".into(), range: CRange::Global, range_path: "fixture".into(), self_only: false, host_only: false, tile_only: false,
        side, motion: 3, category: 1, ignore_target_free: false,force_ignore_camouflage:false,target_free_exempt:0, ignore_ally_target_free: false, ignore_heal_free: false, ignore_motion: false,
        exclude_owner: false, filter: TagBuffFilter::default(), post, max, secondary: None, height: None, block_cnt_limit: None, post_class,
    }
}

#[test]
fn reed2_trait_heal_selector_compiles_with_its_subclass_filter() {
    let Some(modes) = crate::opcomp::traits_data().mode_general.get("char_1020_reed2") else { return };
    let comps = modes.values().next().unwrap().clone();
    let p = crate::prefab::EnemyPrefab { comps, ..Default::default() };
    let ability = p.comps.iter().find(|c| c.class == "EmptyAbility").unwrap();
    let s = crate::selector_runtime::compile_selector(&p, ability, &|_| None).expect("compiles");
    assert_eq!(s.post, 3);
    assert_eq!(s.max, 1);
    // `_abnormalFlags` [7] = HEAL_FREE, `_abnormalFlagExcluded` 1.
    assert_eq!(s.post_class, Some(PostClass::AbnormalFlag { flags: vec![7], excluded: true, immune: false }));
}

#[test]
fn abnormal_flag_filter_drops_heal_free_and_the_ratio_order_drops_full_hp() {
    let (mut b, _) = battle();
    let owner = ally(&mut b, 0, 1000);
    let full = ally(&mut b, 1, 1000);
    let low = ally(&mut b, 2, 300);
    let mid = ally(&mut b, 3, 800);
    let barred = ally(&mut b, 4, 100);
    let heal_free = b.buffs.register(BuffSpec {
        abnormal: crate::buff::ABN_HEAL_FREE,
        native_abnormal_flags: Ok(1 << 7),
        ..BuffSpec::simple("r3_heal_free", SourceKind::EnemyTalent, None, Vec::new())
    });
    b.add_buff(heal_free, barred, None);
    let excl = PostClass::AbnormalFlag { flags: vec![7], excluded: true, immune: false };
    // Lowest ratio first; full HP (owner, `full`) invalid; HEAL_FREE removed.
    let got = b.find_selector_targets(owner, owner, &spec(1, 3, 128, Some(excl.clone())), &[]).unwrap();
    assert_eq!(got, vec![low, mid]);
    let got = b.find_selector_targets(owner, owner, &spec(1, 3, 1, Some(excl)), &[]).unwrap();
    assert_eq!(got, vec![low]);
    // Not excluded: only candidates carrying a listed flag stay.
    let incl = PostClass::AbnormalFlag { flags: vec![7], excluded: false, immune: false };
    assert_eq!(b.find_selector_targets(owner, owner, &spec(1, 3, 128, Some(incl)), &[]).unwrap(), vec![barred]);
    // Empty list: nothing removed by the subclass.
    let none = PostClass::AbnormalFlag { flags: vec![], excluded: true, immune: false };
    assert_eq!(b.find_selector_targets(owner, owner, &spec(1, 3, 128, Some(none)), &[]).unwrap(), vec![barred, low, mid]);
    let _ = full;
}

#[test]
fn enemy_options_filter_reads_level_motion_and_apply_way() {
    let (mut b, enemy) = battle();
    let owner = ally(&mut b, 0, 1000);
    let t = &b.level.enemies[b.world.enemy[enemy as usize].unwrap().template as usize];
    let (level, way) = (t.level_type, t.apply_way);
    let opts = |level_mask: i64, motion_mask: i64, allow: bool, apply_way: i64| {
        spec(2, 0, 128, Some(PostClass::EnemyOptions { level_mask, motion_mask, allow_none_apply_way: allow, apply_way, immune: None }))
    };
    let run = |s: &SelectorSpec| b.find_selector_targets(owner, enemy, s, &[]).unwrap().contains(&enemy);
    assert!(run(&opts(7, 3, true, 3)));
    assert!(!run(&opts(7 & !(1 << level), 3, true, 3)), "level mask");
    let motion = b.changeable_motion_mode(enemy);
    assert!(!run(&opts(7, 3 & !(1 << motion), true, 3)), "motion mask");
    if way != 0 {
        assert!(!run(&opts(7, 3, true, 3 & !way)), "apply way");
    } else {
        assert!(run(&opts(7, 3, true, 0)), "allowNoneApplyWay with applyWay NONE");
        assert!(!run(&opts(7, 3, false, 3)));
    }
}

#[test]
fn enemy_options_unhosted_flags_refuse_at_compile() {
    let mut c = crate::prefab::Comp { class: "AdvancedSelectorWithEnemyOptions".into(), kind: "selector".into(), path: "x/Selector".into(), ..Default::default() };
    c.opts.insert("_targetSide".into(), serde_json::json!(2));
    c.opts.insert("_excludeInCombat".into(), serde_json::json!(1));
    let range = crate::prefab::Comp { class: "GlobalRange".into(), kind: "other".into(), path: "x/Selector".into(), ..Default::default() };
    let mut a = crate::prefab::Comp { class: "EmptyAbility".into(), kind: "ability".into(), path: "x".into(), ..Default::default() };
    a.opts.insert("_selector".into(), serde_json::json!({"$ref": "x/Selector#AdvancedSelectorWithEnemyOptions"}));
    let p = crate::prefab::EnemyPrefab { comps: vec![a.clone(), range, c], ..Default::default() };
    let e = crate::selector_runtime::compile_selector(&p, &a, &|_| None).expect_err("refuses");
    assert!(e.contains("_excludeInCombat"), "{e}");
}
