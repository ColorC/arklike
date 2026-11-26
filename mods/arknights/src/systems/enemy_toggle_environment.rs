//! [STUB ToggleablePassiveBuffAbility] Ordinary environment queries and Buff
//! graph effects; the existing toggle still owns held/unmanaged lifetimes.
use crate::{
    battle::Battle,
    enemy_toggle_checkers::{Check, Node},
    event::Sink,
    fp::Fp,
    systems::nodes::Ctx,
    world::{Uid, World},
};

impl<S: Sink> Battle<S> {
    pub(crate) fn enemy_toggle_condition(&self, owner: Uid, check: Check) -> Result<bool, String> {
        let u = owner as usize;
        if !self.world.alive.get(u).copied().unwrap_or(false) {
            return Ok(false);
        }
        let pos = self.world.pos[u];
        let cell = World::cell_of(pos);
        let Some(tile) = self.level.tile(cell) else {
            return Ok(false);
        };
        Ok(match check {
            Check::TileMask(mask) => tile.advanced_buildable_mask & mask != 0,
            Check::Center(max) => crate::route::distance(pos, crate::route::centre(cell)) <= max,
            Check::TileSide(side) => self.act27_entity_side_check(owner,match side {
                0=>crate::faction_tiles::TileSide::Ally,1=>crate::faction_tiles::TileSide::Enemy,
                _=>return Err("Act27SideChecker native mechanism side unavailable".into())})?,
            Check::Abnormal {
                flags,
                combos,
                disable,
            } => {
                let list = (0..46)
                    .filter(|i| flags & (1i64 << i) != 0)
                    .collect::<Vec<i32>>();
                let mut any = self.native_buff_any_flag(owner, &list)?;
                if !any && combos != 0 {
                    if self.world.combo_immune_base[u] != 0 {
                        return Err("checker base combo source counts missing".into());
                    }
                    let mut manager = crate::combo_immune::NativeComboManager::new(
                        crate::combo_immune::native_mapping()?,
                    );
                    for &id in self.buffs.by_owner.get(u).into_iter().flatten() {
                        let instance = &self.buffs.insts[id as usize];
                        if instance.finished || !instance.enabled {
                            continue;
                        }
                        let spec = self.buffs.spec_of(id);
                        manager.push_mask(
                            spec.native_abnormal_combos.clone()?,
                            i64::from(spec.combo_immune.clone()?),
                        );
                    }
                    for i in 0..3 {
                        if combos & (1 << i) != 0 && manager.get_combo_flag(i)? {
                            any = true;
                            break;
                        }
                    }
                }
                any != disable
            }
            Check::RangeTiles {
                radius,
                min,
                mode,
                keys,
            } => {
                let mut count = 0;
                for row in 0..self.level.height {
                    for col in 0..self.level.width {
                        let c = crate::data::Cell { row, col };
                        let Some(t) = self.level.tile(c) else {
                            continue;
                        };
                        if !keys
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|k| k.as_str() == Some(&t.key))
                        {
                            continue;
                        }
                        if crate::route::distance(pos, crate::route::centre(c)) > radius {
                            continue;
                        }
                        if let Some(want) = mode {
                            let actual = self
                                .tile_plans
                                .get((row * self.level.width + col) as usize)
                                .and_then(Option::as_ref)
                                .and_then(|p| p.dynamic.as_ref())
                                .map(|d| d.mode)
                                .ok_or_else(|| {
                                    format!(
                                        "range tile checker mode Host missing at {},{}",
                                        row, col
                                    )
                                })?;
                            if actual != want {
                                continue;
                            }
                        }
                        count += 1;
                    }
                }
                count >= min
            }
        })
    }
    pub(crate) fn run_enemy_toggle_node(&mut self, cx: &Ctx, node: &Node) -> bool {
        let result = (|| -> Result<bool, String> {
            match node {
                Node::BlockVolume { at, delta,minus } => {
                    let Some(owner) = self.node_role(cx, *at) else {
                        return Ok(false);
                    };
                    let u = owner as usize;
                    let Some(enemy) = self.world.enemy[u] else {
                        return Ok(false);
                    };
                    let value=match delta {crate::nodes::BbRef::Lit(v)=>*v,
                        crate::nodes::BbRef::Rt(_)=>cx.buff.and_then(|b|self.bb_get(b,*delta))}
                        .ok_or("block volume runtime amount missing")?;
                    if !value.is_finite() || value.fract()!=0. {return Err("block volume runtime amount invalid".into());}
                    let delta=if *minus {-(value as i64)}else{value as i64};
                    let volume = enemy
                        .block_cost
                        .checked_add(delta)
                        .filter(|v| *v >= 0)
                        .ok_or("block volume arithmetic invalid")?;
                    if let Some(blocker) = self.world.blocked_by[u] {
                        let o = blocker as usize;
                        let block =
                            self.world.blocker[o].ok_or("block volume relation has no blocker")?;
                        let used = block
                            .used
                            .checked_add(delta)
                            .filter(|v| *v >= 0)
                            .ok_or("block volume usage arithmetic invalid")?;
                        if used > block.capacity {
                            self.release_block(owner);
                        } else {
                            self.world.blocker[o].as_mut().unwrap().used = used;
                        }
                    }
                    self.world.enemy[u].as_mut().unwrap().block_cost = volume;
                    Ok(true)
                }
                Node::FearAdd {
                    at,
                    source,
                    radius,
                    degree,
                } => {
                    let Some(owner) = self.node_role(cx, *at) else {
                        return Ok(false);
                    };
                    let Some(source) = self.node_role(cx, *source) else {
                        return Ok(false);
                    };
                    let buff = cx.buff.ok_or("fear tiles require the real Buff instance")?;
                    let origin = self.world.pos[owner as usize];
                    let source = self.world.pos[source as usize];
                    let away = (origin.0 - source.0, origin.1 - source.1);
                    let away_len = crate::route::distance(origin, source).to_f64();
                    let flying = self.world.enemy[owner as usize].is_some_and(|e| e.flying);
                    let mut cells = Vec::new();
                    for row in 0..self.level.height {
                        for col in 0..self.level.width {
                            let c = crate::data::Cell { row, col };
                            let Some(tile) = self.level.tile(c) else {
                                continue;
                            };
                            if !flying && !tile.walkable() {
                                continue;
                            }
                            let end = crate::route::centre(c);
                            let distance = crate::route::distance(origin, end);
                            if distance <= Fp::ZERO || distance > *radius {
                                continue;
                            }
                            // Literal “四散”: self-fear can choose every direction;
                            // externally sourced fear keeps the authored away cone.
                            if away_len > 0. {
                                let delta = (end.0 - origin.0, end.1 - origin.1);
                                let cosine = (delta.0.to_f64() * away.0.to_f64()
                                    + delta.1.to_f64() * away.1.to_f64())
                                    / (distance.to_f64() * away_len);
                                if cosine < degree.to_f64().to_radians().cos() {
                                    continue;
                                }
                            }
                            cells.push(c);
                        }
                    }
                    self.enemy_toggle_state.fear.insert(buff, (owner, cells));
                    Ok(true)
                }
                Node::FearRemove { at } => {
                    let Some(owner) = self.node_role(cx, *at) else {
                        return Ok(false);
                    };
                    let buff = cx
                        .buff
                        .ok_or("fear removal requires the real Buff instance")?;
                    if self
                        .enemy_toggle_state
                        .fear
                        .get(&buff)
                        .is_some_and(|(target, _)| *target == owner)
                    {
                        self.enemy_toggle_state.fear.remove(&buff);
                        self.enemy_toggle_state.fear_destination.remove(&owner);
                        Ok(true)
                    } else {
                        Ok(false)
                    }
                }
                Node::Steam {
                    source,
                    snapshot,
                    range,
                    side,
                } => {
                    let Some(owner) = self.node_role(cx, *source) else {
                        return Ok(false);
                    };
                    let center = if *snapshot {
                        cx.tile.ok_or("steam snapshot tile missing")?
                    } else {
                        let Some(tile)=self.faction_root_tile_index(owner)else{return Ok(false);};
                        crate::data::Cell{row:tile as i32/self.level.width,col:tile as i32%self.level.width}
                    };
                    let offsets = range.clone().unwrap_or_else(|| vec![(0, 0)]);
                    let mut applied = false;
                    for (row, col) in offsets {
                        let cell = crate::data::Cell {
                            row: center.row + row,
                            col: center.col + col,
                        };
                        if self.level.tile(cell).is_none() {
                            continue;
                        }
                        let native_side=match side{0=>crate::faction_tiles::TileSide::None,1=>crate::faction_tiles::TileSide::Ally,2=>crate::faction_tiles::TileSide::Enemy,_=>return Err("Act27 paint side outside native enum".into())};
                        applied |= self.act27_paint(cell,native_side)?;
                    }
                    Ok(applied)
                }
            }
        })();
        match result {
            Ok(value) => value,
            Err(why) => {
                self.refuse(crate::backend::Mech::Component, why);
                false
            }
        }
    }

    /// [STUB AddFearTargetTiles] The existing FEARED movement consumes the
    /// exact Buff's candidate cells. Route progress is preserved for recovery.
    pub(crate) fn enemy_toggle_fear_step(&mut self, owner: Uid, step: Fp) -> bool {
        let candidates = self
            .enemy_toggle_state
            .fear
            .values()
            .filter(|(u, _)| *u == owner)
            .flat_map(|(_, cells)| cells.iter().copied())
            .filter(|cell| {
                crate::route::distance(self.world.pos[owner as usize], crate::route::centre(*cell))
                    > Fp::ZERO
            })
            .collect::<Vec<_>>();
        if !self
            .enemy_toggle_state
            .fear
            .values()
            .any(|(u, _)| *u == owner)
        {
            return false;
        }
        if candidates.is_empty() {
            return true;
        }
        let u = owner as usize;
        let old = self.world.pos[u];
        // [STUB AddFearTargetTiles] 假设：文字未规定随机转向频率，
        // 每次选一个目标格，走到后再用战斗随机数选择下一个。
        let destination = self
            .enemy_toggle_state
            .fear_destination
            .get(&owner)
            .copied()
            .filter(|cell| {
                candidates.contains(cell)
                    && crate::route::distance(old, crate::route::centre(*cell)) > step
            });
        let destination = destination.unwrap_or_else(|| {
            let pick = self.roll_index(candidates.len());
            candidates[pick]
        });
        self.enemy_toggle_state
            .fear_destination
            .insert(owner, destination);
        let end = crate::route::centre(destination);
        let distance = crate::route::distance(old, end);
        if distance <= Fp::ZERO {
            return true;
        }
        let amount = step.min(distance).div(distance);
        let next = (
            old.0 + (end.0 - old.0).mul(amount),
            old.1 + (end.1 - old.1).mul(amount),
        );
        let c = World::cell_of(next);
        if self.world.enemy[u].is_some_and(|e| e.flying)
            || self.level.tile(c).is_some_and(|t| t.walkable())
        {
            self.world.pos[u] = next;
            if let Some(steer) = self.world.steer[u].as_mut() {
                steer.pos = crate::steering::V2 {
                    x: next.0.to_f64() as f32,
                    y: next.1.to_f64() as f32,
                };
            }
        }
        true
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{attributes::Attr, buff, event::NullSink};
    fn field(id: &str) -> (Battle<NullSink>, Uid, usize) {
        let scope: Vec<serde_json::Value> = serde_json::from_str(include_str!(
            "../../../ak_game/fixtures/enemy_toggle_checkers_t49c.json"
        ))
        .unwrap();
        let row = scope.iter().find(|r| r["enemy"] == id).unwrap();
        super::super::enemy_toggle_checkers::tests::field(row["level"].as_str().unwrap(), id)
    }
    #[test]
    // TEXT enemy_10083_hlbird SelfFear.fear "生命值首次降至一半以下时，在数秒内陷入恐惧"
    // TEXT enemy_10084_hlegle SelfFear.fear "生命值首次降至一半以下时，在数秒内陷入恐惧"
    // TEXT enemy_10085_hllevi SelfFear.fear "生命值首次降至一半以下时，在数秒内陷入恐惧"
    // TEXT enemy_10086_hltigr SelfFear.fear "生命值首次降至一半以下时，在数秒内陷入恐惧"
    fn fear_uses_real_hp_edge_five_second_life_movement_and_once_latch() {
        for id in [
            "enemy_10083_hlbird",
            "enemy_10083_hlbird_2",
            "enemy_10084_hlegle",
            "enemy_10084_hlegle_2",
            "enemy_10085_hllevi",
            "enemy_10085_hllevi_2",
            "enemy_10086_hltigr",
            "enemy_10086_hltigr_2",
        ] {
            let (mut b, owner, t) = field(id);
            let u = owner as usize;
            let index = b.level.enemies[t]
                .comp
                .abilities
                .iter()
                .position(|a| a.path.ends_with("/SelfFear"))
                .unwrap();
            b.world.pos[u] = (Fp::from_int(3), Fp::from_int(2));
            let speed = b.world.attrs[u].get(Attr::MoveSpeed);
            let max = b.world.stats[u].max_hp;
            b.world.hp[u] = max.div(Fp::from_int(2)) + max.mul(Fp::from_data(0.00002));
            b.comp_tick_native_hp_checkers(owner).unwrap();
            assert_eq!(
                b.world.abnormal[u] & buff::ABN_FEARED,
                0,
                "{id}: above half"
            );
            b.world.hp[u] = max.div(Fp::from_int(2));
            b.comp_tick_native_hp_checkers(owner).unwrap();
            assert_ne!(
                b.world.abnormal[u] & buff::ABN_FEARED,
                0,
                "{id}: first half-HP edge"
            );
            assert_eq!(
                b.world.attrs[u].get(Attr::MoveSpeed),
                speed.mul(Fp::from_data(1.5))
            );
            let fear = b.buffs.by_owner[u]
                .iter()
                .copied()
                .find(|&id| {
                    !b.buffs.insts[id as usize].finished && b.buffs.spec_of(id).key == "fear"
                })
                .unwrap();
            assert_eq!(b.buffs.spec_of(fear).life, Some(Fp::from_int(5)));
            assert!(b.enemy_toggle_state.fear.contains_key(&fear));
            let pos = b.world.pos[u];
            let route = b.world.mover[u].clone();
            b.dt = Fp::from_data(0.05);
            b.enemy_update(owner);
            assert_ne!(b.world.pos[u], pos, "{id}: actual movement");
            assert_eq!(
                b.world.mover[u].as_ref().map(|m| m.plan),
                route.as_ref().map(|m| m.plan)
            );
            b.comp_detach(owner, index);
            assert_ne!(
                b.world.abnormal[u] & buff::ABN_FEARED,
                0,
                "unmanaged fear survives ability unload"
            );
            b.dt = b.buffs.insts[fear as usize].remaining.unwrap() - Fp::from_raw(1);
            b.tick_buffs(owner);
            b.flush_finished_buffs_native(owner);
            assert_ne!(
                b.world.abnormal[u] & buff::ABN_FEARED,
                0,
                "one FP before expiry"
            );
            b.dt = Fp::from_raw(1);
            b.tick_buffs(owner);
            b.flush_finished_buffs_native(owner);
            assert_eq!(b.world.abnormal[u] & buff::ABN_FEARED, 0);
            assert!(
                !b.enemy_toggle_state.fear.contains_key(&fear),
                "ON_BUFF_FINISH removes only its own candidate set"
            );
            assert_eq!(b.world.attrs[u].get(Attr::MoveSpeed), speed);
            b.world.hp[u] = max;
            b.comp_attach(owner, t, index);
            b.comp_tick_native_hp_checkers(owner).unwrap();
            assert_eq!(b.world.abnormal[u] & buff::ABN_FEARED, 0);
            b.world.hp[u] = max.div(Fp::from_int(2));
            b.comp_tick_native_hp_checkers(owner).unwrap();
            assert_eq!(
                b.world.abnormal[u] & buff::ABN_FEARED,
                0,
                "first HP crossing is once per unit, including reattachment"
            );
        }
    }
    #[test]
    // TEXT enemy_1232_dssalr_2 Buff.block_volume "生命值低于一半时，防御力与占用阻挡数提升"
    fn low_hp_volume_changes_real_blocker_usage_and_restores_on_off_and_detach() {
        let (mut b, owner, t) = field("enemy_1232_dssalr_2");
        let u = owner as usize;
        let index = b.level.enemies[t]
            .comp
            .abilities
            .iter()
            .position(|a| a.path.ends_with("/Buff"))
            .unwrap();
        let initial = b.world.enemy[u].unwrap().block_cost;
        let defense = b.world.attrs[u].get(Attr::Def);
        let hp = b.world.stats[u].max_hp;
        let blocker = b.world.spawn(
            crate::event::Side::Ally,
            1,
            b.world.pos[u],
            b.world.attrs[u].clone(),
        );
        b.buffs.ensure_owner(blocker);
        b.world.blocker[blocker as usize] = Some(crate::world::Blocker {
            capacity: 5,
            used: 0,
        });
        b.add_blockee(blocker, owner);
        b.world.hp[u] = hp.div(Fp::from_int(2));
        b.comp_tick_native_hp_checkers(owner).unwrap();
        assert_eq!(b.world.enemy[u].unwrap().block_cost, initial + 1);
        assert_eq!(b.world.blocker[blocker as usize].unwrap().used, initial + 1);
        assert_eq!(
            b.world.attrs[u].get(Attr::Def),
            defense.mul(Fp::from_int(4))
        );
        b.world.hp[u] = hp;
        b.comp_tick_native_hp_checkers(owner).unwrap();
        b.flush_finished_buffs_native(owner);
        assert_eq!(b.world.enemy[u].unwrap().block_cost, initial);
        assert_eq!(b.world.blocker[blocker as usize].unwrap().used, initial);
        assert_eq!(b.world.attrs[u].get(Attr::Def), defense);
        b.world.hp[u] = hp.div(Fp::from_int(2));
        b.comp_tick_native_hp_checkers(owner).unwrap();
        assert_eq!(b.world.enemy[u].unwrap().block_cost, initial + 1);
        b.comp_detach(owner, index);
        b.flush_finished_buffs_native(owner);
        assert_eq!(b.world.enemy[u].unwrap().block_cost, initial);
    }

    #[test]
    // TEXT enemy_1178_dscorp_2 NightBuff.move_speed "处于无视野的区域时，移动速度提升"
    fn night_mask_changes_real_speed_only_in_the_authored_region() {
        let (mut b, owner, t) = field("enemy_1178_dscorp_2");
        let u = owner as usize;
        b.world.pos[u] = (Fp::ONE, Fp::ONE);
        let cell = World::cell_of(b.world.pos[u]);
        let bit = (cell.row * b.level.width + cell.col) as usize;
        b.level.tiles[bit].advanced_buildable_mask = 1;
        b.comp_update(owner);
        let base = b.world.attrs[u].get(Attr::MoveSpeed);
        let index = b.level.enemies[t]
            .comp
            .abilities
            .iter()
            .position(|a| a.path.ends_with("/NightBuff"))
            .unwrap();
        for mask in [8, 1, 8] {
            b.level.tiles[bit].advanced_buildable_mask = mask;
            b.comp_update(owner);
            b.flush_finished_buffs_native(owner);
            assert_eq!(
                b.world.attrs[u].get(Attr::MoveSpeed),
                if mask == 8 {
                    base.mul(Fp::ONE + Fp::from_data(0.3))
                } else {
                    base
                }
            );
        }
        b.comp_detach(owner, index);
        b.flush_finished_buffs_native(owner);
        assert_eq!(b.world.attrs[u].get(Attr::MoveSpeed), base);
    }

    #[test]
    // TEXT enemy_1181_napkgt_2 NightBuff "所处地块获得视野时立刻激活"
    fn illumination_wakes_sleeping_mode_and_does_not_restore_sleep() {
        let (mut b, owner, _) = field("enemy_1181_napkgt_2");
        let u = owner as usize;
        b.world.pos[u] = (Fp::ONE, Fp::ONE);
        let cell = World::cell_of(b.world.pos[u]);
        let bit = (cell.row * b.level.width + cell.col) as usize;
        b.level.tiles[bit].advanced_buildable_mask = 8;
        b.comp_switch_mode(owner, 0, "text_sleep_in_dark");
        b.comp_update(owner);
        assert_eq!(b.world.comp[u].as_ref().unwrap().mode, 0);
        b.level.tiles[bit].advanced_buildable_mask = 1;
        b.comp_update(owner);
        assert_eq!(b.world.comp[u].as_ref().unwrap().mode, 1);
        b.level.tiles[bit].advanced_buildable_mask = 8;
        b.comp_update(owner);
        b.flush_finished_buffs_native(owner);
        assert_eq!(
            b.world.comp[u].as_ref().unwrap().mode,
            1,
            "switch_mode_no_restore does not put it back to sleep"
        );
    }

    #[test]
    // TEXT enemy_1231_dsrunr Evade.prob "获得物理与法术闪避（处于部分异常状态时失效）"
    fn abnormal_checker_removes_real_evasion_and_rearms_after_control_ends() {
        use crate::data::DamageType;
        let (mut b, owner, t) = field("enemy_1231_dsrunr");
        let u = owner as usize;
        b.world.pos[u] = (Fp::ONE, Fp::ONE);
        b.comp_update(owner);
        let index = b.level.enemies[t]
            .comp
            .abilities
            .iter()
            .position(|a| a.path.ends_with("/Evade"))
            .unwrap();
        let source = b.world.spawn(
            crate::event::Side::Ally,
            1,
            b.world.pos[u],
            b.world.attrs[u].clone(),
        );
        b.buffs.ensure_owner(source);
        b.world.attrs[u].raw[Attr::MagicResistance.idx()] = Fp::ZERO;
        b.world.attrs[u].recompute(b.buffs.owner_mods(owner));
        b.rng = crate::rng::LegacyRandom::new(1);
        let hp = b.world.hp[u];
        for _ in 0..8 {
            b.deal_buff_damage(source, owner, Fp::from_int(10), DamageType::Magical);
        }
        assert!(
            hp - b.world.hp[u] < Fp::from_int(80),
            "enabled 80% evade cancels actual ordinary packets"
        );
        let control = b
            .literal_cc_status(source, owner, "stun", Fp::from_int(5))
            .unwrap();
        b.comp_update(owner);
        b.flush_finished_buffs_native(owner);
        assert!(!b.world.comp[u].as_ref().unwrap().on[index]);
        let hp = b.world.hp[u];
        for _ in 0..8 {
            b.deal_buff_damage(source, owner, Fp::from_int(10), DamageType::Magical);
        }
        assert_eq!(
            (hp - b.world.hp[u]).as_f32(),
            Fp::from_int(80).as_f32()
        );
        b.remove_buff(control, "text_control_ends");
        b.flush_finished_buffs_native(owner);
        b.comp_update(owner);
        assert!(b.world.comp[u].as_ref().unwrap().on[index]);
        b.comp_detach(owner, index);
        b.flush_finished_buffs_native(owner);
        assert!(!b.buffs.contains_enabled(owner, "dsrunr_evade", None));
        b.comp_attach(owner, t, index);
        assert!(b.buffs.contains_enabled(owner, "dsrunr_evade", None));
    }

    fn ally(b: &mut Battle<NullSink>, pos: (Fp, Fp)) -> Uid {
        use crate::attributes::{AttrSet, N_ATTR};
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(100000);
        raw[Attr::Atk.idx()] = Fp::from_int(100);
        let u = b
            .world
            .spawn(crate::event::Side::Ally, 1, pos, AttrSet::new(raw));
        b.buffs.ensure_owner(u);
        b.world.unit_meta[u as usize].actual_character = true;
        b.world.unit_meta[u as usize].native_kind = "Character";
        b.live_ops.push(u);
        u
    }

    #[test]
    // TEXT enemy_1050_lslime RangeDamage.interval "被阻挡时会进行自爆造成高额伤害"
    fn blocked_periodic_damage_uses_named_attack_board_range_and_interval() {
        let (mut b, owner, _) = field("enemy_1050_lslime");
        let board = crate::enemy_casting_buff::board(
            &b.level.enemies[0],
            "enemy_1050_lslime/RangeDamageAbility",
        );
        let expected = b.level.enemies[0]
            .talent_bb
            .iter()
            .find(|(key, _, _)| key.eq_ignore_ascii_case("rangedamage.attack@damage"))
            .unwrap()
            .1;
        assert_eq!(
            board
                .iter()
                .find(|(key, _)| key == "damage")
                .map(|(_, value)| *value),
            Some(expected)
        );
        let pos = b.world.pos[owner as usize];
        let close = ally(&mut b, pos);
        let far = ally(&mut b, (pos.0 + Fp::from_int(20), pos.1));
        let hp = b.world.hp[close as usize];
        let far_hp = b.world.hp[far as usize];
        b.dt = Fp::from_int(10);
        b.tick_buffs(owner);
        b.enemy_casting_tick(owner);
        assert_eq!(
            b.world.hp[close as usize], hp,
            "unblocked has no periodic burst"
        );
        b.world.blocked_by[owner as usize] = Some(close);
        b.comp_update(owner);
        b.dt = Fp::from_data(9.99);
        b.tick_buffs(owner);
        b.enemy_casting_tick(owner);
        assert_eq!(b.world.hp[close as usize], hp, "wait the complete interval");
        b.dt = Fp::from_data(0.01);
        b.tick_buffs(owner);
        b.enemy_casting_tick(owner);
        assert_eq!(
            (hp - b.world.hp[close as usize]).as_f32(),
            expected as f32
        );
        assert_eq!(
            b.world.hp[far as usize], far_hp,
            "outside the authored range"
        );
        b.world.blocked_by[owner as usize] = None;
        b.comp_update(owner);
        b.flush_finished_buffs_native(owner);
        let hp = b.world.hp[close as usize];
        b.dt = Fp::from_int(10);
        b.tick_buffs(owner);
        b.enemy_casting_tick(owner);
        assert_eq!(
            b.world.hp[close as usize], hp,
            "release ends the periodic source"
        );
    }

    #[test]
    // TEXT enemy_2124_dyjsfg Overload "生命值首次低于50%时，自身占用阻挡数、攻击力与移动速度提升"
    fn overload_is_once_and_retains_its_unmanaged_buff_until_buff_end() {
        let (mut b, owner, _) = field("enemy_2124_dyjsfg");
        let u = owner as usize;
        let speed = b.world.attrs[u].get(Attr::MoveSpeed);
        let atk = b.world.attrs[u].get(Attr::Atk);
        let volume = b.world.enemy[u].unwrap().block_cost;
        b.world.hp[u] = b.world.stats[u].max_hp.div(Fp::from_int(2));
        b.comp_tick_native_hp_checkers(owner).unwrap();
        assert_eq!(
            b.world.attrs[u].get(Attr::MoveSpeed),
            speed.mul(Fp::from_int(2))
        );
        assert_eq!(b.world.attrs[u].get(Attr::Atk), atk.mul(Fp::from_data(1.5)));
        assert_eq!(b.world.enemy[u].unwrap().block_cost, volume + 1);
        b.world.hp[u] = b.world.stats[u].max_hp;
        b.comp_tick_native_hp_checkers(owner).unwrap();
        assert_eq!(b.world.enemy[u].unwrap().block_cost, volume + 1);
        let overload = b.buffs.by_owner[u]
            .iter()
            .copied()
            .find(|&id| {
                !b.buffs.insts[id as usize].finished
                    && b.buffs.spec_of(id).key == "enemy_dyjsfg_t[overload]"
            })
            .unwrap();
        b.remove_buff(overload, "text_effect_end");
        b.flush_finished_buffs_native(owner);
        assert_eq!(
            b.world.enemy[u].unwrap().block_cost,
            volume,
            "finish reverses the same volume delta"
        );
        assert_eq!(b.world.attrs[u].get(Attr::MoveSpeed), speed);
        assert_eq!(b.world.attrs[u].get(Attr::Atk), atk);
        b.world.hp[u] = Fp::ONE;
        b.comp_tick_native_hp_checkers(owner).unwrap();
        assert_eq!(
            b.world.enemy[u].unwrap().block_cost,
            volume,
            "once latch prevents a second overload"
        );
    }

    #[test]
    // TEXT enemy_2124_dyjsfg CombatAoe.combat_atk_scale "每次被阻挡时对周围额外造成一次高额物理伤害"
    fn blocked_edge_triggers_real_skill_and_delayed_area_packet() {
        let (mut b, owner, t) = field("enemy_2124_dyjsfg");
        let pos = b.world.pos[owner as usize];
        let close = ally(&mut b, pos);
        let far = ally(&mut b, (pos.0 + Fp::from_int(10), pos.1));
        let hp = b.world.hp[close as usize];
        let far_hp = b.world.hp[far as usize];
        let own_hp = b.world.hp[owner as usize];
        b.comp_update(owner);
        assert!(b.enemy_casting_held.casts.is_empty());
        b.world.blocked_by[owner as usize] = Some(close);
        b.comp_update(owner);
        let plan = b.level.enemies[t]
            .skills
            .iter()
            .find_map(|s| match s {
                crate::enemy_skill::EnemySkillImpl::CastingBuff { plan }
                    if plan.prefab_key == "CombatAoe" =>
                {
                    Some(plan.clone())
                }
                _ => None,
            })
            .unwrap();
        assert!(b
            .enemy_casting_held
            .casts
            .values()
            .any(|c| c.plan.path == plan.path));
        b.play_time += plan.pre_delay + plan.duration;
        b.enemy_casting_tick(owner);
        assert_eq!(
            b.world.hp[owner as usize], own_hp,
            "a self-directed control skill never attacks itself"
        );
        assert_eq!(
            b.world.hp[close as usize], hp,
            "the area Buff waits 0.5 seconds"
        );
        b.dt = Fp::from_data(0.49);
        b.tick_buffs(owner);
        assert_eq!(b.world.hp[close as usize], hp);
        b.dt = Fp::from_data(0.01);
        b.tick_buffs(owner);
        assert_eq!(
            hp - b.world.hp[close as usize],
            b.world.attrs[owner as usize]
                .get(Attr::Atk)
                .mul(Fp::from_int(2))
        );
        assert_eq!(b.world.hp[far as usize], far_hp, "only radius 1.6 is hit");
    }

    #[test]
    // TEXT enemy_1350_mgcshp Act27SideChecker "处于洋红蒸汽中同时攻击3个单位"
    // TEXT enemy_1350_mgcshp_2 Act27SideChecker "处于洋红蒸汽中同时攻击3个单位"
    // TEXT enemy_1351_yhhshp Act27SideChecker "可以被洋红蒸汽或纯白水汽发现"
    fn steam_writer_and_checker_share_real_cells_and_side_changes() {
        use crate::{
            component::{CKind, Checker},
            nodes::Role,
        };
        for id in [
            "enemy_1350_mgcshp",
            "enemy_1350_mgcshp_2",
            "enemy_1351_yhhshp",
        ] {
            let (mut b, owner, t) = field(id);
        b.act27_test_init();
            let u = owner as usize;
            let conditions = b.level.enemies[t]
                .comp
                .abilities
                .iter()
                .enumerate()
                .filter_map(|(i, a)| match a.kind {
                    CKind::Toggle {
                        checker: Checker::Environment(Check::TileSide(want)),
                        ..
                    } => Some((i, want)),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert!(!conditions.is_empty());
            for side in [0, 1, 2, 1, 0] {
                let node = crate::nodes::Op::EnemyToggle(Box::new(Node::Steam {
                    source: Role::Source,
                    snapshot: false,
                    range: None,
                    side,
                }));
                assert!(b.run_list(
                    &Ctx {
                        source: Some(owner),
                        target: Some(owner),
                        ..Default::default()
                    },
                    &[node]
                ));
                b.act27_test_refresh();
                b.comp_update(owner);
                for &(i, want) in &conditions {
                    assert_eq!(
                        b.world.comp[u].as_ref().unwrap().on[i],
                        side == 1 << want,
                        "{id} side {side}"
                    );
                }
            }
            assert!(b.refused.is_empty(), "{id}: {:?}", b.refused);
        }
    }
    #[test]
    // TEXT ReedTile ep_damage "燃烧的芦苇丛对其中的我方单位造成法术伤害和灼燃损伤"
    fn burning_reed_mode_delivers_environmental_damage_without_an_actor() {
        let (mut b, _, _) = field("enemy_1288_duskls");
        let cell = crate::data::Cell { row: 2, col: 3 };
        let bit = (cell.row * b.level.width + cell.col) as usize;
        b.level.tiles[bit].key = "tile_reed".into();
        b.level.tiles[bit].kind = crate::data::TileKind::Unsupported;
        b.level.tiles[bit].blackboard = vec![
            ("dynamic".into(), 0., None),
            ("damage".into(), 100., None),
            ("ep_damage".into(), 100., None),
        ];
        b.tile_plans = crate::tiles::prepare(&mut b.level);
        assert!(
            b.tile_plans[bit]
                .as_ref()
                .and_then(|p| p.dynamic.as_ref())
                .is_some(),
            "{:?}",
            b.level.load_refusals
        );
        b.register_tile_specs();
        let target = ally(&mut b, crate::route::centre(cell));
        // A controlled allied Entity has no operator-template slot. Use its
        // supported CLR identity rather than a partial Character fixture.
        b.world.unit_meta[target as usize].native_kind = "Entity";
        b.tile_sync_unit(target);
        assert!(b.refused.is_empty(), "{:?}", b.refused);
        let hp = b.world.hp[target as usize];
        b.dt = Fp::ONE;
        b.tick_buffs(target);
        assert_eq!(
            b.world.hp[target as usize], hp,
            "unlit reeds cause no burning damage"
        );
        b.switch_tile_mode(cell, 1).unwrap();
        b.tile_sync_unit(target);
        b.tick_buffs(target);
        assert_eq!((hp - b.world.hp[target as usize]).as_f32(), 100.);
        assert_eq!(
            b.world.element[target as usize].bar[3].as_f32(),
            100.
        );
        let burning = b.buffs.by_owner[target as usize]
            .iter()
            .copied()
            .find(|&id| {
                !b.buffs.insts[id as usize].finished
                    && b.buffs.spec_of(id).key == "buff_reed_flaming[ally]"
            })
            .unwrap();
        assert!(!b.buffs.insts[burning as usize].finished);
        b.switch_tile_mode(cell, 0).unwrap();
        b.tile_sync_unit(target);
        b.flush_finished_buffs_native(target);
        let hp = b.world.hp[target as usize];
        b.tick_buffs(target);
        assert_eq!(
            b.world.hp[target as usize], hp,
            "leaving the burning mode ends its damage source"
        );
    }

    #[test]
    // TEXT enemy_1288_duskls aura.range_radius "位于燃烧的芦苇丛附近时攻击额外造成灼燃损伤"
    // TEXT enemy_1288_duskls_2 aura.range_radius "位于燃烧的芦苇丛附近时攻击额外造成灼燃损伤"
    // TEXT enemy_1292_duskld_2 aura.ep_damage_ratio "位于燃烧的芦苇丛附近时攻击额外造成灼燃损伤"
    fn burning_reed_range_uses_real_tile_mode_and_element_damage_consumer() {
        use crate::{
            component::{CKind, Checker},
            data::{Cell, DamageType, TileKind},
        };
        for id in [
            "enemy_1288_duskls",
            "enemy_1288_duskls_2",
            "enemy_1292_duskld_2",
        ] {
            let (mut b, owner, t) = field(id);
            let u = owner as usize;
            let reed = Cell { row: 2, col: 3 };
            let bit = (reed.row * b.level.width + reed.col) as usize;
            b.level.tiles[bit].key = "tile_reed".into();
            b.level.tiles[bit].kind = TileKind::Unsupported;
            b.level.tiles[bit].blackboard = vec![("dynamic".into(), 0., None)];
            b.tile_plans = crate::tiles::prepare(&mut b.level);
            b.register_tile_specs();
            assert!(
                b.tile_plans[bit]
                    .as_ref()
                    .and_then(|p| p.dynamic.as_ref())
                    .is_some(),
                "{:?}",
                b.level.load_refusals
            );
            b.world.pos[u] = (Fp::from_int(2), Fp::from_int(2));
            b.world.attrs[u].raw[Attr::Atk.idx()] = Fp::from_int(100);
            b.world.attrs[u].recompute(b.buffs.owner_mods(owner));
            b.world.stats[u].atk = Fp::from_int(100);
            let target = ally(&mut b, (Fp::from_int(2), Fp::from_int(3)));
            let index = b.level.enemies[t]
                .comp
                .abilities
                .iter()
                .position(|a| {
                    a.path.ends_with("/aura")
                        && matches!(
                            a.kind,
                            CKind::Toggle {
                                checker: Checker::Environment(_),
                                ..
                            }
                        )
                })
                .unwrap();
            b.comp_update(owner);
            b.deal_damage(
                owner,
                target,
                Fp::from_int(100),
                DamageType::Magical,
                Fp::ZERO,
                Fp::ZERO,
            );
            assert_eq!(
                b.world.element[target as usize].bar[3],
                Fp::ZERO,
                "unlit reeds grant no burning damage"
            );
            assert!(b.switch_tile_mode(reed, 1).unwrap());
            b.comp_update(owner);
            b.deal_damage(
                owner,
                target,
                Fp::from_int(100),
                DamageType::Magical,
                Fp::ZERO,
                Fp::ZERO,
            );
            assert_eq!(b.world.element[target as usize].bar[3], Fp::from_int(100));
            b.world.pos[u] = (Fp::from_data(1.5), Fp::from_int(2));
            b.comp_update(owner);
            assert!(
                b.world.comp[u].as_ref().unwrap().on[index],
                "radius 1.5 is inclusive"
            );
            b.world.pos[u].0 -= Fp::from_data(0.00001);
            b.comp_update(owner);
            b.flush_finished_buffs_native(owner);
            assert!(!b.world.comp[u].as_ref().unwrap().on[index]);
            b.deal_damage(
                owner,
                target,
                Fp::from_int(100),
                DamageType::Magical,
                Fp::ZERO,
                Fp::ZERO,
            );
            assert_eq!(b.world.element[target as usize].bar[3], Fp::from_int(100));
            b.world.pos[u] = (Fp::from_int(2), Fp::from_int(2));
            b.comp_update(owner);
            assert!(b.world.comp[u].as_ref().unwrap().on[index]);
            b.switch_tile_mode(reed, 0).unwrap();
            b.comp_update(owner);
            assert!(!b.world.comp[u].as_ref().unwrap().on[index]);
            b.switch_tile_mode(reed, 1).unwrap();
            b.comp_update(owner);
            b.comp_detach(owner, index);
            b.flush_finished_buffs_native(owner);
            assert!(!b.buffs.contains_enabled(
                owner,
                if id.contains("duskld") {
                    "enemy_duskld_ep_damage"
                } else {
                    "enemy_duskls_ep_damage"
                },
                None
            ));
        }
    }
    #[test]
    // TEXT enemy_2140_shsgzd Boom "处于近地悬浮时，会持续轰炸造成群体物理伤害"
    // TEXT enemy_2141_shsgz2 Boom "处于近地悬浮时，会持续轰炸造成群体物理伤害"
    fn tile_center_bomb_uses_the_ordinary_area_projectile_packet() {
        use crate::component::{CKind, Checker};
        for id in ["enemy_2140_shsgzd", "enemy_2141_shsgz2"] {
            let (mut b, owner, t) = field(id);
            let mode = b.level.enemies[t]
                .comp
                .abilities
                .iter()
                .find_map(|a| {
                    matches!(
                        a.kind,
                        CKind::Toggle {
                            checker: Checker::Environment(Check::Center(_)),
                            ..
                        }
                    )
                    .then_some(a.mode)
                    .flatten()
                })
                .unwrap();
            let pos = b.world.pos[owner as usize];
            let close = ally(&mut b, (pos.0 + Fp::ONE, pos.1));
            let far = ally(&mut b, (pos.0 + Fp::from_int(4), pos.1));
            let hp = b.world.hp[close as usize];
            let far_hp = b.world.hp[far as usize];
            b.comp_switch_mode(owner, mode, "text_fly_bomb");
            assert!(b.update_enemy_current_tile(owner, true));
            b.comp_update(owner);
            b.dt = Fp::from_data(0.2);
            b.tick_buffs(owner);
            b.enemy_casting_tick(owner);
            assert!(
                !b.projectiles.is_empty(),
                "{id}: the actual center trigger emits a projectile"
            );
            let scale = b.level.enemies[t]
                .comp
                .abilities
                .iter()
                .find_map(|a| match &a.kind {
                    CKind::CastingComponent { plan } if a.alias == "Boom" => {
                        plan.damage.map(|(_, scale)| scale)
                    }
                    _ => None,
                })
                .unwrap();
            b.projectiles_tick();
            assert_eq!(
                (hp - b.world.hp[close as usize]).as_f32(),
                b.world.attrs[owner as usize]
                    .get(Attr::Atk)
                    .mul(scale)
                    .as_f32(),
                "{id}: physical area packet"
            );
            assert_eq!(
                b.world.hp[far as usize], far_hp,
                "outside the authored projectile radius"
            );
            let hp = b.world.hp[close as usize];
            b.tick_buffs(owner);
            b.enemy_casting_tick(owner);
            b.projectiles_tick();
            assert_eq!(
                b.world.hp[close as usize], hp,
                "the same center is consumed until the next entry"
            );
            assert!(b.refused.is_empty(), "{id}: {:?}", b.refused);
        }
    }

    #[test]
    // TEXT enemy_2140_shsgzd EnemyOnTileCenterChecker "处于近地悬浮时，会持续轰炸造成群体物理伤害"
    // TEXT enemy_2141_shsgz2 EnemyOnTileCenterChecker "处于近地悬浮时，会持续轰炸造成群体物理伤害"
    fn tile_center_checker_has_inclusive_distance_and_fresh_held_buffs_on_reentry() {
        use crate::component::{CKind, Checker};
        for id in ["enemy_2140_shsgzd", "enemy_2141_shsgz2"] {
            let (mut b, owner, t) = field(id);
            let u = owner as usize;
            let index = b.level.enemies[t]
                .comp
                .abilities
                .iter()
                .position(|a| {
                    matches!(
                        a.kind,
                        CKind::Toggle {
                            checker: Checker::Environment(Check::Center(_)),
                            ..
                        }
                    )
                })
                .unwrap();
            let mode = b.level.enemies[t].comp.abilities[index].mode.unwrap();
            b.comp_switch_mode(owner, mode, "text_enter_fly");
            let max = match b.level.enemies[t].comp.abilities[index].kind {
                CKind::Toggle {
                    checker: Checker::Environment(Check::Center(max)),
                    ..
                } => max,
                _ => panic!(),
            };
            b.world.pos[u] = (Fp::ONE + max, Fp::ONE);
            b.comp_update(owner);
            assert!(b.world.comp[u].as_ref().unwrap().on[index]);
            let old = b.world.comp[u]
                .as_ref()
                .unwrap()
                .held
                .iter()
                .find(|(i, _)| *i as usize == index)
                .unwrap()
                .1;
            b.world.pos[u].0 += Fp::from_data(0.000001);
            b.comp_update(owner);
            b.flush_finished_buffs_native(owner);
            assert!(!b.world.comp[u].as_ref().unwrap().on[index]);
            assert!(b.buffs.insts[old as usize].finished);
            b.world.pos[u] = (Fp::ONE, Fp::ONE);
            b.comp_update(owner);
            let new = b.world.comp[u]
                .as_ref()
                .unwrap()
                .held
                .iter()
                .find(|(i, _)| *i as usize == index)
                .unwrap()
                .1;
            assert_ne!(old, new);
            b.comp_detach(owner, index);
            b.flush_finished_buffs_native(owner);
            assert!(b.buffs.insts[new as usize].finished);
        }
    }
}
