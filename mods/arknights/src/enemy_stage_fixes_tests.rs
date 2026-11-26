use crate::{
    attributes::{Attr, AttrSet, N_ATTR},
    battle::Battle,
    data::DamageType,
    data::GameData,
    event::{JsonlSink, Side},
    fp::Fp,
    snapshot::Snapshot,
    world::Uid,
};
use std::sync::OnceLock;
type B = Battle<JsonlSink<Vec<u8>>>;
fn field(stage: &str) -> B {
    static DATA: OnceLock<GameData> = OnceLock::new();
    let data =
        DATA.get_or_init(|| GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap());
    let mut snap = Snapshot::from_json(include_str!(
        "../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
    ))
    .unwrap();
    snap.level_id = format!("Obt/Roguelike/RO3/level_rogue3_{stage}");
    snap.squad.clear();
    snap.deploy_script.clear();
    Battle::new(data, &snap, JsonlSink::new(Vec::new()), false).unwrap()
}
fn spawn(b: &mut B, id: &str) -> Uid {
    let t = b.level.enemies.iter().position(|t| t.prefab == id).unwrap();
    let n = b.world.len();
    b.spawn_at(
        t,
        0,
        (Fp::from_data(3.5), Fp::from_data(3.5)),
        0,
        Fp::ZERO,
        Fp::ZERO,
        (0, 0, 0),
        None,
    );
    assert_eq!(b.world.len(), n + 1, "{:?}", b.refused);
    n as Uid
}
fn probe(b: &mut B, side: Side, x: f64, y: f64) -> Uid {
    let mut raw = [Fp::ZERO; N_ATTR];
    raw[Attr::MaxHp.idx()] = Fp::from_int(100000);
    raw[Attr::Atk.idx()] = Fp::from_int(1000);
    raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
    let u = b.world.spawn(
        side,
        0,
        (Fp::from_data(x), Fp::from_data(y)),
        AttrSet::new(raw),
    );
    b.buffs.ensure_owner(u);
    b.world.unit_meta[u as usize].actual_character = true;
    if side == Side::Ally {
        b.live_ops.push(u);
    }
    u
}
fn events(b: &B) -> Vec<serde_json::Value> {
    String::from_utf8(b.sink.out.clone())
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}
// TEXT enemy_1161_tidmag EpDamage "攻击时对目标及其周围四格内的所有我方单位造成伤害，额外造成侵蚀损伤"
#[test]
fn splash_element_center_four_neighbors_outside_and_burst() {
    for id in ["enemy_1161_tidmag", "enemy_1162_magmot"] {
        let mut b = field("3-4");
        let s = spawn(&mut b, id);
        b.world.pos[s as usize] = (Fp::from_data(3.5), Fp::from_data(3.5));
        let targets: Vec<_> = [
            (3.5, 3.5),
            (4.5, 3.5),
            (2.5, 3.5),
            (3.5, 4.5),
            (3.5, 2.5),
            (4.5, 4.5),
            (5.5, 3.5),
        ]
        .into_iter()
        .map(|(x, y)| probe(&mut b, Side::Ally, x, y))
        .collect();
        b.world.stats[s as usize].atk = Fp::from_int(500);
        b.enemy_strike_hit(
            s,
            targets[0],
            0,
            false,
            DamageType::Magical,
            crate::systems::combat::EnemyProj::Prefab,
            false,
        );
        b.projectiles_tick();
        for (i, &t) in targets.iter().enumerate() {
            assert!(
                (b.world.element[t as usize].bar[2]
                    - if i < 5 { Fp::from_int(400) } else { Fp::ZERO })
                .abs()
                    < Fp::from_data(0.01),
                "{id} target {i}: {:?}",
                b.refused
            );
        }
        b.world.attrs[targets[0] as usize].raw[Attr::Def.idx()] = Fp::from_int(200);
        b.world.attrs[targets[0] as usize].fin[Attr::Def.idx()] = Fp::from_int(200);
        b.world.stats[targets[0] as usize].def = Fp::from_int(200);
        let before = b.world.stats[targets[0] as usize].def;
        for _ in 0..2 {
            b.enemy_strike_hit(
                s,
                targets[0],
                0,
                false,
                DamageType::Magical,
                crate::systems::combat::EnemyProj::Prefab,
                false,
            );
            b.projectiles_tick();
        }
        assert_eq!(
            b.world.stats[targets[0] as usize].def,
            before - Fp::from_int(100)
        );
        assert!(events(&b).iter().any(|e| e["kind"] == "ep_burst"));
    }
}
// TEXT enemy_1164_bmbmot Boom "死亡后对周围造成物理伤害和侵蚀损伤"
#[test]
fn boom_death_once_range_physical_and_erosion_not_withdraw() {
    for death in [true, false] {
        let mut b = field("3-4");
        let s = spawn(&mut b, "enemy_1164_bmbmot");
        let near = probe(&mut b, Side::Ally, 3.5, 3.5);
        let far = probe(&mut b, Side::Ally, 6.5, 3.5);
        b.world.attrs[s as usize].raw[Attr::Atk.idx()] = Fp::from_int(100);
        b.world.stats[s as usize].atk = Fp::from_int(100);
        if death {
            b.kill(s, None);
            b.kill(s, None);
        } else {
            b.finish_unit(s, None, "withdraw");
        }
        // The burst projectile reaches when its lifetime ends (Projectile.OnTick ).
        for _ in 0..300 { if !b.projectiles.iter().any(|p| p.source == Some(s)) { break; } b.projectiles_tick(); }
        assert_eq!(
            b.world.hp[near as usize],
            Fp::from_int(if death { 99800 } else { 100000 })
        );
        assert!(
            (b.world.element[near as usize].bar[2]
                - if death { Fp::from_int(170) } else { Fp::ZERO })
            .abs()
                < Fp::from_data(0.01)
        );
        assert_eq!(b.world.hp[far as usize], Fp::from_int(100000));
        assert_eq!(b.world.element[far as usize].bar[2], Fp::ZERO);
    }
}

