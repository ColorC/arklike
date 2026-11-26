//! [STUB SandboxCheckHasFoodBuff/CreateBuffInCircleRange/UpdateAttackMaxTarget]
//! Food is an actual attribute buff. Attraction follows a real walkable route.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{BuffSpec,SourceKind},data::{Cell,DamageType},equipment_talent_hosts::Kind as H,equipment_trait_hosts::Effect,event::Sink,fp::Fp,module_runtime_wave54_sandbox::Kind as K,world::{Uid,World}};
use std::collections::{BTreeMap,BTreeSet,VecDeque};
#[derive(Default)]pub(super) struct Runtime{foods:BTreeMap<Uid,u32>,food_boards:BTreeMap<usize,Vec<(Attr,FormulaItem,Fp)>>,held:BTreeMap<Uid,(u32,Vec<(Attr,FormulaItem,Fp)>)>,active:BTreeSet<Uid>,attract:BTreeMap<Uid,Attract>}
struct Attract{owner:Uid,path:VecDeque<Cell>}
impl<S:Sink> Battle<S>{
 fn sandbox54_module(&self,o:Uid)->Option<(bool,Fp,Fp,Fp)>{let ti=self.world.op.get(o as usize)?.as_ref()?.template as usize;self.ops[ti].equipment_trait_hosts.iter().find_map(|e|match e{Effect::Wave54Sandbox(K::Module{enabled,radius,block,fragile})=>Some((*enabled,*radius,*block,*fragile)),_=>None})}
 fn sandbox54_running(&self,o:Uid)->bool{self.world.alive[o as usize]&&!self.world.disappeared[o as usize]&&(self.skill_state(o).is_some_and(|s|s.active.is_some())||self.literal_passive_window(o))}
 pub(crate) fn sandbox54_food_allows_sp(&self,o:Uid)->bool{self.sandbox54_module(o).is_some_and(|(on,_,_,_)|on)&&self.equipment_talent_hosts_runtime.sandbox54.foods.get(&o).is_some_and(|&b|!self.buffs.insts[b as usize].finished)}
 /// Apply a supplied `char_attribute_mul` food rune board. These are full
 /// table multipliers (1.08 means +8%), retained across this battle's deployments.
 /// Other rune families must enter through their own real food producer.
 pub fn consume_module_food(&mut self,o:Uid,food_bb:&BTreeMap<String,Fp>)->Result<(),String>{
  if self.game_tag!="sandbox"{return Err("food module input requires sandbox mode".into());}
  if !self.world.alive.get(o as usize).copied().unwrap_or(false)||self.world.unit_meta[o as usize].token_host.is_some(){return Err("food recipient must be a live operator".into());}
  if food_bb.is_empty(){return Err("food attribute board is empty".into());}
  let mut mods=Vec::new();for(k,&v)in food_bb{let attr=match k.as_str(){"max_hp"=>Attr::MaxHp,"atk"=>Attr::Atk,"def"=>Attr::Def,_=>return Err(format!("food rune attribute {k} unsupported"))};if v<=Fp::ZERO{return Err(format!("food multiplier {k} must be positive"));}mods.push((attr,FormulaItem::FinalScaler,v));}
  let ti=self.world.op[o as usize].as_ref().ok_or("food recipient operator template missing")?.template as usize;
  if let Some(old)=self.equipment_talent_hosts_runtime.sandbox54.foods.remove(&o){self.remove_buff(old,"sandbox_food_replaced");}
  let id=self.buffs.register(BuffSpec::simple("sandbox_real_food",SourceKind::Rune,None,mods.clone()));
  let buff=self.add_buff(id,o,Some(o)).ok_or("food attribute buff rejected")?;self.equipment_talent_hosts_runtime.sandbox54.foods.insert(o,buff);self.equipment_talent_hosts_runtime.sandbox54.food_boards.insert(ti,mods);self.sandbox54_tick();Ok(())
 }
 pub(crate) fn sandbox54_born(&mut self,o:Uid){
  if self.world.unit_meta[o as usize].token_host.is_some(){return;}let Some(ti)=self.world.op[o as usize].as_ref().map(|p|p.template as usize)else{return;};let Some(mods)=self.equipment_talent_hosts_runtime.sandbox54.food_boards.get(&ti).cloned()else{return;};
  let id=self.buffs.register(BuffSpec::simple("sandbox_real_food",SourceKind::Rune,None,mods));if let Some(b)=self.add_buff(id,o,Some(o)){self.equipment_talent_hosts_runtime.sandbox54.foods.insert(o,b);}
 }
 pub(crate) fn sandbox54_host_tick(&mut self,ti:usize,i:usize,o:Option<Uid>,k:&K,wanted:&mut BTreeSet<(usize,usize,Uid,u8)>){
  let Some(o)=o else{return;};if let K::BlockSp{value}=k{let blocked=self.world.blocker[o as usize].is_some_and(|b|b.used>0);self.equipment_host_mod((ti,i,o,0),Some(o),if blocked{vec![(Attr::SpRecoveryPerSec,FormulaItem::Addition,*value)]}else{vec![]},wanted);}
 }
 pub(crate) fn sandbox54_tick(&mut self){
  if !self.ops.iter().any(|t|t.equipment_trait_hosts.iter().any(|e|matches!(e,Effect::Wave54Sandbox(_)))){return;}
  let mut wanted=BTreeSet::new();let mut active=BTreeSet::new();
  for o in self.live_ops.clone(){if !self.world.alive[o as usize]||self.world.disappeared[o as usize]{continue;}let Some((enabled,radius,block,_))=self.sandbox54_module(o)else{continue;};if !enabled{continue;}
   let running=self.sandbox54_running(o);let mut mods=Vec::new();
   if running&&block>Fp::ZERO{mods.push((Attr::BlockCnt,FormulaItem::Addition,block));}
   if !mods.is_empty(){wanted.insert(o);let old=self.equipment_talent_hosts_runtime.sandbox54.held.get(&o);if !old.is_some_and(|(b,m)|!self.buffs.insts[*b as usize].finished&&*m==mods){if let Some((b,_))=self.equipment_talent_hosts_runtime.sandbox54.held.remove(&o){self.remove_buff(b,"sandbox_module_condition_changed");}let id=self.buffs.register(BuffSpec::simple("sandbox_module",SourceKind::Talent,None,mods.clone()));if let Some(b)=self.add_buff(id,o,Some(o)){self.equipment_talent_hosts_runtime.sandbox54.held.insert(o,(b,mods));}}}
   if running{active.insert(o);if !self.equipment_talent_hosts_runtime.sandbox54.active.contains(&o){let goal=World::cell_of(self.world.pos[o as usize]);for t in self.live_hostiles(){if !self.world.alive[t as usize]||self.world.disappeared[t as usize]||crate::route::distance(self.world.pos[o as usize],self.world.pos[t as usize])>radius{continue;}let from=World::cell_of(self.world.pos[t as usize]);match crate::route::module_target_path(&self.level,from,goal,self.changeable_motion_mode(t),true){Ok(Some(path))=>{self.equipment_talent_hosts_runtime.sandbox54.attract.insert(t,Attract{owner:o,path:path.into()});},Ok(None)=>{},Err(e)=>self.refuse(crate::backend::Mech::Component,e)}}}}
  }
  let stale=self.equipment_talent_hosts_runtime.sandbox54.held.keys().copied().filter(|o|!wanted.contains(o)).collect::<Vec<_>>();for o in stale{let(b,_)=self.equipment_talent_hosts_runtime.sandbox54.held.remove(&o).unwrap();self.remove_buff(b,"sandbox_module_condition_off");}
  self.equipment_talent_hosts_runtime.sandbox54.attract.retain(|&t,a|self.world.alive[t as usize]&&active.contains(&a.owner));self.equipment_talent_hosts_runtime.sandbox54.active=active;
 }
 pub(crate) fn sandbox54_fragile(&self,t:Uid,dtype:DamageType)->Fp{if dtype!=DamageType::Physical{return Fp::ONE;}self.world.blocked_by[t as usize].and_then(|o|self.sandbox54_module(o)).filter(|(on,_,_,_)|*on).map_or(Fp::ONE,|(_,_,_,v)|v)}
 pub(crate) fn sandbox54_all_blocked(&self,o:Uid)->bool{self.sandbox54_running(o)&&self.sandbox54_module(o).is_some_and(|(on,_,block,_)|on&&block>Fp::ZERO)}
 pub(crate) fn sandbox54_attack_targets(&self,o:Uid,targets:&mut Vec<Uid>){if !self.sandbox54_all_blocked(o){return;}for &t in &self.live_hostiles(){if self.world.alive[t as usize]&&!self.world.disappeared[t as usize]&&self.world.blocked_by[t as usize]==Some(o)&&!targets.contains(&t){targets.push(t);}}}
 /// The literal attract host holds this enemy (Entity.isAttracted).
 pub(crate) fn sandbox54_attracting(&self,t:Uid)->bool{self.equipment_talent_hosts_runtime.sandbox54.attract.get(&t).is_some_and(|a|self.sandbox54_running(a.owner))}
 pub(crate) fn sandbox54_attract_move(&mut self,t:Uid)->bool{
  let Some(a)=self.equipment_talent_hosts_runtime.sandbox54.attract.get(&t)else{return false;};if !self.sandbox54_running(a.owner){return false;}let u=t as usize;
  if self.world.blocked_by[u].is_some()||self.world.abnormal[u]&(crate::buff::ABN_STUNNED|crate::buff::ABN_FROZEN|crate::buff::ABN_UNMOVABLE_ANY)!=0{return false;}
  let Some(&next)=a.path.front()else{return true;};let pos=self.world.pos[u];let dest=crate::route::centre(next);let distance=crate::route::distance(pos,dest);let step=self.world.attrs[u].get(Attr::MoveSpeed).mul(self.level.options.move_multiplier).mul(self.dt).min(distance);
  if distance>Fp::ZERO{let k=step.div(distance);self.world.pos[u]=(pos.0+(dest.0-pos.0).mul(k),pos.1+(dest.1-pos.1).mul(k));self.update_enemy_current_tile(t,false);self.tile_sync_unit(t);}
  if step>=distance{self.equipment_talent_hosts_runtime.sandbox54.attract.get_mut(&t).unwrap().path.pop_front();}true
 }
 pub(crate) fn sandbox54_finish(&mut self,o:Uid){if let Some(b)=self.equipment_talent_hosts_runtime.sandbox54.foods.remove(&o){self.remove_buff(b,"sandbox_food_recipient_departed");}if let Some((b,_))=self.equipment_talent_hosts_runtime.sandbox54.held.remove(&o){self.remove_buff(b,"sandbox_module_owner_departed");}self.equipment_talent_hosts_runtime.sandbox54.active.remove(&o);self.equipment_talent_hosts_runtime.sandbox54.attract.retain(|&t,a|t!=o&&a.owner!=o);}
}
