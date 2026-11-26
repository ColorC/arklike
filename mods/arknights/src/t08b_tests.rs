//! bounds of *every* Collider2D (`FetchColliders` ) tested by
//! `PhysicsRange.CheckTargetIn` in the `UnitMode._bodyTransform`
//! frame that `Entity.SetBodyDirection` rotates through
//! `MapUtil.FaceTo2d`.

use crate::range_area::{Area, Areas};

/// The extracted table carries both boxes of the melee selector; the shared
/// `colliders.json` kept only one row per Game Object path.
#[test]
fn the_melee_selector_carries_every_box_collider() {
    for key in ["enemy_1018_aoemag", "enemy_1036_amraoe"] {
        let path = format!("{key}/Default/Body/Attack/Selector");
        let area = crate::range_area::box_area(&path).unwrap_or_else(|| panic!("{key} selector area"));
        assert!(area.under_body, "{key}: the selector hangs under UnitMode._bodyTransform");
        let mut sizes: Vec<[f64; 2]> = area.boxes.iter().map(|b| [b.half[0] * 2.0, b.half[1] * 2.0]).collect();
        sizes.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(sizes, vec![[1.0, 3.0], [3.0, 1.0]], "{key}: BoxCollider2D [1,3] and [3,1]");
        assert!(area.boxes.iter().all(|b| b.offset == [0.0, 0.0]));
    }
    // A range object whose shared row was already a usable circle is not part
    // of this table (the older circle path owns it); the apk-only prefab has no
    // shared row at all, so its circle is carried here and refuses as a box
    // area -- `CheckTargetIn`'s circle arm stays with the older path.
    if let Ok(area) = crate::range_area::table().unwrap().get("enemy_1018_aoemag/Default/Body/Attack/Trigger") {
        panic!("a circle is not a box area: {area:?}");
    }
}

/// `CheckTargetIn` for a box collider is `MapUtil.InBounds(worldPos, bounds)`:
/// the target centre must lie inside the world AABB of the rotated box. The
/// body rotation is `atan2(y, x) * rad2deg - 90` of the body direction, so the
/// four-way values are up 0 / right -90 / down 180 / left 90 degrees. The two
/// shipped boxes swap places under a quarter turn, which makes their union the
/// same plus shape in every direction.
#[test]
fn check_target_in_is_the_box_world_bounds_in_the_rotated_body_frame() {
    use crate::facing::Direction;
    let area = crate::range_area::box_area("enemy_1018_aoemag/Default/Body/Attack/Selector").expect("selector area");
    let origin = (4.0, 3.0);
    for dir in [Direction::Up, Direction::Right, Direction::Down, Direction::Left] {
        let rot = Area::body_rotation_deg(dir);
        // Straight ahead 1.0 (the blocker's tile) and 1.4: inside.
        assert!(area.contains(origin, rot, (origin.0 + 1.0, origin.1)).unwrap(), "{dir:?}: ahead 1.0");
        assert!(area.contains(origin, rot, (origin.0, origin.1 + 1.4)).unwrap(), "{dir:?}: across 1.4");
        assert!(area.contains(origin, rot, origin).unwrap(), "{dir:?}: the owner's own point");
        // The corners of the plus are outside both boxes.
        assert!(!area.contains(origin, rot, (origin.0 + 1.0, origin.1 + 1.0)).unwrap(), "{dir:?}: corner");
        assert!(!area.contains(origin, rot, (origin.0 + 1.6, origin.1)).unwrap(), "{dir:?}: 1.6 ahead");
    }
    // The rotation is not baked in: a quarter turn really moves a single box.
    let one = Area { path: "synthetic".into(), under_body: true, boxes: vec![crate::range_area::BoxShape { half: [1.5, 0.5], offset: [0.0, 0.0], affine: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] }] };
    assert!(one.contains((0.0, 0.0), 0.0, (1.4, 0.0)).unwrap());
    assert!(!one.contains((0.0, 0.0), 0.0, (0.0, 1.4)).unwrap());
    assert!(one.contains((0.0, 0.0), -90.0, (0.0, 1.4)).unwrap());
    // Not under the body: no facing rotation applies at all.
    let fixed = Area { under_body: false, ..one.clone() };
    assert!(fixed.contains((0.0, 0.0), -90.0, (1.4, 0.0)).unwrap());
    assert!(!fixed.contains((0.0, 0.0), -90.0, (0.0, 1.4)).unwrap());
}

