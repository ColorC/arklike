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
    b.world.unit_meta[u as usize].category = 1;
    if side == Side::Enemy {
        b.world.unit_meta[u as usize].native_kind = "Enemy";
    }
    b.world.motion[u as usize].current_tile = Some(cell);
    u
}
fn field_at(
    path: &str,
    compile_path: &str,
) -> (
    Battle<Events>,
    Uid,
    usize,
    Arc<crate::enemy_casting_buff::Plan>,
) {
    let scope: serde_json::Value = serde_json::from_str(include_str!(
        "../../ak_game/fixtures/text_enemy_casting_owner_action_hosts_members.json"
    ))
    .unwrap();
    let row = scope["component_objects"]
        .as_array()
        .unwrap()
        .iter()
        .chain(scope["skill_object_contexts"].as_array().unwrap().iter())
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
    let plan = Arc::new(
        crate::enemy_casting_buff::compile_component(&b.level.enemies[t], compile_path).unwrap(),
    );
    let i = 912;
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
fn field(
    path: &str,
) -> (
    Battle<Events>,
    Uid,
    usize,
    Arc<crate::enemy_casting_buff::Plan>,
) {
    field_at(path, path)
}
fn pulse(b: &mut Battle<Events>, u: Uid, at: Fp) {
    b.play_time = at;
    b.enemy_casting_tick(u);
    b.enemy_active_buff_tick(u);
    b.enemy_casting_tile_tick_all().unwrap();
}
fn passive(b: &mut Battle<Events>, owner: Uid, path: &str) {
    let t = b.world.enemy[owner as usize].unwrap().template as usize;
    let ability = b.level.enemies[t]
        .comp
        .abilities
        .iter()
        .find(|a| a.path == path && matches!(a.kind, crate::component::CKind::Passive { .. }))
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
        b.add_buff(spec, owner, Some(owner));
    }
}

