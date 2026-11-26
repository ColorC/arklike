use crate::{
    attributes::{Attr, AttrSet, N_ATTR},
    battle::Battle,
    data::{Cell, GameData},
    event::{Event, Kind, Side, Sink},
    fp::Fp,
    snapshot::Snapshot,
    world::{EnemyComp, Uid},
};
use std::sync::{Arc, OnceLock};

#[derive(Default)]
struct Events(Vec<Event>);
impl Sink for Events {
    const ENABLED: bool = true;
    fn emit(&mut self, e: &Event, _: &[String]) {
        self.0.push(e.clone());
    }
}
fn data() -> &'static GameData {
    static D: OnceLock<GameData> = OnceLock::new();
    D.get_or_init(|| GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap())
}
fn unit(b: &mut Battle<Events>, side: Side, cell: Cell) -> Uid {
    let mut a = [Fp::ZERO; N_ATTR];
    for (k, v) in [
        (Attr::MaxHp, 10000),
        (Attr::Atk, 100),
        (Attr::Def, 0),
        (Attr::AttackSpeed, 100),
        (Attr::MoveSpeed, 1),
        (Attr::BaseAttackTime, 1),
    ] {
        a[k.idx()] = Fp::from_int(v);
    }
    let u = b
        .world
        .spawn(side, 1, crate::route::centre(cell), AttrSet::new(a));
    b.buffs.ensure_owner(u);
    b.world.unit_meta[u as usize].actual_character = side == Side::Ally;
    if side == Side::Ally {
        b.world.unit_meta[u as usize].native_kind = "Character";
        b.world.op[u as usize] = Some(crate::world::OperatorComp {
            template: 0,
            tile: cell,
            melee: true,
            deploy_seq: u,
            range_bits: Default::default(),
            range_dir: crate::snapshot::Direction::Right,
            range_extend: 0,
            skill: None,
            fly_first: false,
            selector: crate::world::Selector::Advanced,
            deployed_at: Fp::ZERO,
            cond: vec![],
            skill_buffs: vec![],
        });
        b.op_at_cell[(cell.row * b.level.width + cell.col) as usize] = Some(u);
        b.live_ops.push(u);
    }
    u
}
fn field(
    path: &str,
) -> (
    Battle<Events>,
    Uid,
    usize,
    Arc<crate::enemy_casting_buff::Plan>,
) {
    let scope: serde_json::Value = serde_json::from_str(include_str!(
        "../../ak_game/fixtures/text_enemy_skill_object_hosts_members.json"
    ))
    .unwrap();
    let row = scope["component_objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["path"] == path)
        .unwrap();
    let mut s = Snapshot::from_json(include_str!(
        "../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
    ))
    .unwrap();
    s.level_id = row["level"].as_str().unwrap().into();
    s.deploy_script.clear();
    let mut b = Battle::new(data(), &s, Events::default(), false).unwrap();
    // Controlled Host tests retain real assets/routes and supply their own units.
    b.world.alive.fill(false);
    b.live_enemies.clear();
    b.live_ops.clear();
    b.op_at_cell.fill(None);
    b.deploy_queue.clear();
    b.dt = Fp::from_data(0.05);
    let t = b
        .level
        .enemies
        .iter()
        .position(|t| t.prefab == row["enemy"].as_str().unwrap())
        .unwrap();
    let (i, plan) = b.level.enemies[t]
        .skills
        .iter()
        .enumerate()
        .find_map(|(i, s)| match s {
            crate::enemy_skill::EnemySkillImpl::CastingBuff { plan } if plan.path == path => {
                Some((i, plan.clone()))
            }
            _ => None,
        })
        .unwrap();
    for (j, skill) in b.level.enemies[t].skills.iter_mut().enumerate() {
        if j != i {
            *skill = crate::enemy_skill::EnemySkillImpl::Disabled {
                prefab_key: format!("text_other_{j}"),
            };
        }
    }
    let u = unit(&mut b, Side::Enemy, Cell { row: 1, col: 1 });
    b.world.enemy[u as usize] = Some(EnemyComp {
        template: t as u16,
        block_cost: 1,
        apply_way: 1,
        range_radius: Fp::from_int(3),
        life_point_reduce: 1,
        flying: false,
        unblockable: false,
        unharmful: false,
        always_count_as_killed: false,
    });
    b.world.enemy_skill_cd[u as usize] = b.level.enemies[t]
        .skills
        .iter()
        .map(|_| (Fp::ZERO, 0))
        .collect();
    b.world.enemy_sp[u as usize] = plan.sp_cost;
    let n = b.level.enemies[t].comp.abilities.len();
    b.world.comp[u as usize] = Some(crate::systems::components::CompState {
        mode: plan.mode.unwrap_or(0),
        mode_present: true,
        mode_known: true,
        default_mode: Some(0),
        on: vec![false; n],
        latched: vec![false; n],
        restore_at: vec![None; n],
        cast_run: vec![false; n],
        ..Default::default()
    });
    b.live_enemies.push(u);
    b.sched.wave_live = 1;
    (b, u, i, plan)
}
fn pulse(b: &mut Battle<Events>, u: Uid, at: Fp) {
    b.play_time = at;
    b.enemy_casting_tick(u);
    b.enemy_active_buff_tick(u);
    b.enemy_casting_tile_tick_all().unwrap();
}
fn starts(b: &Battle<Events>) -> usize {
    b.sink
        .0
        .iter()
        .filter(|e| e.kind == Kind::SkillStart)
        .count()
}

fn passive(b: &mut Battle<Events>, owner: Uid, path: &str) {
    let t = b.world.enemy[owner as usize].unwrap().template as usize;
    let ability = b.level.enemies[t]
        .comp
        .abilities
        .iter()
        .find(|a| a.path == path)
        .unwrap();
    let crate::component::CKind::Passive { buffs } = &ability.kind else {
        panic!("real passive caller missing")
    };
    for cb in buffs.clone() {
        let spec = crate::systems::components::spec_of(
            &cb,
            crate::buff::SourceKind::EnemyTalent,
            &mut b.programs,
        );
        let spec = b.buffs.register(spec);
        if !cb.peek.is_empty() {
            b.spec_peek.insert(spec, cb.peek.clone());
        }
        b.add_buff(spec, owner, Some(owner)).unwrap();
    }
}

#[test]
// TEXT ymgung Jump.jump_anim_time "被阻挡或遇到地穴时短暂起飞一段时间"
fn jump_switches_actual_motion_and_cleans_up_after_two_seconds_and_interrupt() {
    for key in ["enemy_10113_ymgung", "enemy_10113_ymgung_2"] {
        for interrupt in [false, true] {
            let path = format!("{key}/Modes/Walk/Body/Skills/Jump");
            let (mut b, u, i, p) = field(&path);
            assert!(b.casting_start(u, i, Some(u)));
            pulse(&mut b, u, Fp::ZERO);
            assert!(b.world.enemy[u as usize].unwrap().flying, "{:?}", b.refused);
            assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode, 1);
            assert_eq!(starts(&b), 1);
            let ids = b.buffs.by_owner[u as usize].clone();
            assert!(ids
                .iter()
                .any(|&id| b.buffs.spec_of(id).key == "ymgung_m0_s[switch_mode]"));
            if interrupt {
                b.enemy_casting_interrupt(u, Some(&p.path));
            } else {
                pulse(&mut b, u, Fp::from_int(2));
            }
            b.flush_finished_buffs_native(u);
            assert!(!b.world.enemy[u as usize].unwrap().flying);
            assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode, 0);
            assert!(!b
                .buffs
                .contains_enabled(u, "ymgung_m0_s[switch_mode]", None));
        }
    }
}

