//! [STUB AbilitySequenceGroup/AbilityParallelGroup/AbilityFirstSucceedGroup]
//! Group membership is authored data, including explicit empty/default fields.
pub(crate) fn is_child(p: &crate::prefab::EnemyPrefab, path: &str) -> bool {
    p.comps
        .iter()
        .filter(|a| {
            matches!(
                a.class.as_str(),
                "AbilitySequenceGroup" | "AbilityParallelGroup" | "AbilityFirstSucceedGroup" | "AbilityRandomGroup"
            )
        })
        .any(|a| {
            a.opts
                .get("_abilities")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
                .any(|r| {
                    r["$ref"]
                        .as_str()
                        .and_then(|r| r.rsplit_once('#'))
                        .is_some_and(|(child, _)| child == path)
                })
        })
}
pub(crate) fn inherited_talent<'a>(
    p: &'a crate::prefab::EnemyPrefab,
    path: &str,
    class: &str,
) -> Option<&'a crate::prefab::Comp> {
    let parent = p
        .comps
        .iter()
        .filter(|a| {
            matches!(
                a.class.as_str(),
                "AbilitySequenceGroup" | "AbilityParallelGroup" | "AbilityFirstSucceedGroup" | "AbilityRandomGroup"
            )
        })
        .find(|a| {
            a.opts
                .get("_abilities")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
                .any(|r| {
                    r["$ref"]
                        .as_str()
                        .and_then(|r| r.rsplit_once('#'))
                        .is_some_and(|(child, kind)| child == path && kind == class)
                })
        })?;
    p.comps
        .iter()
        .filter(|c| {
            c.kind == "talent"
                && (c.path == parent.path || parent.path.starts_with(&format!("{}/", c.path)))
        })
        .max_by_key(|c| c.path.len())
}
pub(crate) fn prepare_fields(p: &crate::prefab::EnemyPrefab) -> crate::prefab::EnemyPrefab {
    let mut result = p.clone();
    let Some(key) = p.comps.first().and_then(|c| c.path.split('/').next()) else {
        return result;
    };
    if let Ok(original) = crate::enemy_casting_buff::with_fields(p, key) {
        let roots = original
            .comps
            .iter()
            .filter(|a| {
                matches!(
                    a.class.as_str(),
                    "AbilitySequenceGroup"
                        | "AbilityRandomGroup"
                        | "AbilityParallelGroup"
                        | "AbilityFirstSucceedGroup"
                        | "ActiveAbilityWrapper"
                )
            })
            .map(|a| a.path.as_str())
            .collect::<Vec<_>>();
        for (c, raw) in result.comps.iter_mut().zip(original.comps.iter()) {
            // Summoned group children use the same fixed-grid Aura Host;
            // ConstBoxRange's authored range ID must survive projection too.
            if c.class == "ConstBoxRange" {
                if let Some(id) = raw.opts.get("_rangeId") {
                    c.opts.insert("_rangeId".into(), id.clone());
                }
            }
            // The sparse projection also omitted explicit BuffData defaults
            // needed by the ordinary lifetime/priority Host. Keep the real
            // child lists, without adding unrelated raw options to binders.
            if roots
                .iter()
                .any(|root| c.path == *root || c.path.starts_with(&format!("{root}/")))
            {
                c.buffs = raw.buffs.clone();
            }
            if matches!(
                c.class.as_str(),
                "AbilitySequenceGroup" | "AbilityParallelGroup" | "AbilityFirstSucceedGroup" | "AbilityRandomGroup"
            ) {
                if let Some(refs) = raw.opts.get("_abilities") {
                    c.opts.insert("_abilities".into(), refs.clone());
                }
            }
        }
    }
    result
}

