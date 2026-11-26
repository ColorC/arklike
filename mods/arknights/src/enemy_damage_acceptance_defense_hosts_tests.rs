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
        "../../ak_game/fixtures/text_enemy_damage_acceptance_defense_hosts_members.json"
    ))
    .unwrap();
    let old: serde_json::Value =
        serde_json::from_str(include_str!("../../ak_game/fixtures/text_enemy_aura_members.json")).unwrap();
    let row = scope["candidate_consumers"]
        .as_array()
        .unwrap()
        .iter()
        .chain(scope["component_objects"].as_array().unwrap())
        .chain(old["component_objects"].as_array().unwrap())
        .find(|r| r["enemy"] == key)
        .unwrap();
    let mut s = basic();
    s.level_id = row["level"].as_str().unwrap().into();
    Level::load(data(), &s)
        .unwrap()
        .enemies
        .into_iter()
        .find(|t| t.key == key || t.prefab == key)
        .unwrap()
}
fn field(key: &str) -> (Battle<NullSink>, Uid) {
    let t = member(key);
    let mut b = Battle::new(data(), &basic(), NullSink, false).unwrap();
    b.level.enemies[0] = t;
    b.register_comp_specs();
    let route = b.plans.iter().position(|p| p.is_some()).unwrap();
    b.spawn_enemy(0, route, Fp::ZERO, Fp::ZERO, (0, 0, 0));
    let u = *b.live_enemies.last().unwrap();
    (b, u)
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

fn hit(b: &mut Battle<NullSink>, u: Uid, n: i64, ty: crate::data::DamageType) {
    b.node_damage(crate::systems::damage::NodePacket {
        src: None,
        at: u,
        dst: u,
        atk: Fp::from_int(n),
        dtype: ty,
        attack_type: None,
        calc: false,
        skip: false,
        unhurtable: true,
        ignore_for_sp: true,
    });
}
fn ally(b: &mut Battle<NullSink>, owner: Uid, offset: f64) -> Uid {
    let mut raw = [Fp::ZERO; N_ATTR];
    raw[Attr::MaxHp.idx()] = Fp::from_int(10000);
    let pos = b.world.pos[owner as usize];
    let u = b.world.spawn(
        Side::Ally,
        1,
        (pos.0 + Fp::from_data(offset), pos.1),
        AttrSet::new(raw),
    );
    b.buffs.ensure_owner(u);
    b.world.unit_meta[u as usize].category = 1;
    u
}
#[test]
// TEXT enemy_1439_dslntf_2 1.interval "受到伤害时进入临战状态：移动速度大幅度提升，持续对周围造成神经损伤"
fn damage_enters_combat_and_periodic_aura_cleans_up() {
    let (mut b, u) = field("enemy_1439_dslntf_2");
    let near = ally(&mut b, u, 2.);
    let far = ally(&mut b, u, 3.);
    assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode, 0);
    let speed = b.world.attrs[u as usize].get(Attr::MoveSpeed);
    let epoch = b.node_refusal_epoch;
    hit(&mut b, u, 1, crate::data::DamageType::True);
    b.comp_update(u);
    assert_eq!(
        b.world.comp[u as usize].as_ref().unwrap().mode,
        1,
        "{:?}",
        b.refused
    );
    assert_eq!(
        b.world.attrs[u as usize].get(Attr::MoveSpeed),
        speed.mul(Fp::from_int(5))
    );
    let a = b.level.enemies[0]
        .comp
        .abilities
        .iter()
        .find(|a| a.path.ends_with("/Talents/1"))
        .unwrap();
    let CKind::Aura { range, buffs, .. } = &a.kind else {
        panic!("aura")
    };
    assert!(matches!(range,crate::component::CRange::Circle(r) if *r==Fp::from_data(2.5)));
    assert_eq!(
        buffs[0].graph.as_ref().unwrap().trigger,
        Some((Fp::ONE, Fp::ONE))
    );
    b.dt = Fp::from_data(0.25);
    for _ in 0..3 {
        b.tick_buffs(near);
    }
    assert!(b.world.element[near as usize]
        .bar
        .iter()
        .all(|v| *v == Fp::ZERO));
    for _ in 0..2 {
        b.tick_buffs(near);
        b.tick_buffs(far);
    }
    let expected = b.world.attrs[u as usize]
        .get(Attr::Atk)
        .mul(Fp::from_data(0.1));
    let first = b.world.element[near as usize]
        .bar
        .iter()
        .copied()
        .fold(Fp::ZERO, |a, v| a + v);
    assert!(
        (first.to_f64() - expected.to_f64()).abs() < 0.001,
        "{first:?} {expected:?}: {:?}",
        b.refused
    );
    for _ in 0..4 {
        b.tick_buffs(near);
    }
    let second = b.world.element[near as usize]
        .bar
        .iter()
        .copied()
        .fold(Fp::ZERO, |a, v| a + v);
    assert!((second.to_f64() - 2. * expected.to_f64()).abs() < 0.001);
    assert!(b.world.element[far as usize]
        .bar
        .iter()
        .all(|v| *v == Fp::ZERO));
    let amount = b.world.element[near as usize].bar;
    b.world.pos[near as usize].0 += Fp::from_int(10);
    b.comp_update(u);
    for _ in 0..8 {
        b.tick_buffs(near);
    }
    assert_eq!(b.world.element[near as usize].bar, amount);
    b.world.pos[near as usize] = b.world.pos[u as usize];
    b.comp_update(u);
    b.comp_switch_mode(u, 0, "text_leave_mode");
    let amount = b.world.element[near as usize].bar;
    for _ in 0..8 {
        b.tick_buffs(near);
    }
    assert_eq!(b.world.element[near as usize].bar, amount);
    assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
}
#[test]
// TEXT enemy_10054_cjhot aoe "持续对周围造成法术伤害和灼燃损伤"
fn original_aura_caller_keeps_damage_and_element_and_detaches() {
    let (mut b, u) = field("enemy_10054_cjhot");
    let target = ally(&mut b, u, 0.);
    b.comp_update(u);
    let epoch = b.node_refusal_epoch;
    let hp = b.world.hp[target as usize];
    b.dt = Fp::from_data(0.25);
    for _ in 0..5 {
        b.tick_buffs(target);
    }
    assert!(b.world.hp[target as usize] < hp);
    assert!(b.world.element[target as usize]
        .bar
        .iter()
        .any(|v| *v > Fp::ZERO));
    b.comp_on_death(u);
    let hp = b.world.hp[target as usize];
    let ep = b.world.element[target as usize].bar;
    for _ in 0..8 {
        b.tick_buffs(target);
    }
    assert_eq!(b.world.hp[target as usize], hp);
    assert_eq!(b.world.element[target as usize].bar, ep);
    assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
}