// TEXT enemy_1164_bmbmot Boom "死亡后对周围造成物理伤害和侵蚀损伤"；Bleed.hp_ratio=0.04，每秒按最大生命值流失，耗尽时走同一死亡爆炸。
#[test]
fn boat_bleeds_by_max_hp_and_naturally_explodes_once() {
    let mut b = field("3-4");
    let owner = spawn(&mut b, "enemy_1164_bmbmot");
    let near = probe(&mut b, Side::Ally, 3.5, 3.5);
    let far = probe(&mut b, Side::Ally, 6.5, 3.5);
    let friend = probe(&mut b, Side::Enemy, 3.5, 3.5);
    b.world.attrs[owner as usize].raw[Attr::Atk.idx()] = Fp::from_int(100);
    b.world.stats[owner as usize].atk = Fp::from_int(100);
    let max_hp = b.world.stats[owner as usize].max_hp;
    let pulse = |b: &mut B, frames| {
        for _ in 0..frames {
            if !b.world.alive[owner as usize] { break; }
            b.play_time += b.dt;
            b.frame += 1;
            b.tick_buffs(owner);
            b.flush_finished_buffs_native(owner);
        }
    };
    pulse(&mut b, 32);
    assert!((b.world.hp[owner as usize] - max_hp.mul(Fp::from_data(0.96))).abs() < Fp::from_data(0.01), "{:?}", b.refused);
    pulse(&mut b, 30);
    assert!((b.world.hp[owner as usize] - max_hp.mul(Fp::from_data(0.92))).abs() < Fp::from_data(0.01), "each tick uses maximum HP");
    pulse(&mut b, 800);
    assert!(!b.world.alive[owner as usize], "self damage must reach ordinary death: {:?}", b.refused);
    // The burst projectile reaches when its lifetime ends (Projectile.OnTick ).
    for _ in 0..300 { if !b.projectiles.iter().any(|p| p.source == Some(owner)) { break; } b.projectiles_tick(); }
    assert_eq!(b.world.hp[near as usize], Fp::from_int(99800));
    assert!((b.world.element[near as usize].bar[2] - Fp::from_int(170)).abs() < Fp::from_data(0.01));
    for target in [far, friend] {
        assert_eq!(b.world.hp[target as usize], Fp::from_int(100000));
        assert_eq!(b.world.element[target as usize].bar[2], Fp::ZERO);
    }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
}
// TEXT enemy_1311_mhkryk ShieldUp "捕食<硬甲爪兽>或<刚甲爪兽>后，会留下其甲壳充当防御工具，使背面以外所受伤害大幅降低"
#[test]
fn stage_shield_and_rush_compile_without_original_refusals() {
    let b = field("4-4");
    for id in [
        "enemy_1311_mhkryk",
        "enemy_1311_mhkryk_2",
        "enemy_1309_mhboar_2",
    ] {
        let t = b.level.enemies.iter().find(|t| t.prefab == id).unwrap();
        assert!(
            t.talent_refused.is_empty(),
            "{id}: talents {:?}; components {:?}; skills {:?}",
            t.talent_refused,
            t.comp.refused,
            t.skill_refused
        );
        assert!(
            t.skill_refused.is_empty(),
            "{id}: skills {:?}",
            t.skill_refused
        );
        assert!(
            t.comp.refused.is_empty(),
            "{id}: components {:?}",
            t.comp.refused
        );
    }
}