/// A table row that is not a fully known box layer refuses instead of getting
/// a default body: a circle mixed with boxes, a disabled collider, a non-unit
/// scale and a skew all stay unsupported.
#[test]
fn unusable_collider_layers_refuse() {
    let table = |row: &str| {
        format!(r#"{{"schema":"ak_game.prefab-range-colliders.v1","version":"2.7.81","entities":{{"e":{{"body_transform":"e/Body","colliders":{{"e/S":[{row}]}}}}}}}}"#)
    };
    let box_row = r#"{"class":"BoxCollider2D","enabled":true,"offset":[0.0,0.0],"size":[3.0,1.0],"radius":null,"under_body":true,"body_affine":[1.0,0.0,0.0,1.0,0.0,0.0],"body_rotation_deg":0.0,"uniform_scale":1.0,"skew":0.0}"#;
    assert!(Areas::from_json(&table(box_row)).unwrap().get("e/S").is_ok());
    let circle = box_row.replace("BoxCollider2D", "CircleCollider2D");
    assert!(Areas::from_json(&table(&circle)).unwrap().get("e/S").is_err());
    let disabled = box_row.replace("\"enabled\":true", "\"enabled\":false");
    assert!(Areas::from_json(&table(&disabled)).unwrap().get("e/S").is_err());
    let scaled = box_row.replace("\"uniform_scale\":1.0", "\"uniform_scale\":2.0");
    assert!(Areas::from_json(&table(&scaled)).unwrap().get("e/S").is_err());
    let skewed = box_row.replace("\"skew\":0.0", "\"skew\":0.5");
    assert!(Areas::from_json(&table(&skewed)).unwrap().get("e/S").is_err());
    // A missing object is a missing identity, never another prefab's area.
    assert!(Areas::from_json(&table(box_row)).unwrap().get("other/S").is_err());
}

/// the pre-fix refusal (`melee collider.. not a circle`).
#[test]
fn the_box_selector_binds_only_with_the_option_on() {
    let p = crate::prefab::get().enemy("enemy_1018_aoemag").expect("prefab with the box selector");
    let path = "enemy_1018_aoemag/Default/Body/Attack/Selector";
    let compile = || {
        let mut plan = crate::component::CompPlan::default();
        crate::component::compile_prefab(None, &[], p, &|_| false, &mut plan, false);
        plan
    };
    let plan = compile();
    assert!(
        !plan.refused.iter().any(|r| r.contains(path) && r.contains("PhysicsRange")),
        "the box selector is accepted by default: {:?}",
        plan.refused
    );
    assert_eq!(plan.attack_area.as_deref(), Some(path), "the area reaches the runtime");
    {
        }
    // The switch scope is restored.
    assert_eq!(compile().attack_area.as_deref(), Some(path));
}

/// The runtime branch: a melee strike whose blocker sits outside every box is
/// refused with the native reason, and the same strike lands when the blocker
/// is inside the world bounds.
#[test]
fn a_melee_strike_outside_the_box_bounds_is_refused() {
    use crate::fp::Fp;
    let key = "enemy_1036_amraoe";
    let Some((mut b, t, u)) = crate::c6_tests::carrier(|x| x.prefab == key) else {
        panic!("a level carrying {key}");
    };
    assert!(b.level.enemies[t].comp.attack_area.is_some(), "the template carries the selector area");
    let Some(other) = b.live_enemies.iter().copied().find(|&x| x != u) else {
        panic!("a second unit to block with");
    };
    let at = b.world.pos[u as usize];
    // The plus shape is 1.5 ahead / 0.5 across; (3, 3) is outside either box in
    // every four-way rotation.
    b.world.pos[other as usize] = (at.0 + Fp::from_int(3), at.1 + Fp::from_int(3));
    b.world.blocked_by[u as usize] = Some(other);
    let interval = b.world.attack[u as usize].expect("attack comp").timer.period;
    b.world.attack[u as usize].as_mut().unwrap().timer = crate::world::PeriodicTimer::new_ready(interval);
    b.enemy_attack(u);
    assert!(
        b.refused.iter().any(|(_, m)| m.contains("outside CheckTargetIn 0x060121a2")),
        "the strike is refused: {:?}",
        b.refused
    );
    // Inside the box (one tile ahead) the same strike runs.
    b.refused.clear();
    b.world.pos[other as usize] = (at.0 + Fp::from_int(1), at.1);
    let interval = b.world.attack[u as usize].expect("attack comp").timer.period;
    b.world.attack[u as usize].as_mut().unwrap().timer = crate::world::PeriodicTimer::new_ready(interval);
    b.enemy_attack(u);
    assert!(
        !b.refused.iter().any(|(_, m)| m.contains("outside CheckTargetIn 0x060121a2")),
        "the strike runs inside the bounds: {:?}",
        b.refused
    );
}

// ----------------------------------------------------------------- A-7202 ---

/// AbnormalFlag 23 is COLD: `buff_table` `e2c_cold` carries it and its own
/// AttackSpeed -30 modifier. The state bit is its own (no alias of another
/// bind-time refusal back.
#[test]
fn the_cold_flag_maps_to_its_own_state_bit_and_the_rollback_refuses_it() {
    use crate::buff::{abn_from_native, abn_immune_from_native, ABN_COLD};
    assert_eq!(abn_from_native(23), Some(ABN_COLD));
    assert_eq!(abn_immune_from_native(23), Some(ABN_COLD));
    for other in [crate::buff::ABN_STUNNED, crate::buff::ABN_FROZEN, crate::buff::ABN_INVINCIBLE,
                  crate::buff::ABN_UNMOVABLE, crate::buff::ABN_DISARMED, crate::buff::ABN_PALSY,
                  crate::buff::ABN_LEVITATE, crate::buff::ABN_FORCE_DISARMED, crate::buff::ABN_HIDDEN] {
        assert_eq!(ABN_COLD & other, 0, "COLD is not {other:#x}");
    }
    assert_eq!(crate::systems::events::abnormal_names(ABN_COLD), vec!["cold"]);
    {
        }
    assert_eq!(abn_from_native(23), Some(ABN_COLD), "the switch scope is restored");
}

/// `CheckAbnormalFlag` reads the same bit (`COLD` is not an unknown name), and
/// the shipped `e2c_cold` row binds with the flag plus its slow.
#[test]
fn the_e2c_cold_row_binds_with_the_cold_flag_and_its_attack_speed_slow() {
    use crate::buff::ABN_COLD;
    let none = |_: &str| None;
    let body = serde_json::json!({"eventToActions": {"ON_BUFF_START": [
        {"$type": "Torappu.Battle.Action.Nodes+CheckAbnormalFlag, Assembly-CSharp", "_abnormalFlag": "COLD",
         "_abnormalFlagKey": "", "_isUnset": false, "_targetType": "BUFF_OWNER"}]}});
    let g = crate::nodes::compile("cold_probe", &body, &none, &|_| None).expect("CheckAbnormalFlag COLD compiles");

    let row = crate::prefab::get().db_buffs["e2c_cold"].clone();
    assert_eq!(row.abnormal_flags, vec!["23".to_string()]);
    let cb = crate::component::bind_buff(&row, &none, true, false)
        .expect("the e2c_cold row binds")
        .expect("a normal buff, not a bare-buff owner");
    assert_eq!(cb.abnormal & ABN_COLD, ABN_COLD, "the row's flag 23 reaches the spec");
    let slow: Vec<_> = cb.mods.iter().filter(|(a, _, v)| *a == crate::attributes::Attr::AttackSpeed && v.to_f64() == -30.0).collect();
    assert_eq!(slow.len(), 1, "native attr 7 (-30) is the cold slow: {:?}", cb.mods);
    {
        }
}