#[test]
// TEXT enemy_10065_ftzlc onfire "可以被灼藤或灼芯点燃"
fn onfire_cast_holds_only_its_own_switch_buff_and_cleans_on_end_or_interrupt() {
    for id in ["enemy_10065_ftzlc", "enemy_10065_ftzlc_2"] {
        for interrupt in [false, true] {
            let path = format!("{id}/Modes/Default/Body/Skills/onfire");
            let (mut b, u, i, p) = field(&path);
            let epoch = b.node_refusal_epoch;
            assert!(b.casting_start_attached(u, i, Some(u), p.clone()));
            assert!(b
                .buffs
                .contains_enabled(u, "enemy_ftzlc[switch_mode]", None));
            assert!(p.duration > Fp::ZERO);
            if interrupt {
                b.enemy_casting_interrupt(u, Some(&path));
            } else {
                pulse(&mut b, u, p.duration);
            }
            b.flush_finished_buffs_native(u);
            assert!(!b
                .buffs
                .contains_enabled(u, "enemy_ftzlc[switch_mode]", None));
            assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode, 1);
            assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
        }
    }
}
#[test]
// TEXT enemy_1406_chghmr PowerHit "每次被阻挡后，首次攻击的攻击力大幅提升"
fn powerhit_runs_owner_actions_at_hit_and_not_at_start_or_interrupt() {
    for id in ["enemy_1406_chghmr", "enemy_1406_chghmr_2"] {
        let path = format!("{id}/Skills/PowerHit");
        let (mut b, u, i, p) = field(&path);

        assert_eq!(p.action_events.len(), 1);
        assert_eq!(p.action_events[0].0, 4);
        let victim = unit(&mut b, Side::Ally, Cell { row: 1, col: 1 });
        b.world.blocked_by[u as usize] = Some(victim);
        let mut mark = crate::buff::BuffSpec::simple(
            "enemy_chghmr_damage_up[mark]",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        );
        mark.native_ability_events_empty = true;
        mark.trigger_actions_known_empty = true;
        let mark = b.buffs.register(mark);
        b.add_buff(mark, u, Some(u));
        assert!(b.casting_start_attached(u, i, Some(victim), p.clone()));
        let hp = b.world.hp[victim as usize];
        b.enemy_casting_interrupt(u, Some(&path));
        assert_eq!(b.world.hp[victim as usize], hp);
        assert!(b
            .buffs
            .contains_enabled(u, "enemy_chghmr_damage_up[mark]", None));
        assert!(b.casting_start_attached(u, i, Some(victim), p.clone()));
        pulse(&mut b, u, p.pre_delay);
        assert!(!b
            .buffs
            .contains_enabled(u, "enemy_chghmr_damage_up[mark]", None));
        let scale = p.damage.unwrap().1;
        let mut attrs = b.world.attrs[u as usize];
        attrs.recompute(
            p.during
                .iter()
                .flat_map(|d| &d.buffs)
                .flat_map(|b| b.mods.iter().copied()),
        );
        assert!(
            (b.world.hp[victim as usize] - (hp - attrs.get(Attr::Atk).mul(scale))).abs()
                < Fp::from_data(0.001)
        );
    }
}
#[test]
// TEXT enemy_10075_mpwrj Boom "对周围造成大量法术伤害"
fn boom_damages_selected_allies_then_kills_the_owner() {
    let path = "enemy_10075_mpwrj/Modes/Default/Body/Skills/Boom";
    let (mut b, u, i, p) = field(path);
    let near = unit(&mut b, Side::Ally, Cell { row: 1, col: 1 });
    let col = b.level.width - 1;
    let far = unit(&mut b, Side::Ally, Cell { row: 0, col });
    let hp = b.world.hp[near as usize];
    let far_hp = b.world.hp[far as usize];
    let epoch = b.node_refusal_epoch;
    assert!(b.casting_start_attached(u, i, Some(near), p.clone()));
    assert!(b.world.alive[u as usize]);
    pulse(&mut b, u, p.pre_delay);
    assert!(
        (b.world.hp[near as usize] - (hp - Fp::from_int(100).mul(p.damage.unwrap().1))).abs()
            < Fp::from_data(0.001)
    );
    assert_eq!(b.world.hp[far as usize], far_hp);
    assert!(!b.world.alive[u as usize]);
    assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
}
#[test]
// TEXT enemy_2057_smkght Victory "攻击速度、移动速度、防御力、法术抗性大幅提升"
fn victory_applies_authored_permanent_owner_stats_and_clears_mark_at_finish() {
    let path = "enemy_2057_smkght/Skills/Victory";
    let (mut b, u, i, p) = field(path);
    let buff = p
        .events
        .iter()
        .flat_map(|(_, _, bs)| bs)
        .find(|b| b.key == "enemy_smkght_victory[buff]")
        .unwrap();
    assert_eq!(buff.life, None);
    assert_eq!(buff.mods.len(), 4);
    let expected = buff.mods.clone();
    let mut expected_attrs = b.world.attrs[u as usize];
    expected_attrs.recompute(expected.iter().copied());
    let mut marker = crate::buff::BuffSpec::simple(
        "victory_mark",
        crate::buff::SourceKind::EnemyTalent,
        None,
        vec![],
    );
    marker.native_ability_events_empty = true;
    marker.trigger_actions_known_empty = true;
    let marker = b.buffs.register(marker);
    b.add_buff(marker, u, Some(u));
    assert!(b.casting_start_attached(u, i, Some(u), p.clone()));
    pulse(&mut b, u, p.pre_delay);
    assert!(b
        .buffs
        .contains_enabled(u, "enemy_smkght_victory[buff]", None));
    assert!(b.buffs.contains_enabled(u, "victory_mark", None));
    pulse(&mut b, u, p.duration);
    assert!(!b.buffs.contains_enabled(u, "victory_mark", None));
    for (attr, _, _) in expected {
        assert_eq!(
            b.world.attrs[u as usize].get(attr),
            expected_attrs.get(attr)
        );
    }
}
#[test]
// TEXT enemy_2008_flking RefreshShield "周期性地添加正比于自身最大生命值的伤害防护屏障"
fn shield_capacity_reads_live_owner_max_hp_before_nested_buff_start() {
    let path = "enemy_2008_flking/SKills/RefreshShield";
    let (mut b, u, i, p) = field(path);
    let epoch = b.node_refusal_epoch;
    assert_eq!(p.owner_dynamic.unwrap().0, Attr::MaxHp);
    let capacity = b.world.attrs[u as usize]
        .get(Attr::MaxHp)
        .mul(p.owner_dynamic.unwrap().1);
    assert!(b.casting_start_attached(u, i, Some(u), p.clone()));
    pulse(&mut b, u, p.pre_delay);
    let shield = b.buffs.by_owner[u as usize]
        .iter()
        .copied()
        .find(|&id| {
            !b.buffs.insts[id as usize].finished && b.buffs.spec_of(id).key == "flking_shield[core]"
        })
        .unwrap();
    let g = b.buffs.spec_of(shield).graph.as_ref().unwrap();
    let slot = g.rt_keys.iter().position(|k| k == "dynamic").unwrap();
    assert_eq!(
        b.bb_get(shield, crate::nodes::BbRef::Rt(slot as u8)),
        Some(capacity.as_f32())
    );
    let source = unit(&mut b, Side::Ally, Cell { row: 1, col: 1 });
    let hp = b.world.hp[u as usize];
    b.deal_normal_damage_ex(
        source,
        u,
        Fp::from_int(100),
        crate::data::DamageType::True,
        Fp::ZERO,
        Fp::ZERO,
        false,
    );
    assert_eq!(b.world.hp[u as usize], hp);
    assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
}