#[test]
// TEXT enemy_2042_syboss StunAOE.duration "使我方单位晕眩，晕眩期间持续受到法术伤害"
fn stun_area_waits_for_animation_event_then_damages_only_selected_allies() {
    let (mut b, u, i, p) = field("enemy_2042_syboss/Modes/S2/Skills/StunAOE");
    let ally = unit(&mut b, Side::Ally, Cell { row: 1, col: 2 });
    let other = unit(&mut b, Side::Enemy, Cell { row: 1, col: 2 });
    assert!(p.pre_delay > Fp::ZERO);
    assert!(b.casting_start(u, i, Some(u)));
    pulse(&mut b, u, (p.pre_delay - Fp::from_data(0.01)).max(Fp::ZERO));
    assert_eq!(
        b.world.abnormal[ally as usize] & crate::buff::ABN_STUNNED,
        0
    );
    pulse(&mut b, u, p.pre_delay);
    assert_ne!(
        b.world.abnormal[ally as usize] & crate::buff::ABN_STUNNED,
        0,
        "{:?}",
        b.refused
    );
    let hp = b.world.hp[ally as usize];
    b.dt = Fp::from_int(1);
    b.tick_buffs(ally);
    b.flush_finished_buffs_native(ally);
    assert!(b.world.hp[ally as usize] < hp, "{:?}", b.refused);
    assert_eq!(b.world.hp[other as usize], Fp::from_int(10000));
    let stun = p.active.iter().find(|b| b.key == "syboss_s[stun]").unwrap();
    assert!(stun.life.unwrap() > Fp::ZERO);
    b.dt = stun.life.unwrap() + Fp::ONE;
    b.tick_buffs(ally);
    b.flush_finished_buffs_native(ally);
    assert_eq!(
        b.world.abnormal[ally as usize] & crate::buff::ABN_STUNNED,
        0
    );
}

