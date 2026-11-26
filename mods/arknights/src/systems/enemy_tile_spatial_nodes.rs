//! [STUB Transport/AssignEnemyLastMoveDirectionToBB/AssignDirectionToBB]
//! Shared spatial action Host; skill and Buff callers use ordinary nodes.
use crate::{battle::Battle, enemy_tile_spatial_nodes::Plan, event::Sink, fp::Fp, systems::nodes::Ctx, world::Uid};

const PENDING: &str = "__spatial_unbalanced_distance";

fn graph_actions(graph:&crate::nodes::Graph)->impl Iterator<Item=&crate::nodes::Op>{
    graph.events.iter().flat_map(|(_,ops)|ops.iter()).chain([
        &graph.before_fall,&graph.before_exit_unbalanced,&graph.before_dead,
        &graph.ability_finish,&graph.before_disappear,&graph.before_appear,
        &graph.abnormal_dirty,&graph.before_target_modifier,&graph.ability_spell,
    ].into_iter().flat_map(|ops|ops.iter()))
}
fn matching_child(graph:&crate::nodes::Graph,key:&str,template:&str)->Option<crate::nodes::ChildBuff>{
    fn visit(op:&crate::nodes::Op,key:&str,template:&str)->Option<crate::nodes::ChildBuff>{
        if let crate::nodes::Op::IfElse{cond,then,els}=op{
            if let Some(child)=visit(cond,key,template){return Some(child);}
            for op in then.iter().chain(els){if let Some(child)=visit(op,key,template){return Some(child);}}
        }
        for child in op.child_buffs(){
            if child.0.key==key&&child.0.template==template{return Some(child.clone());}
            if let Some(graph)=child.0.graph.as_ref(){if let Some(child)=matching_child(graph,key,template){return Some(child);}}
        }
        None
    }
    graph_actions(graph).find_map(|op|visit(op,key,template))
}

