use crate::{
    attributes::{Attr, AttrSet, N_ATTR},
    battle::Battle,
    component::CKind,
    data::{GameData, Level},
    event::{NullSink, Side},
    fp::Fp,
    snapshot::Snapshot,
    world::{EnemyComp, Uid},
};
fn data() -> &'static GameData {
    static D: std::sync::OnceLock<GameData> = std::sync::OnceLock::new();
    D.get_or_init(|| GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap())
}
fn basic() -> Snapshot {
    Snapshot::from_json(include_str!(
        "../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
    ))
    .unwrap()
}
fn member(key: &str) -> crate::data::EnemyTemplate {
    let scope: serde_json::Value = serde_json::from_str(include_str!(
        "../../ak_game/fixtures/text_enemy_reborn_lifecycle_members.json"
    ))
    .unwrap();
    let row = scope["component_objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["enemy"] == key)
        .unwrap();
    let mut snapshot = basic();
    snapshot.level_id = row["level"].as_str().unwrap().into();
    Level::load(data(), &snapshot)
        .unwrap()
        .enemies
        .into_iter()
        .find(|t| t.prefab == key)
        .unwrap()
}
fn field(key: &str) -> (Battle<NullSink>, Uid) {
    let t = member(key);
    let mut b = Battle::new(data(), &basic(), NullSink, false).unwrap();
    b.level.enemies = vec![t];
    b.register_comp_specs();
    let owner = unit(&mut b, 0);
    b.comp_on_spawn(owner);
    (b, owner)
}
fn unit(b: &mut Battle<NullSink>, template: u16) -> Uid {
    let mut raw = [Fp::ZERO; N_ATTR];
    for (a, v) in [
        (Attr::MaxHp, 1000),
        (Attr::Atk, 100),
        (Attr::AttackSpeed, 100),
        (Attr::BaseAttackTime, 2),
    ] {
        raw[a.idx()] = Fp::from_int(v);
    }
    let cell = (0..b.level.height)
        .flat_map(|row| (0..b.level.width).map(move |col| crate::data::Cell { row, col }))
        .find(|&cell| b.level.tile(cell).is_some_and(|t| t.walkable()))
        .unwrap();
    let uid = b.world.spawn(
        Side::Enemy,
        1,
        crate::route::centre(cell),
        AttrSet::new(raw),
    );
    b.buffs.ensure_owner(uid);
    b.world.unit_meta[uid as usize].category = 1;
    b.world.unit_meta[uid as usize].native_kind = "Enemy".into();
    b.world.unit_meta[uid as usize].id = b.level.enemies[template as usize].key.clone();
    b.world.unit_meta[uid as usize].filter_tags =
        b.level.enemies[template as usize].filter_tags.clone();
    b.world.motion[uid as usize].current_tile = Some(cell);
    b.world.attack[uid as usize] = Some(crate::world::Attack {
        timer: crate::world::PeriodicTimer::new_ready(Fp::from_int(2)),
        damage_type: crate::data::DamageType::Physical,
        penetrate_ratio: Fp::ZERO,
        penetrate_fixed: Fp::ZERO,
    });
    b.world.enemy[uid as usize] = Some(EnemyComp {
        template,
        block_cost: 1,
        apply_way: 0,
        range_radius: Fp::ONE,
        life_point_reduce: 1,
        flying: false,
        unblockable: false,
        unharmful: false,
        always_count_as_killed: false,
    });
    b.live_enemies.push(uid);
    b.sched.wave_live += 1;
    uid
}
fn step(b: &mut Battle<NullSink>, owner: Uid) {
    b.frame += 1;
    b.play_time += b.dt;
    if b.reborning(owner) {
        b.comp_reborn_tick(owner);
    } else {
        b.tick_buffs(owner);
        b.flush_finished_buffs_native(owner);
    }
}
fn finish(b: &mut Battle<NullSink>, owner: Uid, limit: f64) {
    let until = b.play_time + Fp::from_data(limit);
    while b.reborning(owner) && b.play_time < until {
        step(b, owner);
    }
    assert!(!b.reborning(owner), "timed reborn ended: {:?}", b.refused);
}
fn buff(b: &mut Battle<NullSink>, owner: Uid, key: &str) -> u32 {
    let mut s =
        crate::buff::BuffSpec::simple(key, crate::buff::SourceKind::EnemyTalent, None, vec![]);
    s.trigger_actions_known_empty = true;
    s.native_ability_events_empty = true;
    let s = b.buffs.register(s);
    b.add_buff(s, owner, Some(owner)).unwrap()
}

#[test]
// TEXT RebornTalent _maxRespawnCnt "首次死亡后重生，重生后攻击力提升"
fn lethal_hit_waits_once_then_restores_hp_mode_and_vulnerability() {
    for (key, duration, mode, ratio) in [
        ("enemy_1505_frstar", 5., 0, 1.),
        ("enemy_1510_frstar2", 10., 1, 1.),
        ("enemy_1516_jakill", 4., 1, 1.),
        ("enemy_1517_xi", 5., 1, 1.),
        ("enemy_2007_flwitch", 6.6, 1, 1.),
    ] {
        let (mut b, u) = field(key);
        // Let the asset's initial spawn protection expire before the first
        // actual lethal hit; it is distinct from its post-rebirth protection.
        for _ in 0..3600 {
            if b.world.abnormal[u as usize] & crate::buff::ABN_INVINCIBLE == 0 {
                break;
            }
            step(&mut b, u);
        }
        assert_eq!(
            b.world.abnormal[u as usize] & crate::buff::ABN_INVINCIBLE,
            0,
            "{key}: spawn protection expires"
        );
        let blocker = b.world.spawn(
            Side::Ally,
            1,
            b.world.pos[u as usize],
            b.world.attrs[u as usize],
        );
        b.buffs.ensure_owner(blocker);
        b.world.blocker[blocker as usize] = Some(crate::world::Blocker {
            capacity: 1,
            used: 1,
        });
        b.world.blocked_by[u as usize] = Some(blocker);
        let pos = b.world.pos[u as usize];
        if let Some(fields) = crate::prefab::get()
            .enemy(key)
            .and_then(|p| p.move_controller(key))
            .transpose()
            .expect("enemy foot offset")
        {
            let mut steer = crate::steering::MoveState::reset(
                crate::steering::V2 {
                    x: pos.0.to_f64() as f32,
                    y: pos.1.to_f64() as f32,
                },
                fields,
            );
            steer.velocity = crate::steering::V2 { x: 1., y: 0. };
            b.world.steer[u as usize] = Some(steer);
        }
        let before = b.node_refusal_epoch;
        b.deal_buff_damage(u, u, Fp::from_int(2000), crate::data::DamageType::True);
        assert!(
            b.world.alive[u as usize] && b.reborning(u),
            "{key}: {:?}; alive={} hp={:?}; comp={:?}; kinds={:?}",
            b.refused,
            b.world.alive[u as usize],
            b.world.hp[u as usize],
            b.world.comp[u as usize],
            b.level.enemies[0]
                .comp
                .abilities
                .iter()
                .filter(|a| matches!(a.kind, CKind::Reborn { .. }))
                .collect::<Vec<_>>()
        );
        assert!(!b.live_enemies.contains(&u));
        // PC RebornState.OnEnterae75c0 registers a real Attributes modifier;
        // get_abnormalFlagMaskae89d0=0x128. Selection and native flag queries
        // must both see it, rather than only damage.rs rejecting the packet.
        let mask=crate::buff::ABN_BLOCK_FREE|crate::buff::ABN_INVINCIBLE|crate::buff::ABN_UNBALANCE_IMMUNE;
        assert_eq!(b.world.abnormal[u as usize]&mask,mask,"{key}: RebornState modifier projection");
        for flag in [3,5,8]{assert_eq!(b.native_buff_any_flag(u,&[flag]),Ok(true),"{key}: native flag {flag}");}
        // TEXT RebornTalent RebornState "重生": release real blocking capacity and hold position during the wait.
        assert!(b.world.blocked_by[u as usize].is_none());
        assert_eq!(b.world.blocker[blocker as usize].unwrap().used, 0);
        assert!(b.reborning_units.contains(&u));
        assert!(
            !b.comp_try_fake_death(u, None),
            "same stage cannot start twice"
        );
        let hp = b.world.hp[u as usize];
        b.deal_buff_damage(u, u, Fp::from_int(2000), crate::data::DamageType::True);
        assert_eq!(
            b.world.hp[u as usize], hp,
            "reborn state rejects another actual hit"
        );
        assert_eq!(b.world.comp[u as usize].as_ref().unwrap().reborn_cnt, 1);
        for _ in 0..((duration / b.dt.to_f64()).floor() as usize).saturating_sub(1) {
            step(&mut b, u);
        }
        assert!(b.reborning(u), "{key}: waits authored {duration} seconds");
        assert_eq!(b.world.pos[u as usize], pos);
        finish(&mut b, u, 1.);
        assert!(!b.reborn_state_modifiers.contains(&u),"{key}: OnExit removes this modifier before ordinary active Buffs");
        if let Some(steer) = &b.world.steer[u as usize] {
            assert_eq!(steer.velocity.x, 0.);
            assert_eq!(steer.velocity.y, 0.);
        }
        assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode, mode);
        assert_eq!(
            b.world.hp[u as usize],
            b.world.stats[u as usize].max_hp.mul(Fp::from_data(ratio)),
            "{key}"
        );
        if key == "enemy_2007_flwitch" {
            // TEXT enemy_2007_flwitch reborn.max_hp "重生": authored post-rebirth max_hp +50% and atk +90%.
            assert_eq!(b.world.stats[u as usize].max_hp, Fp::from_int(1500));
            assert!(
                (b.world.stats[u as usize].atk - Fp::from_int(190)).abs() < Fp::from_data(0.001)
            );
        }
        if matches!(key, "enemy_1505_frstar" | "enemy_1510_frstar2") {
            // TEXT enemy_1505_frstar reborn.atk "重生后攻击力提升": selected board +50%.
            assert_eq!(b.world.stats[u as usize].atk, Fp::from_int(150));
        }
        if key == "enemy_1517_xi" {
            // TEXT enemy_1517_xi reborn.atk "攻击力提升": selected board +5%.
            assert!(
                (b.world.stats[u as usize].atk - Fp::from_int(105)).abs() < Fp::from_data(0.001)
            );
        }
        assert_eq!(b.live_enemies.iter().filter(|&&x| x == u).count(), 1);
        assert_eq!(
            b.world.attack[u as usize].unwrap().timer.remaining,
            Fp::ZERO,
            "attack can resume"
        );
        // All authored post-reborn invulnerability is allowed to expire.
        for _ in 0..1000 {
            step(&mut b, u);
        }
        assert_eq!(
            b.world.abnormal[u as usize] & crate::buff::ABN_INVINCIBLE,
            0,
            "{key}"
        );
        b.deal_buff_damage(u, u, Fp::from_int(10000), crate::data::DamageType::True);
        assert!(!b.world.alive[u as usize], "{key}: second death is final");
        assert_eq!(b.node_refusal_epoch, before, "{key}: {:?}", b.refused);
    }
}

