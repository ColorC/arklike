use crate::{
    native_card_misc::{ExtraBuildParameters as Extra, Life},
    native_card_placement::{self as native, Condition, ExtraChecker},
    snapshot::Direction,
};
use std::collections::BTreeMap;

#[test]
fn manual_masks_and_ignore_tile_type_do_not_bypass_advanced_bits() {
    let condition = Extra { buildable_type: 1, advanced_mask: 1, check_manually: true,
        manually_type: 2, ..Default::default() };
    assert!(native::field_masks_allow(&condition, 2, 1, 1, true));
    assert!(!native::field_masks_allow(&condition, 2, 1, 1, false));
    assert!(native::field_masks_allow(&condition, 1, 1, 1, false));
    let ignore = Extra { ignore_tile_types: 2, ..condition };
    assert!(native::field_masks_allow(&ignore, 0, 1, 3, true));
    assert!(!native::field_masks_allow(&ignore, 0, 4, 3, true));
    assert!(!native::field_masks_allow(&ignore, 0, 1, 1, true));
    let extended = Extra { advanced_mask: 5, ..ignore };
    assert!(native::field_masks_allow(&extended, 0, 5, 3, true));
}

#[test]
fn missing_original_fields_refuse_and_source_tile_types_use_the_table() {
    let mut raw = native::assets()["conditions"]["char_123_fang"].clone();
    raw.as_object_mut().unwrap().remove("ignoreBuildableTypeTileTypes");
    assert!(Condition::read(&raw).unwrap_err().contains("ignoreBuildableTypeTileTypes"));
    assert_eq!(native::source_tile_types("tile_hole").unwrap(), 1 | 2);
    assert_eq!(native::source_tile_types("tile_end").unwrap(), 1 | 4);
    assert_eq!(native::source_tile_types("tile_sleep_road").unwrap(), 1 | 32);
    assert_eq!(native::source_tile_types("unlisted_tile_key").unwrap(), 1,
        "native GetTileTypesMask starts DEFAULT even for keys not in any category");
}

fn battle() -> crate::battle::Battle<crate::event::NullSink> {
    let mut battle = crate::battle::Battle::new(
        crate::c10e_tests::data().expect("actual source GameData"),
        &crate::c13_tests::basic(), crate::event::NullSink, false,
    ).unwrap();
    battle.deploy_queue.clear();
    battle
}
fn board(values: &[(&str, f32)]) -> BTreeMap<String, f32> {
    values.iter().map(|(key, value)| ((*key).into(), *value)).collect()
}

#[test]
fn production_misc_add_remove_changes_real_placement_without_changing_profession() {
    let mut b = battle();
    let ti = b.ops.iter().position(|t| t.char_id == "char_123_fang").expect("Fang fixture card");
    let index = b.level.tiles.iter().position(|t| t.buildable == 2 && t.advanced_buildable_mask == 1)
        .expect("actual ranged tile");
    let cell = crate::data::Cell { row: index as i32 / b.level.width, col: index as i32 % b.level.width };
    assert!(!b.check_native_card_placement(ti, cell, Direction::Right, true).unwrap());
    let buff = b.add_native_card_buff_from_board(ti, &board(&[("buildable_type", 2.0)]), false,
        Life::AllTheTime, None, None, None).unwrap();
    assert!(b.check_native_card_placement(ti, cell, Direction::Right, true).unwrap());
    assert!(b.ops[ti].melee, "additional placement bits do not change native profession/position");
    b.remove_native_card_buff(ti, buff.id).unwrap();
    assert!(!b.check_native_card_placement(ti, cell, Direction::Right, true).unwrap());
}

#[test]
fn exclude_no_target_reads_tile_character_and_forced_build_keeps_the_snapshot() {
    let mut b = battle();
    let ti = 0;
    let index = b.level.tiles.iter().position(|tile| tile.permits_position(b.ops[ti].melee)
        && tile.advanced_buildable_mask == 1).expect("source placeable tile");
    let cell = crate::data::Cell { row: index as i32 / b.level.width, col: index as i32 % b.level.width };
    b.add_native_card_buff_from_board(ti, &board(&[("exclude_no_target_tile", 1.0)]), false,
        Life::UntilNextSpawn, None, None, None).unwrap();
    assert!(!b.check_native_card_placement(ti, cell, Direction::Right, true).unwrap());
    // Native BuildAt has no CheckBuildable call. The explicit forced path
    // copies the actual additional fields before OnSpawn removes that Buff.
    let uid = b.try_deploy_squad_unit(ti, cell, Direction::Right, 0).unwrap();
    assert!(b.native_character_card_misc(uid).unwrap().extra_build.exclude_no_target);
    assert!(!b.native_card_misc(ti).unwrap().extra_build.exclude_no_target);
}

#[test]
fn dynamic_delegate_identity_expires_with_its_original_card_buff() {
    let mut b = battle();
    let ti = 0;
    let index = b.level.tiles.iter().position(|tile| tile.permits_position(b.ops[ti].melee)
        && tile.advanced_buildable_mask == 1).unwrap();
    let cell = crate::data::Cell { row: index as i32 / b.level.width, col: index as i32 % b.level.width };
    let buff = b.add_native_card_buff_from_board(ti, &board(&[("dynamic_build_condition_mask", 2.0)]), false,
        Life::AllTheTime, None, None, None).unwrap();
    assert!(b.check_native_card_placement(ti, cell, Direction::Right, true).unwrap(),
        "the native CardBuff constructor's null delegate passes");
    assert!(b.set_native_card_extra_checker(ti, buff.id + 1, 2, ExtraChecker::OwnerRange { owner: u32::MAX }).is_err());
    b.set_native_card_extra_checker(ti, buff.id, 2, ExtraChecker::OwnerRange { owner: u32::MAX }).unwrap();
    assert!(b.check_native_card_placement(ti, cell, Direction::Right, true).is_err(),
        "a live delegate with unknown native owner must not default successful");
    b.remove_native_card_buff(ti, buff.id).unwrap();
    assert!(b.check_native_card_placement(ti, cell, Direction::Right, true).unwrap(),
        "stale delegate records cannot outlive the original shared lifecycle id");
}