fn mark(b: &mut B, u: Uid, key: &str) -> u32 {
    let spec = b.buffs.register(crate::buff::BuffSpec::simple(
        key,
        crate::buff::SourceKind::EnemyTalent,
        None,
        vec![],
    ));
    b.add_buff(spec, u, Some(u)).unwrap()
}
// TEXT enemy_1304_mhwolf Attack.Selector "优先攻击<角兽>和<亢角兽>"
#[test]
fn ordinary_melee_selector_filters_buff_tags_and_nearest_marked() {
    let mut b = field("4-4");
    let s = spawn(&mut b, "enemy_1304_mhwolf");
    let a = probe(&mut b, Side::Enemy, 3.7, 3.5);
    let z = probe(&mut b, Side::Enemy, 4.0, 3.5);
    let ally = probe(&mut b, Side::Ally, 3.6, 3.5);
    mark(&mut b, z, "mhshep_mark");
    mark(&mut b, ally, "mhshep_mark");
    assert_eq!(b.enemy_range_target(s).0, Some(z));
    let id = mark(&mut b, a, "mhshep_mark");
    assert_eq!(b.enemy_range_target(s).0, Some(a));
    b.remove_buff(id, "test_end");
    assert_eq!(b.enemy_range_target(s).0, Some(z));
    let t = b.world.enemy[s as usize].unwrap().template as usize;
    b.level.enemies[t]
        .comp
        .attack_tag_selectors
        .get_mut(&0)
        .unwrap()
        .filter
        .tag = "preferred".into();
    assert_eq!(b.enemy_range_target(s).0, None);
    b.world.unit_meta[z as usize]
        .filter_tags
        .push("preferred".into());
    assert_eq!(b.enemy_range_target(s).0, Some(z));
    b.world.pos[z as usize].0 = Fp::from_int(30);
    assert_eq!(b.enemy_range_target(s).0, None);
}
// TEXT enemy_1311_mhkryk ShieldUp "捕食<硬甲爪兽>或<刚甲爪兽>后，会留下其甲壳充当防御工具，使背面以外所受伤害大幅降低"
#[test]
fn predation_kill_switches_shield_and_directional_resistance_is_mode_scoped() {
    for id in ["enemy_1311_mhkryk", "enemy_1311_mhkryk_2"] {
        let mut b = field("4-4");
        let s = spawn(&mut b, id);
        let prey = spawn(&mut b, "enemy_1306_mhtrtl");
        let front = probe(&mut b, Side::Ally, 4.5, 3.5);
        let back = probe(&mut b, Side::Ally, 2.5, 3.5);
        let side = probe(&mut b, Side::Ally, 3.5, 4.5);
        b.native_face_to(s, (1., 0.), true, false);
        let raw_damage =
            Fp::from_int(100).mul(Fp::ONE - b.world.stats[s as usize].res.div(Fp::from_int(100)));
        let hp = b.world.hp[s as usize];
        b.deal_damage(
            front,
            s,
            Fp::from_int(100),
            DamageType::Magical,
            Fp::ZERO,
            Fp::ZERO,
        );
        assert!((hp - b.world.hp[s as usize] - raw_damage).abs() < Fp::from_data(0.01));
        let unmarked = probe(&mut b, Side::Enemy, 3.5, 3.5);
        b.kill(unmarked, Some(s));
        assert_eq!(b.world.comp[s as usize].as_ref().unwrap().mode, 0);
        let before_shield = b.world.hp[s as usize];
        b.kill(prey, Some(s));
        for _ in 0..150 {
            b.play_time += b.dt;
            b.enemy_casting_tick(s);
        }
        assert_eq!(
            b.world.comp[s as usize].as_ref().unwrap().mode,
            1,
            "{:?}",
            b.refused
        );
        assert_eq!(
            b.world.hp[s as usize], before_shield,
            "Shield.max_hp_ratio=1 keeps HP"
        );
        b.native_face_to(s, (1., 0.), true, false);
        for (source, want) in [
            (front, raw_damage.mul(Fp::from_data(0.2))),
            (back, raw_damage),
            (side, raw_damage.mul(Fp::from_data(0.2))),
        ] {
            let hp = b.world.hp[s as usize];
            b.deal_damage(
                source,
                s,
                Fp::from_int(100),
                DamageType::Magical,
                Fp::ZERO,
                Fp::ZERO,
            );
            assert!(
                (hp - b.world.hp[s as usize] - want).abs() < Fp::from_data(0.01),
                "{id}: {:?}",
                b.refused
            );
        }
        b.comp_switch_mode(s, 2, "test_shield_reverse");
        assert_eq!(b.world.comp[s as usize].as_ref().unwrap().mode, 2);
        mark(&mut b, s, "mhflsb_flash_mark");
        for _ in 0..20 {
            b.play_time += b.dt;
            b.tick_buffs(s);
            b.enemy_casting_tick(s);
        }
        assert_eq!(
            b.world.comp[s as usize].as_ref().unwrap().mode,
            3,
            "flash drops shell: {:?}",
            b.refused
        );
        let hp = b.world.hp[s as usize];
        b.deal_damage(
            front,
            s,
            Fp::from_int(100),
            DamageType::Magical,
            Fp::ZERO,
            Fp::ZERO,
        );
        assert!((hp - b.world.hp[s as usize] - raw_damage).abs() < Fp::from_data(0.01));
    }
}
// TEXT enemy_1309_mhboar_2 Rush "冲撞时逐渐加速，并对经过与阻挡自身的目标根据移动速度造成伤害"
#[test]
fn rush_acceleration_predelay_levitate_and_speed_scaled_contacts() {
    let mut b = field("4-4");
    let s = spawn(&mut b, "enemy_1309_mhboar_2");
    let speed = b.world.attrs[s as usize].get(Attr::MoveSpeed);
    for _ in 0..80 {
        b.play_time += b.dt;
        b.tick_buffs(s);
    }
    assert_eq!(b.world.attrs[s as usize].get(Attr::MoveSpeed), speed);
    for _ in 0..80 {
        b.play_time += b.dt;
        b.tick_buffs(s);
    }
    assert!(
        b.world.attrs[s as usize].get(Attr::MoveSpeed) > speed,
        "{:?}",
        b.refused
    );
    for _ in 0..500 {
        b.play_time += b.dt;
        b.tick_buffs(s);
    }
    let capped = b.world.attrs[s as usize].get(Attr::MoveSpeed);
    assert!(
        (capped - speed.mul(Fp::ONE + Fp::from_data(0.333).mul(Fp::from_int(35)))).abs()
            < Fp::from_data(0.01),
        "cap {capped:?}, base {speed:?}, {:?}",
        b.refused
    );
    for _ in 0..100 {
        b.play_time += b.dt;
        b.tick_buffs(s);
    }
    assert_eq!(b.world.attrs[s as usize].get(Attr::MoveSpeed), capped);
    let flag = b.buffs.register({
        let mut spec = crate::buff::BuffSpec::simple(
            "test_levitate",
            crate::buff::SourceKind::Abnormal,
            None,
            vec![],
        );
        spec.abnormal = crate::buff::ABN_LEVITATE;
        spec.native_abnormal_flags = Ok(1 << 25);
        spec
    });
    let lev = b.add_buff(flag, s, Some(s)).unwrap();
    for _ in 0..10 {
        b.play_time += b.dt;
        b.tick_buffs(s);
    }
    assert_eq!(
        b.world.attrs[s as usize].get(Attr::MoveSpeed),
        speed,
        "levitate must clear rush"
    );
    b.remove_buff(lev, "land");
    for _ in 0..150 {
        b.play_time += b.dt;
        b.tick_buffs(s);
    }
    let v = b.world.attrs[s as usize].get(Attr::MoveSpeed);
    b.world.pos[s as usize] = (Fp::from_data(3.49), Fp::from_int(3));
    let near = probe(&mut b, Side::Ally, 3.49, 3.0);
    let wrong = probe(&mut b, Side::Ally, 3.51, 3.0);
    let friend = probe(&mut b, Side::Enemy, 3.49, 3.0);
    let hp = b.world.hp[near as usize];
    b.comp_update(s);
    assert!(
        (hp - b.world.hp[near as usize] - v.mul(Fp::from_int(800))).abs() < Fp::ONE,
        "Crash speed units: {:?}",
        b.refused
    );
    assert_eq!(b.world.hp[wrong as usize], Fp::from_int(100000));
    assert_eq!(b.world.hp[friend as usize], Fp::from_int(100000));
    let hp = b.world.hp[near as usize];
    b.comp_on_attack_hit_attachments(s, near);
    b.tick_buffs(near);
    assert!(
        (hp - b.world.hp[near as usize] - v.mul(Fp::from_int(600))).abs() < Fp::ONE,
        "FirstAttack speed units: {:?}",
        b.refused
    );
    assert_eq!(b.world.attrs[s as usize].get(Attr::MoveSpeed), speed);
}