#[test]
// TEXT ManualTriggerRebornTalent Revive.interval "需要5次伤害击倒的怨恨的余烬，一段时间后重生"
fn prop_keeps_authored_marks_and_revives_through_its_real_listener() {
    for (key, mark, hp) in [
        ("enemy_1288_duskls", "", 5),
        ("enemy_1288_duskls_2", "enemy_duskls_mark", 5),
        ("enemy_1292_duskld_2", "enemy_duskld_mark", 10),
    ] {
        let (mut b, u) = field(key);
        let retained = (!mark.is_empty()).then(|| buff(&mut b, u, mark));
        if let Some(id) = retained {
            let i = b.level.enemies[0]
                .comp
                .abilities
                .iter()
                .position(|a| a.mode == Some(0) && matches!(a.kind, CKind::Reborn { .. }))
                .unwrap();
            b.world.comp[u as usize]
                .as_mut()
                .unwrap()
                .held
                .push((i as u16, id));
        }
        let removed = buff(&mut b, u, "text_nonretained");
        b.world.hp[u as usize] = Fp::ZERO;
        b.kill(u, None);
        finish(&mut b, u, 2.);
        assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode, 1);
        assert_eq!(
            b.world.attrs[u as usize].raw[Attr::MaxHp.idx()],
            Fp::from_int(hp)
        );
        assert!(b.buffs.insts[removed as usize].finished);
        if let Some(id) = retained {
            assert!(!b.buffs.insts[id as usize].finished);
        }
        let at = b.play_time;
        while b.play_time < at + Fp::from_data(9.5) {
            step(&mut b, u);
        }
        assert!(!b.reborning(u));
        assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode, 1);
        while !b.reborning(u) && b.play_time < at + Fp::from_data(10.5) {
            step(&mut b, u);
        }
        assert!(b.reborning(u), "actual periodic listener: {:?}", b.refused);
        assert!(
            !b.comp_manual_reborn(u, true),
            "manual repeat while in the same state is rejected"
        );
        assert_eq!(
            b.world.attrs[u as usize].raw[Attr::MaxHp.idx()],
            Fp::from_int(1000)
        );
        finish(&mut b, u, 2.);
        assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode, 0);
        assert_eq!(b.world.hp[u as usize], Fp::from_int(1000));
        assert!(!b
            .buffs
            .contains_enabled(u, "enemy_duskls_revive_listener", None));
        assert!(
            !b.comp_manual_reborn(u, true),
            "manual talent detached outside the prop mode"
        );
    }
}

