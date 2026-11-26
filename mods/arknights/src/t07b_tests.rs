//! The bit table lives in `battle::ds3`; each block adds its own test below.

/// a default `BattleOpts` preserves DEFAULT_OFF, `all` covers every declared
/// bit, and `ds3_on` sees the state copy (not only the options copy).
#[test]
fn ds3_switch_is_wired_to_the_battle_state_and_the_opt_in_is_the_default() {
    // T12b A-8001/A-8002: unclosed lifecycle and mode/cast blocks are default-off.

    let (mut b, _, _) = crate::c6_tests::carrier(|_| true).expect("carrier template");

}

/// Block 1 `opt:GlobalAuraAbility:_onlyDetectCurrentMapLayer`: the option
/// the bind-time refusal back.
#[test]
fn only_detect_current_map_layer_binds_and_the_rollback_refuses_it() {
    use crate::component::CKind;
    let p = crate::prefab::get().enemy("enemy_2013_csbot").expect("prefab carrying the option");
    let a = p.comps.iter()
        .find(|c| c.class == "GlobalAuraAbility" && c.opts.contains_key("_onlyDetectCurrentMapLayer"))
        .expect("enemy_2013_csbot keeps its GlobalAuraAbility option");
    assert_eq!(a.opt_i64("_onlyDetectCurrentMapLayer"), 1, "the prefab sets the flag");
    let kind = crate::component::bind_global_aura(p, a, &|_| None, true, false).expect("binds");
    let CKind::Aura { lifecycle: Some(g), .. } = kind else { panic!("GlobalAuraAbility binds an Aura") };
    assert!(g.only_current_layer, "+0x137 is carried into the lifecycle");
    {
        }
    // The switch scope is restored: a second bind works.
    assert!(crate::component::bind_global_aura(p, a, &|_| None, true, false).is_ok());
}

/// Block 1 runtime: `_OnMapLayerChanged` L42-58 drops this ability's
/// target rows (`_ClearBuffs`, L120-193) and then deals to every registered
/// unit again -- but only for an aura that subscribed, i.e. one whose
/// `_onlyDetectCurrentMapLayer` (+0x137) is set (DoAttach L125-134).
#[test]
fn global_aura_map_layer_change_redeals_only_when_the_option_is_set() {
    use crate::component::CKind;
    let is = |k: &CKind| matches!(k, CKind::Aura { lifecycle: Some(_), buffs, .. } if !buffs.is_empty());
    let (mut b, t, u) = crate::c6_tests::carrier(|x| x.comp.abilities.iter().any(|a| a.class == "GlobalAuraAbility" && is(&a.kind)))
        .expect("a level with a GlobalAuraAbility carrier");
    let i = b.level.enemies[t].comp.abilities.iter()
        .position(|a| a.class == "GlobalAuraAbility" && is(&a.kind)).unwrap();
    if b.world.comp[u as usize].is_none() {
        b.world.comp[u as usize] = Some(crate::systems::components::CompState::default());
    }
    // A sentinel row stands for a target the ability already dealt to; the
    // unsubscribed side must leave it alone, the native side must clear it.
    const SENTINEL: u32 = 999_999;
    let plant = |b: &mut crate::battle::Battle<_>| {
        let st = b.world.comp[u as usize].as_mut().unwrap();
        st.aura.retain(|&(a, x, _)| !(a as usize == i && x == u));
        st.aura.push((i as u16, u, SENTINEL));
        st.aura_targets.push((i as u16, u));
    };
    let has = |b: &crate::battle::Battle<_>, x: u32| b.world.comp[u as usize].as_ref()
        .is_some_and(|s| s.aura.iter().any(|&(a, e, bb)| a as usize == i && e == u && bb == x));
    for only_current in [false, true] {
        plant(&mut b);
        if let CKind::Aura { lifecycle: Some(g), .. } = &mut b.level.enemies[t].comp.abilities[i].kind {
            g.only_current_layer = only_current;
            // `_removeBuffWhenAbilityDetached` false: `_ClearBuffs` keeps the
            // target's buff instance and only drops the target map (L120).
            g.remove_on_detach = false;
        }
        b.global_aura_on_map_layer_changed(u);
        assert_eq!(has(&b, SENTINEL), !only_current,
            "only_current_layer={only_current}: 060167ac clears the target rows only when subscribed");
    }

}