// TEXT enemy_1309_mhboar_2 Rush "冲撞时逐渐加速"；Rush 监听黑板：晕眩、束缚、冻结、浮空终止冲撞，解除后重新等待 predelay。
#[test]
fn rush_controls_clear_capped_speed_and_restart_with_the_full_predelay() {
    for status in ["stun", "root", "frozen", "levitate"] {
        let mut b = field("4-4");
        let owner = spawn(&mut b, "enemy_1309_mhboar_2");
        let speed = b.world.attrs[owner as usize].get(Attr::MoveSpeed);
        let pulse = |b: &mut B, frames| {
            for _ in 0..frames {
                b.play_time += b.dt;
                b.frame += 1;
                b.tick_buffs(owner);
                b.flush_finished_buffs_native(owner);
            }
        };
        pulse(&mut b, 700);
        assert!(b.world.attrs[owner as usize].get(Attr::MoveSpeed) > speed);
        let controller = probe(&mut b, Side::Ally, 6.5, 3.5);
        let control = b.literal_cc_status(controller, owner, status, Fp::from_int(10))
            .unwrap_or_else(|| panic!("{status}: {:?}", b.refused));
        pulse(&mut b, 10);
        assert_eq!(b.world.attrs[owner as usize].get(Attr::MoveSpeed), speed, "{status}: capped Rush must stop");
        b.remove_buff(control, "text_control_end");
        pulse(&mut b, 80);
        assert_eq!(b.world.attrs[owner as usize].get(Attr::MoveSpeed), speed, "{status}: keep 3s restart delay");
        pulse(&mut b, 80);
        assert!(b.world.attrs[owner as usize].get(Attr::MoveSpeed) > speed, "{status}: Rush resumes");
        assert!(b.refused.is_empty(), "{status}: {:?}", b.refused);
    }
}

