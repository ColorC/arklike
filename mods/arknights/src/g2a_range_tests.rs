use crate::physical_range::{circles_overlap, CharacterCollisions, CollisionError};

fn fixture() -> CharacterCollisions {
    CharacterCollisions::from_json(r#"{
      "schema":"arknights.character-root-collision.v1","version":"2.7.81","character_denominator":3,
      "entities": {
        "fixture_circle":{"status":"ok","class":"CircleCollider2D","radius":0.375,"offset":[0,0],"scale":[1,1,1],"enabled":true,"is_trigger":true,"active":true,"parentless":true,"layer":10,"collider_count":1},
        "fixture_box":{"status":"unsupported","class":"BoxCollider2D","reason":"box is outside this circle-only Host"},
        "fixture_missing":{"status":"missing","reason":"APK entry absent"}
      }}"#).unwrap()
}

#[test]
fn shape_query_reaches_target_body_outside_point_radius_and_uses_current_position() {
    let table = fixture();
    assert!(table.overlaps_character("fixture_circle", (0.0, 0.0), 1.0, (1.25, 0.0)).unwrap());
    assert!(!table.overlaps_character("fixture_circle", (0.0, 0.0), 1.0, (2.0, 0.0)).unwrap());
    assert!(table.overlaps_character("fixture_circle", (0.0, 0.0), 0.0, (0.25, 0.0)).unwrap());
}

#[test]
fn circle_tangent_inside_and_outside_are_geometric_without_fitted_radius() {
    assert!(circles_overlap((0.0, 0.0), 1.0, (1.375, 0.0), 0.375).unwrap());
    assert!(circles_overlap((0.0, 0.0), 1.0, (0.75, 0.75), 0.375).unwrap());
    assert!(!circles_overlap((0.0, 0.0), 1.0, (1.376, 0.0), 0.375).unwrap());
}

#[test]
fn missing_and_non_circle_assets_propagate_errors() {
    let table = fixture();
    assert!(matches!(table.circle_radius("unlisted"), Err(CollisionError::MissingAsset(_))));
    assert!(matches!(table.circle_radius("fixture_missing"), Err(CollisionError::MissingAsset(_))));
    assert!(matches!(table.circle_radius("fixture_box"), Err(CollisionError::NonCircle { .. })));
}

#[test]
fn body_offset_scale_and_disabled_are_not_silently_flattened() {
    let mut table = fixture();
    table.entities.get_mut("fixture_circle").unwrap().offset = Some([0.0, 0.5]);
    assert!(matches!(table.circle_radius("fixture_circle"), Err(CollisionError::Offset { .. })));
    table.entities.get_mut("fixture_circle").unwrap().offset = Some([0.0, 0.0]);
    table.entities.get_mut("fixture_circle").unwrap().scale = Some([2.0, 2.0, 1.0]);
    assert!(matches!(table.circle_radius("fixture_circle"), Err(CollisionError::Scale { .. })));
    table.entities.get_mut("fixture_circle").unwrap().scale = Some([1.0, 1.0, 1.0]);
    table.entities.get_mut("fixture_circle").unwrap().enabled = Some(false);
    assert!(matches!(table.circle_radius("fixture_circle"), Err(CollisionError::UnsupportedAsset { .. })));
}

#[test]
fn invalid_query_geometry_never_becomes_no_candidate_success() {
    assert!(matches!(circles_overlap((0.0, 0.0), -1.0, (0.0, 0.0), 0.375), Err(CollisionError::InvalidRadius { .. })));
    assert!(matches!(circles_overlap((0.0, 0.0), -f64::MIN_POSITIVE, (0.0, 0.0), 0.375), Err(CollisionError::InvalidRadius { .. })));
    assert!(matches!(circles_overlap((f64::NAN, 0.0), 1.0, (0.0, 0.0), 0.375), Err(CollisionError::InvalidPosition { .. })));
    assert!(matches!(circles_overlap((0.0, 0.0), 1.0, (0.0, 0.0), 0.0), Err(CollisionError::InvalidRadius { .. })));
}

#[test]
fn builtin_census_covers_every_binding_character_with_verified_asset_data() {
    let table = crate::physical_range::builtin().unwrap();
    assert_eq!(table.character_denominator, 462);
    assert_eq!(table.entities.len(), table.character_denominator);
    for key in table.entities.keys() {
        assert!(table.circle_radius(key).unwrap() > 0.0, "{key}");
    }
    let doc: serde_json::Value = serde_json::from_str(crate::rule_data_str!("character_collision.json")).unwrap();
    assert_eq!(doc["source"]["all_recorded_bundle_hashes_checked_against_apk"], true);
    assert!(doc["unprocessed_ids"].as_array().unwrap().is_empty());
    assert!(matches!(table.circle_radius("unrecorded_resource_identity"), Err(CollisionError::MissingAsset(_))));
}

#[test]
fn token_census_and_character_queries_use_each_authored_root_body() {
    let doc: serde_json::Value = serde_json::from_str(crate::rule_data_str!("token_collision.json")).unwrap();
    let table = CharacterCollisions::from_json(crate::rule_data_str!("token_collision.json")).unwrap();
    assert_eq!(table.entities.len(), 73);
    assert_eq!(table.entities.len(), table.character_denominator);
    assert!(doc["unprocessed_ids"].as_array().unwrap().is_empty());
    for (key, asset) in &table.entities {
        if asset.status == "ok" {
            let radius = table.circle_radius(key).unwrap();
            assert_eq!(crate::physical_range::character_circle_radius(key).unwrap(), radius);
            assert_eq!(crate::tiles_cast::character_radius(key).unwrap(), radius);
        } else {
            assert!(crate::physical_range::character_circle_radius(key).is_err(), "{key}");
        }
    }
}

#[test]
fn summoned_character_is_a_ranged_candidate_only_within_its_body_reach() {
    use crate::fp::Fp;
    let data = crate::c10o_tests::data().expect("task gamedata");
    let (mut b, host) = crate::c10o_tests::field(data, crate::c10o_tests::top(data,"char_1035_wisdel",0), 1);
    let token = b.live_ops.iter().copied().find(|&u| b.world.unit_meta[u as usize].token_host == Some(host)).unwrap();
    let enemy = b.live_enemies[0];
    let template = b.world.enemy[enemy as usize].unwrap().template as usize;
    b.level.enemies[template].comp.attack_tag_selectors.clear();
    b.world.enemy[enemy as usize].as_mut().unwrap().range_radius = Fp::ONE;
    b.world.pos[host as usize] = (Fp::from_int(999), Fp::from_int(999));
    b.world.pos[enemy as usize] = (Fp::ZERO, Fp::ZERO);
    b.world.pos[token as usize] = (Fp::from_data(1.2), Fp::ZERO);
    // TEXT 死魂灵的余息 "部署后立刻在攻击范围内召唤一个魂灵之影":
    // the summoned Character has its own authored layer-10.25 body, which can be
    // reached by an enemy ranged attack even when its centre is outside.
    assert_eq!(b.enemy_range_target(enemy).0, Some(token));
    b.world.pos[token as usize] = (Fp::from_data(1.3), Fp::ZERO);
    // TEXT 同上：魂灵之影的独立实体仍受敌方攻击距离限制。
    assert_eq!(b.enemy_range_target(enemy).0, None);
    assert!(!b.refused.iter().any(|(_, why)| why.contains("native ranged candidate collider")), "{:?}", b.refused);
}