#[test]
// TEXT enemy_1511_mdrock BuffDuringCasting "释放技能直接夺取最近的非敌方留声机；周期性刷新屏障"
fn mudrock_cast_protection_is_owned_for_the_actual_cast_only() {
    for name in ["Occupy", "RefreshShield"] {
        for interrupt in [false, true] {
            let path = format!("enemy_1511_mdrock/Skills/{name}");
            let (mut b, u, i, p) = field(&path);
            let epoch = b.node_refusal_epoch;
            assert_eq!(
                p.during
                    .iter()
                    .flat_map(|d| &d.buffs)
                    .filter(|b| b.key.starts_with("mdrock_c["))
                    .count(),
                2
            );
            assert!(b.casting_start_attached(u, i, Some(u), p.clone()));
            assert!(b
                .buffs
                .contains_enabled(u, "mdrock_c[unbalance_immune]", None));
            assert!(b
                .buffs
                .contains_enabled(u, "mdrock_c[stunned_immune]", None));
            assert_ne!(b.buffs.owner_immune(u) & crate::buff::ABN_STUNNED, 0);
            if interrupt {
                b.enemy_casting_interrupt(u, Some(&path));
            } else {
                pulse(&mut b, u, p.duration);
            }
            b.flush_finished_buffs_native(u);
            assert!(!b
                .buffs
                .contains_enabled(u, "mdrock_c[unbalance_immune]", None));
            assert!(!b
                .buffs
                .contains_enabled(u, "mdrock_c[stunned_immune]", None));
            assert_eq!(b.buffs.owner_immune(u) & crate::buff::ABN_STUNNED, 0);
            assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
        }
    }
}
#[test]
// TEXT enemy_2082_skzdd Shield_S1 "一定距离之外的单位造成的物理与法术伤害大幅降低"
fn shield_distance_uses_the_actual_source_and_excludes_true_damage() {
    let path = "enemy_2082_skzdd/Modes/Default/Body/Skills/SpawnEnemy_S1";
    let (mut b, u, _, _) = field(path);
    let shield = "enemy_2082_skzdd/Modes/Default/Body/Talents/Shield_S1";
    let t = b.world.enemy[u as usize].unwrap().template as usize;
    let board = crate::enemy_casting_buff::board(&b.level.enemies[t], shield);
    println!("DISTANCE_BOARD {board:?}");
    passive(&mut b, u, shield);
    let epoch = b.node_refusal_epoch;
    let src = unit(&mut b, Side::Ally, Cell { row: 1, col: 1 });
    for dt in [
        crate::data::DamageType::Physical,
        crate::data::DamageType::Magical,
        crate::data::DamageType::True,
    ] {
        b.world.pos[src as usize] = b.world.pos[u as usize];
        let hp = b.world.hp[u as usize];
        b.deal_normal_damage_ex(src, u, Fp::from_int(100), dt, Fp::ZERO, Fp::ZERO, false);
        assert!((b.world.hp[u as usize] - (hp - Fp::from_int(100))).abs() < Fp::from_data(0.001));
        b.world.pos[src as usize] = (Fp::from_int(100), Fp::from_int(100));
        let hp = b.world.hp[u as usize];
        b.deal_normal_damage_ex(src, u, Fp::from_int(100), dt, Fp::ZERO, Fp::ZERO, false);
        let resistance = board
            .iter()
            .find(|(k, _)| k == "damage_resistance")
            .unwrap()
            .1;
        let expected = if dt == crate::data::DamageType::True {
            Fp::from_int(100)
        } else {
            Fp::from_int(100).mul(Fp::ONE - Fp::from_data(resistance))
        };
        assert!((b.world.hp[u as usize] - (hp - expected)).abs() < Fp::from_data(0.002));
    }
    assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
}