#[test]
// TEXT PropLikeEnemy _specificModeIndex "需要5次伤害击倒的怨恨的余烬": the same class supplies the 10-hit guard variant.
fn prop_born_animation_then_counts_real_damage_packets_and_final_death_cancels_listener() {
    for (key, hits) in [
        ("enemy_1288_duskls", 5),
        ("enemy_1288_duskls_2", 5),
        ("enemy_1292_duskld_2", 10),
    ] {
        let (mut b, u) = field(key);
        b.world.hp[u as usize] = Fp::ZERO;
        b.kill(u, None);
        finish(&mut b, u, 2.);
        // The zero-delay anim_trigger still spells in the following normal
        // ability update, then its actual TriggerEnemySkill starts BornAnim.
        step(&mut b, u);
        b.enemy_casting_tick(u);
        // TEXT BornAnim _animKey "被击倒时暂时变为": the actual mode-one skill owns its temporary invulnerability.
        assert!(
            b.enemy_casting_held
                .casts
                .values()
                .any(|c| c.plan.path.ends_with("/BornAnim")),
            "{key}: real BornAnim cast; {:?}",
            b.refused
        );
        assert!(
            b.buffs.contains_enabled(u, "enemy_duskls_invincible", None)
                || b.buffs.contains_enabled(u, "enemy_duskld_invincible", None)
        );
        for _ in 0..90 {
            step(&mut b, u);
            b.enemy_casting_tick(u);
        }
        assert_eq!(
            b.world.abnormal[u as usize] & crate::buff::ABN_INVINCIBLE,
            0
        );
        for n in 1..=hits {
            b.deal_buff_damage(
                u,
                u,
                Fp::from_int(100000),
                if n % 2 == 0 {
                    crate::data::DamageType::Magical
                } else {
                    crate::data::DamageType::Physical
                },
            );
            assert_eq!(
                b.world.hp[u as usize],
                Fp::from_int(hits - n),
                "{key}: packet {n}"
            );
            assert_eq!(b.world.alive[u as usize], n < hits);
        }
        for _ in 0..400 {
            step(&mut b, u);
        }
        assert!(!b.world.alive[u as usize]);
        assert!(!b.reborning(u));
        assert!(!b.live_enemies.contains(&u));
    }
}