// TEXT EnemySkill skill_start "敌人技能施放时发出一次真实技能开始事件"
#[test]
fn skill_start_has_identity_target_and_rejects_disabled_or_cooldown_attempts() {
    let mut b = field("4-4");
    let s = spawn(&mut b, "enemy_1311_mhkryk");
    let t = b.world.enemy[s as usize].unwrap().template as usize;
    let (index, plan) = b.level.enemies[t]
        .skills
        .iter()
        .enumerate()
        .find_map(|(i, p)| {
            if let crate::enemy_skill::EnemySkillImpl::CastingBuff { plan } = p {
                (plan.prefab_key.eq_ignore_ascii_case("ShieldUp")).then_some((i, plan.clone()))
            } else {
                None
            }
        })
        .unwrap();
    let target = probe(&mut b, Side::Ally, 3.5, 3.5);
    b.enemy_casting_tick(s);
    assert!(!events(&b).iter().any(|e| e["kind"] == "skill_start"));
    let mut refused = (*plan).clone();
    refused.enabled = false;
    assert!(!b.casting_start_plan(s, index, Some(target), std::sync::Arc::new(refused)));
    assert!(!events(&b).iter().any(|e| e["kind"] == "skill_start"));
    assert!(b.casting_start_plan(s, index, Some(target), plan.clone()));
    for _ in 0..150 {
        b.play_time += b.dt;
        b.enemy_casting_tick(s);
    }
    let ev = events(&b);
    let starts: Vec<_> = ev
        .iter()
        .filter(|e| e["kind"] == "skill_start" && e["logic"]["skill_id"] == plan.prefab_key)
        .collect();
    assert_eq!(starts.len(), 1, "{ev:?}");
    assert_eq!(starts[0]["src"]["uid"], s);
    assert_eq!(starts[0]["dst"]["uid"], target);
}