#[test]
// TEXT enemy_1351_yhhshp Boom_ally/Boom_enemy "爆炸对周围所有友方单位造成法术伤害；爆炸并治疗周围所有友方单位"
fn steam_explosions_apply_their_actual_heal_or_damage_and_kill_only_the_caster() {
    for name in ["Boom_ally", "Boom_enemy"] {
        let path = format!("enemy_1351_yhhshp/Skills/{name}");
        let (mut b, u, i, p) = field(&path);
        let target = unit(&mut b, Side::Ally, Cell { row: 1, col: 1 });
        b.world.hp[target as usize] = Fp::from_int(5000);
        let friendly = unit(&mut b, Side::Enemy, Cell { row: 1, col: 1 });
        let friendly_hp = b.world.hp[friendly as usize];
        let epoch = b.node_refusal_epoch;
        assert!(b.casting_start_attached(u, i, Some(u), p.clone()));
        assert!(b.world.alive[u as usize]);
        assert_eq!(b.world.hp[target as usize], Fp::from_int(5000));
        pulse(&mut b, u, p.pre_delay);
        let t = b.world.enemy[u as usize].unwrap().template as usize;
        let bb = crate::enemy_casting_buff::board(&b.level.enemies[t], &path);
        let key = if name == "Boom_ally" {
            "heal_scale"
        } else {
            "atk_scale"
        };
        let scale = bb.iter().find(|(k, _)| k == key).map(|v| v.1).unwrap_or(1.);
        let expected = Fp::from_int(5000)
            + Fp::from_int(100)
                .mul(Fp::from_data(scale))
                .mul(if name == "Boom_ally" {
                    Fp::ONE
                } else {
                    -Fp::ONE
                });
        assert!(
            (b.world.hp[target as usize] - expected).abs() < Fp::from_data(0.001),
            "{name}: {:?}",
            b.refused
        );
        assert_eq!(b.world.hp[friendly as usize], friendly_hp);
        assert!(!b.world.alive[u as usize]);
        assert!(b.world.alive[friendly as usize]);
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    }
}
#[test]
// TEXT enemy_1151_dslntc Scream "受伤后进入临战状态，对周围持续造成神经损伤"
fn scream_listener_and_named_attack_keep_real_targets_and_element_amount() {
    for id in ["enemy_1151_dslntc", "enemy_1151_dslntc_2"] {
        let path = format!("{id}/Mode/Normal/Talent/Scream");
        let (mut b, u, i, plan) = field(&path);
        let target = unit(&mut b, Side::Ally, Cell { row: 1, col: 1 });
        let friendly = unit(&mut b, Side::Enemy, Cell { row: 1, col: 1 });
        let t = b.world.enemy[u as usize].unwrap().template as usize;
        let bb = crate::enemy_casting_buff::board(&b.level.enemies[t], &path);
        let ratio = bb.iter().find(|(k, _)| k == "ep_damage_ratio").unwrap().1;
        passive(&mut b, u, &path);
        let epoch = b.node_refusal_epoch;
        b.dt = Fp::ONE;
        b.tick_buffs(u);
        assert_eq!(
            b.world.element[target as usize].bar[1],
            Fp::from_int(100).mul(Fp::from_data(ratio))
        );
        assert_eq!(b.world.element[friendly as usize].bar[1], Fp::ZERO);
        assert!(plan.damage.is_none());
        assert!(plan.element.is_some());
        assert!(b.casting_start_attached(u, i, None, plan.clone()));
        pulse(&mut b, u, plan.pre_delay);
        assert_eq!(
            b.world.element[target as usize].bar[1],
            Fp::from_int(200).mul(Fp::from_data(ratio))
        );
        assert_eq!(b.world.hp[target as usize], Fp::from_int(10000));

        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    }
}
#[test]
// TEXT enemy_1121_lifbos Liberty "第一次解放时同时解放全场敌人"
fn liberty_once_copies_the_named_ability_string_through_the_child_buff() {
    for id in ["enemy_1121_lifbos", "enemy_1121_lifbos_2"] {
        let path = format!("{id}/Modes/L/Talents/Liberty");
        let named = format!("{id}/Modes/L/LibertyOthersAbility");
        let (mut b, u, _, plan) = field_at(&path, &named);
        let t = b.world.enemy[u as usize].unwrap().template as usize;
        let handle = b.level.enemies[t]
            .comp
            .abilities
            .iter()
            .position(|a| a.path == named)
            .unwrap();
        let locked = unit(&mut b, Side::Enemy, Cell { row: 1, col: 2 });
        b.world.enemy[locked as usize] = b.world.enemy[u as usize];
        b.world.comp[locked as usize] = b.world.comp[u as usize].clone();
        b.world.comp[locked as usize].as_mut().unwrap().mode = 0;
        b.live_enemies.push(locked);
        let mut confinement = crate::buff::BuffSpec::simple(
            "enemy_confinement",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        );
        confinement.native_ability_events_empty = true;
        confinement.trigger_actions_known_empty = true;
        let confinement = b.buffs.register(confinement);
        b.add_buff(confinement, locked, Some(locked));
        b.comp_attach(u, t, handle);
        let epoch = b.node_refusal_epoch;
        passive(&mut b, u, &path);
        assert!(b.buffs.contains_enabled(u, "lifbos_trigger_ability", None));
        assert!(
            b.enemy_casting_held
                .casts
                .values()
                .any(|c| c.plan.path == named),
            "{:?}",
            b.refused
        );
        let casts = b.enemy_casting_held.casts.len();
        passive(&mut b, u, &path);
        assert_eq!(b.enemy_casting_held.casts.len(), casts);
        pulse(&mut b, u, plan.pre_delay);
        assert_eq!(b.world.comp[locked as usize].as_ref().unwrap().mode, 2);
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    }
}

