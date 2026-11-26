use super::*;
fn board(values: &[(&str, f32)]) -> BTreeMap<String, f32> {
    values.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}
fn field() -> Battle<crate::event::NullSink> {
    let mut b = Battle::new(
        crate::c10e_tests::data().unwrap(),
        &crate::c13_tests::basic(),
        crate::event::NullSink,
        false,
    )
    .unwrap();
    b.deploy_queue.clear();
    b
}
#[test]
fn native_fields_combine_as_bits_and_bools_after_single_pc_conversion() {
    let a = Options::from_blackboard(&board(&[
        ("buildable_type", 1.),
        ("advanced_buildable_mask", 2.),
        ("ignore_respawning_state", 1.),
        ("exclude_no_target_tile", 1.),
    ]));
    let b = Options::from_blackboard(&board(&[
        ("buildable_type", 2.),
        ("advanced_buildable_mask", 4.),
        ("dont_occupy_max_deploy_cnt", 1.),
        ("manually_buildable_type", -0.25),
        ("dynamic_build_condition_mask", 2147483648.),
    ]));
    let mut c = a;
    c.combine(b);
    assert_eq!(
        (c.extra_build.buildable_type, c.extra_build.advanced_mask),
        (3, 6)
    );
    assert_eq!(c.extra_build.manually_type, -1);
    assert_eq!(c.extra_build.dynamic_mask, i32::MIN);
    assert!(c.ignore_respawning && c.dont_occupy_max_deploy && c.extra_build.exclude_no_target);
    assert!(c.permits_state(3));
    assert!(!c.permits_state(2));
    c.not_valid_to_build = true;
    assert!(!c.permits_state(1));
}
#[test]
fn original_card_state_and_next_spawn_snapshot_use_shared_properties() {
    let mut b = field();
    b.reset_card_respawn(0, Fp::from_int(12)).unwrap();
    assert!(!b.card_ready(0));
    let handle = b
        .add_native_card_buff_from_board(
            0,
            &board(&[
                ("ignore_respawning_state", 1.),
                ("dont_occupy_deploy_cnt", 1.),
                ("buildable_type", 2.),
            ]),
            false,
            Life::UntilNextSpawn,
            Some("shared".into()),
            None,
            None,
        )
        .unwrap();
    assert!(b.card_ready(0));
    assert!(b.act44_card_slotless(0));
    let options = b.native_card_misc(0).unwrap();
    let uid = b
        .try_deploy_squad_unit(
            0,
            crate::data::Cell { row: 0, col: 0 },
            crate::snapshot::Direction::Right,
            0,
        )
        .unwrap();
    assert_eq!(b.native_character_card_misc(uid).unwrap(), options);
    assert_eq!(b.deployed, 0);
    assert!(!b.native_card_misc_live_ids(0).unwrap().contains(&handle.id));
    assert_eq!(b.native_card_misc(0).unwrap(), Options::default());
    assert!(!b.act44_card_slotless(0));
    assert!(b.withdraw_node(uid, false, true, false));
    assert_eq!(b.deployed, 0);
}
#[test]
fn different_owner_handles_and_key_removal_do_not_remove_a_peer() {
    let mut b = field();
    let a = b
        .add_native_card_buff_from_board(
            0,
            &board(&[("ignore_respawning_state", 1.)]),
            false,
            Life::AllTheTime,
            Some("same".into()),
            Some(100),
            None,
        )
        .unwrap();
    let z = b
        .add_native_card_buff_from_board(
            0,
            &board(&[("not_valid_to_build", 1.)]),
            false,
            Life::AllTheTime,
            Some("same".into()),
            Some(200),
            None,
        )
        .unwrap();
    let peer = b
        .add_native_card_buff_from_board(
            1,
            &board(&[("ignore_respawning_state", 1.)]),
            false,
            Life::AllTheTime,
            Some("same".into()),
            Some(100),
            None,
        )
        .unwrap();
    b.finish_native_card_buffs_by_key("same", Some(0)).unwrap();
    assert!(b.native_card_misc_live_ids(0).unwrap().is_empty());
    assert!(b.remove_native_card_buff(0, a.id).is_err());
    assert!(b.remove_native_card_buff(0, z.id).is_err());
    assert_eq!(b.native_card_misc_live_ids(1).unwrap(), vec![peer.id]);
    assert!(b.native_card_misc(1).unwrap().ignore_respawning);
    assert!(b.card_ready(0));
}
#[test]
fn source_factory_period_passes_clamp_and_flags_are_shared_and_restore_on_expiry() {
    let mut b = field();
    let base = b.cards[0].native.unwrap().new_respawn_period;
    let h = b
        .add_native_card_buff_from_board(
            0,
            &board(&[
                ("respawn_time", -0.25),
                ("min_respawn_time", 9.),
                ("max_respawn_time", 10.),
                ("not_add_respawn_cost_cnt", 0.),
                ("value", -3.),
            ]),
            true,
            Life::UntilNextSpawn,
            None,
            None,
            None,
        )
        .unwrap();
    let expected = b.native_card_runtime_period(0, base).unwrap();
    assert!(expected <= Fp::from_int(10));
    assert!(!b.cards[0].native.unwrap().add_cost_count);
    b.remove_native_card_buff(0, h.id).unwrap();
    assert!(b.cards[0].native.unwrap().add_cost_count);
    assert_eq!(b.cards[0].native.unwrap().new_respawn_period, base);
    let h = b
        .add_native_card_buff_from_board(
            0,
            &board(&[("respawn_disabled", 0.)]),
            false,
            Life::AllTheTime,
            None,
            None,
            None,
        )
        .unwrap();
    assert!(
        b.cards[0].respawn_disabled,
        "original ContainsKey branch ignores the zero value"
    );
    b.remove_native_card_buff(0, h.id).unwrap();
    assert!(!b.cards[0].respawn_disabled);
}
#[test]
fn immediate_and_limited_modifiers_follow_original_update_and_tick_boundaries() {
    let mut b = field();
    b.add_native_card_buff_from_board(
        0,
        &board(&[("not_valid_to_build", 1.)]),
        false,
        Life::Immediately,
        None,
        None,
        None,
    )
    .unwrap();
    assert!(b.native_card_misc(0).unwrap().not_valid_to_build);
    assert!(b.native_card_misc_live_ids(0).unwrap().is_empty());
    b.native_card_buffs_tick().unwrap();
    assert!(
        b.native_card_misc(0).unwrap().not_valid_to_build,
        "life4 raw removal does not trigger another update next tick"
    );
    b.add_native_card_buff_from_board(0, &board(&[]), false, Life::AllTheTime, None, None, None)
        .unwrap();
    assert!(b.card_ready(0));
    b.dt = Fp::from_f32(0.25);
    let limited = b
        .add_native_card_buff_from_board(
            0,
            &board(&[("ignore_respawning_state", 1.)]),
            false,
            Life::Limited,
            None,
            None,
            None,
        )
        .unwrap();
    b.native_card_buffs_tick().unwrap();
    assert!(
        b.native_card_misc(0).unwrap().ignore_respawning,
        "LIMITED ctor has remaining=-1 until a real setter"
    );
    b.set_native_card_buff_remaining_time(0, limited.id, Fp::from_f32(0.5))
        .unwrap();
    b.native_card_buffs_tick().unwrap();
    assert!(b.native_card_misc(0).unwrap().ignore_respawning);
    b.native_card_buffs_tick().unwrap();
    assert!(!b.native_card_misc(0).unwrap().ignore_respawning);
}
fn source_buff(b: &mut Battle<crate::event::NullSink>, owner: Uid) -> BuffUid {
    let mut spec = crate::buff::BuffSpec::simple(
        "native_misc_owner",
        crate::buff::SourceKind::Talent,
        None,
        vec![],
    );
    spec.max_stack = 2;
    spec.trigger_actions_known_empty = true;
    spec.native_ability_events_empty = true;
    let spec = b.buffs.register(spec);
    b.add_buff(spec, owner, Some(owner)).unwrap()
}
#[test]
fn native_hold_owner_survives_mark_finish_and_expires_after_container_cleanup() {
    let mut b = field();
    let u = b.deploy_squad_unit(
        0,
        crate::data::Cell { row: 0, col: 0 },
        crate::snapshot::Direction::Right,
        0,
    );
    let owner = source_buff(&mut b, u);
    b.add_native_card_buff_from_board(
        0,
        &board(&[("not_valid_to_build", 1.)]),
        false,
        Life::HoldByBuff,
        Some("held".into()),
        Some(u),
        Some(owner),
    )
    .unwrap();
    b.remove_buff(owner, "source_owner_finished");
    b.native_card_buffs_tick().unwrap();
    assert!(
        b.native_card_misc(0).unwrap().not_valid_to_build,
        "MarkFinish has not recycled the source ObjectPtr"
    );
    b.flush_finished_buff_native(owner);
    b.native_card_buffs_tick().unwrap();
    assert!(b.native_card_misc(0).unwrap().not_valid_to_build);
    b.add_native_card_buff_from_board(0, &board(&[]), false, Life::AllTheTime, None, None, None)
        .unwrap();
    assert!(!b.native_card_misc(0).unwrap().not_valid_to_build);
}
#[test]
fn native_sync_spawn_decrements_actual_source_buff_and_mixed_key_entries_are_not_replayed() {
    let mut b = field();
    let u = b.deploy_squad_unit(
        0,
        crate::data::Cell { row: 0, col: 0 },
        crate::snapshot::Direction::Right,
        0,
    );
    let owner = source_buff(&mut b, u);
    b.buffs.insts[owner as usize].stack = 2;
    b.add_native_card_buff_from_board(
        0,
        &board(&[("not_valid_to_build", 1.)]),
        false,
        Life::UntilNextSpawnSyncWithBuff,
        Some("sync".into()),
        Some(u),
        Some(owner),
    )
    .unwrap();
    b.native_card_buffs_on_spawned(0).unwrap();
    assert_eq!(b.buffs.insts[owner as usize].stack, 1);
    assert!(!b.buffs.insts[owner as usize].finished);
    b.native_card_buffs_on_spawned(0).unwrap();
    assert!(b.buffs.insts[owner as usize].finished);
    b.flush_finished_buff_native(owner);
    b.native_card_refresh_runtime_options(0).unwrap();
    assert!(b.native_card_misc_live_ids(0).unwrap().is_empty());
    b.add_native_card_buff_from_board(
        0,
        &board(&[("value", -2.)]),
        false,
        Life::UntilNextSpawn,
        Some("peer".into()),
        None,
        None,
    )
    .unwrap();
    b.add_native_card_buff_from_board(
        0,
        &board(&[("not_valid_to_build", 1.)]),
        false,
        Life::UntilNextSpawnDeckTriggerOnce,
        Some("peer".into()),
        None,
        None,
    )
    .unwrap();
    b.native_card_buffs_on_spawned(0).unwrap();
    assert!(b.native_card_misc_live_ids(0).unwrap().is_empty());
}
#[test]
fn source_available_and_token_capacity_do_not_use_single_on_field_proxy() {
    let mut b = Battle::new(
        crate::c10e_tests::data().unwrap(),
        &crate::c13_tests::level_snap("Obt/Roguelike/RO6/level_rogue6_c-2", "rogue_6"),
        crate::event::NullSink,
        false,
    )
    .unwrap();
    let ti = b
        .ops
        .iter()
        .position(|t| t.char_id == "trap_001_crate")
        .unwrap();
    b.cards[ti].spawned = b.cards[ti].native.unwrap().max_deploy.unwrap().into();
    b.cards[ti].on_field = Some(0);
    assert!(!b.native_card_misc_ready(ti).unwrap());
    b.add_native_card_buff_from_board(
        ti,
        &board(&[("dont_occupy_max_deploy_cnt", 1.)]),
        false,
        Life::AllTheTime,
        None,
        None,
        None,
    )
    .unwrap();
    assert!(
        b.native_card_misc_ready(ti).unwrap(),
        "native TokenCard cap bypass and Card.state are authoritative"
    );
}

