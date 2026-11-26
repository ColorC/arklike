//! [STUB RewriteTileOptions] Clear a located Character through the ordinary
//! withdrawal path after its tile becomes unbuildable.
impl<S: crate::event::Sink> crate::battle::Battle<S> {
    // [STUB SelectorForceHitBehaviour] Ground fields tick independently of
    // the source's visibility, cast and entity lifetime. Per-owner calls may
    // refresh in the same frame; each field's next time prevents extra hits.
    pub(crate) fn passive_ground_areas_tick(&mut self) {
        let owners = self
            .enemy_casting_extras
            .attached
            .iter()
            .map(|a| a.owner)
            .collect::<std::collections::BTreeSet<_>>();
        for owner in owners {
            if let Err(e) = self.extra_attached_tick(owner) {
                self.refuse(crate::backend::Mech::Component, e);
            }
        }
    }
    pub(crate) fn passive_clear_unbuildable(
        &mut self,
        cell: crate::data::Cell,
    ) -> Result<(), String> {
        let Some(tile) = self.level.tile(cell) else {
            return Ok(());
        };
        let index = (cell.row * self.level.width + cell.col) as usize;
        let Some(uid) = self.op_at_cell.get(index).copied().flatten() else {
            return Ok(());
        };
        let Some(op) = self.world.op[uid as usize].as_ref() else {
            return Ok(());
        };
        let template = &self.ops[op.template as usize];
        let mask = if template.melee { 1 } else { 2 };
        let buildable =
            tile.buildable & mask != 0 && crate::tiles_extra::allows(&template.char_id, tile)?;
        if !buildable {
            self.withdraw_node(uid, true, true, true);
        }
        Ok(())
    }
}
// Focused ordinary Buff/packet hosts for the passive-template family.
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        battle::Battle,
        buff::SourceKind,
        data::{Cell, DamageType},
        event::{NullSink, Side},
        fp::Fp,
        world::Uid,
    };
    fn field() -> Battle<NullSink> {
        Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap()
    }
    fn unit<S:crate::event::Sink>(b: &mut Battle<S>, side: Side, x: i64) -> Uid {
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(10000);
        raw[Attr::Atk.idx()] = Fp::from_int(100);
        raw[Attr::MoveSpeed.idx()] = Fp::ONE;
        let u = b.world.spawn(
            side,
            1,
            crate::route::centre(Cell {
                row: 1,
                col: x as i32,
            }),
            AttrSet::new(raw),
        );
        b.buffs.ensure_owner(u);
        if side == Side::Enemy {
            b.world.enemy[u as usize] = Some(crate::world::EnemyComp {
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
            b.live_enemies.push(u);
            b.sched.wave_live += 1;
        }
        u
    }
    fn bound(template: &str, bb: &[(&str, f64)]) -> crate::component::CBuff {
        let pb:crate::prefab::PrefabBuff=serde_json::from_value(serde_json::json!({"key":template,"template":template,"life_type":2,"trigger":[2,0,1.,true,-1.],"on_event_priority":0,"override_on_event_priority":false})).unwrap();
        crate::component::bind_buff(
            &pb,
            &|k| {
                bb.iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(k))
                    .map(|(_, v)| *v)
            },
            true,
            true,
        )
        .unwrap()
        .unwrap()
    }
    fn add<S:crate::event::Sink>(b: &mut Battle<S>, u: Uid, cb: &crate::component::CBuff) -> u32 {
        let spec =
            crate::systems::components::spec_of(cb, SourceKind::EnemyTalent, &mut b.programs);
        let sid = b.buffs.register(spec);
        b.add_buff(sid, u, Some(u)).unwrap()
    }
    fn damage(b: &mut Battle<NullSink>, u: Uid, n: i64, ty: DamageType) {
        let epoch = b.node_refusal_epoch;
        b.node_damage(crate::systems::damage::NodePacket {
            src: None,
            at: u,
            dst: u,
            atk: Fp::from_int(n),
            dtype: ty,
            attack_type: None,
            calc: false,
            skip: false,
            unhurtable: false,
            ignore_for_sp: true,
        });
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    }
    #[test]
    // TEXT enemy_1249_lysdb Shield.max_block_damage_cnt "可以抵挡一次物理或法术伤害"
    fn one_hit_shield_ignores_true_damage_then_ends_after_one_matching_packet() {
        for ty in [DamageType::Physical, DamageType::Magical] {
            let mut b = field();
            let u = unit(&mut b, Side::Enemy, 2);
            let cb = bound(
                "enemy_lysdb[damage_block_fixed]",
                &[("max_block_damage_cnt", 1.), ("block_damage_cnt", 0.)],
            );
            let id = add(&mut b, u, &cb);
            damage(&mut b, u, 100, DamageType::True);
            assert_eq!(b.world.hp[u as usize], Fp::from_int(9900));
            assert!(!b.buffs.insts[id as usize].finished);
            damage(&mut b, u, 200, ty);
            assert_eq!(b.world.hp[u as usize], Fp::from_int(9900));
            assert!(b.buffs.insts[id as usize].finished);
            damage(&mut b, u, 200, ty);
            assert!((b.world.hp[u as usize].to_f64() - 9700.).abs() < 0.001);
        }
    }
    #[test]
    // TEXT mousek_shield dynamic "能够吸收大量法术伤害的屏障"
    fn dynamic_magical_shield_spends_real_pool_and_leaves_excess_damage() {
        for template in [
            "mousek_shield",
            "enemy_mdhmmr_shield",
            "enemy_mdrock_s_2[shield_normal]",
        ] {
            let mut b = field();
            let u = unit(&mut b, Side::Enemy, 2);
            let cb = bound(template, &[("dynamic", 300.)]);
            let id = add(&mut b, u, &cb);
            damage(&mut b, u, 100, DamageType::Physical);
            assert_eq!(b.world.hp[u as usize], Fp::from_int(9900));
            damage(&mut b, u, 200, DamageType::Magical);
            assert_eq!(b.world.hp[u as usize], Fp::from_int(9900));
            assert!(!b.buffs.insts[id as usize].finished);
            damage(&mut b, u, 150, DamageType::Magical);
            assert!((b.world.hp[u as usize].to_f64() - 9850.).abs() < 0.001);
            assert!(b.buffs.insts[id as usize].finished);
        }
    }
    #[test]
    // TEXT enemy_2055_smlead FreezeAura "周期性对周围我方干员施加寒冷"
    fn cold_range_excludes_allies_and_far_units_and_expires() {
        let mut b = field();
        let owner = unit(&mut b, Side::Enemy, 2);
        let near = unit(&mut b, Side::Ally, 3);
        let far = unit(&mut b, Side::Ally, 6);
        let same = unit(&mut b, Side::Enemy, 3);
        let cb = bound(
            "enemy_smlead_cold[trigger]",
            &[("freeze", 4.5), ("range_radius", 2.)],
        );
        let id = add(&mut b, owner, &cb);
        b.run_owner_event(owner, crate::nodes::Ev::BuffTrigger, None);
        assert_ne!(b.world.abnormal[near as usize] & crate::buff::ABN_COLD, 0);
        assert_eq!(b.world.abnormal[far as usize] & crate::buff::ABN_COLD, 0);
        assert_eq!(b.world.abnormal[same as usize] & crate::buff::ABN_COLD, 0);
        b.remove_buff(id, "test_detach");
        b.dt = Fp::from_int(5);
        b.tick_buffs(near);
        b.flush_finished_buffs_native(near);
        assert_eq!(b.world.abnormal[near as usize] & crate::buff::ABN_COLD, 0);
    }
    #[test]
    // TEXT enemy_1341_bthtms_2 ReduceCost.max_cost "每有一个扰乱者队长在场时我方费用上限降低一定数值"
    fn cost_cap_stacks_per_instance_and_restores_on_removal() {
        let mut b = field();
        b.level.options.max_cost = 99;
        b.cost = 99;
        let first = unit(&mut b, Side::Enemy, 2);
        let second = unit(&mut b, Side::Enemy, 3);
        let cb = bound("bthtms_t_1[max_cost]", &[("max_cost", 10.)]);
        let a = add(&mut b, first, &cb);
        let c = add(&mut b, second, &cb);
        assert_eq!(b.level.options.max_cost, 79);
        assert_eq!(b.cost, 79);
        b.remove_buff(a, "test_detach");
        b.flush_finished_buffs_native(first);
        assert_eq!(b.level.options.max_cost, 89);
        b.remove_buff(c, "test_detach");
        b.flush_finished_buffs_native(second);
        assert_eq!(b.level.options.max_cost, 99);
        assert_eq!(b.cost, 79);
    }
    #[test]
    // TEXT enemy_1310_mhprpn_2 QuillSpray "每损失一定生命值向背面半圆范围造成伤害"
    fn quill_damage_runs_on_hp_crossing_only_and_filters_rear_side_and_radius() {
        let mut b = field();
        let owner = unit(&mut b, Side::Enemy, 3);
        b.world.facing[owner as usize] = 1;
        let rear = unit(&mut b, Side::Ally, 2);
        let front = unit(&mut b, Side::Ally, 4);
        let far = unit(&mut b, Side::Ally, 0);
        let same = unit(&mut b, Side::Enemy, 2);
        let cb = bound(
            "enemy_mhprpn_spray",
            &[("hp_ratio", 0.1), ("atk_scale", 1.1), ("range_radius", 1.8)],
        );
        add(&mut b, owner, &cb);
        damage(&mut b, owner, 999, DamageType::True);
        assert_eq!(b.world.hp[rear as usize], Fp::from_int(10000));
        damage(&mut b, owner, 2, DamageType::True);
        assert!((b.world.hp[rear as usize].to_f64() - 9890.).abs() < 0.01);
        for u in [front, far, same] {
            assert_eq!(b.world.hp[u as usize], Fp::from_int(10000));
        }
        damage(&mut b, owner, 1, DamageType::True);
        assert!((b.world.hp[rear as usize].to_f64() - 9890.).abs() < 0.01);
    }
    #[test]
    // TEXT enemy_rogue4_dlc2 lockTile "所在位置不可部署": locking withdraws only the located Character and finishing restores the original tile options.
    fn tile_lock_withdraws_located_unit_then_restores_only_its_tile() {
        let d = crate::c10o_tests::data().unwrap();
        let (mut b, u) =
            crate::c10o_tests::field(d, crate::c10o_tests::top(d, "char_102_texas", 0), 1);
        let cell = b.world.op[u as usize].as_ref().unwrap().tile;
        let index = (cell.row * b.level.width + cell.col) as usize;
        let original = crate::tile_options::current(&b.level.tiles[index]).unwrap();
        let body = crate::prefab::template_info("enemy_rogue4_dlc2_lockTile")
            .unwrap()
            .body
            .as_ref()
            .unwrap();
        let mut raw = body["eventToActions"]["ON_BUFF_START"][0].clone();
        raw["_useOwnerRootTile"] = false.into();
        let action = crate::nodes::compile(
            "lock_text",
            &serde_json::json!({"eventToActions":{"ON_BUFF_START":[raw]}}),
            &|_| None,
            &|_| None,
        )
        .unwrap();
        let cx = crate::systems::nodes::Ctx {
            tile: Some(cell),
            ..Default::default()
        };
        assert!(b.run_list(&cx, &action.events[0].1));
        assert_eq!(b.level.tiles[index].buildable, 0);
        assert!(!b.world.alive[u as usize]);
        assert!(b.op_at_cell[index].is_none());
        let raw = body["eventToActions"]["ON_BUFF_FINISH"][1].clone();
        let action = crate::nodes::compile(
            "restore_text",
            &serde_json::json!({"eventToActions":{"ON_BUFF_START":[raw]}}),
            &|_| None,
            &|_| None,
        )
        .unwrap();
        assert!(b.run_list(&cx, &action.events[0].1));
        assert_eq!(
            crate::tile_options::current(&b.level.tiles[index]).unwrap(),
            original
        );
    }
    #[test]
    // TEXT enemy_rogue4_dlc2 lockTile.restoreTile "所在位置不可部署": actual Buff finish restores its changed cell even after the owner has moved.
    fn tile_lock_buff_restores_its_owned_cell_without_an_event_tile() {
        let d = crate::c10o_tests::data().unwrap();
        let (mut b, op) =
            crate::c10o_tests::field(d, crate::c10o_tests::top(d, "char_102_texas", 0), 1);
        let cell = b.world.op[op as usize].as_ref().unwrap().tile;
        let index = (cell.row * b.level.width + cell.col) as usize;
        let original = crate::tile_options::current(&b.level.tiles[index]).unwrap();
        let owner = unit(&mut b, Side::Enemy, cell.col as i64);
        b.world.pos[owner as usize] = crate::route::centre(cell);
        b.world.motion[owner as usize].current_tile = Some(cell);
        let cb = bound("enemy_rogue4_dlc2_lockTile", &[("restoreTile", 1.)]);
        let id = add(&mut b, owner, &cb);
        assert_eq!(b.level.tiles[index].buildable, 0);
        assert!(!b.world.alive[op as usize]);
        assert_eq!(b.enemy_passive_templates.tiles.get(&id), Some(&cell));
        let other = Cell {
            row: cell.row,
            col: (cell.col + 1) % b.level.width,
        };
        let oi = (other.row * b.level.width + other.col) as usize;
        let untouched = b.level.tiles[oi].clone();
        b.world.pos[owner as usize] = crate::route::centre(other);
        b.world.motion[owner as usize].current_tile = Some(other);
        b.node_tile = None;
        b.remove_buff(id, "test_detach");
        b.flush_finished_buffs_native(owner);
        assert_eq!(
            crate::tile_options::current(&b.level.tiles[index]).unwrap(),
            original
        );
        assert_eq!(b.level.tiles[oi].buildable, untouched.buildable);
        assert!(!b.enemy_passive_templates.tiles.contains_key(&id));
    }
}