#[test]
// TEXT enemy_1142_mershd AirSupportDef "生命值首次降至一半以下时，向可移动战术机库呼叫<铁砧>支援作战"
fn support_uses_real_beacon_source_and_direct_trigger_produces_same_drone() {
    for key in ["enemy_1142_mershd", "enemy_1142_mershd_2"] {
        let path = format!("{key}/Skills/AirSupportDef");
        let (mut b, u, i, p) = field(&path);
        let beacon = unit(&mut b, Side::Enemy, Cell { row: 2, col: 2 });
        b.world.unit_meta[beacon as usize].category = 2;
        let mut marker = crate::buff::BuffSpec::simple(
            "trap_airsup_base",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        );
        marker.trigger_actions_known_empty = true;
        marker.native_ability_events_empty = true;
        let spec = b.buffs.register(marker);
        b.add_buff(spec, beacon, Some(beacon));
        let handle = b.comp_enemy_skill(u, "AirSupportDef").unwrap();
        assert_eq!(
            b.level.enemies[b.world.enemy[u as usize].unwrap().template as usize]
                .comp
                .abilities[handle]
                .path,
            p.path
        );
        passive(&mut b, u, &format!("{key}/Talent/HalfHPCallDef"));
        b.dt = Fp::from_data(0.1);
        b.tick_buffs(u);
        assert_eq!(starts(&b), 0);
        b.world.hp[u as usize] = Fp::from_int(4000);
        b.tick_buffs(u);
        assert_eq!(starts(&b), 1);
        pulse(&mut b, u, p.pre_delay);
        let child = *b
            .live_enemies
            .iter()
            .find(|&&x| x != u)
            .expect("drone spawned");
        let t = b.world.enemy[child as usize].unwrap();
        assert_eq!(
            b.level.enemies[t.template as usize].prefab,
            if key.ends_with("_2") {
                "enemy_1146_defspd_2"
            } else {
                "enemy_1146_defspd"
            }
        );
        assert_eq!(
            crate::world::World::cell_of(b.world.pos[child as usize]),
            Cell { row: 2, col: 2 }
        );
        assert!(t.flying);
        assert!(t.unharmful);
        assert_eq!(b.world.enemy_skill_cd[u as usize][i].1, 1);
    }
}

