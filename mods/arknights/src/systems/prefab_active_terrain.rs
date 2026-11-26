//! [STUB Sbell2AttachListenerToTileAbility] Snow shares the displacement
//! tile registry; attraction uses ordinary walkable route search and speed.
use crate::{battle::Battle,crowd_displacement::SnowTalent,data::{Cell,DamageType},event::Sink,fp::Fp,
    prefab_active_terrain::{Kind,Plan},world::{Uid,World}};
use std::collections::{BTreeMap,BTreeSet};
#[derive(Default)]pub(crate) struct Runtime{states:BTreeMap<Uid,State>,attract:BTreeMap<Uid,Attract>}
struct State{next:Fp,extra:BTreeSet<(i32,i32)>}
struct Attract{owner:Uid,goal:Cell,end:Fp}
impl<S:Sink> Battle<S>{
    fn terrain_plan(&self,owner:Uid)->Option<Plan>{self.active_buff_text_plan(owner)?.terrain.clone()}
    fn terrain_running(&self,owner:Uid)->bool{self.world.alive[owner as usize]&&self.skill_state(owner).is_some_and(|s|s.active.is_some())}
    pub(super) fn terrain_cast(&mut self,owner:Uid,p:&Plan){self.comp_switch_mode(owner,p.mode,"literal_snow_skill");self.active_terrain_runtime.states.insert(owner,State{next:self.play_time+if p.kind==Kind::SnowAttract{p.v("interval")}else{p.t("interval")},extra:BTreeSet::new()});
        if p.kind==Kind::SnowAttract{let c=World::cell_of(self.world.pos[owner as usize]);let goals:Vec<_>=(-1..=1).flat_map(|r|(-1..=1).map(move|col|Cell{row:c.row+r,col:c.col+col})).filter(|&c|self.level.tile(c).is_some_and(|t|t.walkable()&&t.height_type==0)).collect();
            for t in self.live_hostiles(){if !self.world.alive[t as usize]||!self.active_extra_scope(owner,t){continue;}let from=World::cell_of(self.world.pos[t as usize]);if self.level.tile(from).is_none(){continue;}
                let goal=goals.iter().copied().filter_map(|goal|crate::route::find_path(&self.level,from,goal,true).map(|path|(path.len(),goal))).min_by_key(|(n,c)|(*n,c.row,c.col)).map(|(_,c)|c);
                if let Some(goal)=goal{self.active_terrain_runtime.attract.insert(t,Attract{owner,goal,end:self.play_time+p.v("attract_time")});}
            }
        }
    }
    pub(super) fn terrain_attack(&mut self,owner:Uid,p:&Plan)->bool{let Some(t)=self.select_operator_targets(owner,1).first().copied()else{return true;};let scale=p.v(if p.kind==Kind::SnowGrow{"attack@atk_scale_s2"}else{"attack@atk_scale_s3"});// Trait says group magical damage without a radius: assume one tile.
        let centre=self.world.pos[t as usize];let targets=self.live_hostiles().iter().copied().filter(|&e|self.world.alive[e as usize]&&self.target_side_matches(owner,e,2)&&crate::route::distance(centre,self.world.pos[e as usize])<=Fp::ONE).collect::<Vec<_>>();for (i,e) in targets.into_iter().enumerate(){self.active_attack_deliver(owner,e,1,scale,DamageType::Magical,i==0);}
        if p.kind==Kind::SnowGrow{let c=World::cell_of(self.world.pos[t as usize]);self.terrain_add_snow(owner,c,p,true);}
        let u=owner as usize;self.world.op_cast[u]=None;self.world.op_state[u]=super::combat::OP_IDLE;self.world.attack[u].as_mut().unwrap().timer.next();true
    }
    fn terrain_add_snow(&mut self,owner:Uid,cell:Cell,p:&Plan,spread:bool){if !self.level.tile(cell).is_some_and(|t|t.walkable()&&t.height_type==0){return;}
        let talent=SnowTalent{damage:p.t("talent_magic_scale"),slow:p.t("move_speed"),max_layers:p.t("max_cast_cnt").floor_int() as usize};
        // The prose leaves accumulation at the attack point unspecified:
        // assume one layer per spell, using the ordinary snow-layer Host.
        let extra=self.terrain_running(owner)&&p.kind==Kind::SnowGrow;let overflow=self.add_active_snow(owner,cell,talent,extra,if extra{p.v("talent@s2_magic_scale")}else{Fp::ZERO},if extra{p.v("talent@cold")}else{Fp::ZERO});
        if overflow&&spread&&p.kind==Kind::SnowGrow{for(dr,dc)in[(0,1),(1,0),(0,-1),(-1,0)]{let c=Cell{row:cell.row+dr,col:cell.col+dc};let cap=p.v("talent@max_cast_tile_count").floor_int() as usize;if self.active_terrain_runtime.states[&owner].extra.len()>=cap{break;}
                if self.level.tile(c).is_some_and(|t|t.walkable()&&t.height_type==0)&&self.active_snow_layers(owner,c.row,c.col)==0{self.terrain_add_snow(owner,c,p,false);self.active_terrain_runtime.states.get_mut(&owner).unwrap().extra.insert((c.row,c.col));}}
        }
    }
    pub(crate) fn tick_active_terrain(&mut self){for owner in self.live_ops.clone(){let Some(p)=self.terrain_plan(owner)else{continue;};if !self.world.alive[owner as usize]{continue;}let active=self.terrain_running(owner);let period=if active&&p.kind==Kind::SnowAttract{p.v("interval")}else{p.t("interval")};
            let state=self.active_terrain_runtime.states.entry(owner).or_insert(State{next:self.play_time+period,extra:BTreeSet::new()});if self.play_time<state.next{continue;}state.next+=period;
            let cells:Vec<_>=self.level.tiles.iter().enumerate().filter(|(i,t)|t.walkable()&&t.height_type==0&&self.world.op[owner as usize].as_ref().unwrap().range_bits.get(i/64).is_some_and(|b|b&(1u64<<(i%64))!=0)).map(|(i,_)|Cell{row:i as i32/self.level.width,col:i as i32%self.level.width}).collect();
            for c in cells{self.terrain_add_snow(owner,c,&p,active);}
            if active&&p.kind==Kind::SnowGrow{for(r,c)in self.active_terrain_runtime.states[&owner].extra.clone(){self.terrain_add_snow(owner,Cell{row:r,col:c},&p,true);}}
        }
        let stale=self.active_terrain_runtime.attract.iter().filter_map(|(&t,a)|(!self.world.alive[t as usize]||!self.world.alive[a.owner as usize]||self.play_time>=a.end||!self.terrain_running(a.owner)).then_some(t)).collect::<Vec<_>>();for t in stale{self.active_terrain_runtime.attract.remove(&t);}
    }
    /// The literal attract host holds this enemy (Entity.isAttracted).
    pub(crate) fn terrain_attracting(&self,target:Uid)->bool{self.active_terrain_runtime.attract.get(&target).is_some_and(|a|self.play_time<a.end&&self.terrain_running(a.owner))}
    pub(crate) fn terrain_attract_move(&mut self,target:Uid)->bool{let Some(a)=self.active_terrain_runtime.attract.get(&target)else{return false;};if self.play_time>=a.end||!self.terrain_running(a.owner){return false;}let u=target as usize;if self.world.blocked_by[u].is_some()||self.world.abnormal[u]&(crate::buff::ABN_STUNNED|crate::buff::ABN_FROZEN|crate::buff::ABN_UNMOVABLE_ANY)!=0{return false;}
        let from=World::cell_of(self.world.pos[u]);if self.level.tile(from).is_none(){return false;}let Some(path)=crate::route::find_path(&self.level,from,a.goal,true)else{return false;};let Some(&next)=path.first()else{return true;};let dest=crate::route::centre(next);let pos=self.world.pos[u];let distance=crate::route::distance(pos,dest);let step=self.world.attrs[u].get(crate::attributes::Attr::MoveSpeed).mul(self.level.options.move_multiplier).mul(self.dt).min(distance);
        if distance>Fp::ZERO{let f=step.div(distance);self.world.pos[u]=(pos.0+(dest.0-pos.0).mul(f),pos.1+(dest.1-pos.1).mul(f));self.tile_sync_unit(target);}true
    }
    pub(crate) fn terrain_penetration(&self,owner:Uid,dtype:DamageType)->Fp{if dtype==DamageType::Magical&&self.terrain_running(owner){if let Some(p)=self.terrain_plan(owner).filter(|p|p.kind==Kind::SnowAttract){return p.v("magic_resist_penetrate_fixed");}}Fp::ZERO}
    pub(super) fn terrain_finish(&mut self,owner:Uid){if self.terrain_plan(owner).is_some()&&self.world.alive[owner as usize]{self.comp_switch_mode(owner,0,"literal_snow_skill_end");}self.active_terrain_runtime.attract.retain(|_,a|a.owner!=owner);self.finish_active_snow(owner);if let Some(p)=self.terrain_plan(owner){if let Some(s)=self.active_terrain_runtime.states.get_mut(&owner){s.next=self.play_time+p.t("interval");s.extra.clear();}}}
}
