//! [STUB ChannelingMeleeAttack/SelectorTrigger] Shared channel pulses,
//! independent burning fields, normal attack packets and reaction callbacks.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff,event::Sink,data::DamageType,fp::Fp,prefab_other_ak_attack::{Kind,Plan},world::{Uid,World}};
use std::{collections::{BTreeMap,BTreeSet},sync::Arc};
#[derive(Default)]pub(crate) struct Runtime {states:BTreeMap<Uid,State>,zones:Vec<Zone>,armed_finishes:BTreeMap<Uid,u32>,early_finish_sent:BTreeSet<Uid>}
struct State {start:Fp,next:Fp,loss:Fp,counter:Fp,targets:Vec<Uid>,held:BTreeMap<Uid,u32>,seen:BTreeSet<Uid>,frozen:BTreeSet<Uid>,early_finish_frame:Option<u32>}
struct Zone {owner:Uid,centre:(Fp,Fp),end:Fp,next:Fp,atk:Fp,scale:Fp,element:Fp,cross:bool}
impl<S:Sink> Battle<S> {
    fn other_special_plan(&self,o:Uid)->Option<Arc<Plan>>{let op=self.world.op.get(o as usize)?.as_ref()?;self.ops[op.template as usize].skill.as_ref()?.prefab.as_ref()?.other_ak.as_ref()?.special.clone()}
    fn other_special_live(&self,o:Uid)->Option<Arc<Plan>>{self.other_ak_attack_runtime.states.contains_key(&o).then(||self.other_special_plan(o)).flatten()}
    pub(super) fn arm_channel_finish(&mut self, owner: Uid, wait: Fp) {
        // ThreePartChannelingAnimation.OnCastStart schedules its first
        // fixed yield when CastSkill enters the state. The owner Buff's
        // later simulator spell step does not restart this clock.
        let frames = crate::g3f::round_fp_to_i32(wait.div(self.dt)).max(1) as u32;
        self.other_ak_attack_runtime.armed_finishes.insert(owner, self.frame + frames - 1);
    }
    pub(super) fn other_special_cast(&mut self,o:Uid,p:&Plan){
        let mut targets=self.literal_cc_enemies(o,false);
        targets.truncate(if p.kind==Kind::TargetDot{p.v("max_target").floor_int() as usize}else{1});
        let early_finish_frame = self.other_ak_attack_runtime.armed_finishes.remove(&o);
        let s=State{start:self.play_time,next:self.play_time+p.delay,loss:self.play_time+Fp::ONE,counter:self.play_time,targets,held:BTreeMap::new(),seen:BTreeSet::new(),frozen:BTreeSet::new(),early_finish_frame};
        self.other_ak_attack_runtime.states.insert(o,s);
        if p.kind==Kind::TargetBurn {if let Some(&t)=self.other_ak_attack_runtime.states[&o].targets.first(){self.other_ak_attack_runtime.zones.push(Zone{owner:o,centre:self.world.pos[t as usize],end:self.play_time+p.v("attack@projectile_life_time"),next:self.play_time+Fp::ONE,atk:self.world.stats[o as usize].atk,scale:p.v("attack@atk_scale"),element:p.v("attack@ep_damage_ratio"),cross:false});}}
        self.other_special_sync(o,p);
    }
    fn other_special_targets(&self,o:Uid,ground:bool)->Vec<Uid>{self.literal_cc_enemies(o,ground).into_iter().filter(|&t|self.target_side_matches(o,t,2)).collect()}
    fn other_special_front(&self,o:Uid,t:Uid)->bool{let a=self.world.op[o as usize].as_ref().unwrap();let(dr,dc)=crate::systems::deploy::rotate(0,1,a.range_dir);let c=World::cell_of(self.world.pos[t as usize]);c.row==a.tile.row+dr&&c.col==a.tile.col+dc}
    fn other_special_sync(&mut self,o:Uid,p:&Plan){
        if matches!(p.kind,Kind::Water|Kind::TargetDot){
            let ts=if p.kind==Kind::Water{self.other_special_targets(o,true)}else{self.other_ak_attack_runtime.states[&o].targets.iter().copied().filter(|&t|self.world.alive[t as usize]).collect()};
            let stale:Vec<_>=self.other_ak_attack_runtime.states[&o].held.keys().copied().filter(|t|!ts.contains(t)).collect();
            for t in stale{let b=self.other_ak_attack_runtime.states.get_mut(&o).unwrap().held.remove(&t).unwrap();self.remove_buff(b,"literal_channel_leave");}
            for t in ts{if !self.other_ak_attack_runtime.states[&o].held.contains_key(&t){if let Some(b)=self.literal_cc_modifier(o,t,"literal_channel_slow",None,vec![(Attr::MoveSpeed,FormulaItem::FinalScaler,Fp::ONE+p.v("move_speed"))]){self.other_ak_attack_runtime.states.get_mut(&o).unwrap().held.insert(t,b);}}}
        }
        if p.kind==Kind::Freeze{
            let end=self.other_ak_attack_runtime.states[&o].start+p.duration;
            for t in self.other_special_targets(o,false){if self.world.abnormal[t as usize]&buff::ABN_FROZEN!=0{
                self.other_ak_attack_runtime.states.get_mut(&o).unwrap().frozen.insert(t);
                for b in self.buffs.by_owner[t as usize].clone(){if !self.buffs.insts[b as usize].finished&&self.buffs.spec_of(b).abnormal&buff::ABN_FROZEN!=0{let r=self.buffs.insts[b as usize].remaining.unwrap_or(Fp::ZERO);self.buffs.insts[b as usize].remaining=Some(r.max(end-self.play_time));}}
            }}
        }
    }
    pub(super) fn other_beam_targets(&self,o:Uid)->Vec<Uid>{
        let op=self.world.op[o as usize].as_ref().unwrap();let mut cell=op.tile;let mut dir=op.range_dir;let mut visited=BTreeSet::new();let mut cells=BTreeSet::new();
        // Prose leaves coincident reflectors/ties unspecified: use the first
        // live deployed ally on the tile and stop an exact repeated ray state.
        loop{let(dr,dc)=crate::systems::deploy::rotate(0,1,dir);cell.row+=dr;cell.col+=dc;if cell.row<0||cell.col<0||cell.row>=self.level.height||cell.col>=self.level.width{break;}
            let code=(cell.row,cell.col,dr,dc);if !visited.insert(code){break;}cells.insert((cell.row,cell.col));
            if let Some(a)=self.live_ops.iter().copied().find(|&a|a!=o&&self.world.alive[a as usize]&&self.target_side_matches(o,a,1)&&World::cell_of(self.world.pos[a as usize])==cell){if let Some(a)=self.world.op[a as usize].as_ref(){dir=a.range_dir;}}
        }
        self.live_hostiles().iter().copied().filter(|&t|self.world.alive[t as usize]&&self.target_side_matches(o,t,2)&&self.world.abnormal[t as usize]&buff::ABN_TARGET_FREE_SET==0&&{let c=World::cell_of(self.world.pos[t as usize]);cells.contains(&(c.row,c.col))}).collect()
    }
    pub(super) fn other_special_tick(&mut self,o:Uid,p:&Plan){
        self.other_special_sync(o,p);
        if self.other_ak_attack_runtime.states[&o].early_finish_frame.is_some_and(|frame| self.frame >= frame) {
            if self.other_ak_attack_runtime.early_finish_sent.insert(o) {
                self.env_skill_event(o, false);
            }
            return;
        }
        if p.kind==Kind::HalfExtra{
            if self.play_time>=self.other_ak_attack_runtime.states[&o].next{
                if let Some(t)=self.other_special_targets(o,false).into_iter().find(|t|self.world.hp[*t as usize]<self.world.stats[*t as usize].max_hp.mul(p.v("hp_ratio"))&&!self.other_ak_attack_runtime.states[&o].seen.contains(t)){
                    // Text only says a short spacing: one normal logical tick
                    // separates different enemies; this is not observation fit.
                    let s=self.other_ak_attack_runtime.states.get_mut(&o).unwrap();s.seen.insert(t);s.next=self.play_time+self.dt;
                    self.deal_damage(o,t,self.world.stats[o as usize].atk.mul(p.v("atk_scale_s2_extra")),DamageType::Physical,Fp::ZERO,Fp::ZERO);
                }
            }
        }
        if p.kind==Kind::Flame&&self.play_time>=self.other_ak_attack_runtime.states[&o].loss{
            self.other_ak_attack_runtime.states.get_mut(&o).unwrap().loss+=Fp::ONE;
            self.active_attack_hp_loss(o,self.world.stats[o as usize].max_hp.mul(p.v("hp_ratio")));
            // [STUB ChannelingMeleeAttack] HP loss can synchronously finish
            // the owner and this channel. A finished channel has no pulse
            // later in that same update; never retain/read the removed state.
            if !self.other_ak_attack_runtime.states.contains_key(&o){return;}
        }
        if !matches!(p.kind,Kind::Water|Kind::TargetDot|Kind::Flame|Kind::Saw|Kind::RampSaw|Kind::Beam)||self.play_time<self.other_ak_attack_runtime.states[&o].next{return;}
        self.other_ak_attack_runtime.states.get_mut(&o).unwrap().next+=p.interval;
        let ts=match p.kind{Kind::Beam=>self.other_beam_targets(o),Kind::TargetDot=>self.other_ak_attack_runtime.states[&o].targets.clone(),_=>self.other_special_targets(o,true)};
        for t in ts{if !self.world.alive[t as usize]{continue;}if matches!(p.kind,Kind::Saw|Kind::RampSaw)&&!self.other_special_front(o,t){continue;}
            let amount=if p.kind==Kind::Water{p.v("damage_value")}else if matches!(p.kind,Kind::Saw|Kind::RampSaw){self.world.stats[o as usize].atk}else{self.world.stats[o as usize].atk.mul(p.v("atk_scale"))};
            if p.kind==Kind::Flame{self.literal_cc_modifier(o,t,"literal_flame_res",Some(Fp::ONE),vec![(Attr::MagicResistance,FormulaItem::Addition,p.v("magic_resistance"))]);}
            if p.attachment_hits{self.equipment_native_ability_hit(o,t);}
            self.deal_damage(o,t,amount,if matches!(p.kind,Kind::Saw|Kind::RampSaw){DamageType::Physical}else{DamageType::Magical},Fp::ZERO,Fp::ZERO);
        }
    }
    pub(crate) fn tick_other_special_zones(&mut self){let zones=std::mem::take(&mut self.other_ak_attack_runtime.zones);for mut z in zones{
        if self.play_time>=z.end{continue;}if self.play_time>=z.next{z.next+=Fp::ONE;
            for t in self.live_hostiles(){if !self.world.alive[t as usize]||!self.target_side_matches(z.owner,t,2)||self.changeable_motion_mode(t)==1||self.world.abnormal[t as usize]&buff::ABN_TARGET_FREE_SET!=0{continue;}
                let a=World::cell_of(z.centre);let b=World::cell_of(self.world.pos[t as usize]);let within=if z.cross{(a.row-b.row).abs()+(a.col-b.col).abs()<=1}else{crate::route::distance(z.centre,self.world.pos[t as usize])<=Fp::ONE};
                // The prose omits burning-ground radius: use the target tile
                // plus its four neighbors, matching a one-tile ground field.
                if within{self.deal_damage(z.owner,t,z.atk.mul(z.scale),DamageType::Magical,Fp::ZERO,Fp::ZERO);if z.element>Fp::ZERO{self.element_add(z.owner,t,3,z.atk.mul(z.element),z.element);}}
            }
        }self.other_ak_attack_runtime.zones.push(z);
    }}
    pub(super) fn other_special_attack(&mut self,o:Uid,p:&Plan)->bool{
        if matches!(p.kind,Kind::Reflect|Kind::Counter|Kind::TargetBurn|Kind::TargetDot|Kind::Flame|Kind::Saw|Kind::RampSaw|Kind::Beam|Kind::Cost){return true;}
        if !self.normal_attack_ready(o,false,false){return true;}
        let mut ts=self.other_special_targets(o,false);
        if p.kind==Kind::Water{ts.retain(|&t|self.world.blocked_by[t as usize].is_some());}
        if p.kind==Kind::Freeze{ts.sort_by_key(|&t|self.world.abnormal[t as usize]&buff::ABN_FROZEN!=0);}
        let cap=match p.kind{Kind::LowHpScale=>usize::MAX,Kind::HalfExtra=>p.v("attack@max_target_s2").floor_int() as usize,Kind::Freeze=>p.v("max_target").floor_int() as usize,_=>1};
        if ts.is_empty(){return true;}let first=ts[0];let dtype=if matches!(p.kind,Kind::Water|Kind::Freeze|Kind::LowHpScale|Kind::AllyBlocked){DamageType::Magical}else{self.world.attack[o as usize].unwrap().damage_type};
        if p.kind==Kind::Heavy{
            for n in 0..p.packets{let t=if p.random{self.rng_rolls+=1;ts[(self.rng.next_f64()*ts.len() as f64) as usize]}else{first};let heavy=n==0||p.packets==8&&n==4;let scale=p.v(if heavy{"attack@atk_scale_heavy"}else{"attack@atk_scale_light"});
                // A larger splash is specified without geometry. Use one tile
                // for light attacks and 1.5 tiles for the S1 heavy projectile.
                let radius=if heavy&&p.packets==3{Fp::from_data(1.5)}else{Fp::ONE};let centre=self.world.pos[t as usize];
                for e in self.live_hostiles(){if self.world.alive[e as usize]&&self.target_side_matches(o,e,2)&&self.world.abnormal[e as usize]&buff::ABN_TARGET_FREE_SET==0&&crate::route::distance(centre,self.world.pos[e as usize])<=radius{self.active_attack_deliver(o,e,1,scale,dtype,n==0);}}
            }
        }else{ts.truncate(cap);for t in ts{self.active_attack_deliver(o,t,1,Fp::ONE,dtype,true);}}
        if p.kind==Kind::AllyBlocked{let a=World::cell_of(self.world.pos[o as usize]);for t in self.live_hostiles(){let valid=self.world.blocked_by[t as usize].is_some_and(|b|{let c=World::cell_of(self.world.pos[b as usize]);b!=o&&self.target_side_matches(o,b,1)&&(a.row-c.row).abs()<=1&&(a.col-c.col).abs()<=1});if self.world.alive[t as usize]&&valid{self.deal_damage(o,t,self.world.stats[o as usize].atk.mul(p.v("atk_scale")),DamageType::Magical,Fp::ZERO,Fp::ZERO);}}}
        if p.kind==Kind::AttackBurn{let centre=self.world.pos[first as usize];if let Some(z)=self.other_ak_attack_runtime.zones.iter_mut().find(|z|z.owner==o&&z.cross&&z.centre==centre){z.end=self.play_time+p.v("projectile_life_time");}else{self.other_ak_attack_runtime.zones.push(Zone{owner:o,centre,end:self.play_time+p.v("projectile_life_time"),next:self.play_time+Fp::ONE,atk:self.world.stats[o as usize].atk,scale:p.v("burn.atk_scale"),element:Fp::ZERO,cross:true});}}
        self.world.op_cast[o as usize]=None;self.world.op_state[o as usize]=crate::systems::combat::OP_IDLE;self.world.attack[o as usize].as_mut().unwrap().timer.next();true
    }
    pub(crate) fn other_special_damage_scale(&self,src:Option<Uid>,t:Uid,dtype:DamageType)->Fp{
        let mut factor=Fp::ONE;
        for &o in &self.live_ops{if !self.world.alive[o as usize]||!self.target_side_matches(o,t,2)||!self.multi_target_in_range(o,t){continue;}
            if let Some(p)=self.other_special_plan(o).filter(|p|p.kind==Kind::Freeze){let flags=self.world.abnormal[t as usize];if flags&buff::ABN_FROZEN!=0{factor=factor.max(p.talent["damage_scale_freeze"]);}else if flags&buff::ABN_COLD!=0{factor=factor.max(p.talent["damage_scale_cold"]);}}
        }
        if let Some(p)=src.and_then(|s|self.other_special_live(s)){if p.kind==Kind::LowHpScale&&dtype==DamageType::Magical&&self.world.hp[t as usize]<self.world.stats[t as usize].max_hp.mul(p.v("hp_ratio")){factor=factor.mul(p.v("damage_scale"));}}
        factor
    }
    pub(crate) fn other_special_normal_hit(&mut self,src:Option<Uid>,t:Uid,attack:bool){
        if !attack||!self.world.alive[t as usize]{return;}let Some(o)=src else{return;};
        if let Some(p)=self.other_special_plan(o).filter(|p|p.kind==Kind::Freeze){if self.target_side_matches(o,t,2){self.literal_cc_status(o,t,"cold",p.talent["cold"]);}}
    }
    pub(crate) fn other_special_evade(&mut self,t:Uid,dtype:DamageType)->bool{
        let Some(p)=self.other_special_live(t).filter(|p|p.kind==Kind::Counter&&dtype==DamageType::Physical)else{return false;};
        self.rng_rolls+=1;if self.rng.next_f64()>=p.v("jaksel_skill_2[evade].prob").to_f64(){return false;}
        true
    }
    pub(crate) fn other_special_evaded(&mut self,t:Uid){
        let Some(p)=self.other_special_live(t).filter(|p|p.kind==Kind::Counter)else{return;};
        if self.play_time>=self.other_ak_attack_runtime.states[&t].counter{if let Some(e)=self.other_special_targets(t,false).first().copied(){let period=self.world.attack[t as usize].unwrap().timer.period.mul(p.v("base_attack_time"));self.other_ak_attack_runtime.states.get_mut(&t).unwrap().counter=self.play_time+period;self.active_attack_deliver(t,e,1,p.v("attack@atk_scale"),DamageType::Physical,true);}}
    }
    pub(crate) fn other_special_received_attack(&mut self,src:Option<Uid>,t:Uid,attack:bool){if !attack{return;}let Some(src)=src.filter(|&s|s!=t&&self.world.alive[s as usize]&&self.target_side_matches(t,s,2))else{return;};let Some(p)=self.other_special_live(t).filter(|p|p.kind==Kind::Reflect)else{return;};self.deal_damage(t,src,self.world.stats[t as usize].def.mul(p.v("atk_scale")),DamageType::Physical,Fp::ZERO,Fp::ZERO);}
    pub(super) fn other_special_finish(&mut self,o:Uid,p:&Plan,why:&str){let Some(mut s)=self.other_ak_attack_runtime.states.remove(&o)else{return;};
        if p.kind==Kind::Cost&&why=="time_up"&&self.world.alive[o as usize]{let roll=self.rng.next_f64();self.rng_rolls+=1;let pre=self.cost;self.cost=(pre+p.cost_reward(roll).floor_int()).min(self.level.options.max_cost);self.emit_cost_change(Some(o),"literal_random_skill_cost",pre,self.cost);}
        if p.kind==Kind::Freeze{for t in self.other_special_targets(o,false){if self.world.abnormal[t as usize]&buff::ABN_FROZEN!=0{s.frozen.insert(t);}}for t in s.frozen{if !self.world.alive[t as usize]||self.world.abnormal[t as usize]&buff::ABN_FROZEN==0{continue;}if why=="time_up"{self.deal_damage(o,t,self.world.stats[o as usize].atk.mul(p.v("atk_scale")),DamageType::Magical,Fp::ZERO,Fp::ZERO);}for b in self.buffs.by_owner[t as usize].clone(){if self.buffs.spec_of(b).abnormal&buff::ABN_FROZEN!=0{self.remove_buff(b,"literal_freeze_end");}}}}
        for b in s.held.into_values(){if !self.buffs.insts[b as usize].finished{self.remove_buff(b,"literal_channel_end");}}
    }
    pub(super) fn take_channel_finish_event(&mut self, owner: Uid) -> bool {
        self.other_ak_attack_runtime.armed_finishes.remove(&owner);
        self.other_ak_attack_runtime.early_finish_sent.remove(&owner)
    }
}

#[cfg(all(test, feature = "repo-tests"))]
#[path="../../../ak_game/tests/support/text_channel_lifecycle.rs"]
mod tests;