#[test]
// TEXT enemy_2123_dyjsww LevelUp "战斗经过一定时间后进入第二形态"
fn timed_passive_calls_the_same_skill_object_after_stage_override_360_seconds() {
    let (mut b, u, _, p) = field("enemy_2123_dyjsww/Skills/DyjswwSwitch");
    passive(
        &mut b,
        u,
        "enemy_2123_dyjsww/Modes/Default/Body/Talents/LevelUp",
    );
    b.dt = Fp::from_int(359);
    b.tick_buffs(u);
    assert_eq!(starts(&b), 0);
    b.dt = Fp::ONE;
    b.tick_buffs(u);
    assert_eq!(starts(&b), 1, "{:?}", b.refused);
    let cast = b
        .enemy_casting_held
        .casts
        .values()
        .find(|c| c.plan.path == p.path)
        .unwrap();
    assert_eq!(cast.plan.prefab_key, "DyjswwSwitch");
    pulse(&mut b, u, p.pre_delay);
    assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode, 1);
}

#[test]
// TEXT enemy_2039_syskad BerserkCorrupt "额外召唤2个<伊莎玛拉之泪>"
fn flowers_choose_two_empty_character_surrounding_tiles_and_keep_summon_objects() {
    let (mut b, u, _, p) = field("enemy_2039_syskad/Modes/Default/Skills/BerserkCorrupt");
    let ground = b
        .level
        .tiles
        .iter()
        .find(|t| t.walkable() && t.buildable != 0 && t.height_type == 0)
        .unwrap()
        .clone();
    for t in &mut b.level.tiles {
        *t = ground.clone();
    }
    let attacker = unit(&mut b, Side::Ally, Cell { row: 2, col: 2 });
    unit(&mut b, Side::Ally, Cell { row: 2, col: 3 });
    passive(&mut b, u, "enemy_2039_syskad/Talents/Berserk");
    assert_eq!(starts(&b), 0);
    b.deal_normal_damage_ex(
        attacker,
        u,
        Fp::from_int(6000),
        crate::data::DamageType::Physical,
        Fp::ZERO,
        Fp::ZERO,
        false,
    );
    assert_eq!(starts(&b), 1, "{:?}", b.refused);
    assert_eq!(b.world.stats[u as usize].atk, Fp::from_int(150));
    pulse(&mut b, u, p.pre_delay);
    let flowers: Vec<_> = b.live_enemies.iter().copied().filter(|&x| x != u).collect();
    assert_eq!(flowers.len(), 2, "{:?}", b.refused);
    let cells: Vec<_> = flowers
        .iter()
        .map(|&x| crate::world::World::cell_of(b.world.pos[x as usize]))
        .collect();
    assert_ne!(cells[0], cells[1]);
    for cell in cells {
        assert_ne!(cell, Cell { row: 2, col: 2 });
        assert_ne!(cell, Cell { row: 2, col: 3 });
        assert!((cell.row - 2).abs() <= 1);
    }
    for x in flowers {
        assert_eq!(
            b.level.enemies[b.world.enemy[x as usize].unwrap().template as usize].prefab,
            "enemy_2040_syrott"
        );
    }
}

#[test]
// TEXT enemy_2123_dyjsww DyjswwSwitch "进入第二形态"
fn tile_marker_keeps_empty_endpoint_for_ten_seconds_and_owner_changes_mode() {
    let (mut b, u, i, p) = field("enemy_2123_dyjsww/Skills/DyjswwSwitch");
    let cell = b
        .level
        .tiles
        .iter()
        .position(|t| t.key == "tile_end")
        .map(|i| Cell {
            row: i as i32 / b.level.width,
            col: i as i32 % b.level.width,
        })
        .unwrap();
    assert!(b.casting_start(u, i, Some(u)));
    pulse(&mut b, u, p.pre_delay);
    assert_eq!(
        b.world.comp[u as usize].as_ref().unwrap().mode,
        1,
        "{:?}",
        b.refused
    );
    assert!(b.enemy_casting_tiles.shots.iter().any(|s|s.cell==cell&&matches!(s.delivery,crate::enemy_casting_tile::Delivery::Marker{life,..}if life==Fp::from_int(10))));
    let hp = b.world.hp[u as usize];
    pulse(&mut b, u, p.pre_delay + Fp::from_int(9));
    assert!(!b.enemy_casting_tiles.shots.is_empty());
    pulse(&mut b, u, p.pre_delay + Fp::from_int(11));
    assert!(b.enemy_casting_tiles.shots.is_empty());
    assert_eq!(b.world.hp[u as usize], hp);
}

