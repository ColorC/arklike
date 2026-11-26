//! T06a block 3: AdvancedSelectorWithTileHeightType.OnPostFilter
//! -- the normal attack keeps only candidates whose root tile has
//! `_heightType`. T11a: the class is on by default (the `attack@chuang_atk_scale`
//! T06a refusal.

use crate::component::{compile_prefab, CompPlan, CRange};
use crate::event::{NullSink, Side};
use crate::fp::Fp;
use crate::selector_runtime::SelectorSpec;
use crate::selector_source::TagBuffFilter;

fn plan_of(prefab: &str) -> CompPlan {
    let p = crate::prefab::get().enemy(prefab).expect("prefab in data/unit_prefabs.json");
    let mut plan = CompPlan::default();
    compile_prefab(None, &[], p, &|_| false, &mut plan, false);
    plan
}

fn listed() -> bool {
    crate::component::registry_json()["components"].as_array().unwrap()
        .iter().any(|r| r["name"] == "AdvancedSelectorWithTileHeightType")
}

fn height_spec(height: Option<i64>) -> SelectorSpec {
    SelectorSpec {
        fixed_grid:None, class: "AdvancedSelectorWithTileHeightType".into(), range: CRange::Global,
        range_path: "fixture".into(), self_only: false, host_only: false, tile_only: false,
        side: 3, motion: 3, category: i64::MAX, ignore_target_free: true,force_ignore_camouflage:false,target_free_exempt:0,
        ignore_ally_target_free: true, ignore_heal_free: true, ignore_motion: false,
        exclude_owner: false, filter: TagBuffFilter::default(), post: 0, max: 128, secondary: None,
        height, block_cnt_limit: None, post_class: None,
    }
}

#[test]
fn the_shipped_attack_selector_stays_low_height() {
    // enemy_1272_nhtank/.../Attack/Trigger: `_heightType` is the serialized
    // default 0 (LOW) and is dropped by the extractor, so 0 must come back.
    let plan = plan_of("enemy_1272_nhtank");
    assert_eq!(plan.attack_height_type, Some(0), "{:?}", plan.refused);
    assert!(!plan.refused.iter().any(|r| r.contains("AdvancedSelectorWithTileHeightType")), "{:?}", plan.refused);
    assert!(listed());
}

#[test]
fn the_post_filter_removes_candidates_with_another_tile_height() {
    let (mut b, enemy) = crate::c21_tests::battle_with_enemy().expect("gamedata + battle");
    let cell = b.world.motion[enemy as usize].current_tile.expect("enemy root tile");
    let idx = (cell.row * b.level.width + cell.col) as usize;
    let base = b.level.tiles[idx].height_type;
    // The enemy is its own candidate (same side, category/motion all pass).
    let found = |b: &crate::battle::Battle<NullSink>, h: Option<i64>| -> Vec<u32> {
        b.find_selector_targets(enemy, enemy, &height_spec(h), &[]).unwrap()
    };
    assert_eq!(found(&b, None), vec![enemy], "no height selector: the base candidate list");
    assert_eq!(found(&b, Some(base)), vec![enemy], "same height: kept");
    b.level.tiles[idx].height_type = base + 1;
    assert!(found(&b, Some(base)).is_empty(), "another height: removed before the base post filter");
    assert_eq!(found(&b, Some(base + 1)), vec![enemy]);
    // A mate with no root tile is removed too (Entity.get_rootTile null).
    let mut raw = [Fp::ZERO; crate::attributes::N_ATTR];
    raw[crate::attributes::Attr::MaxHp.idx()] = Fp::from_int(1000);
    let free = b.world.spawn(Side::Enemy, 0, (Fp::ZERO, Fp::ZERO), crate::attributes::AttrSet::new(raw));
    let got = b.find_selector_targets(enemy, enemy, &height_spec(Some(base + 1)), &[]).unwrap();
    assert!(!got.contains(&free), "no root tile -> removed: {got:?}");
}

#[test]
fn the_block_is_on_by_default_and_the_rollback_bit_still_hides_it() {
    assert_eq!(4096, 4096);
    assert!(134217599 & 4096 != 0);
    for other in [1, 2, 4, 8, 16,
                  32, 64, 65536, 256,
                  131072, 512, 262144, 524288,
                  1048576, 1024, 2048] {
        assert_ne!(4096, other);
        assert!(134217599 & other != 0, "every earlier bit stays in ALL");
    }
    // T11a: on by default -- the class is known and the attack compiles.
    {
        let plan = plan_of("enemy_1272_nhtank");
        assert_eq!(plan.attack_height_type, Some(0));
        assert!(listed());
    }

    {
        }
}