#[test]
// TEXT RebornTalent _useAbilityToHandle "首次被击倒时坠落为一块防御力极高的残骸"
fn named_death_handle_is_real_and_destroy_does_not_resurrect() {
    for key in [
        "enemy_10151_nspace",
        "enemy_10151_nspace_2",
        "enemy_1539_reid",
    ] {
        let (mut b, u) = field(key);
        b.world.hp[u as usize] = Fp::ZERO;
        b.kill(u, None);
        assert!(b.reborning(u), "{key}: {:?}", b.refused);
        assert!(
            b.enemy_casting_held
                .casts
                .keys()
                .any(|(owner, _)| *owner == u),
            "{key}: actual named cast"
        );
        let held = b
            .enemy_casting_held
            .instances
            .values()
            .flatten()
            .copied()
            .collect::<Vec<_>>();
        b.suicide(u, false, true);
        assert!(!b.world.alive[u as usize]);
        assert!(!b.reborning(u));
        assert!(!b.reborning_units.contains(&u));
        assert!(b
            .enemy_casting_held
            .casts
            .keys()
            .all(|(owner, _)| *owner != u));
        assert!(held.iter().all(|&id| b.buffs.insts[id as usize].finished));
        for _ in 0..10 {
            b.comp_reborn_tick(u);
        }
        assert!(!b.live_enemies.contains(&u));
    }
}

