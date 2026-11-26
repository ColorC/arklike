//! [STUB Chen3S2CastSkill/DemetrS3CastSkill/Kalts2StatesRecorder]
//! Relocation updates the ordinary occupancy, tile and range hosts. Orders
//! retain existing deploy/skill syntax and never create a second actor.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff,data::{Cell,DamageType},event::Sink,fp::Fp,prefab_other_ak_moves::{Kind,Plan},world::{Uid,World}};
use std::{collections::{BTreeMap,BTreeSet},sync::Arc};
#[derive(Default)]pub(crate) struct Runtime{states:BTreeMap<Uid,State>}
struct State{start:Fp,origin:Cell,motion:i32,next:Fp,target:Option<Uid>,left:u32,post:bool,grace:bool,ending:bool,striking:bool,last_attack:Fp,held:Vec<u32>,allowed:BTreeSet<Uid>,attacked:BTreeSet<Uid>}
impl<S:Sink> Battle<S>{
    fn ak_move_plan(&self,o:Uid)->Option<Arc<Plan>>{let op=self.world.op.get(o as usize)?.as_ref()?;self.ops[op.template as usize].skill.as_ref()?.prefab.as_ref()?.other_ak.as_ref()?.moves.clone()}
    fn ak_move_targets(&self,o:Uid)->Vec<Uid>{
        if self.ak_move_plan(o).is_some_and(|p|p.kind==Kind::Slash){
            let op=self.world.op[o as usize].as_ref().unwrap();let ti=op.template as usize;
            if let Some(grids)=self.ops[ti].skill_range.as_ref(){return self.live_hostiles().iter().copied().filter(|&t|self.world.alive[t as usize]&&self.target_side_matches(o,t,2)&&self.world.abnormal[t as usize]&buff::ABN_TARGET_FREE_SET==0&&{let c=World::cell_of(self.world.pos[t as usize]);grids.iter().any(|&(r,col)|{let(dr,dc)=crate::systems::deploy::rotate(r,col,op.range_dir);c.row==op.tile.row+dr&&c.col==op.tile.col+dc})}).collect();}
        }
        self.literal_cc_enemies(o,false).into_iter().filter(|&t|self.target_side_matches(o,t,2)).collect()
    }
    fn ak_move_destination(&self,o:Uid,c:Cell)->bool{let Some(tile)=self.level.tile(c)else{return false;};let op=self.world.op[o as usize].as_ref().unwrap();let i=(c.row*self.level.width+c.col)as usize;let bit=if op.melee{1}else{2};tile.buildable&bit!=0&&self.op_at_cell[i].is_none_or(|v|v==o)}
    fn ak_move_relocate(&mut self,o:Uid,c:Cell,reserve:bool)->bool{
        if !self.ak_move_destination(o,c){return false;}
        let u=o as usize;let old=self.world.op[u].as_ref().unwrap().tile;
        let old_i=(old.row*self.level.width+old.col)as usize;
        let keep=reserve&&self.other_ak_moves_runtime.states.get(&o).is_some_and(|s|s.origin==old);
        if !keep&&self.op_at_cell[old_i]==Some(o){self.op_at_cell[old_i]=None;}
        for e in self.live_hostiles(){if self.world.blocked_by[e as usize]==Some(o){self.release_block(e);}}
        self.world.pos[u]=crate::route::centre(c);self.world.op[u].as_mut().unwrap().tile=c;
        self.op_at_cell[(c.row*self.level.width+c.col)as usize]=Some(o);self.world.op_cast[u]=None;
        self.rebuild_range(o);self.tile_sync_unit(o);true
    }
    pub(crate) fn ak_move_ready(&self,o:Uid)->bool{self.ak_move_plan(o).is_none_or(|p|p.kind!=Kind::Slash||!self.ak_move_targets(o).is_empty())}
    pub(super) fn ak_move_cast(&mut self,o:Uid,p:&Plan){
        let op=self.world.op[o as usize].as_ref().unwrap();let origin=op.tile;let motion=self.world.motion[o as usize].mode;
        let target=self.ak_move_targets(o).into_iter().min_by_key(|&t|(crate::route::distance(self.world.pos[o as usize],self.world.pos[t as usize]),t));
        self.other_ak_moves_runtime.states.insert(o,State{start:self.play_time,origin,motion,next:self.play_time,target,left:10,post:false,grace:false,ending:false,striking:false,last_attack:self.play_time,held:vec![],allowed:BTreeSet::new(),attacked:BTreeSet::new()});
        match p.kind{
            Kind::Slash=>{if let Some(b)=self.skill_state(o).and_then(|s|s.active){self.buffs.insts[b as usize].remaining=None;}}
            Kind::Duel=>self.ak_duel_retarget(o,p),
            Kind::Wave=>{for t in self.other_beam_targets(o){let amount=self.world.hp[t as usize].mul(p.v("hp_ratio")).max(self.world.stats[o as usize].atk.mul(p.v("projectile_min_atk_scale")));self.deal_damage(o,t,amount,DamageType::Magical,Fp::ZERO,Fp::ZERO);}},
            Kind::Anchor=>{self.summon_gain(o,1);},
            Kind::Glide=>{
                let before=self.ak_move_targets(o);let op=self.world.op[o as usize].as_ref().unwrap();let(dr,dc)=crate::systems::deploy::rotate(0,1,op.range_dir);let dest=Cell{row:origin.row+dr,col:origin.col+dc};
                // Text omits glide distance. Advance one legal deployment tile
                // and cover the union of the old/new authored attack ranges.
                self.ak_move_relocate(o,dest,false);self.world.motion[o as usize].mode=1;
                let mut swept:BTreeSet<_>=before.into_iter().collect();swept.extend(self.ak_move_targets(o));for t in swept{let fly=self.changeable_motion_mode(t)==1;self.literal_cc_status(o,t,if fly{"ground_bound"}else{"levitate"},p.v(if fly{"buff_duration_ground_bound"}else{"buff_duration_levitate"}));}
            },_=>{}
        }
    }
    fn ak_duel_retarget(&mut self,o:Uid,p:&Plan){
        let origin=self.world.op[o as usize].as_ref().unwrap().tile;let dir=self.world.op[o as usize].as_ref().unwrap().range_dir;
        let t=self.live_hostiles().iter().copied().filter(|&t|self.world.alive[t as usize]&&self.target_side_matches(o,t,2)&&self.changeable_motion_mode(t)!=1&&self.world.abnormal[t as usize]&buff::ABN_TARGET_FREE_SET==0&&{let c=World::cell_of(self.world.pos[t as usize]);p.grids.iter().any(|&(r,col)|{let(dr,dc)=crate::systems::deploy::rotate(r,col,dir);c.row==origin.row+dr&&c.col==origin.col+dc})}).min_by_key(|&t|(crate::route::distance(self.world.pos[o as usize],self.world.pos[t as usize]),t));
        if let Some(t)=t{self.ak_move_relocate(o,World::cell_of(self.world.pos[t as usize]),true);}
        if let Some(s)=self.other_ak_moves_runtime.states.get_mut(&o){s.target=t;s.last_attack=self.play_time;}
    }
    fn ak_slash_end(&mut self,o:Uid,p:&Plan){
        let s=&self.other_ak_moves_runtime.states[&o];let dest=s.target.filter(|&t|self.world.alive[t as usize]).map(|t|World::cell_of(self.world.pos[t as usize])).filter(|&c|self.ak_move_destination(o,c)).unwrap_or(s.origin);
        self.ak_move_relocate(o,dest,false);
        let b=self.literal_cc_modifier(o,o,"literal_slash_respawn",None,vec![(Attr::Atk,FormulaItem::Multiplier,p.v("chen3_s2[respawn_buff].atk"))]);
        let s=self.other_ak_moves_runtime.states.get_mut(&o).unwrap();s.post=true;if let Some(b)=b{s.held.push(b);}
        if let Some(b)=self.skill_state(o).and_then(|s|s.active){self.buffs.insts[b as usize].remaining=Some(p.duration);}
    }
    pub(super) fn ak_move_tick(&mut self,o:Uid,p:&Plan){
        if p.kind==Kind::Duel&&self.play_time-self.other_ak_moves_runtime.states[&o].last_attack>=Fp::ONE{self.ak_duel_retarget(o,p);}
        if p.kind!=Kind::Slash||self.other_ak_moves_runtime.states[&o].post||self.play_time<self.other_ak_moves_runtime.states[&o].next{return;}
        let target=self.other_ak_moves_runtime.states[&o].target.filter(|&t|self.world.alive[t as usize]);
        let Some(t)=target else{self.ak_slash_end(o,p);return;};
        let pos=self.world.pos[t as usize];self.other_ak_moves_runtime.states.get_mut(&o).unwrap().striking=true;self.deal_damage(o,t,self.world.stats[o as usize].atk.mul(p.v("atk_scale")),DamageType::Magical,Fp::ZERO,Fp::ZERO);
        let Some(state)=self.other_ak_moves_runtime.states.get_mut(&o)else{return;};state.striking=false;
        let killed=!self.world.alive[t as usize];let replacement=if killed{self.live_hostiles().iter().copied().filter(|&e|self.world.alive[e as usize]&&self.target_side_matches(o,e,2)&&self.world.abnormal[e as usize]&buff::ABN_TARGET_FREE_SET==0).min_by_key(|&e|(crate::route::distance(pos,self.world.pos[e as usize]),e))}else{Some(t)};
        let s=self.other_ak_moves_runtime.states.get_mut(&o).unwrap();s.left-=1;if killed&&replacement.is_some(){s.left+=1;}s.target=replacement;s.next+=p.strike_interval;
        if s.left==0||s.target.is_none(){self.ak_slash_end(o,p);}
    }
    pub(super) fn ak_move_attack(&mut self,o:Uid,p:&Plan)->bool{
        let Some(s)=self.other_ak_moves_runtime.states.get(&o)else{return false;};if s.ending{return true;}
        if p.kind==Kind::Slash&&!s.post||p.kind==Kind::Glide&&self.play_time-s.start<p.v("chant_duration"){return true;}
        if !self.normal_attack_ready(o,false,false){return true;}
        if p.kind==Kind::Anchor{
            let mut ts:Vec<_>=self.live_ops.iter().copied().filter(|&t|self.world.alive[t as usize]&&self.target_side_matches(o,t,1)&&self.multi_target_in_range(o,t)&&self.world.abnormal[t as usize]&buff::ABN_HEAL_FREE==0&&self.world.hp[t as usize]<self.world.stats[t as usize].max_hp).collect();ts.sort_by_key(|&t|(self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),t));ts.truncate(2);if ts.is_empty(){return true;}for t in ts{self.heal(o,t,self.world.stats[o as usize].atk);}
        }else{
            let mut ts=self.ak_move_targets(o);if p.kind==Kind::Wave{ts.retain(|&t|self.changeable_motion_mode(t)!=1);}
            let max=if matches!(p.kind,Kind::Wave|Kind::Glide|Kind::LastStand){p.v("attack@max_target").floor_int()as usize}else{1};ts.truncate(max);if ts.is_empty(){return true;}
            let times=if p.kind==Kind::Wave{3}else if p.kind==Kind::LastStand{if s.grace{4}else{2}}else{1};
            let mut scale=if p.kind==Kind::Wave{p.v("attack@atk_scale")}else{Fp::ONE};let dtype=if matches!(p.kind,Kind::Wave|Kind::Glide){DamageType::Magical}else{self.world.attack[o as usize].unwrap().damage_type};
            if p.kind==Kind::Duel{self.rng_rolls+=1;if self.rng.next_f64()<p.v("attack@demetr_s3[bonus].prob").to_f64(){scale=p.v("attack@demetr_s3[bonus].prob_atk_scale");}self.other_ak_moves_runtime.states.get_mut(&o).unwrap().last_attack=self.play_time;}
            for t in ts{if let Some(s)=self.other_ak_moves_runtime.states.get_mut(&o){s.attacked.insert(t);}self.active_attack_deliver(o,t,times,scale,dtype,true);}
        }
        self.world.op_cast[o as usize]=None;self.world.op_state[o as usize]=crate::systems::combat::OP_IDLE;self.world.attack[o as usize].as_mut().unwrap().timer.next();true
    }
    pub(crate) fn ak_move_evade(&mut self,o:Uid,dtype:DamageType)->bool{let Some(p)=self.ak_move_plan(o).filter(|p|p.kind==Kind::Slash&&matches!(dtype,DamageType::Physical|DamageType::Magical))else{return false;};if self.other_ak_moves_runtime.states.get(&o).is_none_or(|s|!s.post){return false;}self.rng_rolls+=1;self.rng.next_f64()<p.v("chen3_s2[respawn_buff].prob").to_f64()}
    pub(crate) fn ak_move_retrigger(&mut self,o:Uid)->Option<bool>{let p=self.ak_move_plan(o)?;if p.kind!=Kind::LastStand{return None;}let s=self.other_ak_moves_runtime.states.get_mut(&o)?;if s.grace{self.withdraw_node(o,true,true,true);return Some(true);}s.grace=true;
        let mut spec=crate::buff::BuffSpec::simple("literal_last_stand_undeadable",crate::buff::SourceKind::Skill,None,vec![]);spec.abnormal=buff::ABN_UNDEADABLE;spec.native_abnormal_flags=Ok(1<<6);let spec=self.buffs.register(spec);if let Some(b)=self.add_buff(spec,o,Some(o)){self.other_ak_moves_runtime.states.get_mut(&o).unwrap().held.push(b);}
        if let Some(b)=self.skill_state(o).and_then(|s|s.active){self.buffs.insts[b as usize].remaining=Some(p.v("before_dead_duration"));}Some(true)}
    pub(crate) fn ak_move_lethal(&mut self,src:Option<Uid>,t:Uid,next:Fp)->Fp{
        if next>Fp::ZERO{return next;}
        if let Some(p)=self.ak_move_plan(t){if let Some(s)=self.other_ak_moves_runtime.states.get_mut(&t){if p.kind==Kind::LastStand&&s.grace{return Fp::ONE;}if p.kind==Kind::Duel{s.ending=true;let origin=s.origin;self.ak_move_relocate(t,origin,false);if let Some(b)=self.skill_state(t).and_then(|s|s.active){self.remove_buff(b,"lethal_return");}return Fp::ONE;}}}
        if self.world.unit_meta[t as usize].actual_character&&self.world.unit_meta[t as usize].token_host.is_none(){let guardian=self.other_ak_moves_runtime.states.iter().find_map(|(&o,s)|(s.grace&&self.world.alive[o as usize]&&self.target_side_matches(o,t,1)&&self.multi_target_in_range(o,t)&&self.ak_move_plan(o).is_some_and(|p|p.kind==Kind::LastStand)).then_some(o));if let Some(o)=guardian{let hp=self.world.hp[t as usize];let amount=hp-next;self.deal_damage(src.unwrap_or(o),o,amount,DamageType::True,Fp::ZERO,Fp::ZERO);return hp;}}
        next
    }
    pub(crate) fn ak_move_kill(&mut self,_killer:Option<Uid>,victim:Uid){
        let pos=self.world.pos[victim as usize];
        let slashers:Vec<_>=self.other_ak_moves_runtime.states.iter().filter_map(|(&o,s)|(!s.post&&!s.striking&&!s.ending&&s.target==Some(victim)&&self.world.alive[o as usize]&&self.ak_move_plan(o).is_some_and(|p|p.kind==Kind::Slash)).then_some(o)).collect();
        for o in slashers{let replacement=self.live_hostiles().iter().copied().filter(|&e|self.world.alive[e as usize]&&self.target_side_matches(o,e,2)&&self.world.abnormal[e as usize]&buff::ABN_TARGET_FREE_SET==0).min_by_key(|&e|(crate::route::distance(pos,self.world.pos[e as usize]),e));let s=self.other_ak_moves_runtime.states.get_mut(&o).unwrap();s.target=replacement;if replacement.is_some(){s.left+=1;}else if let Some(p)=self.ak_move_plan(o){self.ak_slash_end(o,&p);}}
        if self.world.enemy[victim as usize].is_none_or(|e|self.level.enemies[e.template as usize].level_type==0){return;}
        let owners:Vec<_>=self.other_ak_moves_runtime.states.iter().filter_map(|(&o,s)|(!s.ending&&self.world.alive[o as usize]&&s.attacked.contains(&victim)).then_some(o)).collect();for o in owners{if let Some(p)=self.ak_move_plan(o).filter(|p|p.kind==Kind::Duel){self.ak_duel_retarget(o,&p);}}
    }
    pub(super) fn ak_move_finish(&mut self,o:Uid,p:&Plan,why:&str){let Some(s)=self.other_ak_moves_runtime.states.remove(&o)else{return;};for b in s.held{if !self.buffs.insts[b as usize].finished{self.remove_buff(b,"literal_move_end");}}if p.kind==Kind::Glide{self.world.motion[o as usize].mode=s.motion;}
        if p.kind==Kind::Duel{if self.world.alive[o as usize]{self.ak_move_relocate(o,s.origin,false);}let i=(s.origin.row*self.level.width+s.origin.col)as usize;if self.op_at_cell[i]==Some(o)&&self.world.op[o as usize].as_ref().unwrap().tile!=s.origin{self.op_at_cell[i]=None;}}
        if p.kind==Kind::LastStand&&s.grace&&why=="time_up"&&self.world.alive[o as usize]{self.withdraw_node(o,true,true,true);}
    }
    pub(crate) fn ak_move_owner_deployed(&mut self,o:Uid){if self.ak_move_plan(o).is_some_and(|p|p.kind==Kind::Anchor){self.summon_reset_stock(o,0,1);}}
    pub(crate) fn ak_anchor_can_deploy(&self,o:Uid,c:Cell)->Option<bool>{let p=self.ak_move_plan(o)?;if p.kind!=Kind::Anchor{return None;}Some(self.other_ak_moves_runtime.states.contains_key(&o)&&self.level.tile(c).is_some_and(|t|t.buildable&2!=0)&&{let op=self.world.op[o as usize].as_ref().unwrap();let i=(c.row*self.level.width+c.col)as usize;!op.range_bits.get(i/64).is_some_and(|b|b&(1u64<<(i%64))!=0)})}
    pub(crate) fn ak_anchor_spawned(&mut self,o:Uid,t:Uid){if self.ak_move_plan(o).is_none_or(|p|p.kind!=Kind::Anchor)||!self.other_ak_moves_runtime.states.contains_key(&o){return;}let c=self.world.op[t as usize].as_ref().unwrap().tile;self.recycle_crowd_token(t);if !self.ak_move_relocate(o,c,false){return;}let mut allowed:Vec<_>=self.live_ops.iter().copied().filter(|&a|a!=o&&self.world.alive[a as usize]&&self.world.unit_meta[a as usize].actual_character&&self.world.unit_meta[a as usize].token_host.is_none()&&self.target_side_matches(o,a,1)&&self.multi_target_in_range(o,a)).collect();allowed.sort_by_key(|&a|a);allowed.truncate(2);self.other_ak_moves_runtime.states.get_mut(&o).unwrap().allowed=allowed.into_iter().collect();}
    pub(crate) fn ak_move_player_input(&mut self){let mut i=0;while let Some(order)=self.deploy_queue.get(i).cloned(){if order.tick>self.frame{break;}let target=self.live_ops.iter().copied().find(|&t|self.world.alive[t as usize]&&self.world.unit_meta[t as usize].id==order.char_id);let Some(t)=target else{i+=1;continue;};let c=Cell{row:order.row,col:order.col};let grant=self.other_ak_moves_runtime.states.iter().find_map(|(&o,s)|(s.allowed.contains(&t)&&self.level.tile(c).is_some()&&{let op=self.world.op[o as usize].as_ref().unwrap();let idx=(c.row*self.level.width+c.col)as usize;op.range_bits.get(idx/64).is_some_and(|b|b&(1u64<<(idx%64))!=0)}).then_some(o));let Some(o)=grant else{i+=1;continue;};if !self.ak_move_relocate(t,c,false){i+=1;continue;}self.world.op[t as usize].as_mut().unwrap().range_dir=order.direction;self.rebuild_range(t);self.other_ak_moves_runtime.states.get_mut(&o).unwrap().allowed.remove(&t);self.deploy_queue.remove(i);}}
}