#[test]
// TEXT enemy_2080_skzlwy Rebuild "短暂蓄力并使场上所有干员重新部署于随机位置"
fn rebuild_runs_all_three_phases_and_actual_placement_only_at_final_spell() {
    let (mut b, u, i, p) = field("enemy_2080_skzlwy/Modes/M2/Body/Skills/Rebuild");
    let dest = Cell { row: 0, col: 0 };
    for t in &mut b.level.tiles {
        t.passable_mask = 0;
        t.buildable = 0;
    }
    b.level.tiles[0].passable_mask = 1;
    b.level.tiles[0].buildable = 1;
    b.level.tiles[1].passable_mask = 1;
    b.level.tiles[1].buildable = 1;
    let target = unit(&mut b, Side::Ally, Cell { row: 2, col: 2 });
    let second = unit(&mut b, Side::Ally, Cell { row: 2, col: 3 });
    let before = b.world.pos[target as usize];
    assert!(b.casting_start(u, i, Some(u)));
    pulse(&mut b, u, Fp::ZERO);
    assert_eq!(b.world.pos[target as usize], before);
    let last = p.children.last().unwrap();
    let at = p
        .children
        .iter()
        .take(p.children.len() - 1)
        .fold(Fp::ZERO, |s, c| s + c.duration)
        + last.pre_delay;
    pulse(&mut b, u, at);
    for character in [target, second] {
        let cell = crate::world::World::cell_of(b.world.pos[character as usize]);
        assert!(
            cell == dest || cell == Cell { row: 0, col: 1 },
            "{:?}: {:?}",
            cell,
            b.refused
        );
        assert_eq!(
            b.op_at_cell[(cell.row * b.level.width + cell.col) as usize],
            Some(character)
        );
    }
    assert_ne!(b.world.pos[target as usize], b.world.pos[second as usize]);
    pulse(&mut b, u, p.duration + Fp::ONE);
    assert!(b.enemy_casting_held.instances.is_empty());
}

#[test]
// TEXT EnemySkill initCooldown.cooldown.maxTriggerTime "技能按初始冷却和冷却时间释放，并受次数限制"
fn readiness_sp_and_exhaustion_control_real_payload_and_failed_cast_has_no_start() {
    let (mut b, u, _, p) = field("enemy_2042_syboss/Modes/S2/Skills/StunAOE");
    unit(&mut b, Side::Ally, Cell { row: 1, col: 2 });
    let mut plan = (*p).clone();
    plan.auto = true;
    plan.max_trigger = 1;
    plan.sp_cost = Fp::from_int(2);
    plan.cooldown = Fp::from_int(5);
    plan.mode = None;
    let t = b.world.enemy[u as usize].unwrap().template as usize;
    b.level.enemies[t].skills = vec![crate::enemy_skill::EnemySkillImpl::CastingBuff {
        plan: Arc::new(plan),
    }];
    b.world.enemy_skill_cd[u as usize] = vec![(Fp::ONE, 0)];
    b.enemy_casting_tick(u);
    assert_eq!(starts(&b), 0);
    b.world.enemy_sp[u as usize] = Fp::ZERO;
    b.dt = Fp::ONE;
    b.enemy_casting_tick(u);
    assert_eq!(starts(&b), 0);
    b.world.enemy_sp[u as usize] = Fp::from_int(2);
    b.dt = Fp::ZERO;
    b.enemy_casting_tick(u);
    assert_eq!(starts(&b), 1);
    assert_eq!(b.world.enemy_sp[u as usize], Fp::ZERO);
    assert_eq!(b.world.enemy_skill_cd[u as usize][0], (Fp::from_int(5), 1));
    b.enemy_casting_interrupt(u, None);
    b.world.enemy_sp[u as usize] = Fp::from_int(10);
    b.world.enemy_skill_cd[u as usize][0].0 = Fp::ZERO;
    b.enemy_casting_tick(u);
    assert_eq!(starts(&b), 1);
    let cx = crate::systems::nodes::Ctx {
        source: Some(u),
        target: Some(u),
        ..Default::default()
    };
    let check = crate::enemy_casting_trace::Plan::TriggerSkill {
        owner: crate::nodes::Role::Source,
        target: crate::nodes::Role::Source,
        name: p.prefab_key.clone(),
        active: false,
        ready: true,
        force_selector: false,
        interrupt: 0,
        clear_palsy: false,
        direct: true,
    };
    assert!(!b.run_casting_trace_op(&cx, &check));
    assert_eq!(starts(&b), 1);
}