// TEXT BuffDuringCastingFixed skill_start "施法期间效果随真实技能开始生效，中断时移除，开始事件只发一次"
#[test]
fn during_cast_start_and_interrupt_share_one_skill_event() {
    let mut b = field("4-4");
    let s = spawn(&mut b, "enemy_1311_mhkryk");
    let t = b.world.enemy[s as usize].unwrap().template as usize;
    let mut plan = b.level.enemies[t]
        .skills
        .iter()
        .find_map(|p| {
            if let crate::enemy_skill::EnemySkillImpl::CastingBuff { plan } = p {
                plan.prefab_key
                    .eq_ignore_ascii_case("ShieldUp")
                    .then_some((**plan).clone())
            } else {
                None
            }
        })
        .unwrap();
    let mut buff = b.level.enemies[t]
        .comp
        .abilities
        .iter()
        .flat_map(|a| a.kind.buffs())
        .next()
        .unwrap()
        .clone();
    buff.key = "text_during_def".into();
    buff.graph = None;
    buff.program.clear();
    buff.mods = vec![(
        Attr::Def,
        crate::attributes::FormulaItem::Addition,
        Fp::from_int(300),
    )];
    buff.life = None;
    plan.after_affect.clear();
    plan.events.clear();
    plan.action_events.clear();
    plan.duration = Fp::ONE;
    plan.during = vec![crate::enemy_casting_buff::Behaviour {
        start: 2,
        end: 3,
        component_index: 2048,
        buffs: vec![buff],
    }];
    let before = b.world.stats[s as usize].def;
    let path = plan.path.clone();
    assert!(b.casting_start_plan(s, 0, None, std::sync::Arc::new(plan)));
    assert_eq!(b.world.stats[s as usize].def, before + Fp::from_int(300));
    b.enemy_casting_interrupt(s, Some(&path));
    assert_eq!(b.world.stats[s as usize].def, before);
    assert_eq!(
        events(&b)
            .iter()
            .filter(|e| e["kind"] == "skill_start")
            .count(),
        1
    );
}

// TEXT enemy_1309_mhboar_2 Rush.LEVITATE "浮空时停止冲撞；其它光环状态不应阻塞浮空判断"
#[test]
fn rush_flag_queries_accept_authored_reveal_immunity() {
    let mut b = field("4-4");
    let boar = spawn(&mut b, "enemy_1309_mhboar_2");
    let owner = probe(&mut b, Side::Ally, 3.5, 3.5);
    let mut held = std::collections::BTreeSet::new();
    b.aura_mod(
        (owner, 0, boar, 2),
        vec![],
        crate::buff::ABN_INVISIBLE,
        &mut held,
    );
    assert_eq!(b.native_buff_immune(boar, 9), Ok(true));
    assert_eq!(b.native_buff_any_flag(boar, &[25]), Ok(false));
    let flag = b.buffs.register({
        let mut p = crate::buff::BuffSpec::simple(
            "text_native_levitate",
            crate::buff::SourceKind::Abnormal,
            None,
            vec![],
        );
        p.abnormal = crate::buff::ABN_LEVITATE;
        p.native_abnormal_flags = Ok(1 << 25);
        p
    });
    b.add_buff(flag, boar, Some(owner));
    assert_eq!(b.native_buff_any_flag(boar, &[25]), Ok(true));
    for _ in 0..10 {
        b.play_time += b.dt;
        b.tick_buffs(boar);
    }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
}
// TEXT DisappearState Rush.LEVITATE "消失移动状态不等于浮空，保留阻挡无效与无敌状态"
#[test]
fn disappearing_enemy_has_real_native_state_flags_without_inventing_other_sources() {
    let mut b = field("4-4");
    let boar = spawn(&mut b, "enemy_1309_mhboar_2");
    b.enemy_disappear(boar);
    for flag in [3, 5, 8] {
        assert_eq!(b.native_buff_any_flag(boar, &[flag]), Ok(true));
    }
    assert_eq!(b.native_buff_any_flag(boar, &[25]), Ok(false));
    b.world.state_abn[boar as usize] |= crate::buff::ABN_STUNNED;
    assert!(
        b.native_buff_any_flag(boar, &[25]).is_err(),
        "unknown state source remains explicit"
    );
}
