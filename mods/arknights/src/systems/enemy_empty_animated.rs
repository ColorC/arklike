//! [STUB EmptyAnimatedAbility] Finish listeners share the caster's live Buffs.
use crate::{battle::Battle, event::Sink, world::Uid};
impl<S: Sink> Battle<S> {
    fn level_progress_ratio(&self)->Result<crate::fp::Fp,String>{
        let total=self.sched.total_enemies_count;
        if total<=0{return Err("level progress total enemy count is not positive".into());}
        Ok(crate::fp::Fp::from_int((self.killed+self.escaped)as i64).div(crate::fp::Fp::from_int(total)).clamp(crate::fp::Fp::ZERO,crate::fp::Fp::ONE))
    }
    pub(crate) fn run_empty_animated_effect(
        &mut self,
        cx: &crate::systems::nodes::Ctx,
        effect: &crate::enemy_empty_animated::Effect,
    ) -> bool {
        use crate::{enemy_empty_animated::Effect as E, fp::Fp, nodes::BbRef};
        let result = (|| -> Result<bool, String> {
            match effect {
                E::ProgressAttribute{target,attr,final_scale,guaranteed,maximum}=>{
                    let Some(target)=self.node_role(cx,*target) else{return Ok(false)};
                    let buff=cx.buff.ok_or("level progress attribute needs Buff")?;
                    if self.buffs.insts[buff as usize].owner!=target{return Err("level progress attribute target is not the owning Buff".into());}
                    let guaranteed=self.bb_get(buff,*guaranteed).ok_or("level progress guaranteed percentage missing")?;
                    let maximum=self.bb_get(buff,*maximum).ok_or("level progress maximum percentage missing")?;
                    if !guaranteed.is_finite()||!maximum.is_finite()||guaranteed<0.||maximum<guaranteed{return Err("level progress percentage bounds invalid".into());}
                    // Literal guaranteed/minimum and maximum percentages on the
                    // native growth node; the Buff owns the resulting modifier.
                    let scale=Fp::from_f32(guaranteed).max(self.level_progress_ratio()?.min(Fp::from_f32(maximum)));
                    let mut channels=[Fp::ZERO,Fp::ZERO,Fp::ZERO,Fp::ONE];
                    if *final_scale{channels[3]=scale;}else{channels[1]=scale-Fp::ONE;}
                    self.node_set_attribute_channels(buff,*attr,channels);Ok(true)
                },
                E::LevelProgress{owner,cmp,value}=>{
                    if self.node_role(cx,*owner).is_none(){return Ok(false);}
                    let limit=match value {BbRef::Lit(v)=>*v,BbRef::Rt(_)=>cx.buff.and_then(|id|self.bb_get(id,*value))}.ok_or("level progress threshold missing")?;
                    let progress=self.level_progress_ratio()?;
                    Ok(cmp.test_source(progress,Fp::from_f32(limit),true))
                },
                E::Location { target, x, y } => {
                    let Some(uid) = self.node_role(cx, *target) else {
                        return Ok(false);
                    };
                    let buff = cx.buff.ok_or("location assignment needs Buff")?;
                    // [STUB ] Literal location assignment captures
                    // the selected unit's actual position for the later blink.
                    let pos = self.world.pos[uid as usize];
                    self.bb_set(buff, *x, pos.0.as_f32());
                    self.bb_set(buff, *y, pos.1.as_f32());
                    Ok(true)
                }
                E::SideOfMap { target, left } => {
                    let Some(uid) = self.node_role(cx, *target) else {
                        return Ok(false);
                    };
                    // [STUB ] Literal "left/right side of the map":
                    // split the playable cell centres at the map midpoint;
                    // the centre line belongs to the right side.
                    let mid = Fp::from_int(self.level.width as i64 - 1).div(Fp::from_int(2));
                    Ok((self.world.pos[uid as usize].0 < mid) == *left)
                }
                E::FinishWaveAll => {
                    let managed = self
                        .live_enemies
                        .iter()
                        .copied()
                        .filter(|u| !self.sched.unmanaged.contains(u))
                        .collect::<Vec<_>>();
                    let next = self.sched.wave.checked_add(1).ok_or("next wave overflow")?;
                    self.finish_current_wave();
                    for uid in managed {
                        self.enemy_casting_cleanup
                            .tracked
                            .retain(|(u, _)| *u != uid);
                        self.enemy_casting_cleanup.tracked.push((uid, next));
                    }
                    Ok(true)
                }
                E::WriteUid {
                    target,
                    key,
                    slot,
                    numeric,
                } => {
                    let Some(owner) = self.node_role(cx, *target) else {
                        return Ok(false);
                    };
                    let buff = cx.buff.ok_or("UID writer needs Buff")?;
                    if *numeric {
                        self.bb_set(
                            buff,
                            slot.ok_or("UID numeric output missing")?,
                            owner as f32,
                        );
                    } else {
                        self.rt_strings
                            .entry(buff)
                            .or_default()
                            .insert(key.to_ascii_lowercase(), owner.to_string());
                    }
                    Ok(true)
                }
                E::Global {
                    channel,
                    key,
                    output,
                    slot,
                    text,
                } => {
                    use crate::enemy_casting_bridge::GlobalValue;
                    let buff = cx.buff.ok_or("global board node needs Buff")?;
                    let value = self
                        .enemy_casting_bridge
                        .global
                        .get(&(channel.clone(), key.clone()))
                        .cloned()
                        .ok_or_else(|| format!("global {channel}.{key} missing"))?;
                    match (text, value) {
                        (true, GlobalValue::Text(value)) => {
                            self.rt_strings
                                .entry(buff)
                                .or_default()
                                .insert(output.to_ascii_lowercase(), value);
                        }
                        (false, GlobalValue::Number(value)) => self.bb_set(
                            buff,
                            slot.ok_or("global numeric output missing")?,
                            value.as_f32(),
                        ),
                        _ => return Err("global board value type mismatch".into()),
                    }
                    Ok(true)
                }
                E::BuffUid {
                    source,
                    key,
                    slot,
                    string,
                    enemy,
                    buff: child,
                } => {
                    let parent = cx.buff.ok_or("UID child Buff needs parent")?;
                    let uid = if *string {
                        self.rt_strings
                            .get(&parent)
                            .and_then(|b| b.get(&key.to_ascii_lowercase()))
                            .ok_or("UID string input missing")?
                            .parse::<u32>()
                            .map_err(|_| "UID string invalid")?
                    } else {
                        let value = self
                            .bb_get(parent, BbRef::Rt(slot.ok_or("UID slot missing")?))
                            .ok_or("UID value missing")?;
                        if !value.is_finite() || value < 0. || value.fract() != 0. {
                            return Err("UID numeric value invalid".into());
                        }
                        value as u32
                    };
                    if !self.world.alive.get(uid as usize).copied().unwrap_or(false)
                        || (*enemy && self.world.enemy[uid as usize].is_none())
                    {
                        return Ok(false);
                    }
                    let source = self.node_role(cx, *source);
                    let spec = self.node_child_spec(child, parent);
                    self.rt_parent = self.rt_bb.get(&parent).cloned();
                    let epoch = self.node_refusal_epoch;
                    self.add_buff(spec, uid, source);
                    self.rt_parent = None;
                    if self.node_refusal_epoch != epoch {
                        return Err("UID child Buff refused".into());
                    }
                    Ok(true)
                }
                E::BuffId {
                    source,
                    id,
                    buff: child,
                } => {
                    let parent = cx.buff.ok_or("entity-id child Buff needs parent")?;
                    let source = self.node_role(cx, *source);
                    let targets = (0..self.world.len())
                        .filter(|&u| {
                            self.world.alive[u]
                                && (self.world.enemy[u].is_some_and(|e| {
                                    self.level.enemies[e.template as usize].key == *id
                                }) || self.world.op[u]
                                    .as_ref()
                                    .is_some_and(|o| self.ops[o.template as usize].char_id == *id))
                        })
                        .map(|u| u as u32)
                        .collect::<Vec<_>>();
                    let spec = self.node_child_spec(child, parent);
                    for uid in targets {
                        self.rt_parent = self.rt_bb.get(&parent).cloned();
                        let epoch = self.node_refusal_epoch;
                        self.add_buff(spec, uid, source);
                        self.rt_parent = None;
                        if self.node_refusal_epoch != epoch {
                            return Err("entity-id child Buff refused".into());
                        }
                    }
                    Ok(true)
                }
                E::IgnoreCheckpoints { target, ignore } => {
                    // Nodes.IgnoreAllButMoveCp.Execute
                    // L51-85: GetActionTarget(_ownerType) isinst Enemy; null or
                    // not an Enemy -> false. L86-101: cursor (vslot klass[0xb]
                    // +0xe0) non-null -> BasicCursor.IgnoreAllButMoveCp(_ignore);
                    // true either way. The flag set/clear alone does not touch
                    // the current wait's timer.
                    let Some(owner) = self.node_role(cx, *target) else {
                        return Ok(false);
                    };
                    if self.world.enemy[owner as usize].is_none() {
                        return Ok(false);
                    }
                    self.ignore_all_but_move_cp(owner, *ignore)?;
                    Ok(true)
                }
                E::StaticToken { target } => {
                    let Some(owner) = self.node_role(cx, *target) else {
                        return Ok(false);
                    };
                    if self.world.unit_meta[owner as usize].native_kind
                        == "PropLikeStaticBlockToken"
                    {
                        return Ok(true);
                    }
                    let Some(op) = &self.world.op[owner as usize] else {
                        return Ok(false);
                    };
                    let Some(entity) =
                        crate::predefined_assets::entity(&self.ops[op.template as usize].char_id)
                    else {
                        return Ok(false);
                    };
                    Ok(entity["components"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|c| c["class"] == "PropLikeStaticBlockToken"))
                }
                E::SummonBranch(plan) => {
                    let buff = cx.buff.ok_or("branch summon needs Buff")?;
                    let owner = self.buffs.insts[buff as usize].owner;
                    let index = if plan.all {None} else {
                        match match plan.index {BbRef::Lit(v)=>v,BbRef::Rt(_)=>self.bb_get(buff,plan.index)} {
                            Some(n) if n.is_finite()&&n>=0.&&n.fract()==0.=>Some(n as usize),
                            Some(_)=>return Err("branch summon action_index invalid".into()),
                            None=>None,
                        }
                    };
                    self.empty_animated_summon_branch(owner, index, plan, cx.buff)
                }
                E::FinishKeys { target, keys } => {
                    let Some(owner) = self.node_role(cx, *target) else {
                        return Ok(false);
                    };
                    let buffs = self.buffs.by_owner[owner as usize]
                        .iter()
                        .copied()
                        .filter(|&id| {
                            !self.buffs.insts[id as usize].finished
                                && keys.contains(&self.buffs.spec_of(id).key)
                        })
                        .collect::<Vec<_>>();
                    for id in buffs {
                        self.remove_buff(id, "finish_several_keys");
                    }
                    Ok(true)
                }
                E::Dynamic {
                    target,
                    attribute,
                    scale,
                    output,
                } => {
                    let Some(owner) = self.node_role(cx, *target) else {
                        return Ok(false);
                    };
                    let buff = cx.buff.ok_or("dynamic attribute needs Buff")?;
                    let scale = match scale {
                        BbRef::Lit(v) => *v,
                        BbRef::Rt(_) => self.bb_get(buff, *scale),
                    }
                    .ok_or("dynamic attribute scale missing")?;
                    let value = self.world.attrs[owner as usize]
                        .get(*attribute)
                        .mul(Fp::from_f32(scale));
                    self.bb_set(buff, *output, value.as_f32());
                    Ok(true)
                }
                E::CardCount { key, output } => {
                    let buff = cx.buff.ok_or("remaining card count needs Buff")?;
                    let tokens = self
                        .token_cards
                        .iter()
                        .filter(|c| c.key.as_ref() == Some(key))
                        .map(|c| c.cnt)
                        .sum::<i64>();
                    let cards = self
                        .cards
                        .iter()
                        .enumerate()
                        .take(self.n_squad)
                        .filter(|(i, c)| self.ops[*i].char_id == *key && c.on_field.is_none())
                        .count() as i64;
                    self.bb_set(buff, *output, (tokens + cards) as f32);
                    Ok(true)
                }
                E::String { key, copy, value } => {
                    let buff = cx.buff.ok_or("string assignment needs Buff")?;
                    let text = copy
                        .as_ref()
                        .and_then(|k| self.rt_strings.get(&buff).and_then(|b| b.get(k)))
                        .cloned()
                        .or_else(|| value.clone())
                        .ok_or("string assignment source missing")?;
                    self.rt_strings
                        .entry(buff)
                        .or_default()
                        .insert(key.clone(), text);
                    Ok(true)
                }
                E::Branch { op } => {
                    let mut op = op.clone();
                    if let Some(id) = cx
                        .buff
                        .and_then(|b| self.rt_strings.get(&b))
                        .and_then(|b| b.get("branch_id"))
                    {
                        op.id = id.clone();
                    }
                    Ok(self.move_next_level_branch(&op))
                }
            }
        })();
        match result {
            Ok(v) => v,
            Err(e) => {
                self.refuse(
                    crate::backend::Mech::Component,
                    format!("[STUB EmptyAnimatedAbility] {e}"),
                );
                false
            }
        }
    }

    pub(crate) fn empty_animated_finish_event(&mut self, owner: Uid) {
        let buffs = self
            .buffs
            .by_owner
            .get(owner as usize)
            .cloned()
            .unwrap_or_default();
        for buff in buffs {
            let instance = self.buffs.insts[buff as usize];
            if instance.finished || !instance.enabled {
                continue;
            }
            let actions = self.buffs.specs[instance.spec as usize]
                .graph
                .as_ref()
                .map(|g| g.ability_finish.clone())
                .unwrap_or_default();
            if !actions.is_empty() {
                let cx = self.buff_ctx(buff);
                self.run_list(&cx, &actions);
            }
        }
        self.flush_finished_buffs_native(owner);
    }
}