#[test]
// TEXT enemy_syevil_t[mark] CheckUnitInRebornState "在另一部分在场且未进入假死时，生命值降至0后会进入假死"
fn paired_aura_checks_actual_rebirth_and_cleans_up_both_when_partner_falls() {
    for partner in ["enemy_2029_symon", "enemy_2030_symon2"] {
        let (mut b, owner) = field("enemy_2028_syevil");
        b.level.enemies.push(member(partner));
        b.register_comp_specs();
        let target = unit(&mut b, 1);
        b.comp_on_spawn(target);
        let epoch = b.node_refusal_epoch;
        b.deal_buff_damage(
            owner,
            owner,
            Fp::from_int(2000),
            crate::data::DamageType::True,
        );
        finish(&mut b, owner, 1.);
        assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode, 1);
        assert!(
            b.buffs.contains_enabled(owner, "ally_alive", None),
            "{:?}",
            b.refused
        );
        assert!(b.buffs.contains_enabled(target, "syevil_t_alivemark", None));
        b.deal_buff_damage(
            target,
            target,
            Fp::from_int(2000),
            crate::data::DamageType::True,
        );
        b.flush_finished_buffs_native(target);
        b.flush_finished_buffs_native(owner);
        assert!(
            !b.world.alive[owner as usize] && !b.world.alive[target as usize],
            "{:?}",
            b.refused
        );
        assert!(!b.reborning(owner) && !b.reborning(target));
        assert!(!b.buffs.contains_enabled(owner, "ally_alive", None));
        assert!(!b.reborning_units.contains(&owner) && !b.reborning_units.contains(&target));
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    }
}

#[test]
// TEXT enemy_syevil_t[mark] _ownerType "在另一部分在场且未进入假死时"
fn mark_on_an_already_reborning_target_does_not_forge_a_live_partner() {
    let (mut b, owner) = field("enemy_2028_syevil");
    b.level.enemies.push(member("enemy_2029_symon"));
    b.register_comp_specs();
    let target = unit(&mut b, 1);
    b.comp_on_spawn(target);
    b.world.hp[target as usize] = Fp::ZERO;
    b.kill(target, None);
    assert!(b.reborning(target));
    let cb = b.level.enemies[0]
        .comp
        .abilities
        .iter()
        .find_map(|a| match &a.kind {
            CKind::Aura { buffs, .. } if a.path.ends_with("/FakeDeath") => buffs.first().cloned(),
            _ => None,
        })
        .unwrap();
    let spec = crate::systems::components::spec_of(
        &cb,
        crate::buff::SourceKind::EnemyTalent,
        &mut b.programs,
    );
    let spec = b.buffs.register(spec);
    let mark = b.add_buff(spec, target, Some(owner)).unwrap();
    assert!(!b.buffs.contains_enabled(owner, "ally_alive", None));
    b.remove_buff(mark, "text_leave");
    b.flush_finished_buffs_native(target);
    assert!(
        b.world.alive[owner as usize],
        "mode zero does not run the both-down finish branch"
    );
}

