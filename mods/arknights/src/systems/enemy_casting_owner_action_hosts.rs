//! [STUB CheckDistance] Measure the actual packet source, including ranged hits.
use crate::{
    battle::Battle, enemy_casting_owner_action_hosts::Node, event::Sink, fp::Fp, nodes::BbRef,
    systems::nodes::Ctx,
};
impl<S: Sink> Battle<S> {
    /// Buff.OnAbilityStart16 runs against the concrete calling Ability.
    /// Empty owner lists need no invented Ability family; a subscribed list
    /// with an unproduced family refuses before its first action.
    pub(crate) fn enemy_ability_start_event(&mut self,owner:crate::world::Uid,path:&str,skill_family:Option<u32>)->Result<(),String>{
        let subscribed=self.buffs.by_owner.get(owner as usize).into_iter().flatten().any(|&id|{
            let i=self.buffs.insts[id as usize];!i.finished&&i.enabled&&self.buffs.spec_of(id).graph.as_ref().is_some_and(|g|g.ops(crate::nodes::Ev::AbilityStart).is_some())
        });
        if !subscribed{return Ok(());}
        let family=self.native_ability_families.get(&(owner,path.into())).map(|i|1u32.wrapping_shl(*i)).or(skill_family)
            .ok_or_else(||format!("{path}: OnAbilityStart actual Ability family producer missing"))?;
        let previous=self.owner_action_family.replace((owner,family));let epoch=self.node_refusal_epoch;
        self.run_owner_event(owner,crate::nodes::Ev::AbilityStart,None);
        self.owner_action_family=previous;
        if self.node_refusal_epoch!=epoch{return Err(format!("{path}: OnAbilityStart callback refused"));}
        self.flush_finished_buffs_native(owner);Ok(())
    }
    pub(crate) fn owner_action_buffs(
        &mut self,
        owner: crate::world::Uid,
        target: crate::world::Uid,
        plan: &crate::enemy_casting_buff::Plan,
    ) -> bool {
        let Some((attr, scale)) = plan.owner_dynamic else {
            return self.casting_buffs(owner, target, &plan.path, 0, &plan.active);
        };
        // [STUB SetAttributeAsDynamicVar] Snapshot the live caster attribute
        // before ON_BUFF_START, so nested shield Buffs inherit real capacity.
        let dynamic = self.world.attrs[owner as usize]
            .get(attr)
            .mul(scale)
            .as_f32();
        for spec in self.casting_specs(owner, &plan.path, 0, &plan.active) {
            if let Some(graph) = self.buffs.specs[spec as usize].graph.as_ref() {
                let mut values = graph.rt.iter().map(|v| v.init).collect::<Vec<_>>();
                if let Some(i) = graph
                    .rt_keys
                    .iter()
                    .position(|k| k.eq_ignore_ascii_case("dynamic"))
                {
                    values[i] = Some(dynamic);
                }
                self.rt_parent = Some(values.into_boxed_slice());
            }
            let epoch = self.node_refusal_epoch;
            self.add_buff(spec, target, Some(owner));
            self.rt_parent = None;
            if self.node_refusal_epoch != epoch {
                return false;
            }
        }
        true
    }
    fn owner_action_value(&self, cx: &Ctx, r: BbRef) -> Option<Fp> {
        match r {
            BbRef::Lit(v) => v.map(Fp::from_f32),
            BbRef::Rt(_) => cx.buff.and_then(|b| self.bb_get(b, r)).map(Fp::from_f32),
        }
    }
    pub(crate) fn owner_action_node(&mut self, cx: &Ctx, node: &Node) -> bool {
        let result = (|| -> Result<bool, String> {
            Ok(match node {
                Node::FaceDirection { target, direction } => {
                    let Some(target) = self.node_role(cx, *target) else { return Ok(false); };
                    // CheckFaceDirection -> Entity.faceDirection
                    // : interpret the current face vector, not the body.
                    let actual = crate::facing::parse_direction(self.world.native_facing[target as usize].face_to, 0.0)
                        .map_err(|_| "CheckFaceDirection nonfinite face vector")?;
                    actual == *direction
                }
                Node::Distance {
                    source,
                    target,
                    radius,
                    fallback,
                    position,
                } => {
                    let Some(source) = self.node_role(cx, *source) else {
                        return Ok(false);
                    };
                    let target = if let Some((row, col)) = position {
                        crate::route::centre(crate::data::Cell {
                            row: self
                                .owner_action_value(cx, *row)
                                .ok_or("distance row missing")?
                                .to_f64() as i32,
                            col: self
                                .owner_action_value(cx, *col)
                                .ok_or("distance col missing")?
                                .to_f64() as i32,
                        })
                    } else {
                        let Some(target) = self.node_role(cx, *target) else {
                            return Ok(false);
                        };
                        self.world.pos[target as usize]
                    };
                    crate::route::distance(self.world.pos[source as usize], target)
                        <= self.owner_action_value(cx, *radius).unwrap_or(*fallback)
                }
                Node::Heal {
                    source,
                    target,
                    scale,
                } => {
                    let (Some(source), Some(target)) =
                        (self.node_role(cx, *source), self.node_role(cx, *target))
                    else {
                        return Ok(false);
                    };
                    // Death callbacks can retain a valid source and its ATK;
                    // the heal recipient must still be alive.
                    if !self.world.alive[target as usize] { return Ok(false); }
                    let scale = self
                        .owner_action_value(cx, *scale)
                        .ok_or("heal scale missing")?;
                    let epoch = self.node_refusal_epoch;
                    self.heal(
                        source,
                        target,
                        self.world.stats[source as usize].atk.mul(scale),
                    );
                    if self.node_refusal_epoch != epoch {
                        return Err("owner-action heal packet refused".into());
                    }
                    true
                }
                Node::ClearSp(at) => {
                    let Some(owner) = self.node_role(cx, *at) else {
                        return Ok(false);
                    };
                    if self.world.enemy[owner as usize].is_none() {
                        return Ok(false);
                    }
                    self.world.enemy_sp[owner as usize] = Fp::ZERO;
                    true
                }
                Node::Remaining{attr,formula,value,inverse,end}=>{
                    let Some(buff)=cx.buff else{return Ok(false);};
                    let Some(value)=self.bb_get(buff,*value) else{return Ok(false);};
                    let inst=self.buffs.insts[buff as usize];
                    // Buff.Reset uses a negative remaining time for INFINITY.
                    let life=self.buffs.life_of(buff).unwrap_or(-Fp::ONE);
                    let left=inst.remaining.unwrap_or(-Fp::ONE);
                    let value=crate::enemy_casting_owner_action_hosts::remaining_value(Fp::from_f32(value),life,left,*end,*inverse);
                    let mut channels=[Fp::ZERO,Fp::ZERO,Fp::ZERO,Fp::ONE];
                    channels[*formula]=if *formula==3{crate::attributes::process_final_scaler(value)}else{value};
                    self.node_set_attribute_channels(buff,*attr,channels);
                    true
                },
                Node::Family(mask) => {
                    let family=self.owner_action_family
                        .map(|(_,family)|family)
                        .ok_or("FilterAbilityFamily actual serialized Ability family producer missing")?;
                    family & mask != 0
                }
            })
        })();
        match result {
            Ok(v) => v,
            Err(why) => {
                self.refuse(crate::backend::Mech::EnemySkill, why);
                false
            }
        }
    }
}
