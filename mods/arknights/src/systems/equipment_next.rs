//! [STUB CheckHasEnemyInRange/AdjacentAllyToggleChecker/ON_OWNER_POST_BORN]
use crate::{attributes::{Attr,FormulaItem as F},battle::Battle,buff::{BuffSpec,SourceKind},equipment_next::Kind,equipment_talent_hosts::{Kind as Host,Plan},event::Sink,fp::Fp,world::{Uid,World},data::DamageType};
use std::collections::{BTreeMap,BTreeSet};
#[derive(Default)]
pub(crate) struct Runtime{last_attack:BTreeMap<Uid,Fp>,kills:BTreeMap<(Uid,usize),u32>,hurt:BTreeMap<Uid,Fp>,next:BTreeMap<(Uid,usize),Fp>,rest:BTreeMap<Uid,u32>,shields:BTreeMap<Uid,u32>}
impl<S:Sink> Battle<S>{
 fn next_member(&self,t:Uid,p:&Plan)->bool{p.members.contains(&self.world.unit_meta[t as usize].id)||self.world.unit_meta[t as usize].filter_tags.contains(&p.tag)}
 fn next_enemy_in_range(&self,o:Uid,ground:bool)->bool{self.live_hostiles().iter().copied().any(|e|self.world.alive[e as usize]&&!self.world.disappeared[e as usize]&&self.world.side[e as usize]!=self.world.side[o as usize]&&(!ground||self.world.enemy[e as usize].is_some_and(|x|!x.flying))&&self.equipment_host_contains(o,e,false))}
 pub(super) fn equipment_next_tick(&mut self,ti:usize,i:usize,source:Option<Uid>,p:&Plan,k:&Kind,wanted:&mut BTreeSet<(usize,usize,Uid,u8)>){
  if let Kind::SniperSquad{atk}=k{
   let count=self.ops.iter().take(self.n_squad).filter(|x|x.profession=="SNIPER").count();
   if count>=2{for a in self.live_ops.clone(){if self.world.alive[a as usize]&&self.world.side[a as usize]==crate::event::Side::Ally&&self.world.op[a as usize].as_ref().is_some_and(|x|self.ops[x.template as usize].profession=="SNIPER"){self.equipment_host_mod((ti,i,a,0),source,vec![(Attr::Atk,F::Multiplier,*atk)],wanted);}}}return;
  }
  let Some(o)=source else{return;};let u=o as usize;let origin=World::cell_of(self.world.pos[u]);
  let mods=match *k{
   Kind::KillAttack{each,speed,cap}=>{let n=Fp::from_int(self.equipment_talent_hosts_runtime.next_hosts.kills.get(&(o,i)).copied().unwrap_or(0).min(cap)as i64);vec![(Attr::Atk,F::Multiplier,each.mul(n)),(Attr::AttackSpeed,F::Addition,speed.mul(n))]},
   Kind::SkillSpeed{idle,active}=>vec![(Attr::AttackSpeed,F::Addition,if self.skill_state(o).is_some_and(|s|s.active.is_some()){active}else{idle})],
   Kind::SkillMedicAura{hp,resist}=>{
    if self.skill_state(o).is_some_and(|s|s.active.is_some()){for a in self.live_ops.clone(){if self.world.alive[a as usize]&&self.world.side[a as usize]==self.world.side[u]&&self.world.op[a as usize].as_ref().is_some_and(|x|matches!(self.ops[x.template as usize].profession.as_str(),"MEDIC"|"SUPPORT")){self.equipment_host_mod((ti,i,a,0),Some(o),vec![(Attr::MaxHp,F::Multiplier,hp),(Attr::OneMinusStatusResistance,F::FinalScaler,resist)],wanted);}}}vec![]
   },
   Kind::EnemySp{value} if self.next_enemy_in_range(o,false)=>vec![(Attr::SpRecoveryPerSec,F::Addition,value)],
   Kind::GroundSpeed{value} if self.next_enemy_in_range(o,true)=>vec![(Attr::AttackSpeed,F::Addition,value)],
   Kind::QuietAttack{value,delay} if self.play_time-self.equipment_talent_hosts_runtime.next_hosts.hurt.get(&o).copied().unwrap_or(self.world.op[u].as_ref().unwrap().deployed_at)>=delay=>vec![(Attr::Atk,F::Multiplier,value)],
   Kind::EmptyCross{atk,sp} if !self.live_hostiles().iter().copied().any(|e|self.world.alive[e as usize]&&{let c=World::cell_of(self.world.pos[e as usize]);(c.row-origin.row).abs()+(c.col-origin.col).abs()<=1})=>vec![(Attr::Atk,F::Multiplier,atk),(Attr::SpRecoveryPerSec,F::Addition,sp)],
   Kind::LowSpRest{ratio,heal}=>{
    let rest=self.skill_state(o).is_some_and(|s|s.active.is_none()&&s.sp<=self.ops[ti].skill.as_ref().unwrap().sp_cost.mul(ratio));
    if rest {if self.equipment_talent_hosts_runtime.next_hosts.rest.get(&o).is_none_or(|&id|self.buffs.insts[id as usize].finished){let mut b=BuffSpec::simple("module_low_sp_rest",SourceKind::Talent,None,vec![]);b.abnormal=crate::buff::ABN_FORCE_DISARMED;b.native_abnormal_flags=Ok(1<<18);let id=self.buffs.register(b);if let Some(b)=self.add_buff(id,o,Some(o)){self.equipment_talent_hosts_runtime.next_hosts.rest.insert(o,b);}}vec![(Attr::HpRecoveryPerSecByMaxHpRatio,F::Addition,heal)]}
    else{if let Some(b)=self.equipment_talent_hosts_runtime.next_hosts.rest.remove(&o){self.remove_buff(b,"module_low_sp_rest_end");}vec![]}
   },
   Kind::AdjacentSp{interval,value}=>{
    let yes=self.live_ops.iter().copied().any(|a|a!=o&&self.world.alive[a as usize]&&self.world.unit_meta[a as usize].actual_character&&self.world.side[a as usize]==self.world.side[u]&&self.world.op[a as usize].as_ref().is_some_and(|x|self.ops[x.template as usize].melee)&&{let c=World::cell_of(self.world.pos[a as usize]);(c.row-origin.row).abs()<=1&&(c.col-origin.col).abs()<=1});
    let at=self.equipment_talent_hosts_runtime.next_hosts.next.entry((o,i)).or_insert(self.play_time+interval);if !yes{*at=self.play_time+interval;}else if *at<=self.play_time{*at+=interval;self.modify_entity_sp(o,value,false,"module_adjacent_sp");}vec![]
   },
   Kind::SeaGuard{regen,..}=>{for a in self.live_ops.clone(){if self.world.alive[a as usize]&&self.world.side[a as usize]==self.world.side[u]&&self.next_member(a,p){self.equipment_host_mod((ti,i,a,0),Some(o),vec![(Attr::HpRecoveryPerSecByMaxHpRatio,F::Addition,regen)],wanted);}}vec![]},
   _=>vec![],
  };
  self.equipment_host_mod((ti,i,o,1),Some(o),mods,wanted);
 }
 /// [STUB NoAttackTimeToggleChecker] Consume at the actual accepted spell;
 /// its ATK scale and status spec travel with the ordinary hit/projectile.
 pub(crate) fn equipment_next_prepare(&mut self,o:Uid)->(Fp,Vec<u32>){
  let plans=self.equipment_host_sources();let mut scale=Fp::ONE;let mut cc=vec![];let last=self.equipment_talent_hosts_runtime.next_hosts.last_attack.get(&o).copied().unwrap_or(self.world.op[o as usize].as_ref().unwrap().deployed_at);let mut found=false;
  for (_,_,source,p)in plans{if source!=Some(o){continue;}if let Host::Next(Kind::IdleStrike{delay,scale:value,stun})=p.kind{found=true;if self.play_time-last>=delay{scale=scale.mul(value);cc.push(self.cc_spec("stun",stun));}}}
  if found{self.equipment_talent_hosts_runtime.next_hosts.last_attack.insert(o,self.play_time);}(scale,cc)
 }
 pub(crate) fn equipment_next_killed(&mut self,victim:Uid,by:Option<Uid>){self.equipment_wave46_kill(victim,by);
  if self.world.enemy[victim as usize].is_none(){return;}
  for (_,i,source,p)in self.equipment_host_sources(){if source!=by||by.is_none(){continue;}if let Host::Next(Kind::KillAttack{cap,..})=p.kind{let n=self.equipment_talent_hosts_runtime.next_hosts.kills.entry((by.unwrap(),i)).or_default();*n=(*n+1).min(cap);}}
 }
 pub(crate) fn equipment_next_spell(&mut self,o:Uid,targets:&[Uid],healer:bool){
  if healer||targets.is_empty(){return;}
  for (_,_,source,p)in self.equipment_host_sources(){
   if let (Some(owner),Host::Next(Kind::DefensiveSp{normal,..}))=(source,&p.kind){if self.world.side[owner as usize]==self.world.side[o as usize]&&self.world.op[o as usize].as_ref().and_then(|x|self.ops[x.template as usize].skill.as_ref()).is_some_and(|s|s.sp_type==4){self.modify_entity_sp(o,*normal,false,"module_defensive_sp_on_attack");}}
   if source!=Some(o){continue;}let Host::Next(Kind::FrontHeal{normal,group})=p.kind else{continue;};let origin=World::cell_of(self.world.pos[o as usize]);let dir=self.world.op[o as usize].as_ref().unwrap().range_dir;let (dr,dc)=super::deploy::rotate(0,1,dir);
   for t in self.live_ops.clone(){if !self.world.alive[t as usize]||!self.world.unit_meta[t as usize].actual_character||self.world.side[t as usize]!=self.world.side[o as usize]{continue;}let c=World::cell_of(self.world.pos[t as usize]);let front=c.row==origin.row+dr&&c.col==origin.col+dc;let mut amount=if t==o||front{normal}else{Fp::ZERO};if self.next_member(t,&p){amount+=group;}if amount>Fp::ZERO{self.heal(o,t,amount.mul(Fp::from_int(targets.len()as i64)));}}
  }
 }
 pub(crate) fn equipment_next_damaged(&mut self,o:Uid,amount:Fp){self.equipment_wave48_c_hurt(o,amount);self.equipment_wave46_hurt(o,amount);if amount>Fp::ZERO{self.equipment_talent_hosts_runtime.next_hosts.hurt.insert(o,self.play_time);}}
 pub(crate) fn equipment_next_born(&mut self,o:Uid){self.equipment_wave46_born(o);
  if self.world.unit_meta[o as usize].actual_character {for (_,_,source,p)in self.equipment_host_sources(){if let (Some(owner),Host::Next(Kind::DefensiveSp{born,..}))=(source,&p.kind){if owner!=o&&self.world.side[owner as usize]==self.world.side[o as usize]&&self.next_member(o,&p){self.modify_entity_sp(owner,*born,false,"module_kazimierz_born_sp");}}}}
  let Some(ti)=self.world.op[o as usize].as_ref().map(|x|x.template as usize)else{return;};
  for p in self.ops[ti].equipment_talent_hosts.clone(){let Host::Next(k)=&p.kind else{continue;};match *k{
   Kind::BornRespawn{seconds}=>{for a in 0..self.n_squad{if self.cards[a].on_field.is_none()&&self.cards[a].ready_frame>self.frame&&p.members.contains(&self.ops[a].char_id){if let Err(why)=self.reduce_card_respawn(a,seconds){self.refuse(crate::backend::Mech::Component,why);}}}},
   Kind::BornBlockShield{extra}=>for a in self.live_ops.clone(){if self.world.alive[a as usize]&&self.world.side[a as usize]==self.world.side[o as usize]&&self.world.unit_meta[a as usize].actual_character&&self.world.op[a as usize].as_ref().is_some_and(|x|self.ops[x.template as usize].melee)&&self.world.attrs[a as usize].get(Attr::BlockCnt)>=Fp::from_int(3){let count=1+u32::from(extra&&self.next_member(a,&p));*self.equipment_talent_hosts_runtime.next_hosts.shields.entry(a).or_default()+=count;}},
   _=>{},
  }}
 }
 pub(crate) fn equipment_next_shield(&mut self,o:Uid,ty:DamageType)->bool{if ty!=DamageType::Physical{return false;}if let Some(n)=self.equipment_talent_hosts_runtime.next_hosts.shields.get_mut(&o){if *n>0{*n-=1;return true;}}false}
 /// [STUB filtertag_enhance] The module's full prose restricts the output
 /// multiplier to physical packets against the named enemy family.
 pub(crate) fn equipment_next_output(&self,src:Option<Uid>,dst:Uid,ty:DamageType)->Fp{
  if ty!=DamageType::Physical||self.world.enemy[dst as usize].is_none(){return Fp::ONE;}
  self.equipment_host_sources().into_iter().filter_map(|(_,_,o,p)|if o==src&&o.is_some()&&self.next_member(dst,&p){if let Host::Next(Kind::TaggedPhysical{scale})=p.kind{Some(scale)}else{None}}else{None}).fold(Fp::ONE,|a,b|a.mul(b))
 }
 pub(crate) fn equipment_next_taken(&self,src:Option<Uid>,dst:Uid,ty:DamageType)->Fp{
  if !matches!(ty,DamageType::Physical|DamageType::Magical)||!src.is_some_and(|s|self.world.side[s as usize]!=self.world.side[dst as usize]){return Fp::ONE;}
  self.equipment_host_sources().iter().filter_map(|(_,_,o,p)|if o.is_some()&&self.next_member(dst,p){if let Host::Next(Kind::SeaGuard{reduction,..})=p.kind{Some(Fp::ONE-reduction)}else{None}}else{None}).min().unwrap_or(Fp::ONE)
 }
 pub(crate) fn equipment_next_heal(&self,src:Option<Uid>,skip:bool)->Fp{
  let Some(o)=src.filter(|&o|!skip&&self.skill_state(o).is_some_and(|s|s.active.is_some()))else{return Fp::ONE;};
  self.equipment_host_sources().iter().filter_map(|(_,_,source,p)|if *source==Some(o){if let Host::Next(Kind::SkillHeal{scale})=p.kind{Some(scale)}else{None}}else{None}).fold(Fp::ONE,|a,b|a.mul(b))
 }
}
