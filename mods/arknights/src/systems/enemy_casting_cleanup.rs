//! [STUB range-buff / continuation] Ordinary Battle adapters for literal
//! targeting, relocation, wave tracking and child creation.
use crate::{
    battle::Battle,
    enemy_casting_cleanup::{Pending, Plan},
    event::Sink,
    fp::Fp,
    nodes::Role,
    systems::nodes::Ctx,
    world::{Uid, World},
};
use std::sync::Arc;
impl<S: Sink> Battle<S> {
    // BlinkNode.Execute  calls Enemy.Blink(GridPosition,bool)
    // : check the path-motion plane, release block, place and
    // face the destination in the no-state-switch branch. Parking is a
    // rule binding. The existing node keeps its route and landing check.
    pub(crate) fn blink_tile(&mut self, uid: Uid, cell: crate::data::Cell, park: bool) -> bool {
        let allowed = if park {
            match self.native_check_passable(self.world.motion[uid as usize].path_mode, cell) {
                Ok(allowed) => allowed,
                Err(why) => {
                    self.refuse(crate::backend::Mech::Component, format!("blinkTo: {why}"));
                    return false;
                }
            }
        } else {
            self.level.tile(cell).is_some_and(|tile| tile.walkable())
        };
        if !allowed {
            return false;
        }
        self.release_block(uid);
        let pos = crate::route::centre(cell);
        let old = self.world.pos[uid as usize];
        if park {
            // Enemy.ReleaseBlock clears its own blockees too.
            let blockees: Vec<_> = self.world.blocked_by.iter().enumerate()
                .filter_map(|(i, &blocker)| (blocker == Some(uid)).then_some(i as Uid))
                .collect();
            for blockee in blockees {
                self.release_block_by_blocker(blockee);
            }
            self.cancel_literal_shift(uid);
            self.world.mover[uid as usize] = None;
            self.world.native_cursor[uid as usize] = None;
        }
        self.cleanup_place(uid, pos);
        if park {
            let dx = (pos.0 - old.0).as_f32();
            let dy = (pos.1 - old.1).as_f32();
            let distance = dx.hypot(dy);
            if distance > f32::from_bits(0x3727c5ac) {
                self.native_face_to(uid, (dx / distance, dy / distance), false, false);
            }
        }
        true
    }

