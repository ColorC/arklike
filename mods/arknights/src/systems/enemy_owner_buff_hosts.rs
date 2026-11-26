//! [STUB CheckAbnormalCombo] Evaluate the actual owner, including immunity.
use crate::{battle::Battle, event::Sink, world::Uid};
impl<S: Sink> Battle<S> {
    pub(crate) fn owner_buff_combo(&self, owner: Uid, combo: u8) -> Result<bool, String> {
        if self
            .world
            .combo_immune_base
            .get(owner as usize)
            .copied()
            .ok_or("combo target missing")?
            != 0
        {
            return Err("combo base source counts missing".into());
        }
        let mut manager =
            crate::combo_immune::NativeComboManager::new(crate::combo_immune::native_mapping()?);
        let mut seen = std::collections::BTreeSet::new();
        for &id in self
            .buffs
            .by_owner
            .get(owner as usize)
            .into_iter()
            .flatten()
        {
            if !seen.insert(id) {
                continue;
            }
            let inst = &self.buffs.insts[id as usize];
            if inst.finished || !inst.enabled {
                continue;
            }
            let spec = &self.buffs.specs[inst.spec as usize];
            manager.push_mask(
                spec.native_abnormal_combos.clone()?,
                i64::from(spec.combo_immune.clone()?),
            );
        }
        manager.get_combo_flag(i32::from(combo))
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        buff::{BuffSpec, SourceKind},
        event::{NullSink, Side},
        fp::Fp,
        nodes::{Op, Role},
        systems::nodes::Ctx,
    };
    fn field(id: &str) -> (Battle<NullSink>, Uid, usize) {
        let data = crate::c10e_tests::data().unwrap();
        let scope: serde_json::Value = serde_json::from_str(include_str!(
            "../../../ak_game/fixtures/text_enemy_owner_buff_hosts_members.json"
        ))
        .unwrap();
        let row = scope["component_objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["enemy"] == id)
            .unwrap();
        let mut snap = crate::c13_tests::basic();
        snap.level_id = row["level"].as_str().unwrap().into();
        snap.deploy_script.clear();
        snap.skill_script.clear();
        let mut b = Battle::new(data, &snap, NullSink, false).unwrap();
        b.sched.done = true;
        let t = b.level.enemies.iter().position(|e| e.prefab == id).unwrap();
        let route = b.plans.iter().position(Option::is_some).unwrap();
        b.spawn_enemy(t, route, Fp::ZERO, Fp::ZERO, (0, 0, 0));
        let uid = *b.live_enemies.last().unwrap();
        (b, uid, t)
    }
    fn target(b: &mut Battle<NullSink>) -> Uid {
        let mut a = [Fp::ZERO; N_ATTR];
        a[Attr::MaxHp.idx()] = Fp::from_int(20000);
        a[Attr::AttackSpeed.idx()] = Fp::from_int(100);
        let uid = b.world.spawn(
            Side::Ally,
            1,
            (Fp::from_int(3), Fp::from_int(2)),
            AttrSet::new(a),
        );
        b.buffs.ensure_owner(uid);
        b.world.unit_meta[uid as usize].actual_character = true;
        uid
    }
    #[test]
    // TEXT CheckAbnormalCombo SLEEPING "可被失衡、晕眩等异常状态打断": enabled sleep and combo immunity are separate, owner/source and unset retain their meanings.
    fn owner_buff_combo_conditions_read_real_sources_and_immunities() {
        let (mut b, owner, _) = field("enemy_1269_nhfly");
        let other = target(&mut b);
        let cx = Ctx {
            source: Some(other),
            target: Some(owner),
            ..Default::default()
        };
        let check = Op::CheckCombo {
            at: Role::Target,
            combo: 0,
            unset: false,
        };
        assert!(!b.run_list(&cx, &[check.clone()]));
        let id = b
            .literal_cc_status(other, owner, "sleep", Fp::from_int(2))
            .unwrap();
        assert!(b.run_list(&cx, &[check.clone()]));
        assert!(!b.run_list(
            &cx,
            &[Op::CheckCombo {
                at: Role::Source,
                combo: 0,
                unset: false
            }]
        ));
        let mut immune = BuffSpec::simple("text_combo_immune", SourceKind::Abnormal, None, vec![]);
        immune.combo_immune = Ok(1);
        let spec = b.buffs.register(immune);
        let im = b.add_buff(spec, owner, Some(other)).unwrap();
        assert!(!b.run_list(&cx, &[check.clone()]));
        b.remove_buff(im, "text_end");
        assert!(b.run_list(&cx, &[check.clone()]));
        b.remove_buff(id, "text_end");
        assert!(!b.run_list(&cx, &[check]));
        assert!(b.run_list(
            &cx,
            &[Op::CheckCombo {
                at: Role::Target,
                combo: 0,
                unset: true
            }]
        ));
    }
    #[test]
    // TEXT enemy_10058_cjfrog Attack.buff_key "吐出铜币后只能进行近战攻击": negative predicate preserves mode/mark; positive consumes only its authored key and changes mode.
    fn owner_buff_blackboard_key_controls_the_actual_mode_transition() {
        let (mut b, owner, t) = field("enemy_10058_cjfrog");
        let p = crate::prefab::get().enemy("enemy_10058_cjfrog").unwrap();
        let raw = &p
            .comps
            .iter()
            .find(|c| c.class == "BuffToOwner" && c.opt_i64("_runActionOnEvent") == 3)
            .unwrap()
            .buffs["_buffs"][0];
        let cb = crate::enemy_passive_blackboard::bind_buff(raw, &|_| None, true, true)
            .unwrap()
            .unwrap();
        let spec =
            crate::systems::components::spec_of(&cb, SourceKind::EnemyTalent, &mut b.programs);
        let spec = b.buffs.register(spec);
        b.add_buff(spec, owner, Some(owner));
        assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode, 0);
        let mark = BuffSpec::simple(
            "enemy_cjfrog_hit[success]",
            SourceKind::EnemyTalent,
            None,
            vec![],
        );
        let mid = b.buffs.register(mark);
        let mid = b.add_buff(mid, owner, Some(owner)).unwrap();
        b.add_buff(spec, owner, Some(owner));
        assert_eq!(
            b.world.comp[owner as usize].as_ref().unwrap().mode,
            1,
            "{:?}",
            b.refused
        );
        assert!(b.buffs.insts[mid as usize].finished);
        assert!(b.level.enemies[t]
            .comp
            .refused
            .iter()
            .all(|r| !r.contains("CheckContainsBuff")));
    }
    #[test]
    // TEXT enemy_1317_wdexg 1.attack@sp "弹药上限：3": each ordinary ranged cast consumes one SP and arms exactly one -2 cost hit.
    fn owner_buff_cast_consumes_sp_and_only_once_resets_per_cast() {
        let (mut b, owner, _) = field("enemy_1317_wdexg");
        b.comp_switch_mode(owner, 1, "text_loaded_ammunition");
        b.world.esm[owner as usize].cast_mode = 1;
        b.world.enemy_sp[owner as usize] = Fp::from_int(3);
        b.comp_cast_event(owner, 1, 2);
        b.comp_cast_event(owner, 1, 4);
        assert_eq!(b.world.enemy_sp[owner as usize], Fp::from_int(2));
        b.comp_cast_event(owner, 1, 5);
        b.comp_cast_event(owner, 1, 3);
        b.comp_cast_event(owner, 1, 2);
        b.comp_cast_event(owner, 1, 4);
        assert_eq!(b.world.enemy_sp[owner as usize], Fp::ONE);
        b.owner_finish_events(owner, crate::world::finish::REACH_EXIT);
        assert!(b.enemy_casting_held.instances.is_empty());
    }
    #[test]
    // TEXT enemy_10144_xdelk_2 skill.duration "发动蓄力攻击尝试推动阻挡自身的单位；可被异常状态打断": no early damage, normal end clears success, interrupted end selects recovery and later returns to default.
    fn owner_buff_target_cast_hits_late_and_interruption_keeps_its_end_event() {
        for status in [None, Some("stun"), Some("sleep")] {
            let (mut b, owner, t) = field("enemy_10144_xdelk_2");
            let victim = target(&mut b);
            b.world.pos[owner as usize] = (Fp::from_int(2), Fp::from_int(2));
            b.world.blocked_by[owner as usize] = Some(victim);
            let path = "enemy_10144_xdelk_2/Modes/Default/Body/Skills/skill";
            let plan = std::sync::Arc::new(
                crate::enemy_casting_buff::compile_component(&b.level.enemies[t], path).unwrap(),
            );
            assert_eq!(plan.duration, Fp::from_int(8));
            assert!(plan.pre_delay > Fp::from_int(7));
            let hp = b.world.hp[victim as usize];
            assert!(b.casting_start_attached(owner, usize::MAX, Some(victim), plan.clone()));
            b.play_time += Fp::from_int(6);
            b.enemy_casting_tick(owner);
            assert_eq!(b.world.hp[victim as usize], hp);
            if let Some(status) = status {
                b.literal_cc_status(victim, owner, status, Fp::from_int(2))
                    .unwrap();
                b.enemy_casting_tick(owner);
                assert_eq!(b.world.hp[victim as usize], hp);
                assert_eq!(
                    b.world.comp[owner as usize].as_ref().unwrap().mode,
                    2,
                    "{:?}",
                    b.refused
                );
            } else {
                b.play_time = plan.pre_delay;
                b.enemy_casting_tick(owner);
                assert_eq!(
                    b.world.hp[victim as usize],
                    hp - b.world.stats[owner as usize].atk
                );
                // TEXT enemy_10144_xdelk_2 skill "尝试推动阻挡自身的单位": ordinary displacement moves the actual victim away from the caster.
                for tile in &mut b.level.tiles {
                    tile.height_type = 0;
                    tile.passable_mask = 1;
                }
                let position = b.world.pos[victim as usize];
                b.tick_crowd_displacement();
                assert!(b.world.pos[victim as usize].0 > position.0);
                b.play_time = plan.duration;
                b.enemy_casting_tick(owner);
                assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode, 0);
                assert!(!b.buffs.contains_enabled(owner, "enemy_xdelk_s[on]", None));
            }
            assert!(b.enemy_casting_held.casts.is_empty());
        }
    }
    #[test]
    // TEXT enemy_1218_bomscr_2 boom.attack@s2mode_boom_atk "爆炸，对周围所有目标造成法术伤害及灼燃损伤": actual prefixed board supplies 550 HP/350 elemental damage.
    fn owner_buff_explosion_uses_actual_prefixed_blackboard() {
        let (mut b, owner, t) = field("enemy_1218_bomscr_2");
        let victim = target(&mut b);
        b.world.pos[owner as usize] = (Fp::from_int(2), Fp::from_int(2));
        b.world.blocked_by[owner as usize] = Some(victim);
        let mode = b.level.enemies[t]
            .comp
            .abilities
            .iter()
            .find(|a| a.class == "BuffToOwner" && a.path.ends_with("/Boom/Body/Combat"))
            .unwrap()
            .mode
            .unwrap();
        b.comp_switch_mode(owner, mode, "text_boom");
        b.world.esm[owner as usize].cast_mode = mode;
        let hp = b.world.hp[victim as usize];
        b.comp_cast_event(owner, 2, 2);
        b.comp_cast_event(owner, 2, 4);
        assert_eq!(
            b.world.hp[victim as usize],
            hp - crate::systems::damage::calculate_damage_internal(
                Fp::from_int(550),
                crate::data::DamageType::Magical,
                Fp::ZERO,
                Fp::ZERO,
                Fp::ZERO,
                Fp::ZERO
            )
        );
        assert_eq!(b.world.element[victim as usize].bar[3], Fp::from_int(350));
        assert!(!b.world.alive[owner as usize]);
    }
    #[test]
    // TEXT BuffToOwner _onlyRunOnce "一次施法只生效一次": repeated matching spell events are suppressed, a new cast resets the same component.
    fn owner_buff_only_once_is_scoped_to_its_cast() {
        let (mut b, owner, t) = field("enemy_10144_xdelk_2");
        let path = "enemy_10144_xdelk_2/Modes/Default/Body/Skills/skill";
        let mut plan =
            crate::enemy_casting_buff::compile_component(&b.level.enemies[t], path).unwrap();
        let raw = crate::prefab::PrefabBuff {
            key: "text_once_cost".into(),
            template: "charge_cost".into(),
            life_type: 0,
            max_stack: 1,
            max_valid_stack: -1,
            on_event_priority: Some(0.into()),
            override_on_event_priority: Some(false),
            bb: vec![("cost".into(), 2., None)],
            ..Default::default()
        };
        let cb = crate::enemy_casting_buff::bind_literal(&raw, &|_| None, true, true)
            .unwrap()
            .unwrap();
        plan.events = vec![(4, true, vec![cb])];
        let plan = std::sync::Arc::new(plan);
        b.cost = 10;
        for expected in [12, 14] {
            assert!(b.casting_start_attached(owner, usize::MAX, None, plan.clone()));
            assert!(b.enemy_casting_payload_event(owner, path, 4));
            assert_eq!(b.cost, expected);
            assert!(b.enemy_casting_payload_event(owner, path, 4));
            assert_eq!(b.cost, expected);
            b.interrupt_cast(owner);
        }
        assert!(b.enemy_casting_held.casts.is_empty());
    }

    #[test]
    // TEXT enemy_1269_nhfly switch_to_die "接近干员时，自毁": sleep prevents the finish action, silence is distinct and does not satisfy a control predicate.
    // TEXT enemy_2101_dyspll enemy_dyspll_t "受到一定次数的攻击后被摧毁": the authored 0.1-second trigger honours the same live control condition.
    fn owner_buff_self_destruction_preserves_control_and_silence_conditions() {
        for id in ["enemy_1269_nhfly", "enemy_2101_dyspll"] {
            for status in ["sleep", "silence"] {
                let (mut b, owner, _) = field(id);
                let cc = b
                    .literal_cc_status(owner, owner, status, Fp::from_int(2))
                    .unwrap();
                b.comp_cast_event(owner, 1, 3);
                for _ in 0..5 {
                    b.tick_buffs(owner);
                }
                if status == "sleep" {
                    assert!(
                        b.world.alive[owner as usize],
                        "{id}: sleeping self destruction"
                    );
                    b.remove_buff(cc, "text_wake");
                    b.comp_cast_event(owner, 1, 3);
                    for _ in 0..5 {
                        b.tick_buffs(owner);
                    }
                }
                assert!(
                    !b.world.alive[owner as usize],
                    "{id} {status}: {:?}",
                    b.refused
                );
            }
        }
    }

    #[test]
    // TEXT enemy_10144_xdelk_2 data.attack@fail_duration "蓄力攻击可被打断": recovery lasts the authored 5/4 seconds, even after its blocker is gone.
    // TEXT enemy_10144_xdelk_2 data.attack@fail_duration2 "晕眩等异常状态打断"
    fn owner_buff_recovery_uses_extra_mode_board_and_allows_no_target() {
        for (suffix, seconds) in [("Fail", 5), ("Fail_stun", 4)] {
            let (mut b, owner, t) = field("enemy_10144_xdelk_2");
            let path = format!("enemy_10144_xdelk_2/Modes/{suffix}/Body/Attack");
            let plan =
                crate::enemy_casting_buff::compile_component(&b.level.enemies[t], &path).unwrap();
            assert_eq!(plan.duration, Fp::from_int(seconds));
            assert_eq!(plan.hit_count, 0);
            assert!(plan.allow_no_target);
            assert!(!b.level.enemies[t]
                .talent_refused
                .iter()
                .any(|k| k.contains("fail_duration")));
            b.world.blocked_by[owner as usize] = None;
            b.comp_switch_mode(owner, plan.mode.unwrap(), "text_recovery");
            assert!(b.enemy_component_attack(owner));
            b.play_time = Fp::from_int(seconds) - b.dt;
            b.enemy_casting_tick(owner);
            assert_ne!(b.world.comp[owner as usize].as_ref().unwrap().mode, 0);
            b.play_time = Fp::from_int(seconds);
            b.enemy_casting_tick(owner);
            assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode, 0);
            assert!(b.enemy_casting_held.casts.is_empty());
        }
    }
    #[test]
    // TEXT enemy_10058_cjfrog Prey "捕食周围的<无谓>和<饮啄>，为自身补充1个铜币": the actual hit removes prey, preserves base life and resets the caster to its ranged mode at finish.
    fn owner_buff_prey_exit_marks_success_on_the_caster_and_restores_coin_mode() {
        let (mut b, owner, t) = field("enemy_10058_cjfrog");
        let victim = target(&mut b);
        b.world.side[victim as usize] = Side::Enemy;
        b.world.enemy[victim as usize] = Some(crate::world::EnemyComp {
            template: t as u16,
            block_cost: 1,
            apply_way: 1,
            range_radius: Fp::ONE,
            life_point_reduce: 0,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.sched.unmanaged.push(victim);
        b.live_enemies.push(victim);
        let path = "enemy_10058_cjfrog/Modes/Melee/Body/Skills/Prey";
        let mut plan =
            crate::enemy_casting_buff::compile_component(&b.level.enemies[t], path).unwrap();
        // Isolate selector eligibility; preserve the actual cast, hit payload
        // and owner callbacks. The fixed Level test compiles the real selector.
        plan.selector = None;
        plan.trigger = None;
        plan.auto = false;
        let pre = plan.pre_delay;
        let end = plan.duration;
        let mode = plan.mode.unwrap();
        b.comp_switch_mode(owner, mode, "text_prey");
        let life = b.life;
        assert!(b.casting_start_attached(
            owner,
            usize::MAX,
            Some(victim),
            std::sync::Arc::new(plan)
        ));
        b.play_time = pre;
        b.enemy_casting_tick(owner);
        assert!(!b.world.alive[victim as usize]);
        assert_eq!(
            b.world.finish_reason[victim as usize],
            crate::world::finish::REACH_EXIT
        );
        assert_eq!(
            b.world.esm[victim as usize].state,
            crate::enemy_sm::REACH_EXIT
        );
        assert_eq!(b.life, life);
        b.play_time = end;
        b.enemy_casting_tick(owner);
        assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode, 0);
        assert!(b.enemy_casting_held.casts.is_empty());
    }
    #[test]
    // TEXT enemy_2101_dyspll enemy_dyspl2_inherit_hp "受到一定次数的攻击后被摧毁": a split child inherits exactly the source's lost HP, without changing the source.
    fn owner_buff_split_child_inherits_source_lost_hp() {
        let (mut b, owner, _) = field("enemy_2101_dyspll");
        let child = target(&mut b);
        b.world.attrs[owner as usize].raw[Attr::MaxHp.idx()]=Fp::from_int(10);
        b.world.attrs[owner as usize].recompute(b.buffs.owner_mods(owner));
        b.world.stats[owner as usize]=crate::world::Stats::from_attrs(&b.world.attrs[owner as usize]);
        b.world.hp[owner as usize] = Fp::from_int(7);
        let source_hp = b.world.hp[owner as usize];
        let raw = crate::prefab::PrefabBuff {
            key: "text_inherit_hp".into(),
            template: "enemy_dyspl2_inherit_hp".into(),
            life_type: 0,
            max_stack: 1,
            max_valid_stack: -1,
            on_event_priority: Some(0.into()),
            override_on_event_priority: Some(false),
            ..Default::default()
        };
        let cb = crate::enemy_casting_buff::bind_literal(&raw, &|_| None, true, true)
            .unwrap()
            .unwrap();
        let spec =
            crate::systems::components::spec_of(&cb, SourceKind::EnemyTalent, &mut b.programs);
        let spec = b.buffs.register(spec);
        let hp = b.world.hp[child as usize];
        b.add_buff(spec, child, Some(owner));
        assert_eq!(b.world.hp[child as usize], hp - Fp::from_int(3));
        assert_eq!(b.world.hp[owner as usize], source_hp);
    }
}
