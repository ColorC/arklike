#[cfg(all(test, feature = "repo-tests"))]
pub(crate) mod tests {
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        battle::Battle,
        data::Level,
        event::{NullSink, Side},
        fp::Fp,
    };
    pub(crate) fn field(level: &str, id: &str) -> (Battle<NullSink>, u32, usize) {
        let data = crate::c10e_tests::data().unwrap();
        let mut snapshot = crate::c13_tests::basic();
        snapshot.level_id = level.into();
        let mut template = Level::load(data, &snapshot)
            .unwrap()
            .enemies
            .into_iter()
            .find(|t| t.prefab == id)
            .unwrap();
        // The effect uses real enemy data; this controlled unit field does not
        // depend on route compilation or run a stage/scheduler.
        template.key = id.into();
        let mut b = Battle::new(data, &crate::c13_tests::basic(), NullSink, false).unwrap();
        b.level.enemies[0] = template;
        b.register_comp_specs();
        b.graph_ev_mask = b
            .buffs
            .specs
            .iter()
            .filter_map(|s| s.graph.as_ref())
            .fold(0, |mask, g| mask | g.ev_mask());
        let ranges = b
            .buffs
            .specs
            .iter()
            .filter_map(|s| s.graph.as_ref())
            .flat_map(|g| g.range_ids())
            .collect::<std::collections::BTreeSet<_>>();
        for id in ranges {
            if let Some(grids) = data.range_grids(&id) {
                b.range_grids.insert(id, grids);
            }
        }
        let source = b.level.enemies[0].clone();
        assert!(source.block_volume_known);
        let mut raw = [Fp::ZERO; N_ATTR];
        for (key, value) in [
            (Attr::MaxHp, source.max_hp),
            (Attr::Atk, source.atk),
            (Attr::Def, source.def),
            (Attr::MagicResistance, source.res),
            (Attr::MoveSpeed, source.move_speed),
            (Attr::AttackSpeed, source.attack_speed),
            (Attr::BaseAttackTime, source.base_attack_time),
            (Attr::BlockCnt, Fp::from_int(source.block_cnt)),
            (Attr::TauntLevel, source.taunt_level),
            (Attr::HpRecoveryPerSec, source.hp_recovery),
            (Attr::SpRecoveryPerSec, Fp::ONE),
            (Attr::SpRecoverRatio, Fp::ONE),
            (Attr::SlowDown, Fp::ONE),
        ] {
            raw[key.idx()] = value;
        }
        let side = crate::enemy_side::native_enemy_side(&source.prefab)
            .unwrap()
            .unwrap();
        let owner = b.world.spawn(
            side,
            0,
            (Fp::from_int(2), Fp::from_int(2)),
            AttrSet::new(raw),
        );
        b.buffs.ensure_owner(owner);
        b.world.unit_meta[owner as usize].native_kind = "Enemy";
        b.world.unit_meta[owner as usize].id = source.key.clone();
        b.world.unit_meta[owner as usize].filter_tags = source.filter_tags.clone();
        b.world.enemy[owner as usize] = Some(crate::world::EnemyComp {
            template: 0,
            block_cost: source.block_cost,
            apply_way: source.apply_way,
            range_radius: source.range_radius,
            life_point_reduce: source.life_point_reduce,
            flying: source.motion != 0,
            unblockable: source.unblockable,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.world.attack[owner as usize] = Some(crate::world::Attack {
            timer: crate::world::PeriodicTimer::new_ready(
                crate::systems::scheduler::attack_interval(
                    source.base_attack_time,
                    source.attack_speed,
                ),
            ),
            damage_type: source.attack_dtype,
            penetrate_ratio: Fp::ZERO,
            penetrate_fixed: Fp::ZERO,
        });
        b.init_motion(owner, source.motion as i32);
        b.init_native_facing(owner, (1., 0.));
        b.enemy_sp_init(owner);
        b.live_enemies.push(owner);
        b.comp_init_before_born(owner);
        b.owner_born_event(owner);
        b.talent_on_spawn(owner);
        b.comp_attach_common_born(owner);
        b.owner_post_born_event(owner);
        (b, owner, 0)
    }
    fn target(b: &mut Battle<NullSink>, owner: u32) -> u32 {
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(100000);
        let target = b.world.spawn(
            Side::Ally,
            1,
            b.world.pos[owner as usize],
            AttrSet::new(raw),
        );
        b.buffs.ensure_owner(target);
        target
    }
    #[test]
    // TEXT enemy_1299_ymkilr Invisible "隐匿效果失效后的下一次攻击造成更高伤害"
    // TEXT enemy_1299_ymkilr_2 InvisibleCombat.atk_scale "隐匿效果失效后的下一次攻击造成更高伤害"
    // TEXT enemy_1419_mmcike Invisible "隐匿效果失效后的下一次攻击造成更高伤害"
    fn invisible_cast_consumes_mark_and_restores_only_after_delay() {
        for (level, id) in [
            ("Obt/Roguelike/RO5/level_rogue5_4-1", "enemy_1299_ymkilr"),
            ("Obt/Roguelike/RO5/level_rogue5_4-1", "enemy_1299_ymkilr_2"),
            ("Obt/Roguelike/RO4/level_rogue4_5-8", "enemy_1419_mmcike"),
        ] {
            let (mut b, owner, t) = field(level, id);
            let u = owner as usize;
            let target = target(&mut b, owner);
            let index = b.level.enemies[t]
                .comp
                .abilities
                .iter()
                .position(|a| a.path.ends_with("/Invisible"))
                .unwrap();
            assert_ne!(b.world.abnormal[u] & crate::buff::ABN_INVISIBLE, 0, "{id}");
            let mark = if id.contains("ymkilr") {
                "ymkilr_atk_up[mark]"
            } else {
                "enemy_mmcike_atk_up[mark]"
            };
            assert!(b.buffs.contains_enabled(owner, mark, None));
            let own_hp = b.world.hp[u];
            b.enemy_casting_tick(owner);
            assert!(
                b.enemy_casting_held.casts.is_empty(),
                "a primed self-condition is not an attack target without a blocker"
            );
            assert_eq!(b.world.hp[u], own_hp);
            assert!(b.buffs.contains_enabled(owner, mark, None));
            b.world.blocked_by[u] = Some(target);
            b.comp_update(owner);
            assert_eq!(b.world.abnormal[u] & crate::buff::ABN_INVISIBLE, 0);
            let skill = crate::enemy_skill_objects::catalog().enemies[id]
                .iter()
                .find(|o| o.skill_key == "InvisibleCombat")
                .unwrap();
            let plan = b.level.enemies[t]
                .skills
                .iter()
                .find_map(|s| match s {
                    crate::enemy_skill::EnemySkillImpl::CastingBuff { plan }
                        if plan.path == skill.path =>
                    {
                        Some(plan.clone())
                    }
                    _ => None,
                })
                .expect("ordinary compiler's bound skill plan");
            let row = b.level.enemies[t]
                .skills_raw
                .iter()
                .find(|r| r["prefabKey"] == "InvisibleCombat")
                .unwrap();
            let scale = Fp::from_data(
                row["blackboard"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|v| v["key"] == "atk_scale")
                    .unwrap()["value"]
                    .as_f64()
                    .unwrap(),
            );
            let hp = b.world.hp[target as usize];
            let atk = b.world.attrs[u].get(Attr::Atk);
            b.enemy_casting_tick(owner);
            assert!(
                b.enemy_casting_held
                    .casts
                    .values()
                    .any(|c| c.plan.path == plan.path && c.target == Some(target)),
                "{id}: automatic cast selects the blocker, not its self-condition target"
            );
            assert!(b.unit_in_combat_state(owner));
            assert!(!b.unit_in_attack_state(owner));
            b.world.blocked_by[u] = None;
            assert!(
                b.unit_in_combat_state(owner),
                "cast state is held by the cast, not recomputed from its blocker"
            );
            b.world.blocked_by[u] = Some(target);
            assert!(b.buffs.contains_enabled(
                owner,
                &mark.replace("[mark]", "[mark_finish]"),
                None
            ));
            b.play_time += plan.pre_delay + plan.duration;
            b.enemy_casting_tick(owner);
            assert!(!b.unit_in_combat_state(owner));
            assert_eq!(
                hp - b.world.hp[target as usize],
                atk.mul(scale),
                "{id}: the actual packet uses the authored skill blackboard"
            );
            b.comp_update(owner);
            assert_eq!(b.world.abnormal[u] & crate::buff::ABN_INVISIBLE, 0);
            assert!(
                !b.buffs.contains_enabled(owner, mark, None),
                "spell consumes the next-attack mark"
            );
            b.world.blocked_by[u] = None;
            let delay = match b.level.enemies[t].comp.abilities[index].kind {
                crate::component::CKind::Toggle {
                    checker: crate::component::Checker::Compound { delay, .. },
                    ..
                } => delay,
                _ => panic!(),
            };
            if delay > Fp::ZERO {
                b.play_time += delay - Fp::from_raw(1);
                b.comp_update(owner);
                assert_eq!(b.world.abnormal[u] & crate::buff::ABN_INVISIBLE, 0);
                b.play_time += Fp::from_raw(1);
            }
            b.comp_update(owner);
            assert_ne!(b.world.abnormal[u] & crate::buff::ABN_INVISIBLE, 0);
            assert!(!b.buffs.contains_enabled(
                owner,
                &mark.replace("[mark]", "[mark_finish]"),
                None
            ));
            b.comp_detach(owner, index);
            assert_eq!(b.world.abnormal[u] & crate::buff::ABN_INVISIBLE, 0);
            b.comp_attach(owner, t, index);
            assert_ne!(b.world.abnormal[u] & crate::buff::ABN_INVISIBLE, 0);
            assert!(b.casting_start_plan(owner, 1001, Some(target), plan));
            assert!(b.unit_in_combat_state(owner));
            b.enemy_casting_interrupt(owner, None);
            assert!(b.enemy_casting_held.casts.is_empty());
            assert!(!b.unit_in_combat_state(owner));
        }
    }
}