    pub(crate) fn cleanup_place(&mut self, uid: Uid, pos: (Fp, Fp)) {
        self.world.pos[uid as usize] = pos;
        if let Some(s) = self.world.steer[uid as usize].as_mut() {
            s.pos = crate::steering::V2 {
                x: pos.0.as_f32(),
                y: pos.1.as_f32(),
            };
            s.velocity = crate::steering::V2::ZERO;
        }
        if let Some(mv) = self.world.mover[uid as usize] {
            if let (Some(plan), Some(cursor)) = (
                self.plans
                    .get(mv.plan as usize)
                    .and_then(Option::as_ref)
                    .and_then(|p| p.native.as_ref()),
                self.world.native_cursor[uid as usize].as_mut(),
            ) {
                plan.rebase_checkpoint_cursor(
                    crate::steering::V2 {
                        x: pos.0.as_f32(),
                        y: pos.1.as_f32(),
                    },
                    cursor,
                );
            }
        }
        self.update_enemy_current_tile(uid, false);
        self.tile_sync_unit(uid);
    }
    fn cleanup_add_child(
        &mut self,
        child: &crate::nodes::ChildBuff,
        parent: Option<u32>,
        target: Uid,
        source: Option<Uid>,
        derived: bool,
        finish: bool,
    ) -> Result<(), String> {
        let spec = if let Some(parent) = parent {
            self.node_child_spec(child, parent)
        } else {
            let spec = crate::systems::components::spec_of(
                &child.0,
                crate::buff::SourceKind::EnemyTalent,
                &mut self.programs,
            );
            self.buffs.register(spec)
        };
        self.buffs.ensure_owner(target);
        self.rt_parent = parent.and_then(|p| self.rt_bb.get(&p).cloned());
        let before = self.node_refusal_epoch;
        let live = self.add_buff(spec, target, source);
        self.rt_parent = None;
        if self.node_refusal_epoch != before {
            return Err("casting range Buff callback refused".into());
        }
        if let (Some(p), Some(live)) = (parent, live) {
            if derived {
                if !self.buffs.insts[p as usize].finished {
                    self.derived_buffs.entry(p).or_default().push(live);
                } else if finish {
                    self.remove_buff(live, "parent_finished");
                }
            }
        }
        Ok(())
    }
    fn cleanup_summon(&mut self, pending: &Pending) -> Result<(), String> {
        let Plan::Summon {
            ignore_offset,
            root_pos,
            map_pos,
            passable_mask,
            outside,
            unharmful,
            key,
            count,
            offset,
            offset_default,
            bound,
            managed,
            dont_block,
            stop,
            buffs,
            no_source,
            ..
        } = pending.plan.as_ref()
        else {
            return Err("cleanup pending is not summon".into());
        };
        let host = pending.host;
        if *stop && !self.world.alive[host as usize] {
            return Ok(());
        }
        let mv =
            pending.route.ok_or("follow-route summon source cursor missing")?;
        let template = self
            .level
            .summon_index
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, t)| *t)
            .ok_or_else(|| format!("follow-route summon {key} source not loaded"))?;
        let read_offset = |value: crate::nodes::BbRef, fallback: Fp| -> Result<Fp, String> {
            let value = match value {
                crate::nodes::BbRef::Lit(n) => n,
                crate::nodes::BbRef::Rt(_) => pending.parent.and_then(|p| self.bb_get(p, value)),
            };
            match value {
                Some(n) if n.is_finite() => Ok(Fp::from_data(n as f64)),
                Some(_) => Err("summon runtime offset is nonfinite".into()),
                None => Ok(fallback),
            }
        };
        let offset = (
            read_offset(offset.0, offset_default.0)?,
            read_offset(offset.1, offset_default.1)?,
        );
        // [STUB SummonEnemiesFollowMyRoute] Use the native map position
        // switch; the other branch resolves an actual passable tile.
        let origin = if *root_pos {crate::route::centre(World::cell_of(self.world.pos[host as usize]))}else if *map_pos {self.world.pos[host as usize]}else{
            crate::route::centre(self.nearest_passable_tile(self.world.pos[host as usize],*passable_mask,*outside)
                .ok_or("follow-route summon passable tile missing")?)
        };
        for _ in 0..*count {
            let random = |s: &mut Self| {
                s.rng_rolls += 1;
                (Fp::from_data(s.rng.next_f64()).mul(Fp::from_int(2)) - Fp::ONE).mul(*bound)
            };
            let candidate = (
                origin.0 + offset.0 + if *ignore_offset {Fp::ZERO}else{random(self)},
                origin.1 + offset.1 + if *ignore_offset {Fp::ZERO}else{random(self)},
            );
            // [STUB split offset] Keep the authored BB offset. Random scatter
            // is accepted only on a real passable tile; blocked scatter stays
            // at the requested source offset, like the normal summon host.
            let exact = (origin.0 + offset.0, origin.1 + offset.1);
            let pos = if self
                .level
                .tile(World::cell_of(candidate))
                .is_some_and(|t| t.walkable())
            {
                candidate
            } else {
                exact
            };
            let before = self.world.len();
            self.spawn_at(
                template,
                mv.plan as usize,
                pos,
                mv.step,
                mv.fragment_start,
                mv.wave_start,
                (usize::MAX, usize::MAX, usize::MAX),
                Some(host),
            );
            if self.world.len() == before {
                return Err("follow-route summon birth failed".into());
            }
            let uid = before as Uid;
            self.world.host[uid as usize] = Some(host);
            let harmless=unharmful.unwrap_or_else(||self.world.enemy[host as usize].is_some_and(|e|e.unharmful));
            if let Some(enemy)=self.world.enemy[uid as usize].as_mut(){enemy.unharmful=harmless;}
            self.set_summoned_enemy_managed(uid, *managed, *dont_block);
            if let Some(mark) = no_source {
                self.cleanup_add_child(mark, pending.parent, uid, None, false, false)?;
            }
            for b in buffs {
                self.cleanup_add_child(b, pending.parent, uid, Some(host), false, false)?;
            }
        }
        Ok(())
    }
    pub(crate) fn casting_cleanup_tick(&mut self) {
        let mut i = 0;
        while i < self.enemy_casting_cleanup.tracked.len() {
            let (uid, wave) = self.enemy_casting_cleanup.tracked[i];
            if !self.world.alive[uid as usize] {
                self.enemy_casting_cleanup.tracked.remove(i);
            } else if self.sched.wave >= wave {
                self.enemy_casting_cleanup.tracked.remove(i);
                self.set_wave_enemy_managed(uid, true);
            } else {
                i += 1;
            }
        }
        let mut i = 0;
        while i < self.enemy_casting_cleanup.summons.len() {
            if self.enemy_casting_cleanup.summons[i].at <= self.play_time {
                let p = self.enemy_casting_cleanup.summons.remove(i);
                if let Err(e) = self.cleanup_summon(&p) {
                    self.refuse(crate::backend::Mech::Component, e);
                }
            } else {
                i += 1;
            }
        }
    }
    pub(crate) fn run_casting_cleanup_op(&mut self, cx: &Ctx, p: &Plan) -> bool {
        let r = (|| -> Result<bool, String> {
            match p {
                Plan::TilePosition{target,row,col,release}=>{
                    let Some(u)=self.node_role(cx,*target)else{return Ok(false);};
                    let read=|r:crate::nodes::BbRef|match r {
                        crate::nodes::BbRef::Lit(n)=>n,
                        crate::nodes::BbRef::Rt(_)=>cx.buff.and_then(|b|self.bb_get(b,r)),
                    }.filter(|n|n.is_finite()).map(|n|Fp::from_f32(n).floor_int() as i32).ok_or("ForceSetToTilePosition coordinate missing");
                    let cell=crate::data::Cell{row:read(*row)?,col:read(*col)?};
                    if self.level.tile(cell).is_none(){return Ok(false);}
                    if *release{self.release_block(u);}
                    self.cancel_literal_shift(u);
                    if let Some(old)=self.world.op[u as usize].as_ref().map(|o|o.tile) {
                        let old_index=(old.row*self.level.width+old.col)as usize;
                        let index=(cell.row*self.level.width+cell.col)as usize;
                        if self.op_at_cell[index].is_some_and(|v|v!=u){return Err("tile relocation destination occupied".into());}
                        if self.op_at_cell[old_index]==Some(u){self.op_at_cell[old_index]=None;}
                        self.op_at_cell[index]=Some(u);self.world.op[u as usize].as_mut().unwrap().tile=cell;
                    }
                    self.cleanup_place(u,crate::route::centre(cell));
                    if self.world.op[u as usize].is_some(){self.rebuild_range(u);}
                    Ok(true)
                },
                Plan::Disappeared { target } => Ok(self
                    .node_role(cx, *target)
                    .is_some_and(|u| self.world.disappeared[u as usize])),
                Plan::FilterId {
                    target,
                    ids,
                    exclude,
                } => {
                    let Some(u) = self.node_role(cx, *target) else {
                        return Ok(false);
                    };
                    Ok(ids
                        .iter()
                        .any(|id| id == &self.world.unit_meta[u as usize].id)
                        != *exclude)
                }
                Plan::Release { source, track, absolute, clear_cache } => {
                    let Some(u) = self.node_role(cx, *source) else {
                        return Ok(false);
                    };
                    if self.world.enemy[u as usize].is_none() {
                        return Ok(false);
                    }
                    if *clear_cache {self.enemy_casting_cleanup.tracked.retain(|(uid,_)|*uid!=u);}
                    self.set_wave_enemy_managed(u, false);
                    if let Some(stride) = track {
                        let wave = if *absolute {*stride}else{self
                            .sched
                            .wave
                            .checked_add(*stride)
                            .ok_or("release next-wave overflow")?};
                        self.enemy_casting_cleanup
                            .tracked
                            .retain(|(uid, _)| *uid != u);
                        self.enemy_casting_cleanup.tracked.push((u, wave));
                    }
                    Ok(true)
                }
                Plan::Blockee {
                    owner,
                    buffs,
                    derived,
                    finish,
                } => {
                    let Some(owner) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    let targets = if self.world.enemy[owner as usize].is_some() {
                        self.world.blocked_by[owner as usize]
                            .into_iter()
                            .collect::<Vec<_>>()
                    } else {
                        self.world
                            .blocked_by
                            .iter()
                            .enumerate()
                            .filter_map(|(i, &blocker)| {
                                (blocker == Some(owner)).then_some(i as Uid)
                            })
                            .collect()
                    };
                    let source = cx
                        .buff
                        .and_then(|b| self.buffs.insts[b as usize].source)
                        .or(cx.source);
                    for u in targets {
                        if !self.world.alive[u as usize] {
                            continue;
                        }
                        let side = usize::from(self.world.enemy[u as usize].is_some());
                        self.cleanup_add_child(
                            buffs[side].as_ref().map_err(Clone::clone)?,
                            cx.buff,
                            u,
                            source,
                            *derived,
                            *finish,
                        )?;
                    }
                    Ok(true)
                }
                Plan::Rebuild { target, buffs } => {
                    let Some(u) = self.node_role(cx, *target) else {
                        return Ok(false);
                    };
                    if !self.world.alive[u as usize] {
                        return Ok(false);
                    }
                    let op = self.world.op[u as usize].as_ref();
                    let old = op.map(|o| o.tile);
                    let build = op.map(|o| if o.melee { 1 } else { 2 });
                    let motion = 1i64 << (self.world.motion[u as usize].mode & 31);
                    // [STUB RebuildCharacterOnRandomTile] Text specifies a
                    // random tile. Use actual placeable cells for Characters,
                    // actual passable cells for route Enemies; no fitted list.
                    let cells: Vec<_> = (0..self.level.height)
                        .flat_map(|row| {
                            (0..self.level.width).map(move |col| crate::data::Cell { row, col })
                        })
                        .filter(|&c| {
                            let i = (c.row * self.level.width + c.col) as usize;
                            let t = &self.level.tiles[i];
                            if let Some(build) = build {
                                t.buildable & build != 0
                                    && self.op_at_cell[i].is_none_or(|v| v == u)
                            } else {
                                t.passable_mask & motion != 0
                            }
                        })
                        .collect();
                    if cells.is_empty() {
                        return Ok(false);
                    }
                    self.rng_rolls += 1;
                    let i = (self.rng.next_f64() * cells.len() as f64) as usize;
                    let cell = cells[i.min(cells.len() - 1)];
                    self.release_block(u);
                    self.cancel_literal_shift(u);
                    if let Some(old) = old {
                        let old_i = (old.row * self.level.width + old.col) as usize;
                        if self.op_at_cell[old_i] == Some(u) {
                            self.op_at_cell[old_i] = None;
                        }
                        let i = (cell.row * self.level.width + cell.col) as usize;
                        self.op_at_cell[i] = Some(u);
                        self.world.op[u as usize].as_mut().unwrap().tile = cell;
                    }
                    self.cleanup_place(u, crate::route::centre(cell));
                    if self.world.op[u as usize].is_some() {
                        self.rebuild_range(u);
                    }
                    if let Some(buffs) = buffs {
                        let side = usize::from(self.world.enemy[u as usize].is_some());
                        self.cleanup_add_child(
                            buffs[side].as_ref().map_err(Clone::clone)?,
                            cx.buff,
                            u,
                            cx.source,
                            false,
                            false,
                        )?;
                    }
                    Ok(true)
                }
                Plan::EqualizeHp { source,target,ratio } => {
                    let Some(dst)=self.node_role(cx,*target)else{return Ok(false);};
                    let ratio=if let Some(source)=source {
                        let Some(src)=self.node_role(cx,*source)else{return Ok(false);};
                        let max=self.world.stats[src as usize].max_hp;
                        if max<=Fp::ZERO{return Err("equalize-health source max HP is zero".into());}
                        self.world.hp[src as usize].div(max)
                    }else{*ratio};
                    let value=self.world.stats[dst as usize].max_hp.mul(ratio.clamp(Fp::ZERO,Fp::ONE));
                    let (post,z)=self.try_set_hp_zero(dst,self.world.hp[dst as usize],value);
                    self.world.hp[dst as usize]=post;self.post_hp_zero(dst,z);
                    if post<=Fp::ZERO {self.kill(dst,cx.source);}
                    Ok(true)
                },
                Plan::CopyHp {
                    source,
                    target,
                    ratio,
                } => {
                    let (Some(src), Some(dst)) =
                        (self.node_role(cx, *source), self.node_role(cx, *target))
                    else {
                        return Ok(false);
                    };
                    let (source_max, target_max) = (
                        self.world.stats[src as usize].max_hp,
                        self.world.stats[dst as usize].max_hp,
                    );
                    if source_max <= Fp::ZERO {
                        return Err("copy-health source max HP is zero".into());
                    }
                    let value = if *ratio {
                        self.world.hp[src as usize].div(source_max).mul(target_max)
                    } else {
                        self.world.hp[src as usize]
                    }
                    .max(Fp::ZERO)
                    .min(target_max);
                    let (pre, z) = self.try_set_hp_zero(dst, self.world.hp[dst as usize], value);
                    self.world.hp[dst as usize] = pre;
                    self.post_hp_zero(dst, z);
                    if pre <= Fp::ZERO {
                        self.kill(dst, Some(src));
                    }
                    Ok(true)
                }
                Plan::Track { owner, stride } => {
                    let Some(u) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    if self.world.enemy[u as usize].is_none() {
                        return Ok(false);
                    }
                    let wave = self
                        .sched
                        .wave
                        .checked_add(*stride)
                        .ok_or("tracked wave overflow")?;
                    self.enemy_casting_cleanup.tracked.retain(|(v, _)| *v != u);
                    self.enemy_casting_cleanup.tracked.push((u, wave));
                    Ok(true)
                }
                Plan::FinishWaveTrack {source,stride} => {
                    let Some(u)=self.node_role(cx,*source) else {return Ok(false);};
                    let wave=self.sched.wave.checked_add(*stride).ok_or("finish-wave tracking overflow")?;
                    // [STUB FinishCurrentWave] Release this wave, retaining
                    // the actual source UID for the authored later wave.
                    self.finish_current_wave();
                    if !self.sched.unmanaged.contains(&u){self.sched.unmanaged.push(u);}
                    self.enemy_casting_cleanup.tracked.retain(|(uid,_)|*uid!=u);
                    self.enemy_casting_cleanup.tracked.push((u,wave));
                    Ok(true)
                }
                Plan::Active(node)=>self.run_enemy_active_buff_node(cx,node),
                Plan::BlinkBranch {branch}=>{
                    let Some(owner)=self.node_role(cx,Role::Source)else{return Ok(false);};
                    self.enemy_active_buff_branch_blink(owner,branch)
                }
                Plan::BlinkDistance {distance} => {
                    let Some(owner)=self.node_role(cx,Role::Source) else{return Ok(false);};
                    self.enemy_blink_distance(owner,*distance)
                }
                Plan::BackwardTile {distance,passable,row,col} => {
                    let Some(owner)=self.node_role(cx,Role::BuffOwner) else{return Ok(false);};
                    let pos=self.world.pos[owner as usize];
                    let sign=self.world.facing[owner as usize] as i64;
                    // [STUB AssignBackwardTileToBB] Text says backwards; an
                    // unspecified direction uses the unit's current facing.
                    let target=(pos.0-Fp::from_int(sign).mul(*distance),pos.1);
                    let cell=crate::world::World::cell_of(target);
                    if self.level.tile(cell).is_none_or(|t|*passable&&!t.walkable()){return Ok(false);}
                    let buff=cx.buff.ok_or("backward tile Buff context missing")?;
                    self.bb_set(buff,*row,cell.row as f32);self.bb_set(buff,*col,cell.col as f32);
                    Ok(true)
                }
                Plan::BlinkTile {row,col}=>{
                    let Some(owner)=self.node_role(cx,Role::Source)else{return Ok(false);};
                    let buff=cx.buff.ok_or("blink tile Buff context missing")?;
                    let value=|key|self.bb_get(buff,key).map(|v|v as i32).ok_or("blink tile value missing");
                    let cell=crate::data::Cell{row:value(*row)?,col:value(*col)?};
                    Ok(self.blink_tile(owner,cell,false))
                }
                Plan::BlinkMapPosition {cached} => {
                    // [STUB BlinkNode] A target-carried position Buff moves
                    // its actual caster; the target supplies the destination.
                    let Some(u)=self.node_role(cx,Role::Source) else { return Ok(false); };
                    self.release_block(u);
                    self.cancel_literal_shift(u);
                    let pos=if let Some((x,y))=cached {
                        let buff=cx.buff.ok_or("blink location parent missing")?;
                        let value=|key|self.bb_get(buff,key).filter(|v|v.is_finite()).map(Fp::from_f32).ok_or("blink location value missing");
                        (value(*x)?,value(*y)?)
                    }else{self.world.pos[u as usize]};
                    self.cleanup_place(u,pos);
                    Ok(true)
                }
                Plan::Blink {
                    owner,
                    next: _,
                    end,
                } => {
                    let Some(u) = self.node_role(cx, *owner) else {
                        return Ok(false);
                    };
                    let mv =
                        self.world.mover[u as usize].ok_or("blink actual route cursor missing")?;
                    let plan = self
                        .plans
                        .get(mv.plan as usize)
                        .and_then(Option::as_ref)
                        .ok_or("blink route plan missing")?;
                    let found = plan
                        .steps
                        .iter()
                        .enumerate()
                        .skip(mv.step as usize)
                        .find_map(|(i, s)| match s {
                            crate::route::Step::MoveTo { x, y, .. }
                            | crate::route::Step::AppearAt { x, y } => Some((i, (*x, *y))),
                            _ => None,
                        });
                    let found = found.or_else(|| {
                        end.then(|| {
                            plan.steps
                                .iter()
                                .enumerate()
                                .rev()
                                .find_map(|(i, s)| match s {
                                    crate::route::Step::MoveTo { x, y, .. }
                                    | crate::route::Step::AppearAt { x, y } => Some((i, (*x, *y))),
                                    _ => None,
                                })
                        })
                        .flatten()
                    });
                    let Some((step, pos)) = found else {
                        return Ok(false);
                    };
                    self.release_block(u);
                    if let Some(m) = self.world.mover[u as usize].as_mut() {
                        m.step = step as u16;
                        m.wait_until = None;
                    }
                    self.cleanup_place(u, pos);
                    Ok(true)
                }
                Plan::Position {
                    reassign,
                    target,
                    source,
                    release,
                } => {
                    let (Some(u), Some(src)) =
                        (self.node_role(cx, *target), self.node_role(cx, *source))
                    else {
                        return Ok(false);
                    };
                    if *release {
                        self.release_block(u);
                    }
                    self.cancel_literal_shift(u);
                    let pos = self.world.pos[src as usize];
                    if *reassign {
                        let from=self.world.mover[src as usize].ok_or("position source route missing")?;
                        let own=self.world.mover[u as usize].as_mut().ok_or("position target route missing")?;
                        own.plan=from.plan;own.step=from.step;own.wait_until=from.wait_until;
                        own.fragment_start=from.fragment_start;own.wave_start=from.wave_start;
                        self.world.native_cursor[u as usize]=self.world.native_cursor[src as usize].clone();
                    }
                    self.cleanup_place(u, pos);
                    Ok(true)
                }
                Plan::HasEnemy {source,area,count,assign,exclude,included,excluded,enemy_key} => {
                    use crate::enemy_casting_cleanup::EnemyRange;
                    let Some(src)=self.node_role(cx,*source) else{return Ok(false);};
                    let value=|this:&Self,r:crate::nodes::BbRef|match r{crate::nodes::BbRef::Lit(v)=>v,crate::nodes::BbRef::Rt(_)=>cx.buff.and_then(|b|this.bb_get(b,r))};
                    let radius=match area{EnemyRange::Radius{value:r,default}=>Some(value(self,*r).map(Fp::from_f32).unwrap_or(*default)),_=>None};
                    let grid=match area{EnemyRange::Box(id)=>Some(self.range_grids.get(id).ok_or_else(||format!("enemy fixed box range {id} not loaded"))?.clone()),_=>None};
                    let pos=self.world.pos[src as usize];let origin=World::cell_of(pos);
                    use crate::{facing::Direction as N,snapshot::Direction as D};
                    let direction=match self.world.native_facing[src as usize].body_direction{N::Up=>D::Up,N::Right=>D::Right,N::Down=>D::Down,N::Left=>D::Left};
                    let mut found=0i64;
                    // UnitManager.enemies is a Side bucket, not an Enemy CLR cast.
                    for u in self.world.enemy_units.clone(){
                        let x=u as usize;
                        if !self.world.alive[x]||!self.unit_is_valid(u)?||(*exclude&&u==src)||enemy_key.as_ref().is_some_and(|k|self.world.unit_meta[x].id!=*k)
                            ||!included.iter().all(|k|self.buffs.contains_enabled(u,k,None))||excluded.iter().any(|k|self.buffs.contains_enabled(u,k,None)){continue;}
                        let hit=if let Some(grid)=&grid {
                            let cell=World::cell_of(self.world.pos[x]);
                            let contains=|cell:crate::data::Cell|grid.iter().any(|&(r,c)|{let (dr,dc)=crate::systems::deploy::rotate(r,c,direction);cell.row==origin.row+dr&&cell.col==origin.col+dc});
                            let mut hit=contains(cell);
                            if !hit {if let Some(e)=self.world.enemy[x]{if crate::enemy_side::native_is_giant(&self.level.enemies[e.template as usize].prefab)? {hit=self.native_root_sub_tiles(u)?.iter().copied().any(contains);}}}
                            hit
                        }else{
                            let radius=radius.ok_or("enemy radius missing")?;if radius<Fp::ZERO{return Err("negative enemy range radius Host pending".into());}let d=(self.world.pos[x].0-pos.0,self.world.pos[x].1-pos.1);
                            d.0.mul(d.0)+d.1.mul(d.1)<=radius.mul(radius)
                        };
                        if hit {if count.is_none(){return Ok(true);} found+=1;}
                    }
                    // Native non-count success returns before the optional assignment.
                    if let Some(slot)=assign {let b=cx.buff.ok_or("enemy count output Buff missing")?;self.bb_set(b,*slot,found as f32);}
                    Ok(count.is_some_and(|(r,cmp)|cmp.test_source(Fp::from_int(found),Fp::from_f32(value(self,r).unwrap_or(0.)),true)))
                }
                Plan::Buffs {
                    source_side,
                    arcs,
                    grid,
                    sort_hatred,
                    max_targets,
                    excluded_flags,
                    source,
                    centre,
                    filter,
                    profession,
                    character_only,
                    require_healable,
                    radius,
                    exclude,
                    exclude_current,
                    buffs,
                    derived,
                    finish,
                } => {
                    let (Some(src), Some(centre)) =
                        (self.node_role(cx, *source), self.node_role(cx, *centre))
                    else {
                        return Ok(false);
                    };
                    let pos = self.world.pos[centre as usize];
                    let mut targets: Vec<Uid> = (0..self.world.len() as Uid)
                        .filter(|&u| {
                            let i = u as usize;
                            if !self.world.alive[i]{return false;}
                            // [STUB CreateBuffInRange] _side overrides the
                            // source allegiance used by relative TargetOptions;
                            // a neutral trap can select as an enemy source.
                            let passes=if let Some(source_side)=source_side{
                                let same=*source_side==self.world.side[i];
                                let side_ok=filter.side_any||source_side.target_mask(if filter.same_side{1}else{2})&self.world.side[i].mask()!=0;
                                let mut unit_filter=*filter;unit_filter.side_any=true;unit_filter.tf=false;unit_filter.atf=false;
                                let target_free=if same{filter.atf&&self.world.abnormal[i]&crate::buff::ABN_ALLY_TARGET_FREE!=0}else{filter.tf&&(self.world.disappeared[i]||self.world.abnormal[i]&crate::buff::ABN_TARGET_FREE_SET!=0)};
                                side_ok&&!target_free&&self.passes(src,u,unit_filter)
                            }else{self.passes(src,u,*filter)};
                            if !self.world.alive[i]
                                || !passes
                                || self.world.abnormal[i] & *excluded_flags != 0
                                || (*exclude && u == centre)
                                || (*exclude_current && Some(u) == self.enemy_casting_held.casts.iter()
                                    .find_map(|((owner,_),cast)|(*owner==src).then_some(cast.target).flatten())
                                    .or_else(||self.world.esm[src as usize].pending.map(|h|h.target))
                                    .or(self.world.blocked_by[src as usize]))
                                || (*require_healable
                                    && self.world.abnormal[i] & crate::buff::ABN_HEAL_FREE != 0)
                            {
                                return false;
                            }
                            if *profession != 0 {
                                if let Some(op) = &self.world.op[i] {
                                    let Some(bit) = crate::nodes::source_profession_bit(
                                        &self.ops[op.template as usize].profession,
                                    ) else {
                                        return false;
                                    };
                                    if bit & !*profession != 0 {
                                        return false;
                                    }
                                } else if *character_only
                                    || self.world.unit_meta[i].actual_character
                                {
                                    return false;
                                }
                            }
                            if !crate::enemy_passive_templates::in_arc((self.world.pos[i].0-pos.0,self.world.pos[i].1-pos.1),self.world.facing[centre as usize],arcs) {return false;}
                            if let Some(grid)=grid {
                                let a=World::cell_of(pos);let target=World::cell_of(self.world.pos[i]);
                                let facing=self.world.facing[centre as usize] as i32;
                                if !grid.iter().any(|&(row,col)|a.row+row==target.row&&a.col+col*facing==target.col){return false;}
                            }
                            radius.is_none_or(|r| {
                                let dx = self.world.pos[i].0 - pos.0;
                                let dy = self.world.pos[i].1 - pos.1;
                                dx.mul(dx) + dy.mul(dy) <= r.mul(r)
                            })
                        })
                        .collect();
                    if *sort_hatred {targets.sort_by_key(|&uid|self.selector_weight(uid,centre,4));}
                    if let Some(max)=max_targets {
                        // A6 g9j: CreateBuffInRange._DoAddBuffToTargets
                        // L473-479: `_limitMaxTarget && !_filterTargets` ->
                        // Blackboard.GetIntOrDefault(bb, "max_target" (the
                        // `_maxTargetKey` ctor literal, L44), 0, true).
                        // An absent pair is the native default 0, not a refusal.
                        let n=Some(match max {crate::nodes::BbRef::Lit(v)=>*v,crate::nodes::BbRef::Rt(_)=>cx.buff.and_then(|id|self.bb_get(id,*max))}.unwrap_or(0.0))
                            .filter(|n|n.is_finite()&&*n>=0.).ok_or("range buff runtime max_target missing")?;
                        // Assumption: unspecified ordering uses ordinary UID order.
                        targets.truncate(n.floor() as usize);
                    }
                    for u in targets {
                        let side = usize::from(self.world.enemy[u as usize].is_some());
                        for b in buffs {
                            self.cleanup_add_child(
                                b[side].as_ref().map_err(Clone::clone)?,
                                cx.buff,
                                u,
                                Some(src),
                                *derived,
                                *finish,
                            )?;
                        }
                    }
                    Ok(true)
                }
                Plan::Summon { source, delay, random_delay, count, .. } => {
                    let Some(host) = self.node_role(cx, *source) else {
                        return Ok(false);
                    };
                    if self.world.enemy[host as usize].is_none() {
                        return Ok(false);
                    }
                    if let Some(range)=random_delay {
                        // [STUB SummonEnemiesFollowMyRoute] Each child uses
                        // one seeded delay draw, retaining its own birth Buff.
                        for _ in 0..*count {
                            self.rng_rolls+=1;
                            let at=self.play_time+Fp::from_data(self.rng.next_f64()).mul(*range);
                            let mut single=p.clone();
                            if let Plan::Summon{count,random_delay,..}=&mut single{*count=1;*random_delay=None;}
                            let pending=Pending{host,route:self.world.mover[host as usize],at,plan:Arc::new(single),parent:cx.buff};
                            self.enemy_casting_cleanup.summons.push(pending);
                        }
                        return Ok(true);
                    }
                    let pending = Pending {
                        host,
                        route:self.world.mover[host as usize],
                        at: self.play_time + *delay,
                        plan: Arc::new(p.clone()),
                        parent: cx.buff,
                    };
                    if *delay <= Fp::ZERO {
                        self.cleanup_summon(&pending)?;
                    } else {
                        self.enemy_casting_cleanup.summons.push(pending);
                    }
                    Ok(true)
                }
            }
        })();
        match r {
            Ok(v) => v,
            Err(e) => {
                self.refuse(
                    crate::backend::Mech::Component,
                    format!("[STUB casting cleanup] {e}"),
                );
                false
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        data::Cell,
        event::{NullSink, Side},
        world::{EnemyComp, Mover},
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
    fn unit(b: &mut Battle<NullSink>, side: Side, pos: (Fp, Fp), enemy: bool) -> Uid {
        let mut a = [Fp::ZERO; N_ATTR];
        a[Attr::MaxHp.idx()] = Fp::from_int(1000);
        let u = b.world.spawn(side, 1, pos, AttrSet::new(a));
        b.buffs.ensure_owner(u);
        if enemy {
            b.world.enemy[u as usize] = Some(EnemyComp {
                template: 0,
                block_cost: 1,
                apply_way: 1,
                range_radius: Fp::ONE,
                life_point_reduce: 1,
                flying: false,
                unblockable: false,
                unharmful: false,
                always_count_as_killed: false,
            });
            b.live_enemies.push(u);
            b.sched.wave_live += 1;
            b.world.unit_meta[u as usize].native_kind = "Enemy";
        }
        u
    }
    fn node(template: &str, kind: &str) -> serde_json::Value {
        fn find(v: &serde_json::Value, kind: &str) -> Option<serde_json::Value> {
            if v["$type"].as_str().is_some_and(|s| {
                s.split('+').nth(1).and_then(|s| s.split(',').next()) == Some(kind)
            }) {
                return Some(v.clone());
            }
            match v {
                serde_json::Value::Object(m) => m.values().find_map(|v| find(v, kind)),
                serde_json::Value::Array(a) => a.iter().find_map(|v| find(v, kind)),
                _ => None,
            }
        }
        find(
            crate::prefab::template_info(template)
                .unwrap()
                .body
                .as_ref()
                .unwrap(),
            kind,
        )
        .unwrap()
    }
    fn cx(b: &mut Battle<NullSink>, owner: Uid, source: Uid) -> Ctx {
        let sid = b.buffs.register(crate::buff::BuffSpec::simple(
            "cleanup_text_parent",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        let buff = b.add_buff(sid, owner, Some(source)).unwrap();
        Ctx {
            buff: Some(buff),
            source: Some(source),
            target: Some(owner),
            ..Default::default()
        }
    }
    #[test] // TEXT enemy_2092_skzamy trigger_blink "转移到后续波次": original TrackEnemyInLaterWave rejoins only its actual future wave.
    fn future_wave_tracking_does_not_block_intermediate_wave() {
        let mut b = field();
        let u = unit(&mut b, Side::Enemy, (Fp::ZERO, Fp::ZERO), true);
        b.finish_current_wave();
        assert_eq!(b.sched.wave_live, 0);
        let c = cx(&mut b, u, u);
        let p = crate::enemy_casting_cleanup::compile(
            "TrackEnemyInLaterWave",
            &node("enemy_amiy[trigger_blink_1]", "TrackEnemyInLaterWave"),
            &|_| None,
            &|_| None,
        )
        .unwrap();
        assert!(b.run_casting_cleanup_op(&c, &p));
        b.sched.wave = 1;
        b.casting_cleanup_tick();
        assert_eq!(b.sched.wave_live, 0);
        assert!(b.sched.unmanaged.contains(&u));
        b.sched.wave = 2;
        b.casting_cleanup_tick();
        assert_eq!(b.sched.wave_live, 1);
        assert!(!b.sched.unmanaged.contains(&u));
        b.casting_cleanup_tick();
        assert_eq!(b.sched.wave_live, 1);
    }
    #[test] // TEXT enemy_2146_cadesd Blink "闪烁至下一个路径点": real cursor and tile move to the authored checkpoint, without finishing the enemy.
    fn blink_uses_the_live_route_checkpoint() {
        let mut b = field();
        // Use the ordinary runtime-route scheduler to obtain a real route,
        // compiled checkpoint and Mover; basic's placeholder route is None.
        let host = unit(&mut b, Side::Enemy, (Fp::ZERO, Fp::ZERO), true);
        let key = b.level.enemies[0].key.clone();
        b.level.summon_index.push((key.clone(), 0));
        let spec = crate::nodes::RuntimeSummonSpec {snapshot_tile:false,
            source: Role::BuffOwner,
            target: Role::Target,
            host: None,
            key,
            motion: 0,
            unharmful: false,
            always_count_as_killed: false,
            wait: Fp::ZERO,
            bound: crate::nodes::BbRef::Lit(Some(0.)),
            bound_default: 0.,
            source_grid: None,
            target_grid: None,
            source_end: false,
            no_end: false,
            certain_offset: (0, 0),
            avoid_highland: false,
            buffs: vec![],
            buffs_source: Role::BuffOwner,
        };
        let u = b
            .summon_runtime_route(
                host,
                Cell { row: 0, col: 0 },
                Cell { row: 1, col: 2 },
                &spec,
                (Fp::ZERO, Fp::ZERO),
            )
            .unwrap();
        let live_before = b.sched.wave_live;
        let c = cx(&mut b, u, u);
        let p = crate::enemy_casting_cleanup::compile(
            "BlinkNode",
            &node("enemy_cadejo_blink", "BlinkNode"),
            &|_| None,
            &|_| None,
        )
        .unwrap();
        assert!(b.run_casting_cleanup_op(&c, &p));
        assert_eq!(b.world.pos[u as usize], (Fp::from_int(2), Fp::ONE));
        assert_eq!(
            b.world.motion[u as usize].current_tile,
            Some(Cell { row: 1, col: 2 })
        );
        assert!(b.world.alive[u as usize]);
        assert_eq!(b.sched.wave_live, live_before);
    }
    #[test] // TEXT enemy_2137_shsdgo Jump "跃至目标所在地": force relocation resolves the original Buff source and owner rather than a fabricated cell.
    fn forced_position_uses_actual_source_uid() {
        let mut b = field();
        let u = unit(&mut b, Side::Enemy, (Fp::ZERO, Fp::ZERO), true);
        let anchor = unit(&mut b, Side::Ally, (Fp::from_int(2), Fp::ONE), false);
        let p = crate::enemy_casting_cleanup::compile(
            "ForceSetToSourcePosition",
            &node("enemy_shsdgo_pos", "ForceSetToSourcePosition"),
            &|_| None,
            &|_| None,
        )
        .unwrap();
        let c = cx(&mut b, anchor, u);
        assert!(b.run_casting_cleanup_op(&c, &p));
        assert_eq!(b.world.pos[u as usize], b.world.pos[anchor as usize]);
        assert!(b.world.alive[anchor as usize]);
    }
    #[test] // TEXT skzjkl_m1_s2 trigger "范围内存在带免疫标记的敌人": radius and actual Buff ownership both gate the result.
    fn range_predicate_requires_real_marker_and_radius() {
        let mut b = field();
        let owner = unit(&mut b, Side::Enemy, (Fp::ZERO, Fp::ZERO), true);
        let target = unit(&mut b, Side::Enemy, (Fp::ONE, Fp::ZERO), true);
        let c = cx(&mut b, owner, owner);
        let p = crate::enemy_casting_cleanup::compile(
            "CheckHasEnemyInRange",
            &node("skzjkl_m1_s2[trigger]", "CheckHasEnemyInRange"),
            &|_| None,
            &|_| None,
        )
        .unwrap();
        assert!(!b.run_casting_cleanup_op(&c, &p));
        let sid = b.buffs.register(crate::buff::BuffSpec::simple(
            "skzjbc_immune",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        let mark = b.add_buff(sid, target, Some(target)).unwrap();
        assert!(b.run_casting_cleanup_op(&c, &p));
        b.world.pos[target as usize] = (Fp::from_int(101), Fp::ZERO);
        assert!(!b.run_casting_cleanup_op(&c, &p));
        b.world.pos[target as usize] = (Fp::ONE, Fp::ZERO);
        b.remove_buff(mark, "text_finish");
        assert!(!b.run_casting_cleanup_op(&c, &p));
    }
    #[test] // TEXT enemy_2080_skzlwy Rebuild "标记范围内的敌人": the original radius node adds its real persistent mark, respecting side and range.
    fn radius_buff_applies_original_mark_only_to_eligible_actual_units() {
        let mut b = field();
        let owner = unit(&mut b, Side::Ally, (Fp::ZERO, Fp::ZERO), false);
        let target = unit(&mut b, Side::Enemy, (Fp::ONE, Fp::ZERO), true);
        let far = unit(&mut b, Side::Enemy, (Fp::from_int(101), Fp::ZERO), true);
        // Register a real held abnormal Buff: later mark additions rebuild
        // abnormal flags from the BuffStore, just as ordinary battle calls do.
        let mut heal_free = crate::buff::BuffSpec::simple(
            "cleanup_heal_free",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        );
        heal_free.abnormal = crate::buff::ABN_HEAL_FREE;
        let heal_free = b.buffs.register(heal_free);
        b.add_buff(heal_free, target, Some(target)).unwrap();
        let c = cx(&mut b, owner, owner);
        let p = crate::enemy_casting_cleanup::compile(
            "CreateBuffInRange",
            &node("skzlwy_m2_s1[give_mark]", "CreateBuffInRange"),
            &|_| None,
            &|_| None,
        )
        .unwrap();
        assert!(b.run_casting_cleanup_op(&c, &p));
        assert!(b
            .buffs
            .contains_enabled(target, "skzlwy_s[rebuild_needed]", Some(owner)));
        assert!(!b
            .buffs
            .contains_enabled(far, "skzlwy_s[rebuild_needed]", Some(owner)));
        assert!(!b
            .buffs
            .contains_enabled(owner, "skzlwy_s[rebuild_needed]", Some(owner)));
        // The flag becomes relevant when the same normal target options
        // explicitly declare HEAL purpose. Do not infer that from child VFX.
        let clear = unit(&mut b, Side::Enemy, (Fp::from_int(2), Fp::ZERO), true);
        let mut healing = node("skzlwy_m2_s1[give_mark]", "CreateBuffInRange");
        healing["_targetOptions"]["purposeMask"] = "HEAL".into();
        healing["_targetOptions"]["ignoreHealFree"] = false.into();
        healing["_buffs"][0]["buffKey"] = "cleanup_heal_purpose_mark".into();
        let heal_plan = crate::enemy_casting_cleanup::compile(
            "CreateBuffInRange",
            &healing,
            &|_| None,
            &|_| None,
        )
        .unwrap();
        assert!(matches!(
            &heal_plan,
            Plan::Buffs {
                require_healable: true,
                ..
            }
        ));
        assert_ne!(
            b.world.abnormal[target as usize] & crate::buff::ABN_HEAL_FREE,
            0,
            "the real Buff survives the first non-HEAL mark addition"
        );
        assert!(b.run_casting_cleanup_op(&c, &heal_plan));
        assert!(!b
            .buffs
            .contains_enabled(target, "cleanup_heal_purpose_mark", Some(owner)));
        assert!(b
            .buffs
            .contains_enabled(clear, "cleanup_heal_purpose_mark", Some(owner)));
    }

    #[test] // TEXT enemy_2080_skzlwy Rebuild "重新部署至随机位置": ordinary rebuild chooses a passable tile with battle RNG and clears blocking.
    fn random_rebuild_uses_real_passability_and_releases_blocker() {
        let mut b = field();
        let owner = unit(&mut b, Side::Enemy, (Fp::ONE, Fp::ONE), true);
        let blocker = unit(&mut b, Side::Ally, (Fp::ONE, Fp::ONE), false);
        b.world.blocked_by[owner as usize] = Some(blocker);
        for t in &mut b.level.tiles { t.passable_mask = 0; }
        let cell = crate::data::Cell { row: 0, col: 0 };
        b.level.tiles[0].passable_mask = 1;
        let context = cx(&mut b, owner, owner);
        let p = crate::enemy_casting_cleanup::compile("RebuildCharacterOnRandomTile",
            &serde_json::json!({"_target":"BUFF_OWNER","_createBuff":false}), &|_|None, &|_|None).unwrap();
        let rolls = b.rng_rolls;
        assert!(b.run_casting_cleanup_op(&context, &p));
        assert_eq!(b.world.pos[owner as usize], crate::route::centre(cell));
        assert_eq!(b.world.blocked_by[owner as usize], None);
        assert_eq!(b.rng_rolls, rolls + 1);
    }

    #[test] // TEXT CreateBuffToBlockee skzgly_s1 "对阻挡自身的目标施加标记": only the actual blocker receives the derived mark and parent finish removes it.
    fn blocker_mark_follows_actual_block_relation_and_parent_lifetime() {
        let mut b = field();
        let owner = unit(&mut b, Side::Enemy, (Fp::ONE, Fp::ONE), true);
        let blocker = unit(&mut b, Side::Ally, (Fp::ONE, Fp::ONE), false);
        let other = unit(&mut b, Side::Ally, (Fp::ONE, Fp::ONE), false);
        b.world.blocked_by[owner as usize] = Some(blocker);
        let context = cx(&mut b, owner, owner);
        let p = crate::enemy_casting_cleanup::compile("CreateBuffToBlockee",
            &node("skzgly_s1[to_blocker]", "CreateBuffToBlockee"), &|_|None, &|_|None).unwrap();
        assert!(b.run_casting_cleanup_op(&context, &p));
        assert!(b.buffs.contains_enabled(blocker,"skzgly_s1[mark_target]",Some(owner)));
        assert!(!b.buffs.contains_enabled(other,"skzgly_s1[mark_target]",None));
        b.remove_buff(context.buff.unwrap(), "text_interrupt");
        b.flush_finished_buffs_native(owner);
        b.flush_finished_buffs_native(blocker);
        assert!(!b.buffs.contains_enabled(blocker,"skzgly_s1[mark_target]",None));
    }

    #[test] // TEXT ReleaseEnemyFromCurrentWave wave "不阻塞后续波次": ordinary wave accounting releases once while the unit remains alive; disappearance predicate reads its actual state.
    fn wave_release_is_once_and_disappearance_predicate_tracks_state() {
        let mut b = field();
        let owner = unit(&mut b, Side::Enemy, (Fp::ONE, Fp::ONE), true);
        let context = cx(&mut b, owner, owner);
        let release = crate::enemy_casting_cleanup::compile("ReleaseEnemyFromCurrentWave",
            &serde_json::json!({"_sourceType":"BUFF_OWNER"}), &|_|None, &|_|None).unwrap();
        let count = b.sched.wave_live;
        assert!(b.run_casting_cleanup_op(&context,&release));
        assert!(b.run_casting_cleanup_op(&context,&release));
        assert_eq!(b.sched.wave_live,count-1);
        assert!(b.world.alive[owner as usize]);
        let check=crate::enemy_casting_cleanup::compile("CheckUnitInDisappearState",
            &serde_json::json!({"_ownerType":"BUFF_OWNER"}), &|_|None, &|_|None).unwrap();
        assert!(!b.run_casting_cleanup_op(&context,&check));
        b.world.disappeared[owner as usize]=true;
        assert!(b.run_casting_cleanup_op(&context,&check));
        b.world.unit_meta[owner as usize].id="source_unit".into();
        let filter=crate::enemy_casting_cleanup::compile("FilterId",
            &serde_json::json!({"_targetType":"BUFF_OWNER","_filterId":"source_unit"}), &|_|None, &|_|None).unwrap();
        assert!(b.run_casting_cleanup_op(&context,&filter));
        b.world.unit_meta[owner as usize].id="other".into();
        assert!(!b.run_casting_cleanup_op(&context,&filter));
    }

    #[test] // TEXT enemy_1436_dsdivi split "分裂并继承生命值比例": a real route-following child receives the original no-source mark and CopyHealth Buff.
    fn split_birth_keeps_real_route_source_and_hp_ratio() {
        let mut b = field();
        let host = unit(&mut b, Side::Enemy, (Fp::ONE, Fp::ONE), true);
        b.world.mover[host as usize] = Some(Mover {
            plan: 0,
            step: 0,
            wait_until: None,
            speed_per_tick: Fp::ONE,
            fragment_start: Fp::ZERO,
            wave_start: Fp::ZERO,
        });
        b.world.hp[host as usize] = Fp::from_int(250);
        let c = cx(&mut b, host, host);
        let raw = node("dsdivi_tr_1", "SummonEnemiesFollowMyRouteWithBuff");
        let p = crate::enemy_casting_cleanup::compile(
            "SummonEnemiesFollowMyRouteWithBuff",
            &raw,
            &|k| match k {
                "offset_x" | "offset_y" | "offset_bound" => Some(0.),
                _ => None,
            },
            &|_| None,
        )
        .unwrap();
        let Plan::Summon { key, .. } = &p else {
            panic!()
        };
        b.level.summon_index.push((key.clone(), 0));
        let before = b.world.len();
        assert!(b.run_casting_cleanup_op(&c, &p));
        assert_eq!(b.world.len(), before + 1);
        let child = before as Uid;
        assert_eq!(b.world.host[child as usize], Some(host));
        assert_eq!(b.world.mover[child as usize].unwrap().plan, 0);
        assert_eq!(
            b.world.hp[child as usize],
            b.world.stats[child as usize]
                .max_hp
                .mul(Fp::from_data(0.25))
        );
        assert!(b
            .buffs
            .contains_enabled(child, "dsdivi_tr_1[split_mark]", None));
    }
    #[test] // TEXT SummonEnemiesFollowMyRouteWithBuff offset "分裂": delayed summons read the actual parent's current blackboard offset when spawning and retain the authored vector when no BB override exists.
    fn delayed_split_reads_live_offset_at_birth() {
        let mut b=field();let host=unit(&mut b,Side::Enemy,(Fp::ONE,Fp::ONE),true);
        b.world.mover[host as usize]=Some(Mover{plan:0,step:0,wait_until:None,speed_per_tick:Fp::ONE,fragment_start:Fp::ZERO,wave_start:Fp::ZERO});
        let context=cx(&mut b,host,host);
        let mut raw=node("dsdivi_tr_1","SummonEnemiesFollowMyRouteWithBuff");
        // Isolate live offsets on the explicit map-position branch.
        raw["_useMapPosition"]=true.into();
        raw["_useOffsetInBB"]=true.into();raw["_offsetXKey"]="ox".into();raw["_offsetYKey"]="oy".into();
        raw["_offset"]=serde_json::json!({"x":0.75,"y":0.25});raw["_delayTime"]=serde_json::json!(0.5);
        raw["_additionalBuff"]=serde_json::json!([]);raw["_addNoSourceBuffImmediately"]=false.into();
        let fallback=crate::enemy_casting_cleanup::compile("SummonEnemiesFollowMyRouteWithBuff",&raw,&|k|(k=="offset_bound").then_some(0.),&|_|None).unwrap();
        assert!(matches!(fallback,Plan::Summon{offset:(crate::nodes::BbRef::Lit(Some(x)),crate::nodes::BbRef::Lit(Some(y))),..}if x==0.75&&y==0.25));
        let plan=crate::nodes::with_rt_keys(&["ox","oy"],||crate::enemy_casting_cleanup::compile("SummonEnemiesFollowMyRouteWithBuff",&raw,&|k|(k=="offset_bound").then_some(0.),&|_|None)).unwrap();
        let Plan::Summon{key,..}=&plan else{panic!()};b.level.summon_index.push((key.clone(),0));
        b.rt_bb.insert(context.buff.unwrap(),vec![Some(0.1),Some(0.1)].into_boxed_slice());
        let count=b.world.len();assert!(b.run_casting_cleanup_op(&context,&plan));assert_eq!(b.world.len(),count);
        b.rt_bb.insert(context.buff.unwrap(),vec![Some(0.6),Some(0.2)].into_boxed_slice());
        b.play_time+=Fp::from_data(0.5);b.casting_cleanup_tick();
        assert_eq!(b.world.len(),count+1);
        // Enemy.Init SetPosition: deterministic 4-decimal rounding (V2::deterministic).
        let p=crate::steering::V2{x:(Fp::ONE+Fp::from_f32(0.6)).to_f64() as f32,y:(Fp::ONE+Fp::from_f32(0.2)).to_f64() as f32}.deterministic();
        assert_eq!(b.world.pos[count],(Fp::from_f32(p.x),Fp::from_f32(p.y)));
    }

    #[test] // TEXT enemy_2137_shsdgo Jump "结束时返回原位置": the original tile-position node reads the restored Jump row/col and updates the live route unit's position.
    fn jump_return_uses_live_tile_coordinates() {
        let mut b=field();let owner=unit(&mut b,Side::Enemy,(Fp::ONE,Fp::ONE),true);let context=cx(&mut b,owner,owner);
        let raw=node("enemy_shsdgo_skill_end","ForceSetToTilePosition");
        let plan=crate::nodes::with_rt_keys(&["row","col"],||crate::enemy_casting_cleanup::compile("ForceSetToTilePosition",&raw,&|_|None,&|_|None)).unwrap();
        b.rt_bb.insert(context.buff.unwrap(),vec![Some(0.),Some(2.)].into_boxed_slice());
        assert!(b.run_casting_cleanup_op(&context,&plan));
        assert_eq!(b.world.pos[owner as usize],crate::route::centre(Cell{row:0,col:2}));
    }

    #[test] // TEXT enemy_10002_trtrsl Shine "范围内眩晕敌人": authored circle Buff uses real target options, BB radius and finite stun duration.
    fn circle_buff_respects_range_side_and_finite_lifetime() {
        let mut b = field();
        let owner = unit(&mut b, Side::Ally, (Fp::ZERO, Fp::ZERO), false);
        let target = unit(&mut b, Side::Enemy, (Fp::ONE, Fp::ZERO), true);
        let far = unit(&mut b, Side::Enemy, (Fp::from_int(3), Fp::ZERO), true);
        let c = cx(&mut b, owner, owner);
        let p = crate::enemy_casting_cleanup::compile(
            "CreateBuffInCircleRange",
            &node("enemy_trtrsl_s", "CreateBuffInCircleRange"),
            &|k| match k {
                "radius" => Some(2.),
                "duration" => Some(7.),
                _ => None,
            },
            &|_| None,
        )
        .unwrap();
        assert!(b.run_casting_cleanup_op(&c, &p));
        assert_ne!(
            b.world.abnormal[target as usize] & crate::buff::ABN_STUNNED,
            0
        );
        assert_eq!(b.world.abnormal[far as usize] & crate::buff::ABN_STUNNED, 0);
        assert_eq!(
            b.world.abnormal[owner as usize] & crate::buff::ABN_STUNNED,
            0
        );
        b.dt = Fp::from_int(8);
        b.tick_buffs(target);
        b.flush_finished_buffs_native(target);
        assert_eq!(
            b.world.abnormal[target as usize] & crate::buff::ABN_STUNNED,
            0
        );
    }
    #[test] // TEXT enemy_2123_dyjsww GlobalDoom "强制撤退所有干员": actual profession-filtered Character receives the original withdrawal Buff; Enemy is untouched.
    fn profession_buff_uses_real_operator_deck_and_withdraw_path() {
        let mut b = field();
        let owner = unit(&mut b, Side::Enemy, (Fp::ONE, Fp::ONE), true);
        let other = unit(&mut b, Side::Enemy, (Fp::from_int(2), Fp::ONE), true);
        let op = b.deploy_squad_unit(
            0,
            Cell { row: 0, col: 0 },
            crate::snapshot::Direction::Right,
            0,
        );
        let c = cx(&mut b, owner, owner);
        let p = crate::enemy_casting_cleanup::compile(
            "CreateBuffToCertainProfession",
            &node("enemy_dyjsww_doom", "CreateBuffToCertainProfession"),
            &|_| None,
            &|_| None,
        )
        .unwrap();
        assert!(b.run_casting_cleanup_op(&c, &p));
        assert!(!b.world.alive[op as usize]);
        assert!(b.cards[0].on_field.is_none());
        assert!(b.world.alive[owner as usize]);
        assert!(b.world.alive[other as usize]);
    }
}