#[test]
// TEXT enemy_2134_shrshep Blink.cooldown "受到攻击时向后传送一段距离"
fn blink_moves_back_two_real_cells_and_keeps_its_cooldown_buff() {
    let (mut b, u, i, _) = field("enemy_2134_shrshep/Skills/Blink");
    let ground = b.level.tiles.iter().find(|t| t.walkable()).unwrap().clone();
    for t in &mut b.level.tiles {
        *t = ground.clone();
    }
    b.world.pos[u as usize] = crate::route::centre(Cell { row: 2, col: 3 });
    b.world.facing[u as usize] = 1;
    assert!(b.casting_start(u, i, Some(u)));
    pulse(&mut b, u, Fp::ZERO);
    assert_eq!(
        b.world.pos[u as usize],
        crate::route::centre(Cell { row: 2, col: 1 }),
        "{:?}",
        b.refused
    );
    let id = b.buffs.by_owner[u as usize]
        .iter()
        .copied()
        .find(|&id| b.buffs.spec_of(id).key == "enemy_shrshep_cooldown")
        .unwrap();
    assert_eq!(b.buffs.spec_of(id).life, Some(Fp::from_int(10)));
    assert_eq!(b.buffs.insts[id as usize].source, Some(u));
    assert_eq!(starts(&b), 1);
}

#[test]
// TEXT enemy_1436_dsdivi_2 0 "生命值首次低于一半时，分裂自身"
fn split_uses_the_owners_route_and_copies_actual_hp_ratio_after_animation() {
    let (mut b, u, i, p) = field("enemy_1436_dsdivi_2/Skills/0");
    let ground = b.level.tiles.iter().find(|t| t.walkable()).unwrap().clone();
    for t in &mut b.level.tiles {
        *t = ground.clone();
    }
    let route = b.level.routes.iter().position(|r| r.is_some()).unwrap() as u16;
    assert!(b.plans[route as usize].is_some());
    b.world.mover[u as usize] = Some(crate::world::Mover {
        plan: route,
        step: 0,
        wait_until: None,
        speed_per_tick: Fp::ONE,
        fragment_start: Fp::ZERO,
        wave_start: Fp::ZERO,
    });
    b.world.hp[u as usize] = Fp::from_int(4000);
    assert!(b.casting_start(u, i, Some(u)));
    assert_eq!(b.live_enemies.len(), 1);
    pulse(&mut b, u, p.pre_delay);
    assert_eq!(b.live_enemies.len(), 2, "{:?}", b.refused);
    let child = b.live_enemies[1];
    let e = b.world.enemy[child as usize].unwrap();
    assert_eq!(
        b.level.enemies[e.template as usize].prefab,
        "enemy_1436_dsdivi_2"
    );
    let ratio = b.world.hp[child as usize].div(b.world.stats[child as usize].max_hp);
    assert!((ratio - Fp::from_data(0.4)).abs() < Fp::from_data(0.001));
    assert!(b
        .buffs
        .contains_enabled(child, "dsdivi_tr_1[split_mark]", None));
    assert!(b.world.mover[child as usize].is_some());
    pulse(&mut b, u, p.duration + Fp::ONE);
    assert!(!b.buffs.contains_enabled(u, "dsdivi_tr_1[unmovable]", None));
}