#[test]
fn actual_remaining_modifiers_replay_on_real_update_and_factory_chooses_one_branch() {
    let mut b = field();
    b.reset_card_respawn(0, Fp::from_int(10)).unwrap();
    let half = b
        .add_native_card_buff_from_board(
            0,
            &board(&[("remaining_respawn_time", 0.5)]),
            true,
            Life::AllTheTime,
            None,
            None,
            None,
        )
        .unwrap();
    assert_eq!(b.cards[0].respawn_timer.unwrap().remaining, Fp::from_int(5));
    let other = b
        .add_native_card_buff_from_board(
            0,
            &board(&[("ignore_respawning_state", 1.)]),
            false,
            Life::AllTheTime,
            None,
            None,
            None,
        )
        .unwrap();
    assert_eq!(
        b.cards[0].respawn_timer.unwrap().remaining,
        Fp::from_f32(2.5)
    );
    b.remove_native_card_buff(0, other.id).unwrap();
    assert_eq!(
        b.cards[0].respawn_timer.unwrap().remaining,
        Fp::from_f32(1.25)
    );
    b.remove_native_card_buff(0, half.id).unwrap();
    b.add_native_card_buff_from_board(
        0,
        &board(&[
            ("remaining_respawn_time", 0.5),
            ("respawn_time_max_mult", 100.),
        ]),
        true,
        Life::Immediately,
        None,
        None,
        None,
    )
    .unwrap();
    assert_eq!(
        b.cards[0].respawn_timer.unwrap().remaining,
        Fp::from_f32(0.625),
        "718ec0 returns immediately for remaining key, excluding maxMult"
    );
}
#[test]
fn native_update_uses_current_card_attributes_and_pc_max_mult_wrap() {
    let mut b = field();
    b.reset_card_respawn(0, Fp::from_int(100)).unwrap();
    b.ops[0].respawn_time_data = Some(20);
    b.add_native_card_buff_from_board(
        0,
        &board(&[("respawn_time_max_mult", 0.25)]),
        false,
        Life::Immediately,
        None,
        None,
        None,
    )
    .unwrap();
    assert_eq!(
        b.cards[0].native.unwrap().new_respawn_period,
        Fp::from_int(20)
    );
    assert_eq!(
        b.cards[0].respawn_timer.unwrap().remaining,
        Fp::from_int(95),
        "PC long-FP wrap means period*v, never period*(1+v)"
    );
    b.ops[0].respawn_time_data = Some(40);
    b.add_native_card_buff_from_board(0, &board(&[]), false, Life::AllTheTime, None, None, None)
        .unwrap();
    assert_eq!(
        b.cards[0].native.unwrap().new_respawn_period,
        Fp::from_int(40)
    );
}
#[test]
fn native_limited_expiry_follows_timer_and_predefined_character_flag_has_no_deck_requirement() {
    let mut b = field();
    b.dt = Fp::from_f32(0.25);
    b.reset_card_respawn(0, Fp::from_int(2)).unwrap();
    let h = b
        .add_native_card_buff_from_board(
            0,
            &board(&[("respawn_stopped", 0.)]),
            false,
            Life::Limited,
            None,
            None,
            None,
        )
        .unwrap();
    b.set_native_card_buff_remaining_time(0, h.id, Fp::from_f32(0.25))
        .unwrap();
    b.native_card_respawn_tick();
    assert_eq!(b.cards[0].respawn_timer.unwrap().remaining, Fp::from_int(2));
    assert!(!b.cards[0].respawn_timer_stopped);
    b.native_card_respawn_tick();
    assert_eq!(
        b.cards[0].respawn_timer.unwrap().remaining,
        Fp::from_f32(1.75)
    );
    let mut p = Battle::new(
        crate::c10e_tests::data().unwrap(),
        &crate::c13_tests::level_snap("Obt/Roguelike/RO6/level_rogue6_2-1", "rogue_6"),
        crate::event::NullSink,
        false,
    )
    .unwrap();
    let u = p
        .world
        .op
        .iter()
        .enumerate()
        .find(|(_, op)| op.is_some())
        .unwrap()
        .0 as Uid;
    let count = p.deployed;
    p.native_set_character_dont_occupy(u, true).unwrap();
    p.native_set_character_dont_occupy(u, false).unwrap();
    assert_eq!(p.deployed, count);
}