#[test]
// TEXT enemy_2039_syskad Reborn "充能完成后变身"
// TEXT enemy_2082_skzdd Reborn/RebornS2 "进入第二形态；思维混乱时进入第三形态"
fn reborn_owner_handles_wait_then_restore_authored_hp_and_mode_once() {
    for path in [
        "enemy_2039_syskad/Modes/Monster/Talents/Reborn",
        "enemy_2082_skzdd/Modes/Default/Body/Talents/Reborn",
        "enemy_2082_skzdd/Modes/S2/Body/Talents/RebornS2",
    ] {
        let (mut b, u, _, _) = field(path);
        let t = b.world.enemy[u as usize].unwrap().template as usize;
        let (_, a) = b.level.enemies[t]
            .comp
            .abilities
            .iter()
            .enumerate()
            .find(|(_, a)| {
                a.path == path && matches!(a.kind, crate::component::CKind::Reborn { .. })
            })
            .unwrap();
        let crate::component::CKind::Reborn {
            max,
            duration,
            hp_ratio,
            handle,
            ..
        } = a.kind.clone()
        else {
            unreachable!()
        };
        let h = handle.unwrap();
        let epoch = b.node_refusal_epoch;
        if max == 0 {
            assert!(!b.comp_try_fake_death(u, None));
            assert!(!b.reborning(u));
            continue;
        }
        assert!(b.comp_try_fake_death(u, None), "{path}: {:?}", b.refused);
        assert!(b.reborning(u));
        assert!(!b.comp_try_fake_death(u, None));
        b.dt = duration - Fp::from_data(0.001);
        b.play_time = b.dt;
        b.comp_reborn_tick(u);
        assert!(b.reborning(u));
        b.dt = Fp::from_data(0.002);
        b.play_time = duration + Fp::from_data(0.001);
        b.comp_reborn_tick(u);
        assert!(!b.reborning(u), "{path}: {:?}", b.refused);
        assert!(b.world.alive[u as usize]);
        assert_eq!(
            b.world.hp[u as usize],
            b.world.attrs[u as usize].get(Attr::MaxHp).mul(hp_ratio)
        );
        if let Some(mode) = h.mode {
            assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode, mode);
        }
        assert_eq!(b.node_refusal_epoch, epoch, "{path}: {:?}", b.refused);
    }
}
#[test]
// TEXT enemy_2082_skzdd SpawnEnemy_S1/SpawnEnemy_S2/SpawnToken_S2 "每隔一段时间召唤数个圣卫自动机；进入第二形态后立刻召唤数个圣卫坚盾"
fn spawn_skills_advance_their_own_authored_branch_and_create_actual_enemies() {
    for path in [
        "enemy_2082_skzdd/Modes/Default/Body/Skills/SpawnEnemy_S1",
        "enemy_2082_skzdd/Modes/S2/Body/Skills/SpawnEnemy_S2",
        "enemy_2082_skzdd/Modes/S2/Body/Skills/SpawnToken_S2",
    ] {
        let (mut b, u, i, p) = field(path);
        let epoch = b.node_refusal_epoch;
        let before = b.world.len();
        assert!(b.casting_start_attached(u, i, Some(u), p.clone()));
        pulse(&mut b, u, p.pre_delay);
        for _ in 0..600 {
            b.frame += 1;
            b.play_time += b.dt;
            b.phase_branches();
        }
        println!(
            "SPAWN {path} live={} before={before} deferred={}",
            b.live_enemies.len(),
            b.enemy_casting_held.casts.len()
        );
        assert!(b.world.len() > before, "{path}: {:?}", b.refused);
        assert!((before..b.world.len()).all(|x| b.world.alive[x]));
        if path.ends_with("SpawnToken_S2") {
            assert!(
                (before..b.world.len()).any(|x| b.world.unit_meta[x].predefined
                    && b.world.unit_meta[x].id.starts_with("trap_763_skzddd"))
            );
        } else {
            assert!((before..b.world.len()).any(|x| b.world.enemy[x].is_some()));
        }
        let expected = (before..b.world.len())
            .filter_map(|x| b.world.enemy[x])
            .flat_map(|e| {
                let t = &b.level.enemies[e.template as usize];
                t.comp
                    .refused
                    .iter()
                    .map(|r| format!("{}:{r}", t.key))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        assert_eq!(
            b.node_refusal_epoch - epoch,
            expected.len() as u64,
            "{path}: {:?}",
            b.refused
        );
        for diagnostic in expected {
            assert!(b.refused.iter().any(|(_, r)| *r == diagnostic));
        }
    }
}

#[test]
// TEXT enemy_1545_shpkg Shield/Shield_2 "绒毛屏障存在时受到的物理及法术伤害大幅降低"
fn sheep_shield_uses_each_modes_board_and_retains_real_counter() {
    for path in [
        "enemy_1545_shpkg/Modes/Default/Body/Talents/Shield",
        "enemy_1545_shpkg/Modes/Reborn/Body/Talents/Shield_2",
    ] {
        let (mut b, u, i, p) = field(path);
        let epoch = b.node_refusal_epoch;
        passive(&mut b, u, path);
        assert!(b
            .buffs
            .contains_enabled(u, "enemy_shpkg_shield_checker", None));
        assert!(b.casting_start_attached(u, i, Some(u), p.clone()));
        pulse(&mut b, u, p.pre_delay);
        assert!(
            b.buffs.contains_enabled(u, "enemy_shpkg_shield", None),
            "{:?}",
            b.refused
        );
        let source = unit(&mut b, Side::Ally, Cell { row: 1, col: 1 });
        let hp = b.world.hp[u as usize];
        b.deal_normal_damage_ex(
            source,
            u,
            Fp::from_int(100),
            crate::data::DamageType::Physical,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        let t = b.world.enemy[u as usize].unwrap().template as usize;
        let bb = crate::enemy_casting_buff::board(&b.level.enemies[t], path);
        let resistance = bb.iter().find(|(k, _)| k == "damage_resistance").unwrap().1;
        assert!(
            (b.world.hp[u as usize]
                - (hp - Fp::from_int(100).mul(Fp::ONE - Fp::from_data(resistance))))
            .abs()
                < Fp::from_data(0.001)
        );
        let mut fountain = crate::buff::BuffSpec::simple(
            "stmpq_s_buff",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        );
        fountain.native_ability_events_empty = true;
        fountain.trigger_actions_known_empty = true;
        let fountain = b.buffs.register(fountain);
        b.add_buff(fountain, source, Some(source));
        b.deal_normal_damage_ex(
            source,
            u,
            Fp::from_int(100),
            crate::data::DamageType::Physical,
            Fp::ZERO,
            Fp::ZERO,
            false,
        );
        let checker = b.buffs.by_owner[u as usize]
            .iter()
            .copied()
            .find(|&id| {
                !b.buffs.insts[id as usize].finished
                    && b.buffs.spec_of(id).key == "enemy_shpkg_shield_checker"
            })
            .unwrap();
        let graph = b.buffs.spec_of(checker).graph.as_ref().unwrap();
        let slot = graph
            .rt_keys
            .iter()
            .position(|k| k == "curr_value")
            .unwrap();
        assert_eq!(
            b.bb_get(checker, crate::nodes::BbRef::Rt(slot as u8)),
            Some(148.)
        );
        for _ in 0..74 {
            b.deal_normal_damage_ex(
                source,
                u,
                Fp::from_int(100),
                crate::data::DamageType::Physical,
                Fp::ZERO,
                Fp::ZERO,
                false,
            );
        }

        for _ in 0..5 {
            let until = b
                .enemy_casting_held
                .casts
                .iter()
                .filter(|((owner, _), _)| *owner == u)
                .map(|(_, c)| c.end_at)
                .max();
            if let Some(until) = until {
                pulse(&mut b, u, until);
            } else {
                break;
            }
        }
        b.flush_finished_buffs_native(u);
        assert!(
            !b.buffs.contains_enabled(u, "enemy_shpkg_shield", None),
            "counter={:?}, casts={:?}, refused={:?}",
            b.bb_get(checker, crate::nodes::BbRef::Rt(slot as u8)),
            b.enemy_casting_held.casts.keys().collect::<Vec<_>>(),
            b.refused
        );
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    }
}
#[test]
// TEXT enemy_1545_shpkg DyeAttackTarget "使攻击目标所在地块产生洋红蒸汽"
fn before_target_modifier_dyes_the_actual_hit_tile_only_for_an_attack_family() {
    let path = "enemy_1545_shpkg/Modes/Default/Body/Talents/Shield";
    let (mut b, u, _, _) = field(path);
        b.act27_test_init();
    passive(&mut b, u, "enemy_1545_shpkg/Talents/DyeAttackTarget");
    let target = unit(&mut b, Side::Ally, Cell { row: 1, col: 2 });
    let epoch = b.node_refusal_epoch;
    b.deal_normal_damage_ex(
        u,
        target,
        Fp::from_int(10),
        crate::data::DamageType::Magical,
        Fp::ZERO,
        Fp::ZERO,
        false,
    );
    assert_eq!(b.act27_test_cells().get(&(1, 2)), Some(&2));
    assert!(!b.act27_test_cells().contains_key(&(1, 1)));
    b.act27_test_clear();
    b.deal_buff_damage(
        u,
        target,
        Fp::from_int(10),
        crate::data::DamageType::Magical,
    );
    assert!(!b.act27_test_cells().contains_key(&(1, 2)));
    assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
}

#[test]
// TEXT enemy_1545_shpkg Burst_2_Trigger "只会掉落至地面后再释放不小心爆炸"
fn named_burst_trigger_starts_the_original_mode_two_skill() {
    let path = "enemy_1545_shpkg/Modes/Reborn/Body/Talents/Burst_2_Trigger";
    let (mut b, u, i, p) = field(path);
    let epoch = b.node_refusal_epoch;
    assert!(b.casting_start_attached(u, i, Some(u), p.clone()));
    pulse(&mut b, u, p.pre_delay);
    assert!(
        b.enemy_casting_held
            .casts
            .values()
            .any(|c| c.plan.path.ends_with("/Burst_2")),
        "{:?}",
        b.refused
    );
    assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
}
#[test]
// TEXT enemy_1351_yhhshp ally_buff_trigger/ally_debuff_trigger "所处地块生成洋红蒸汽时；所处地块生成纯白水汽时"
fn only_the_matching_steam_side_and_discovered_marker_trigger_the_named_boom() {
    for (name, skill, side) in [
        ("ally_buff_trigger", "Boom_ally", 1),
        ("ally_debuff_trigger", "Boom_enemy", 2),
    ] {
        let path = format!("enemy_1351_yhhshp/Talents/{name}");
        let cast = format!("enemy_1351_yhhshp/Skills/{skill}");
        let (mut b, u, _, _) = field_at(&path, &cast);
        b.act27_test_init();
        let t = b.world.enemy[u as usize].unwrap().template as usize;
        let index = b.level.enemies[t]
            .comp
            .abilities
            .iter()
            .position(|a| a.path == path)
            .unwrap();
        b.comp_attach(u, t, index);
        assert!(b.enemy_casting_held.casts.is_empty());
        // The map's reveal listener supplies the real discovery marker.
        let mut mark = crate::buff::BuffSpec::simple(
            "enemy_yhhshp_mark",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        );
        mark.native_ability_events_empty = true;
        mark.trigger_actions_known_empty = true;
        let mark = b.buffs.register(mark);
        b.add_buff(mark, u, Some(u));
        b.act27_test_force_side(crate::data::Cell{row:1,col:1},if side == 1 { 2 } else { 1 });
        b.comp_update(u);
        assert!(b
            .enemy_casting_held
            .casts
            .values()
            .all(|c| c.plan.path != cast));
        b.enemy_casting_interrupt(u, None);
        b.add_buff(mark, u, Some(u));
        b.act27_test_force_side(crate::data::Cell{row:1,col:1},side);
        let epoch = b.node_refusal_epoch;
        b.comp_update(u);
        assert!(
            b.enemy_casting_held
                .casts
                .values()
                .any(|c| c.plan.path == cast),
            "{:?}",
            b.refused
        );
        assert!(!b.buffs.contains_enabled(u, "enemy_yhhshp_mark", None));
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    }
}

#[test]
// TEXT enemy_10065_ftzlc Ability0 "可以被灼藤或灼芯点燃"
fn burn_listener_requires_the_mark_and_calls_the_same_onfire_skill() {
    for id in ["enemy_10065_ftzlc", "enemy_10065_ftzlc_2"] {
        let path = format!("{id}/Modes/Default/Body/Skills/onfire");
        let (mut b, u, _, _) = field(&path);
        passive(
            &mut b,
            u,
            &format!("{id}/Modes/Default/Body/GeneralAbilities/Ability0"),
        );
        let epoch = b.node_refusal_epoch;
        b.dt = Fp::from_data(0.2);
        b.tick_buffs(u);
        assert!(b.enemy_casting_held.casts.is_empty());
        let mut mark = crate::buff::BuffSpec::simple(
            "enemy_ftsjc[burn_mark]",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        );
        mark.native_ability_events_empty = true;
        mark.trigger_actions_known_empty = true;
        let mark = b.buffs.register(mark);
        b.add_buff(mark, u, Some(u));
        b.tick_buffs(u);
        assert!(
            b.enemy_casting_held
                .casts
                .values()
                .any(|c| c.plan.path == path),
            "{:?}",
            b.refused
        );
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    }
}