#[test]
// TEXT enemy_2028_syevil FakeDeath "期间生命持续恢复，生命值为满时复活"
fn paired_boss_recovers_real_hp_then_removes_its_downed_aura() {
    let (mut b, u) = field("enemy_2028_syevil");
    b.level.enemies.push(member("enemy_2029_symon"));
    b.register_comp_specs();
    let partner = unit(&mut b, 1);
    b.comp_on_spawn(partner);
    b.world.hp[u as usize] = Fp::ZERO;
    b.kill(u, None);
    finish(&mut b, u, 1.);
    let initial = b.world.hp[u as usize];
    assert!((initial - Fp::from_int(20)).abs() < Fp::from_data(0.01));
    let until = b.play_time + Fp::from_int(100);
    while b.world.comp[u as usize].as_ref().unwrap().mode == 1 && b.play_time < until {
        step(&mut b, u);
    }
    assert!(b.world.alive[u as usize]);
    assert_eq!(b.world.hp[u as usize], Fp::from_int(1000));
    assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode, 0);
    assert!(!b
        .buffs
        .contains_enabled(partner, "syevil_t_alivemark", None));
    assert!(!b.buffs.contains_enabled(u, "ally_alive", None));
}

#[test]
// TEXT enemy_1539_reid Reborn.hp_ratio "首次被击倒后重生，恢复一半生命值"
fn revenge_handle_finishes_with_half_health_and_retained_attack_buff() {
    let (mut b, u) = field("enemy_1539_reid");
    let retained = buff(&mut b, u, "enemy_reid_atkup");
    b.world.hp[u as usize] = Fp::ZERO;
    b.kill(u, None);
    finish(&mut b, u, 10.);
    assert_eq!(b.world.hp[u as usize], Fp::from_int(500));
    assert!(!b.buffs.insts[retained as usize].finished);
    assert!(b
        .enemy_casting_held
        .casts
        .keys()
        .all(|(owner, _)| *owner != u));
}

#[test]
// TEXT enemy_10151_nspace DeadAnim "首次被击倒时坠落为一块防御力极高的残骸"
fn death_animation_finishes_as_a_real_ground_wreck() {
    for key in ["enemy_10151_nspace", "enemy_10151_nspace_2"] {
        let (mut b, u) = field(key);
        b.world.enemy[u as usize].as_mut().unwrap().flying = true;
        b.world.hp[u as usize] = Fp::ZERO;
        b.kill(u, None);
        finish(&mut b, u, 10.);
        assert!(b.world.alive[u as usize], "{key}: {:?}", b.refused);
        assert!(!b.world.enemy[u as usize].unwrap().flying);
        assert!(b.world.enemy[u as usize].unwrap().unharmful);
        assert!(b
            .enemy_casting_held
            .casts
            .keys()
            .all(|(owner, _)| *owner != u));
    }
}

#[test]
// TEXT RebornTalent _abilityName "首次被击倒后重生": a missing handle refuses instead of granting a timed free revive.
fn refused_handle_cannot_fall_through_to_successful_rebirth() {
    let (mut b, u) = field("enemy_1539_reid");
    let a = b.level.enemies[0]
        .comp
        .abilities
        .iter_mut()
        .find(|a| matches!(a.kind, CKind::Reborn { .. }))
        .unwrap();
    let CKind::Reborn {
        handle: Some(handle),
        ..
    } = &mut a.kind
    else {
        unreachable!()
    };
    std::sync::Arc::make_mut(handle).ability_path = Some("missing_handle".into());
    b.world.hp[u as usize] = Fp::ZERO;
    b.kill(u, None);
    assert!(b.world.comp[u as usize].as_ref().unwrap().reborn_failed);
    for _ in 0..400 {
        step(&mut b, u);
    }
    assert!(b.reborning(u));
    assert!(!b.live_enemies.contains(&u));
    assert_eq!(b.world.hp[u as usize], Fp::ZERO);
    assert!(!b.refused.is_empty());
}