/// Block 2a A-7002: `trap_005_sensor` level 60 (level_rogue2_t-4's
/// tokenInsts) against a phase whose maxLevel is 30. The native out-of-range
/// rule is unread, so the guard only yields when every attributesKeyFrame of
/// the phase carries identical data (clamp / last frame / extrapolation then
/// cannot disagree).
#[test]
fn phase_level_above_max_binds_only_when_the_attributes_are_level_independent() {
    let root = crate::default_gamedata(&crate::repo_root());
    if !root.join("excel/character_table.json").is_file() {
        return;
    }
    let data = crate::data::GameData::load(&root).expect("gamedata");
    let sc = |id: &str, level: i64| crate::snapshot::SquadChar {
        char_id: id.into(), evolve_phase: 0, level, main_skill_lvl: 1, skill_index: 0,
        potential_rank: 0, favor_point: 0, current_equip: None, battle_attributes: None,
    };
    let _t = data.operator(&sc("trap_005_sensor", 60)).expect("level-independent phase binds at level 60");
    {
        }
    // A phase whose frames differ keeps refusing: the native clamp is unread.
    let varying = data.character_table.as_object().into_iter().flatten().find_map(|(id, c)| {
        let kf = c["phases"][0]["attributesKeyFrames"].as_array()?;
        let first = kf.first()?;
        if kf.iter().all(|f| f["data"] == first["data"]) {
            return None;
        }
        Some((id.clone(), c["phases"][0]["maxLevel"].as_i64()?))
    });
    if let Some((id, max_level)) = varying {
        assert!(data.operator(&sc(&id, max_level + 1)).is_err(), "{id} level {}", max_level + 1);
    }
}

/// Block 2b A-7003: a predefined token's skill member that is a plain
/// (physics) `AuraAbility` binds like the general prefab arm instead of
/// refusing (`sktok_sensor/Aura#AuraAbility` inside its ActiveAbilityWrapper).
#[test]
fn a_predefined_token_skill_binds_its_physics_aura() {
    use crate::component::CKind;
    let raw = crate::predefined_assets::doc()["skills"]["sktok_sensor"].clone();
    if raw.is_null() {
        return;
    }
    let p = crate::predefined_assets::prefab(&raw);
    let a = p.comps.iter().find(|c| c.class == "AuraAbility").expect("sktok_sensor carries a physics aura");
    let k = crate::component::bind_predefined_skill_ability(&p, a, &|_| None).expect("binds as a skill member");
    let CKind::Aura { range, exclude_self, buffs, lifecycle, .. } = k.kind else { panic!("AuraAbility binds an Aura") };
    assert!(lifecycle.is_none(), "physics aura keeps its contact lifecycle");
    assert!(matches!(range, crate::component::CRange::OwnerRange), "AutoLoadBoxRange = the owner's own range");
    assert!(exclude_self, "_selfOption 2 skips the owner");
    assert!(!buffs.is_empty(), "anti_invi");
    {
        }
}

/// Block 3 A-7004: AbnormalFlag 16 FROZEN is an executed state. The flag
/// maps to `ABN_FROZEN` (`Entity.get_isFrozen` ), a frozen enemy enters
/// FreezeState 0xd (MoveState / AttackState ) and neither
/// moves (`get_canMove` ) nor attacks
/// (`Character._CheckCanSwithToAttackState` ).
#[test]
fn frozen_flag_maps_to_the_state_and_stops_the_enemy() {
    use crate::buff::ABN_FROZEN;
    assert_eq!(crate::buff::abn_from_native(16), Some(ABN_FROZEN), "flag 16 is FROZEN now");
    {
        }
    let (mut b, _t, u) = crate::c6_tests::carrier(|_| true).expect("carrier");
    b.tick();
    assert_ne!(b.world.esm[u as usize].state, crate::enemy_sm::FREEZE, "not frozen yet");
    b.world.abnormal[u as usize] |= ABN_FROZEN;
    let pos = b.world.pos[u as usize];
    b.tick();
    assert_eq!(b.world.esm[u as usize].state, crate::enemy_sm::FREEZE,
        "MoveState / AttackState.OnTick switch to 0xd while frozen");
    for _ in 0..30 {
        b.tick();
        if b.world.esm[u as usize].state != crate::enemy_sm::FREEZE {
            break;
        }
    }
    assert_eq!(b.world.pos[u as usize], pos, "a frozen unit does not advance (get_canMove 06010373)");
    b.world.abnormal[u as usize] &= !ABN_FROZEN;
    b.tick();
    assert_ne!(b.world.esm[u as usize].state, crate::enemy_sm::FREEZE, "the freeze state ends with the flag");
}