#[test]
fn native_finish_key_accepts_null_and_updates_selected_nonmatching_cards() {
    let mut b = field();
    b.add_native_card_buff_from_board(
        0,
        &board(&[]),
        false,
        Life::UntilNextSpawnDeckTriggerOnce,
        None,
        None,
        None,
    )
    .unwrap();
    b.add_native_card_buff_from_board(1, &board(&[]), false, Life::AllTheTime, None, None, None)
        .unwrap();
    b.native_card_buffs_on_spawned(0).unwrap();
    assert!(b.native_card_misc_live_ids(0).unwrap().is_empty());
    assert!(b.native_card_misc_live_ids(1).unwrap().is_empty());
    b.reset_card_respawn(1, Fp::from_int(8)).unwrap();
    b.add_native_card_buff_from_board(
        1,
        &board(&[("remaining_respawn_time", 0.5)]),
        true,
        Life::AllTheTime,
        Some("remaining".into()),
        None,
        None,
    )
    .unwrap();
    assert_eq!(
        b.cards[1].respawn_timer.as_ref().unwrap().remaining,
        Fp::from_int(4)
    );
    b.finish_native_card_buffs_by_key("nonmatching", Some(1))
        .unwrap();
    assert_eq!(
        b.cards[1].respawn_timer.as_ref().unwrap().remaining,
        Fp::from_int(2)
    );
}

#[test]
fn native_remaining_modifier_uses_periodic_timer_ready_epsilon() {
    let mut b = field();
    b.reset_card_respawn(0, Fp::from_int(8)).unwrap();
    b.cards[0].respawn_timer.as_mut().unwrap().remaining = Fp::from_raw(42_949);
    b.add_native_card_buff_from_board(
        0,
        &board(&[("remaining_respawn_time", 1.)]),
        false,
        Life::AllTheTime,
        None,
        None,
        None,
    )
    .unwrap();
    assert_eq!(
        b.cards[0].respawn_timer.as_ref().unwrap().remaining,
        Fp::from_raw(42_949)
    );
    b.cards[0].respawn_timer.as_mut().unwrap().remaining = Fp::from_raw(42_950);
    b.native_card_refresh_runtime_options(0).unwrap();
    assert_eq!(
        b.cards[0].respawn_timer.as_ref().unwrap().remaining,
        Fp::ZERO
    );
}