#[cfg(all(test, feature = "repo-tests"))]
pub(crate) mod tests {
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        battle::Battle,
        component::{CKind, CompPlan},
        data::{EnemyTemplate, GameData, Level},
        event::{NullSink, Side},
        fp::Fp,
        snapshot::Snapshot,
        world::EnemyComp,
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
    pub(crate) fn member(path: &str) -> EnemyTemplate {
        let scope: serde_json::Value = serde_json::from_str(include_str!(
            "../../ak_game/fixtures/text_enemy_ability_groups_members.json"
        ))
        .unwrap();
        let row = scope["component_objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["path"] == path)
            .unwrap();
        let mut s = basic();
        s.level_id = row["level"].as_str().unwrap().into();
        Level::load(data(), &s)
            .unwrap()
            .enemies
            .into_iter()
            .find(|t| t.prefab == row["enemy"].as_str().unwrap())
            .unwrap()
    }
    pub(crate) fn field(mut t: EnemyTemplate, keep: impl Fn(&str) -> bool) -> Battle<NullSink> {
        let mut b = Battle::new(data(), &basic(), NullSink, false).unwrap();
        let abilities = t
            .comp
            .abilities
            .into_iter()
            .filter(|a| keep(&a.path))
            .map(|mut a| {
                a.mode = None;
                a
            })
            .collect();
        t.comp = CompPlan {
            abilities,
            ..Default::default()
        };
        t.skills.clear();
        t.skills_raw.clear();
        b.level.enemies = vec![t];
        b.register_comp_specs();
        b
    }
    pub(crate) fn unit(b: &mut Battle<NullSink>, side: Side, x: f64) -> u32 {
        let mut raw = [Fp::ZERO; N_ATTR];
        for (a, n) in [
            (Attr::MaxHp, 10000),
            (Attr::Atk, 100),
            (Attr::AttackSpeed, 100),
            (Attr::BaseAttackTime, 2),
        ] {
            raw[a.idx()] = Fp::from_int(n);
        }
        let uid = b
            .world
            .spawn(side, 1, (Fp::from_data(x), Fp::ONE), AttrSet::new(raw));
        b.buffs.ensure_owner(uid);
        b.world.unit_meta[uid as usize].category = 1;
        if side == Side::Enemy {
            b.world.enemy[uid as usize] = Some(EnemyComp {
                template: 0,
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
        } else {
            b.live_ops.push(uid);
            b.world.unit_meta[uid as usize].actual_character = true;
            b.world.op[uid as usize] = Some(crate::world::OperatorComp {
                template: 0,
                tile: crate::data::Cell { row: 1, col: 1 },
                melee: true,
                deploy_seq: 1,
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
        }
        uid
    }
    fn pulse(b: &mut Battle<NullSink>, u: u32, at: Fp) {
        b.play_time = at;
        b.frame += 1;
        b.enemy_casting_tick(u);
        b.comp_update(u);
    }

    #[test]
    // TEXT enemy_1209_sfden duration "使周围其他敌方单位暂时隐匿"
    fn finite_wrapper_range_expiry_interrupt_death_and_detach() {
        for end in ["expiry", "interrupt", "death", "detach"] {
            let path = "enemy_1209_sfden/Talent/InvisibleShield";
            let t = member(path);
            let plan = crate::enemy_casting_buff::compile_component(&t, path).unwrap();
            let life = plan.duration;
            assert!(life > Fp::ZERO);
            let mut b = field(t, |p| p == path || p.starts_with(&format!("{path}/")));
            let owner = unit(&mut b, Side::Enemy, 1.);
            let target = unit(&mut b, Side::Enemy, 1.2);
            b.comp_on_spawn(owner);
            assert_eq!(
                b.enemy_component_cast_named(owner, "InvisibleShieldAbility"),
                Some(true)
            );
            pulse(&mut b, owner, Fp::ZERO);
            assert_eq!(
                b.world.abnormal[owner as usize] & crate::buff::ABN_INVISIBLE,
                0,
                "excludes caster"
            );
            assert_ne!(
                b.world.abnormal[target as usize] & crate::buff::ABN_INVISIBLE,
                0,
                "{:?}",
                b.refused
            );
            b.world.pos[target as usize].0 = Fp::from_int(100);
            b.comp_update(owner);
            assert_eq!(
                b.world.abnormal[target as usize] & crate::buff::ABN_INVISIBLE,
                0,
                "leave contact"
            );
            b.world.pos[target as usize].0 = Fp::from_data(1.2);
            b.comp_update(owner);
            assert_ne!(
                b.world.abnormal[target as usize] & crate::buff::ABN_INVISIBLE,
                0
            );
            pulse(&mut b, owner, life - Fp::from_data(0.01));
            assert_ne!(
                b.world.abnormal[target as usize] & crate::buff::ABN_INVISIBLE,
                0
            );
            match end {
                "expiry" => pulse(&mut b, owner, life),
                "interrupt" => {
                    assert_eq!(
                        b.enemy_component_interrupt_named(owner, "InvisibleShieldAbility"),
                        Some(true)
                    );
                }
                "death" => {
                    b.finish_unit(owner, None, "text_death");
                }
                _ => {
                    let i = b.level.enemies[0]
                        .comp
                        .abilities
                        .iter()
                        .position(|a| a.path == path)
                        .unwrap();
                    b.comp_detach(owner, i);
                }
            }
            b.flush_finished_buffs_native(target);
            assert_eq!(
                b.world.abnormal[target as usize] & crate::buff::ABN_INVISIBLE,
                0,
                "{end}: {:?}",
                b.refused
            );
            assert!(b.enemy_casting_held.casts.is_empty(), "{end}");
            assert_eq!(b.node_refusal_epoch, 0, "{end}: {:?}", b.refused);
        }
    }

    #[test]
    // TEXT ActiveAbilityWrapper _wrappedAbilities "能力结束时移除力场": failed start never leaves an earlier child attached.
    fn wrapper_with_missing_child_refuses_before_attaching_any_child() {
        let path = "enemy_1209_sfden/Talent/InvisibleShield";
        let t = member(path);
        let plan = crate::enemy_casting_buff::compile_component(&t, path).unwrap();
        let mut wrapper = (**plan.wrapper.as_ref().unwrap()).clone();
        let mut missing = wrapper.children[0].clone();
        missing.path.push_str("/missing");
        wrapper.children.push(missing);
        let mut b = field(t, |p| p == path || p.starts_with(&format!("{path}/")));
        let owner = unit(&mut b, Side::Enemy, 1.);
        b.comp_on_spawn(owner);
        assert!(b
            .enemy_casting_wrapper_start(owner, &wrapper)
            .unwrap_err()
            .contains("not installed"));
        let i = b.level.enemies[0]
            .comp
            .abilities
            .iter()
            .position(|a| a.path == wrapper.children[0].path)
            .unwrap();
        assert!(!b.comp_active(owner, 0, i));
    }

    #[test]
    // TEXT enemy_1175_dushdo base_attack_time "深池伙友卫队位于附近时，攻击速度大幅提升"
    fn companion_buff_graph_starts_and_interrupts_real_wrapper() {
        let path = "enemy_1175_dushdo/Talent/traitAbility";
        let t = member(path);
        let mut b = field(t, |p| {
            p == path || p.starts_with(&format!("{path}/")) || p.ends_with("/filterMask")
        });
        let owner = unit(&mut b, Side::Enemy, 1.);
        b.comp_on_spawn(owner);
        let a = b.level.enemies[0]
            .comp
            .abilities
            .iter()
            .find(|a| a.path.ends_with("/BaseAttackTimeDown"))
            .unwrap();
        let buff = a.kind.buffs()[0].clone();
        let before = b.world.attrs[owner as usize].get(Attr::BaseAttackTime);
        let expected = buff
            .mods
            .iter()
            .find(|m| m.0 == Attr::BaseAttackTime)
            .unwrap()
            .2;
        let raw = crate::prefab::PrefabBuff {
            key: "companion_contact".into(),
            template: "enemy_dushdo_duholy_trigger".into(),
            life_type: 2,
            max_stack: 1,
            max_valid_stack: -1,
            override_on_event_priority: Some(false),
            on_event_priority: Some(0.into()),
            ..Default::default()
        };
        let cb = crate::enemy_casting_buff::bind_literal(&raw, &|_| None, true, true)
            .unwrap()
            .unwrap();
        let spec = crate::systems::components::spec_of(
            &cb,
            crate::buff::SourceKind::EnemyTalent,
            &mut b.programs,
        );
        let spec = b.buffs.register(spec);
        let id = b.add_buff(spec, owner, Some(owner)).unwrap();
        b.enemy_casting_tick(owner);
        assert_eq!(
            b.world.attrs[owner as usize].get(Attr::BaseAttackTime),
            before + expected
        );
        assert!(b.buffs.contains_enabled(owner, &buff.key, None));
        b.remove_buff(id, "text_companion_left");
        b.flush_finished_buffs_native(owner);
        assert_eq!(
            b.world.attrs[owner as usize].get(Attr::BaseAttackTime),
            before
        );
        assert!(!b.buffs.contains_enabled(owner, &buff.key, None));
        assert_eq!(b.node_refusal_epoch, 0, "{:?}", b.refused);
    }

    #[test]
    // TEXT enemy_1174_duholy traitAbility.attack_speed "激活力场使周围我方攻击速度下降"
    fn companion_force_field_reduces_speed_by_thirty_only_while_in_contact() {
        let path = "enemy_1174_duholy/Talent/traitAbility";
        let t = member(path);
        let mut b = field(t, |p| p == path || p.starts_with(&format!("{path}/")));
        let owner = unit(&mut b, Side::Enemy, 1.);
        let target = unit(&mut b, Side::Ally, 1.2);
        b.comp_on_spawn(owner);
        assert_eq!(
            b.world.attrs[target as usize].get(Attr::AttackSpeed),
            Fp::from_int(100)
        );
        assert!(b.comp_trigger_ability(owner, "traitAbility"));
        b.comp_update(owner);
        assert_eq!(
            b.world.attrs[target as usize].get(Attr::AttackSpeed),
            Fp::from_int(70),
            "{:?}",
            b.refused
        );
        b.world.pos[target as usize].0 = Fp::from_int(100);
        b.comp_update(owner);
        assert_eq!(
            b.world.attrs[target as usize].get(Attr::AttackSpeed),
            Fp::from_int(100)
        );
        b.world.pos[target as usize].0 = Fp::from_data(1.2);
        b.comp_update(owner);
        assert!(b.comp_interrupt_ability(owner, "traitAbility"));
        b.flush_finished_buffs_native(target);
        assert_eq!(
            b.world.attrs[target as usize].get(Attr::AttackSpeed),
            Fp::from_int(100)
        );
        assert_eq!(b.node_refusal_epoch, 0, "{:?}", b.refused);
    }

    #[test]
    // TEXT enemy_1172_dugago Switch2Fly "一段时间后重生为空中单位"
    fn owner_animation_spell_changes_motion_and_releases_owned_cast() {
        let path = "enemy_1172_dugago/Abilities/Switch2Fly";
        let t = member(path);
        let plan = crate::enemy_casting_buff::compile_component(&t, path).unwrap();
        let mut b = field(t, |p| p == path);
        let owner = unit(&mut b, Side::Enemy, 1.);
        b.comp_on_spawn(owner);
        assert_eq!(
            b.enemy_component_cast_named(owner, "dugago_t_ability[fly]"),
            Some(true)
        );
        assert!(!b.world.enemy[owner as usize].unwrap().flying);
        pulse(&mut b, owner, plan.children[0].pre_delay);
        assert!(
            b.world.enemy[owner as usize].unwrap().flying,
            "{:?}",
            b.refused
        );
        pulse(&mut b, owner, plan.duration);
        assert!(b.enemy_casting_held.casts.is_empty());
        assert_eq!(b.node_refusal_epoch, 0, "{:?}", b.refused);
    }

    #[test]
    // TEXT enemy_1338_bhrjst_2 delta_cost_increase_time "在场时，我方自然回费速率下降"
    fn passive_parallel_cost_interval_is_doubled_and_restored_on_detach() {
        let path = "enemy_1338_bhrjst_2/Talents/bhrjst_t_1";
        let t = member(path);
        let mut b = field(t, |p| p == path || p.starts_with(&format!("{path}/")));
        b.level.options.cost_increase_time = Fp::ONE;
        let owner = unit(&mut b, Side::Enemy, 1.);
        b.comp_on_spawn(owner);
        assert_eq!(
            b.level.options.cost_increase_time,
            Fp::from_int(2),
            "{:?}",
            b.refused
        );
        let index = b.level.enemies[0]
            .comp
            .abilities
            .iter()
            .position(|a| a.path.ends_with("/CostManager"))
            .unwrap();
        b.comp_detach(owner, index);
        b.flush_finished_buffs_native(owner);
        assert_eq!(b.level.options.cost_increase_time, Fp::ONE);
        assert_eq!(b.node_refusal_epoch, 0, "{:?}", b.refused);
    }

    #[test]
    // TEXT enemy_2089_skzjkl PassengerStorage "仅能使用被托生莲座装载进入保护目标的干员进行作战"
    fn transition_graph_hides_unremembered_deck_entries_and_keeps_carried_cards() {
        let path = "enemy_2089_skzjkl/Modes/M2/Body/Talents/M2ReviveEnd";
        let t = member(path);
        let mut b = field(t, |p| {
            p.ends_with("/PassengerStorage") || p.ends_with("/SelectCharacter")
        });
        let owner = unit(&mut b, Side::Enemy, 1.);
        b.comp_on_spawn(owner);
        let original = b.cards[0].ready_frame;
        b.enemy_casting_cards
            .remembered
            .entry((owner, "PassengerStorage".into()))
            .or_default()
            .insert(0, 1.);
        let raw = crate::prefab::PrefabBuff {
            key: "text_boss_transition".into(),
            template: "skzjkl_m2_t[withdraw_and_hide]".into(),
            life_type: 0,
            max_stack: 1,
            max_valid_stack: -1,
            override_on_event_priority: Some(false),
            on_event_priority: Some(0.into()),
            ..Default::default()
        };
        let cb = crate::enemy_casting_buff::bind_literal(&raw, &|_| None, true, true)
            .unwrap()
            .unwrap();
        let spec = crate::systems::components::spec_of(
            &cb,
            crate::buff::SourceKind::EnemyTalent,
            &mut b.programs,
        );
        let spec = b.buffs.register(spec);
        // An IMMEDIATELY Buff executes and finishes inside AddBuff, so it
        // deliberately has no surviving instance handle.
        let _ = b.add_buff(spec, owner, Some(owner));
        assert_eq!(b.cards[0].ready_frame, original);
        assert!(b.cards[1..b.n_squad]
            .iter()
            .all(|c| c.ready_frame == u32::MAX));
        assert_eq!(b.node_refusal_epoch, 0, "{:?}", b.refused);
    }

    #[test]
    // TEXT BlockMcreep block_mcreep_cnt.range_radius "阻挡矿脉源石虫": one nearby eligible target is held, while the other remains eligible; detaching removes the exact derived hold.
    fn passive_parallel_selector_and_buff_share_the_creator_board_and_cleanup() {
        let path = "enemy_10126_rkbomb/Talents/BlockMcreep";
        let t = member(path);
        let mut b = field(t, |p| p == path || p.starts_with(&format!("{path}/")));
        let owner = unit(&mut b, Side::Enemy, 1.);
        let first = unit(&mut b, Side::Enemy, 1.2);
        let second = unit(&mut b, Side::Enemy, 1.5);
        // The selector's targetSide=2 addresses the caster's opponents;
        // the protected mining creeps are friendly Enemy entities.
        b.world.side[first as usize] = Side::Ally;
        b.world.side[second as usize] = Side::Ally;
        let mut marker = crate::buff::BuffSpec::simple(
            "enemy_mcreep_able_to_be_blocked",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        );
        marker.native_ability_events_empty = true;
        marker.trigger_actions_known_empty = true;
        let spec = b.buffs.register(marker);
        b.add_buff(spec, first, Some(first)).unwrap();
        b.add_buff(spec, second, Some(second)).unwrap();
        b.comp_on_spawn(owner);
        b.play_time = Fp::from_data(0.31);
        b.dt = Fp::from_data(0.31);
        b.frame += 1;
        b.tick_buffs(owner);
        assert!(
            b.buffs
                .contains_enabled(first, "block_mcreep[to_mcreep]", None),
            "{:?}",
            b.refused
        );
        assert!(!b
            .buffs
            .contains_enabled(second, "block_mcreep[to_mcreep]", None));
        assert_ne!(
            b.world.abnormal[first as usize] & crate::buff::ABN_UNMOVABLE,
            0
        );
        b.play_time = Fp::from_data(0.62);
        b.frame += 1;
        b.tick_buffs(owner);
        assert!(
            !b.buffs
                .contains_enabled(second, "block_mcreep[to_mcreep]", None),
            "capacity stays one"
        );
        let index = b.level.enemies[0]
            .comp
            .abilities
            .iter()
            .position(|a| a.path.ends_with("/Passive"))
            .unwrap();
        b.comp_detach(owner, index);
        b.flush_finished_buffs_native(first);
        assert!(!b
            .buffs
            .contains_enabled(first, "block_mcreep[to_mcreep]", None));
        assert_eq!(
            b.world.abnormal[first as usize] & crate::buff::ABN_UNMOVABLE,
            0
        );
        assert_eq!(b.node_refusal_epoch, 0, "{:?}", b.refused);
    }

    #[test]
    // TEXT enemy_1535_wlfmster FearAura "周围我方单位降低攻击速度，并缓慢回复生命值"
    fn fear_aura_has_real_speed_modifier_and_periodic_healing_until_interrupted() {
        let path = "enemy_1535_wlfmster/CommonAbilities/FearAura";
        let t = member(path);
        let mut b = field(t, |p| {
            p == path
                || p.starts_with(&format!("{path}/"))
                || p == "enemy_1535_wlfmster/Modes/M1/Talents/Reborn"
        });
        let owner = unit(&mut b, Side::Enemy, 1.);
        let target = unit(&mut b, Side::Ally, 1.2);
        b.comp_on_spawn(owner);
        b.world.hp[target as usize] = Fp::from_int(5000);
        let index = b.level.enemies[0]
            .comp
            .abilities
            .iter()
            .position(|a| a.path == path)
            .unwrap();
        b.play_time=Fp::from_int(10);
        assert!(b.comp_trigger_ability(owner, "FearAura"));
        b.enemy_casting_tick(owner);
        b.comp_update(owner);
        assert!(
            b.world.attrs[target as usize].get(Attr::AttackSpeed) < Fp::from_int(100),
            "{:?}",
            b.refused
        );
        let reborn = b.level.enemies[0]
            .comp
            .abilities
            .iter()
            .position(|a| matches!(a.kind, CKind::Reborn { .. }))
            .unwrap();
        let st = b.world.comp[owner as usize].as_mut().unwrap();
        st.reborn_ab = reborn as u16;
        st.reborn_left = Some(Fp::from_int(40));
        b.world.hp[owner as usize] = Fp::ZERO;
        b.dt = Fp::ONE;
        b.enemy_reborn_recharge(owner);
        assert_eq!(b.world.hp[owner as usize], Fp::from_int(250));
        assert_eq!(
            b.world.hp[target as usize],
            Fp::from_int(5000),
            "the boss recharges its own HP"
        );
        b.comp_detach(owner, index);
        b.flush_finished_buffs_native(target);
        assert_eq!(
            b.world.attrs[target as usize].get(Attr::AttackSpeed),
            Fp::from_int(100)
        );
        assert_eq!(b.node_refusal_epoch, 0, "{:?}", b.refused);
    }
}