#[test]
// TEXT enemy_1208_msfji_2 PropLikeEnemy "需要30次伤害击倒"
// TEXT enemy_1206_msfpin_2 PropLikeEnemy "需要15次法术或真实伤害击倒"
fn prop_acceptance_types_zero_damage_and_death_use_real_hit_points() {
    use crate::data::DamageType::*;
    for (key, hits, specific) in [
        ("enemy_1208_msfji_2", 30, false),
        ("enemy_1206_msfpin_2", 15, true),
    ] {
        let (mut b, u) = field(key);
        assert_eq!(b.world.hp[u as usize], Fp::from_int(hits));
        let epoch = b.node_refusal_epoch;
        hit(&mut b, u, 0, Magical);
        assert_eq!(b.world.hp[u as usize], Fp::from_int(hits));
        let mut inv = crate::buff::BuffSpec::simple(
            "text_invalid_hit",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        );
        inv.abnormal = crate::buff::ABN_INVINCIBLE;
        let sp = b.buffs.register(inv);
        let inv = b.add_buff(sp, u, Some(u)).unwrap();
        hit(&mut b, u, 9999, True);
        assert_eq!(b.world.hp[u as usize], Fp::from_int(hits));
        b.remove_buff(inv, "text_expire");
        if specific {
            hit(&mut b, u, 9999, Physical);
            assert_eq!(b.world.hp[u as usize], Fp::from_int(hits));
        }
        for n in 1..=hits {
            let ty = if n % 2 == 0 {
                Magical
            } else if specific {
                True
            } else {
                Physical
            };
            hit(&mut b, u, 9999, ty);
            assert_eq!(b.world.hp[u as usize], Fp::from_int(hits - n), "{key}: {n}");
            assert_eq!(b.world.alive[u as usize], n < hits);
        }
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    }
}
fn enemy_target(b: &mut Battle<NullSink>, owner: Uid, offset: i64, rank: i64, fly: bool) -> Uid {
    let mut t = b.level.enemies[0].clone();
    t.level_type = rank;
    t.comp = Default::default();
    let index = b.level.enemies.len() as u16;
    b.level.enemies.push(t);
    b.register_comp_specs();
    let u = unit(b, index);
    let pos = b.world.pos[owner as usize];
    b.world.pos[u as usize] = (pos.0 + Fp::from_int(offset), pos.1);
    b.world.enemy[u as usize].as_mut().unwrap().flying = fly;
    b.world.motion[u as usize].mode = if fly { 1 } else { 0 };
    u
}
#[test]
// TEXT enemy_10007_trspsb Aura.attack@damage_resistance "使经过自身周围的其他地面非领袖敌人攻击速度、移动速度增加，且受到的物理与法术伤害减少"
fn passing_blessing_filters_and_reduces_real_packets_without_stacking() {
    use crate::data::DamageType::*;
    let (mut b, u) = field("enemy_10007_trspsb");
    let friend = enemy_target(&mut b, u, 0, 0, false);
    let elite = enemy_target(&mut b, u, 0, 1, false);
    let leader = enemy_target(&mut b, u, 0, 2, false);
    let fly = enemy_target(&mut b, u, 0, 0, true);
    let other = ally(&mut b, u, 0.);
    b.comp_update(u);
    let key = "enemy_trspsb_aura";
    for x in [friend, elite] {
        assert!(b.buffs.contains_enabled(x, key, None));
    }
    for x in [u, leader, fly, other] {
        assert!(!b.buffs.contains_enabled(x, key, None));
    }
    let ratio = b.level.enemies[0]
        .talent_bb
        .iter()
        .find(|(k, _, _)| k == "Aura.attack@damage_resistance")
        .unwrap()
        .1;
    let epoch = b.node_refusal_epoch;
    for ty in [Physical, Magical, True] {
        let hp = b.world.hp[friend as usize];
        hit(&mut b, friend, 100, ty);
        let expected = if ty == True {
            100.
        } else {
            100. * (1. - ratio)
        };
        assert!(((hp - b.world.hp[friend as usize]).to_f64() - expected).abs() < 0.01);
    }
    b.world.pos[friend as usize].0 += Fp::from_int(20);
    b.comp_update(u);
    assert!(b.buffs.contains_enabled(friend, key, None));
    b.world.pos[friend as usize] = b.world.pos[u as usize];
    b.comp_update(u);
    assert_eq!(
        b.buffs.by_owner[friend as usize]
            .iter()
            .filter(|&&i| !b.buffs.insts[i as usize].finished && b.buffs.spec_of(i).key == key)
            .count(),
        1
    );
    let attack_speed = b.world.attrs[friend as usize].get(Attr::AttackSpeed);
    let second = unit(&mut b, 0);
    b.world.pos[second as usize] = b.world.pos[u as usize];
    b.comp_on_spawn(second);
    b.comp_update(second);
    assert_eq!(
        b.world.attrs[friend as usize].get(Attr::AttackSpeed),
        attack_speed,
        "overlapping blessings do not double attack speed"
    );
    let hp = b.world.hp[friend as usize];
    hit(&mut b, friend, 100, Physical);
    assert!(
        ((hp - b.world.hp[friend as usize]).to_f64() - 100. * (1. - ratio)).abs() < 0.01,
        "overlapping reduction applies once"
    );
    b.comp_on_death(second);
    b.comp_on_death(u);
    assert!(b.buffs.contains_enabled(friend, key, None));
    b.dt = Fp::from_int(301);
    b.tick_buffs(friend);
    b.flush_finished_buffs_native(friend);
    assert!(!b.buffs.contains_enabled(friend, key, None));
    assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
}
#[test]
// TEXT Shield dynamic "屏障存在时大幅提升防御力；屏障被摧毁时大幅提升移动速度"
// TEXT Shield dynamic "拥有屏障吸收法术伤害，屏障存在时大幅提升生命上限与攻击速度"
fn ordinary_shields_spend_all_layers_restore_stats_and_refresh() {
    use crate::data::DamageType::*;
    for key in [
        "enemy_1060_emouse",
        "enemy_1060_emouse_2",
        "enemy_1091_mdhmmr_2",
        "enemy_1509_mousek",
        "enemy_1511_mdrock",
    ] {
        let (mut b, u) = field(key);
        let epoch = b.node_refusal_epoch;
        let hp = b.world.hp[u as usize];
        let capacity = b.level.enemies[0]
            .talent_bb
            .iter()
            .find(|(k, _, _)| k.eq_ignore_ascii_case("shield.dynamic"))
            .unwrap()
            .1;
        let find_shields = |b: &Battle<NullSink>| {
            b.buffs.by_owner[u as usize]
                .iter()
                .copied()
                .filter(|&id| {
                    !b.buffs.insts[id as usize].finished
                        && b.buffs
                            .spec_of(id)
                            .graph
                            .as_ref()
                            .is_some_and(|g| g.rt_keys.iter().any(|k| k == "dynamic"))
                })
                .collect::<Vec<_>>()
        };
        let shields = find_shields(&b);
        assert_eq!(shields.len(), 3, "{key}: {:?}", b.refused);
        let def = b.world.attrs[u as usize].get(Attr::Def);
        let max = b.world.attrs[u as usize].get(Attr::MaxHp);
        let speed = b.world.attrs[u as usize].get(Attr::MoveSpeed);
        let attack = b.world.attrs[u as usize].get(Attr::AttackSpeed);
        if key.contains("emouse") || key.contains("mousek") {
            assert!(def > b.level.enemies[0].def);
        } else {
            assert!(max > b.level.enemies[0].max_hp);
            assert!(attack > b.level.enemies[0].attack_speed);
        }
        hit(&mut b, u, 100, True);
        assert!((b.world.hp[u as usize].to_f64() - (hp.to_f64() - 100.)).abs() < 0.01);
        assert_eq!(find_shields(&b).len(), 3);
        for n in 0..3 {
            let before = b.world.hp[u as usize];
            let pre_max = b.world.attrs[u as usize].get(Attr::MaxHp);
            let rate = crate::systems::damage::calculate_damage_internal(
                Fp::ONE,
                Magical,
                Fp::ZERO,
                b.world.stats[u as usize].res,
                Fp::ZERO,
                Fp::ZERO,
            );
            let power = ((capacity + 1.) / rate.to_f64()).ceil() as i64;
            let incoming = crate::systems::damage::calculate_damage_internal(
                Fp::from_int(power),
                Magical,
                Fp::ZERO,
                b.world.stats[u as usize].res,
                Fp::ZERO,
                Fp::ZERO,
            );
            let pools = find_shields(&b)
                .iter()
                .map(|id| {
                    let g = b.buffs.spec_of(*id).graph.as_ref().unwrap();
                    let slot = g.rt_keys.iter().position(|k| k == "dynamic").unwrap();
                    Fp::from_f32(b.rt_bb[id][slot].unwrap())
                })
                .fold(Fp::ZERO, |a, v| a + v);
            let leak = (incoming - pools).max(Fp::ZERO);
            hit(&mut b, u, power, Magical);
            let expected = before
                .div(pre_max)
                .mul(b.world.attrs[u as usize].get(Attr::MaxHp))
                - leak;
            assert!(
                (b.world.hp[u as usize].to_f64() - expected.to_f64()).abs() < 0.01,
                "{key} hit {n}: {:?} expected {:?}",
                b.world.hp[u as usize],
                expected
            );
            assert_eq!(find_shields(&b).len(), 2 - n, "{key} hit {n}");
        }
        assert!(shields
            .iter()
            .all(|&id| b.buffs.insts[id as usize].finished));
        if key.contains("emouse") {
            assert_eq!(
                b.world.attrs[u as usize].get(Attr::Def),
                b.level.enemies[0].def
            );
            assert!(b.world.attrs[u as usize].get(Attr::MoveSpeed) > speed);
        } else if key.contains("mousek") {
            assert!(b.world.attrs[u as usize].get(Attr::Def) < def);
        } else {
            assert!(b.world.attrs[u as usize].get(Attr::MaxHp) < max);
            assert!(b.world.attrs[u as usize].get(Attr::AttackSpeed) < attack);
        }
        if key == "enemy_1511_mdrock" {
            let i = b.level.enemies[0]
                .skills_raw
                .iter()
                .position(|r| r["prefabKey"] == "RefreshShield")
                .unwrap();
            let crate::enemy_skill::EnemySkillImpl::CastingBuff { plan } =
                &b.level.enemies[0].skills[i]
            else {
                panic!("ordinary refresh skill")
            };
            assert!(plan.auto);
            let wait = plan.init_cooldown + Fp::ONE;
            b.dt = wait;
            b.play_time += wait;
            b.enemy_casting_tick(u);
            assert!(
                b.enemy_casting_held.casts.contains_key(&(u, i)),
                "ordinary periodic refresh: {:?}",
                b.refused
            );
            let time = b
                .enemy_casting_held
                .casts
                .iter()
                .find(|((owner, _), _)| *owner == u)
                .map(|(_, c)| c.plan.duration)
                .unwrap();
            b.play_time += time;
            b.enemy_casting_tick(u);
            assert_eq!(find_shields(&b).len(), 3, "{:?}", b.refused);
            assert_eq!(b.world.attrs[u as usize].get(Attr::MaxHp), max);
            assert_eq!(b.world.attrs[u as usize].get(Attr::AttackSpeed), attack);
        }
        assert_eq!(b.node_refusal_epoch, epoch, "{key}: {:?}", b.refused);
    }
}
#[test]
// TEXT enemy_10104_mjcbln_2 shield.dynamic "吹至最大时获得屏障和近地悬浮；屏障被击破后失去近地悬浮"
fn balloon_ordinary_inflation_cast_and_barrier_break_restore_ground() {
    use crate::data::DamageType::*;
    let (mut b, u) = field("enemy_10104_mjcbln_2");
    let epoch = b.node_refusal_epoch;

    for _ in 0..7 {
        assert!(b.enemy_component_attack(u), "{:?}", b.refused);
        b.play_time += Fp::from_int(3);
        b.enemy_casting_tick(u);
        b.enemy_skill_tick(u);
        b.comp_update(u);
    }
    // The cast's ordinary ON_SPELL_END invokes Fly after the final inflation.
    b.play_time += Fp::ONE;
    b.enemy_skill_tick(u);
    b.enemy_casting_tick(u);
    b.comp_update(u);
    assert_eq!(
        b.world.comp[u as usize].as_ref().unwrap().mode,
        1,
        "{:?}",
        b.refused
    );
    assert_eq!(b.changeable_motion_mode(u), 1);
    let hp = b.world.hp[u as usize];
    hit(&mut b, u, 100, True);
    assert_eq!(b.world.hp[u as usize], hp - Fp::from_int(100));
    hit(&mut b, u, 1000, Physical);
    assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode, 1);
    let id = b.buffs.by_owner[u as usize]
        .iter()
        .copied()
        .find(|&id| {
            !b.buffs.insts[id as usize].finished && b.buffs.spec_of(id).key == "enemy_mjcbln_shield"
        })
        .unwrap();
    let g = b.buffs.spec_of(id).graph.as_ref().unwrap();
    let slot = g.rt_keys.iter().position(|k| k == "dynamic").unwrap();
    let remaining = b.rt_bb[&id][slot].unwrap() as f64;
    let rate = crate::systems::damage::calculate_damage_internal(
        Fp::ONE,
        Magical,
        Fp::ZERO,
        b.world.stats[u as usize].res,
        Fp::ZERO,
        Fp::ZERO,
    );
    hit(
        &mut b,
        u,
        ((remaining + 1.) / rate.to_f64()).ceil() as i64,
        Magical,
    );
    assert_eq!(
        b.world.comp[u as usize].as_ref().unwrap().mode,
        0,
        "{:?}",
        b.refused
    );
    assert_eq!(b.changeable_motion_mode(u), 0);
    assert!(!b.buffs.contains_enabled(u, "enemy_mjcbln_shield", None));
    assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
}