impl<S:Sink> Battle<S> {
    /// [STUB CreateNoSourceBuff] A target-owned triggered effect retains its
    /// own already-bound talent values (e.g. the module's 大爆炸). The current
    /// caller still supplies ordinary configured buffs when no such exact
    /// key/template exists. Do not import another unit's unrelated effects.
    fn spatial_no_source_binding(&self,target:Uid,configured:&crate::nodes::ChildBuff)->Option<(u32,crate::nodes::ChildBuff)>{
        // Unspecified duplicate ordering follows the ordinary attached Buff
        // order. Both identities must match, including after DB resolution.
        for &id in self.buffs.by_owner.get(target as usize).into_iter().flatten(){
            let inst=self.buffs.insts[id as usize];if inst.finished||!inst.enabled{continue;}
            if let Some(graph)=self.buffs.spec_of(id).graph.as_ref(){
                if let Some(child)=matching_child(graph,&configured.0.key,&configured.0.template){return Some((id,child));}
            }
        }
        None
    }
    fn spatial_bind_target_effect(&self,target:Uid,raw:&serde_json::Value,configured:&crate::nodes::ChildBuff)->Result<crate::nodes::ChildBuff,String>{
        use std::collections::{BTreeMap,BTreeSet};
        let mut values=BTreeMap::<String,(f32,u8)>::new();let mut ambiguous=BTreeSet::new();
        let mut merge=|key:&str,value:f32,rank:u8|{
            if !value.is_finite(){return;}
            let key=key.to_ascii_lowercase();
            match values.get(&key).copied(){
                Some((old,priority))if priority>rank=>{},
                Some((old,priority))if priority==rank&&old!=value=>{ambiguous.insert(key);},
                _=>{ambiguous.remove(&key);values.insert(key,(value,rank));},
            }
        };
        // The owner's own live talent Buffs expose the data they actually
        // bound. A live written value supersedes its original static value.
        for &id in self.buffs.by_owner.get(target as usize).into_iter().flatten(){
            let inst=self.buffs.insts[id as usize];if inst.finished||!inst.enabled||inst.source!=Some(target){continue;}
            for (key,value) in self.spec_peek.get(&inst.spec).into_iter().flatten(){if let Some(value)=value{merge(key,*value,1);}}
            if let Some(g)=self.buffs.spec_of(id).graph.as_ref(){for (slot,key) in g.rt_keys.iter().enumerate(){if let Some(value)=self.bb_get(id,crate::nodes::BbRef::Rt(slot as u8)){merge(key,value,2);}}}
        }
        // Explicit caller values retain precedence; this fills only values
        // that its authored raw payload did not actually receive.
        for (key,value) in &configured.0.peek{if let Some(value)=value{merge(key,*value,3);}}
        let requested_ambiguity=std::cell::RefCell::new(BTreeSet::<String>::new());
        let bb=|key:&str|{let key=key.to_ascii_lowercase();if ambiguous.contains(&key){requested_ambiguity.borrow_mut().insert(key);None}else{values.get(&key).map(|(v,_)|f64::from(*v))}};
        let raw=crate::nodes::prefab_buff_of_template_json(raw)?;
        let enemy=self.world.enemy[target as usize].is_some();
        let result=crate::nodes::with_bound_owner_side(enemy,||crate::component::bind_buff(&raw,&bb,enemy,true));
        if !requested_ambiguity.borrow().is_empty(){return Err(format!("CreateNoSourceBuff ambiguous target blackboard {:?}",requested_ambiguity.borrow()));}
        let bound=result?.ok_or("CreateNoSourceBuff target effect has no executable payload")?;
        if bound.key!=configured.0.key||bound.template!=configured.0.template{return Err("CreateNoSourceBuff target identity changed while binding".into());}
        self.spatial_require_values(&bound,None)?;
        Ok(crate::nodes::ChildBuff(std::sync::Arc::new(bound)))
    }
    fn spatial_require_values(&self,buff:&crate::component::CBuff,parent:Option<u32>)->Result<(),String>{
        use crate::nodes::{Op,BbRef,Graph};
        use std::collections::BTreeSet;
        fn graph<S:Sink>(battle:&Battle<S>,g:&Graph,parent:Option<u32>,inherited:&BTreeSet<String>)->Result<(),String>{
            let mut produced=inherited.clone();
            for op in graph_actions(g){check(battle,g,op,parent,&mut produced)?;}
            Ok(())
        }
        fn check<S:Sink>(battle:&Battle<S>,g:&Graph,op:&Op,parent:Option<u32>,produced:&mut BTreeSet<String>)->Result<(),String>{
            let required=|value:BbRef,name:&str|->Result<(),String>{
                let present=match value{
                    BbRef::Lit(value)=>value.is_some_and(f32::is_finite),
                    BbRef::Rt(slot)=>{
                        let key=g.rt_keys.get(slot as usize).ok_or("NoSource effect scalar slot missing")?;
                        g.rt.get(slot as usize).and_then(|v|v.init).is_some_and(f32::is_finite)
                            || parent.and_then(|id|battle.buffs.spec_of(id).graph.as_ref().and_then(|g|g.rt_keys.iter().position(|k|k.eq_ignore_ascii_case(key))).and_then(|slot|battle.bb_get(id,BbRef::Rt(slot as u8)))).is_some_and(f32::is_finite)
                            || produced.contains(&key.to_ascii_lowercase())
                    },
                };
                if present{Ok(())}else{Err(format!("CreateNoSourceBuff missing actual {name}"))}
            };
            match op{
                Op::BbAssignAttribute{scale:Some(scale),..}=>required(*scale,"attribute scale")?,
                Op::FixedDamage{value,..}|Op::EnvironmentFixedDamage{value,..}=>required(*value,"damage value")?,
                Op::MaxHpDamage{ratio,..}=>required(*ratio,"hp_ratio")?,
                Op::IfElse{cond,then,els}=>{
                    check(battle,g,cond,parent,produced)?;
                    for branch in [then,els]{let mut branch_values=produced.clone();for op in branch{check(battle,g,op,parent,&mut branch_values)?;}}
                },
                _=>{},
            }
            if let Op::BbAssignAttribute{out,..}=op{if let Some(key)=g.rt_keys.get(*out as usize){produced.insert(key.to_ascii_lowercase());}}
            for child in op.child_buffs(){if let Some(child_graph)=child.0.graph.as_ref(){graph(battle,child_graph,parent,produced)?;}}
            Ok(())
        }
        if let Some(g)=buff.graph.as_ref(){graph(self,g,parent,&BTreeSet::new())?;}
        Ok(())
    }
    /// [STUB DamageByDistance] Only collision-accepted forced steps count.
    /// Teleports, ordinary route motion and render changes do not call here.
    pub(crate) fn spatial_unbalanced_step(&mut self,target:Uid,old:(Fp,Fp),new:(Fp,Fp)) {
        let distance=crate::route::distance(old,new);
        if distance<=Fp::ZERO{return;}
        for id in self.buffs.by_owner.get(target as usize).cloned().unwrap_or_default(){
            let inst=self.buffs.insts[id as usize];
            if inst.finished||!inst.enabled{continue;}
            if let Some(pending)=self.rt_numbers.get_mut(&id).and_then(|bb|bb.get_mut(PENDING)) {*pending+=distance.as_f32();}
        }
    }
    fn spatial_transport_place(&mut self,unit:Uid,pos:(Fp,Fp),direction:(f32,f32)){
        self.release_block(unit);
        self.cancel_literal_shift(unit);
        if let Some(op)=self.world.op[unit as usize].as_mut(){
            let old=op.tile; let cell=crate::world::World::cell_of(pos);op.tile=cell;
            if self.level.tile(old).is_some(){let index=(old.row*self.level.width+old.col)as usize;if self.op_at_cell[index]==Some(unit){self.op_at_cell[index]=None;}}
            if self.level.tile(cell).is_some(){self.op_at_cell[(cell.row*self.level.width+cell.col)as usize]=Some(unit);}
        }
        self.cleanup_place(unit,pos);
        if self.world.op[unit as usize].is_some(){self.rebuild_range(unit);}
        else{self.move_face_to(unit,direction,direction);}
    }
    fn spatial_execute(&mut self,cx:&Ctx,plan:&Plan)->Result<bool,String>{
        match plan {
            Plan::ModifierTarget{sp}=>Ok(if *sp{cx.sp_modifier}else{!cx.sp_modifier&&cx.modk.is_some_and(|m|m.damage||m.heal)}),
            Plan::NoSourceBuff{owner,buffs,raw,derived}=>{
                let Some(owner)=self.node_role(cx,*owner)else{return Ok(false)};if !self.world.alive[owner as usize]{return Ok(false);}
                if *derived&&cx.buff.is_none(){return Err("CreateNoSourceBuff derived parent missing".into());}
                let configured=buffs[usize::from(self.world.enemy[owner as usize].is_some())].as_ref().map_err(Clone::clone)?;
                let (parent,buff)=if let Some((parent,buff))=self.spatial_no_source_binding(owner,configured){(Some(parent),buff)}
                    else if self.spatial_require_values(&configured.0,cx.buff).is_ok(){(cx.buff,configured.clone())}
                    else{(None,self.spatial_bind_target_effect(owner,raw,configured)?)};
                self.spatial_require_values(&buff.0,parent)?;
                let spec=if let Some(parent)=parent{self.node_child_spec(&buff,parent)}else{let spec=crate::systems::components::spec_of(&buff.0,crate::buff::SourceKind::EnemyTalent,&mut self.programs);let spec=self.buffs.register(spec);if !buff.0.peek.is_empty(){self.spec_peek.insert(spec,buff.0.peek.clone());}self.has_programs=!self.programs.is_empty();spec};
                self.rt_parent=parent.and_then(|parent|self.rt_bb.get(&parent).cloned());let before=self.node_refusal_epoch;let added=self.add_buff(spec,owner,None);self.rt_parent=None;
                if before!=self.node_refusal_epoch{return Err("CreateNoSourceBuff child callback refused".into());}
                if let(Some(parent),Some(child))=(cx.buff,added){if *derived&&!self.buffs.insts[parent as usize].finished{self.derived_buffs.entry(parent).or_default().push(child);}}
                Ok(true)
            },
            Plan::Transport{source,target,both}=>{
                let (Some(source),Some(target))=(self.node_role(cx,*source),self.node_role(cx,*target))else{return Ok(false)};
                if source==target || !self.world.alive[source as usize] || !self.world.alive[target as usize] || self.world.disappeared[source as usize] || self.world.disappeared[target as usize]{return Ok(false);}
                let (a,b)=(source as usize,target as usize);
                let (apos,bpos)=(self.world.pos[a],self.world.pos[b]);
                let (adir,bdir)=(self.world.native_facing[a].last_move_dir,self.world.native_facing[b].last_move_dir);
                // [STUB Transport] The destination route and checkpoint travel
                // with its position; speed/attributes remain with each unit.
                let (am,bm)=(self.world.mover[a],self.world.mover[b]);
                let (ac,bc)=(self.world.native_cursor[a].clone(),self.world.native_cursor[b].clone());
                if self.world.enemy[a].is_some()&&self.world.enemy[b].is_some(){
                    if am.is_none()||bm.is_none(){return Err("Transport actual enemy route cursor missing".into());}
                    self.world.mover[a]=bm.map(|mut m|{m.speed_per_tick=am.map_or(m.speed_per_tick,|own|own.speed_per_tick);m});
                    self.world.native_cursor[a]=bc;
                    if *both{self.world.mover[b]=am.map(|mut m|{m.speed_per_tick=bm.map_or(m.speed_per_tick,|own|own.speed_per_tick);m});self.world.native_cursor[b]=ac;}
                }
                self.spatial_transport_place(source,bpos,bdir);
                if *both{self.spatial_transport_place(target,apos,adir);}
                Ok(true)
            },
            Plan::Drag{source,target,force,separation}=>{
                let (Some(source),Some(target))=(self.node_role(cx,*source),self.node_role(cx,*target))else{return Ok(false)};
                if !self.world.alive[source as usize]||!self.world.alive[target as usize]||self.world.disappeared[source as usize]||self.world.disappeared[target as usize]{return Ok(false);}
                Ok(self.literal_cc_drag_to_front(source,target,*force,*separation))
            },
            Plan::Direction{target,out,last_move,reverse,host}=>{
                let Some(buff)=cx.buff else{return Err("direction assignment requires actual Buff".into())};
                let Some(mut target)=self.node_role(cx,*target)else{return Ok(false)};
                if *host{target=self.world.unit_meta[target as usize].token_host.or(self.world.host[target as usize]).unwrap_or(target);}
                if !self.world.alive[target as usize]{return Ok(false);}
                let mut direction=if *last_move{
                    if self.world.enemy[target as usize].is_none(){return Ok(false);}
                    crate::facing::parse_direction(self.world.native_facing[target as usize].last_move_dir,0.).map_err(|_|"invalid actual enemy movement direction")?
                }else{
                    // The text specifies deployment direction, independent of
                    // an attack-facing turn or the current sprite orientation.
                    if let Some(op)=self.world.op[target as usize].as_ref(){match op.range_dir{
                        crate::snapshot::Direction::Up=>crate::facing::Direction::Up,
                        crate::snapshot::Direction::Right=>crate::facing::Direction::Right,
                        crate::snapshot::Direction::Down=>crate::facing::Direction::Down,
                        crate::snapshot::Direction::Left=>crate::facing::Direction::Left,
                    }}else{self.world.native_facing[target as usize].body_direction}
                };
                if *reverse{direction=direction.inverse();}
                self.bb_set(buff,*out,direction as i32 as f32);Ok(true)
            },
            Plan::Distance{source,target,init,per_tile,dtype}=>{
                let buff=cx.buff.ok_or("DamageByDistance requires actual Buff")?;
                let Some(target)=self.node_role(cx,*target)else{return Ok(false)};
                if *init{self.rt_numbers.entry(buff).or_default().insert(PENDING.into(),0.);return Ok(true);}
                let amount=self.rt_numbers.get_mut(&buff).and_then(|bb|bb.get_mut(PENDING)).ok_or("DamageByDistance init was not run")?;
                let distance=Fp::from_f32(*amount);*amount=0.;
                if self.buffs.insts[buff as usize].finished{self.rt_numbers.get_mut(&buff).unwrap().remove(PENDING);}
                if !self.world.alive[target as usize]||distance<=Fp::ZERO{return Ok(true);}
                let Some(source)=self.node_role(cx,*source)else{return Ok(false)};
                self.deal_buff_damage(source,target,distance.mul(*per_tile),*dtype);Ok(true)
            },
        }
    }
    pub(crate) fn run_tile_spatial_node(&mut self,cx:&Ctx,plan:&Plan)->bool{
        match self.spatial_execute(cx,plan){Ok(result)=>result,Err(why)=>{self.refuse(crate::backend::Mech::Component,why);false}}
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    include!("../../../ak_game/tests/support/text_enemy_tile_spatial_nodes.rs");
}