#[test]
// TEXT enemy_2080_skzlwy M0Reborn.hp_ratio "复活后，短暂蓄力": the authored transition starts at 1% HP and retains its marks.
fn skz_reborn_talents_apply_their_own_modes_limits_and_retained_keys() {
    let (mut b, u) = field("enemy_2080_skzlwy");
    let retained = buff(&mut b, u, "skzlwy_self_mark");
    b.world.hp[u as usize] = Fp::ZERO;
    b.kill(u, None);
    finish(&mut b, u, 3.);
    assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode, 1);
    // TEXT enemy_2080_skzlwy rebornNextWave "复活后": finishing the wave during rebirth must release this same managed UID exactly once.
    assert!(b.sched.unmanaged.contains(&u));
    assert!((b.world.hp[u as usize] - Fp::from_int(10)).abs() < Fp::from_data(0.001));
    assert!(!b.buffs.insts[retained as usize].finished);
    b.comp_switch_mode(u, 2, "text");
    let CKind::Reborn {
        max,
        handle: Some(handle),
        ..
    } = &b.level.enemies[0]
        .comp
        .abilities
        .iter()
        .find(|a| a.path.ends_with("/M2Reborn"))
        .unwrap()
        .kind
    else {
        panic!("M2Reborn contract")
    };
    assert_eq!(*max, 0);
    assert!(handle
        .ability_path
        .as_deref()
        .unwrap()
        .ends_with("/M2ReviveBegin"));
    // TEXT enemy_2080_skzlwy M2Reborn._maxRespawnCnt "思维混乱时": the zero-cap data cannot grant an additional HP-zero revive.
    b.world.hp[u as usize] = Fp::ZERO;
    b.kill(u, None);
    assert!(!b.world.alive[u as usize]);
    assert!(!b.reborning(u));

    let (mut b, u) = field("enemy_2089_skzjkl");
    b.comp_switch_mode(u, 1, "text");
    let retained = buff(&mut b, u, "enemy_skzjkl_self_mark");
    b.world.hp[u as usize] = Fp::ZERO;
    b.kill(u, None);
    finish(&mut b, u, 1.);
    // TEXT enemy_2089_skzjkl M1Reborn.duration "生命值首次低于0%时": the 0.33-second transition enters mode 2 and preserves the authored self mark.
    assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode, 2);
    assert_eq!(b.world.hp[u as usize], Fp::from_int(1000));
    assert!(!b.buffs.insts[retained as usize].finished);
}

#[test]
// TEXT enemy_1532_minima Reborn "生命值降为0时，斯第奇会出现"
fn full_reborn_sequence_executes_eject_fall_and_keeps_the_landing_mode() {
    let (mut b, u) = field("enemy_1532_minima");
    b.world.enemy[u as usize].as_mut().unwrap().flying = true;
    b.world.hp[u as usize] = Fp::ZERO;
    b.kill(u, None);
    assert!(b.reborning(u), "{:?}", b.refused);
    assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode, 1);
    let epoch = b.node_refusal_epoch;
    let mut fall = false;
    for _ in 0..600 {
        fall |= b.enemy_casting_held.casts.values().any(|c| {
            c.children
                .iter()
                .any(|child| child.started && child.plan.path.ends_with("/Reborn/Fall"))
        });
        if !b.reborning(u) {
            break;
        }
        step(&mut b, u);
    }
    assert!(!b.reborning(u), "{:?}", b.refused);
    assert!(fall, "the group actually executes its Fall child");
    assert!(!b.world.enemy[u as usize].unwrap().flying);
    assert_eq!(
        b.world.comp[u as usize].as_ref().unwrap().mode,
        2,
        "Fall's finish mode is retained"
    );
    assert_eq!(b.world.hp[u as usize], Fp::from_int(1000));
    // TEXT enemy_1532_minima Reborn.stun "出场时晕眩一段时间": selected board supplies 30 seconds.
    assert_ne!(b.world.abnormal[u as usize] & crate::buff::ABN_STUNNED, 0);
    let until = b.play_time + Fp::from_int(28);
    while b.play_time < until {
        step(&mut b, u);
    }
    assert_ne!(b.world.abnormal[u as usize] & crate::buff::ABN_STUNNED, 0);
    let until = b.play_time + Fp::from_int(3);
    while b.play_time < until {
        step(&mut b, u);
    }
    assert_eq!(b.world.abnormal[u as usize] & crate::buff::ABN_STUNNED, 0);
    assert!(b
        .enemy_casting_held
        .casts
        .keys()
        .all(|(owner, _)| *owner != u));
    assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
}
