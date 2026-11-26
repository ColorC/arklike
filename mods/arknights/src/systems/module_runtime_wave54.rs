//! [STUB ON_ATTACK/ON_TAKE_DAMAGE/ON_UNIT_BORN] Ordinary literal module hooks.
use crate::{attributes::{Attr,FormulaItem as F},battle::Battle,data::DamageType,equipment_talent_hosts::Kind as Host,event::Sink,fp::Fp,module_runtime_wave54::Kind as K,world::Uid};
use std::collections::{BTreeMap,BTreeSet};
#[derive(Default)]
pub(super) struct Runtime {
    hurt:BTreeMap<Uid,Fp>,
    dots:BTreeMap<(Uid,Uid),Fp>,
    next_deploy:BTreeSet<Uid>,
    poison:BTreeMap<(Uid,Uid),(Fp,Fp)>,
    immortal:BTreeMap<Uid,Fp>,
    copied:BTreeMap<Uid,String>,
    recycled:BTreeMap<Uid,u32>,
    recycled_tokens:BTreeSet<Uid>,
    stolen:BTreeMap<(Uid,Uid),Fp>,
}
impl<S:Sink> Battle<S> {
    fn wave54_plans(&self)->Vec<(Uid,K)> { self.equipment_host_sources().into_iter().filter_map(|(_,_,o,p)|match (o,&p.kind){(Some(o),Host::Wave54(k))=>Some((o,k.clone())),_=>None}).collect() }
    pub(super) fn wave54_tick(&mut self,ti:usize,i:usize,source:Option<Uid>,k:&K,wanted:&mut BTreeSet<(usize,usize,Uid,u8)>) {
        let Some(o)=source else{return;};
        if matches!(k,K::Immortal{..})&&self.equipment_talent_hosts_runtime.wave54.immortal.get(&o).is_some_and(|&end|end<=self.play_time){self.withdraw_node(o,false,true,true);return;}
        let mods=match k {
            K::WolfSteal{..}=>vec![(Attr::Def,F::FinalAddition,self.wave54_stolen(o))],
            K::Immortal{speed,..} if self.equipment_talent_hosts_runtime.wave54.immortal.contains_key(&o)=>vec![(Attr::AttackSpeed,F::Addition,*speed)],
            K::BurstSp{value} if self.live_hostiles().iter().any(|&e|self.world.alive[e as usize]&&!self.world.disappeared[e as usize]&&self.equipment_host_contains(o,e,false)&&self.world.element[e as usize].until.iter().any(|&end|end>self.play_time))=>vec![(Attr::SpRecoveryPerSec,F::Addition,*value)],
            K::QuietAttack{value,delay} if self.play_time-self.equipment_talent_hosts_runtime.wave54.hurt.get(&o).copied().unwrap_or(self.world.op[o as usize].as_ref().unwrap().deployed_at)>=*delay=>vec![(Attr::Atk,F::Multiplier,*value)],
            K::BarrierAttack{value} if self.small_b_barrier(o)>Fp::ZERO=>vec![(Attr::Atk,F::Multiplier,*value)],
            _=>vec![],
        };
        self.equipment_host_mod((ti,i,o,0),Some(o),mods,wanted);
        if matches!(k,K::WolfSteal{..}) {
            for(t,value)in self.wave54_stolen_targets(o){if self.world.alive[t as usize]{self.equipment_host_mod((ti,i,t,1),Some(o),vec![(Attr::Def,F::FinalAddition,-value)],wanted);}}
        }
        if let K::Recycle{heal,cap,..}=k {
            let a=crate::world::World::cell_of(self.world.pos[o as usize]);
            let tokens=self.live_ops.iter().copied().filter(|&t|self.world.alive[t as usize]&&!self.world.disappeared[t as usize]&&self.world.unit_meta[t as usize].token_host==Some(o)).filter(|&t|{let b=crate::world::World::cell_of(self.world.pos[t as usize]);(a.row-b.row).abs()+(a.col-b.col).abs()==1}).collect::<Vec<_>>();
            for t in tokens{if !self.equipment_talent_hosts_runtime.wave54.recycled_tokens.insert(t){continue;}self.recycle_crowd_token(t);self.heal(o,o,self.world.stats[o as usize].max_hp.mul(*heal));let n=self.equipment_talent_hosts_runtime.wave54.recycled.entry(o).or_default();*n=(*n+1).min(*cap);}
        }
        if let K::NecrosisDot{scale,interval}=k {
            let targets=self.equipment_talent_hosts_runtime.wave54.dots.keys().copied().filter(|(s,_)|*s==o).collect::<Vec<_>>();
            for pair@(_,t) in targets {
                if !self.world.alive[t as usize]||self.world.disappeared[t as usize]||self.world.element[t as usize].until[4]<=self.play_time {self.equipment_talent_hosts_runtime.wave54.dots.remove(&pair);continue;}
                let next=self.equipment_talent_hosts_runtime.wave54.dots.get_mut(&pair).unwrap();
                if self.play_time>=*next {*next+=*interval;self.deal_buff_damage(o,t,self.world.stats[o as usize].atk.mul(*scale),DamageType::Elemental);}
            }
        }
        if let K::Poison{normal,ranged,burst,..}=k {
            let targets=self.equipment_talent_hosts_runtime.wave54.poison.keys().copied().filter(|(s,_)|*s==o).collect::<Vec<_>>();
            for pair@(_,t) in targets {
                if !self.world.alive[t as usize]||self.world.disappeared[t as usize]{self.equipment_talent_hosts_runtime.wave54.poison.remove(&pair);continue;}
                let (end,next)=self.equipment_talent_hosts_runtime.wave54.poison.get_mut(&pair).unwrap();
                if self.play_time>=*next&&*next<=*end {
                    *next+=Fp::ONE;
                    // The authored attack apply-way distinguishes ranged users.
                    let damage=if self.world.enemy[t as usize].is_some_and(|e|crate::talent_misc::checks_ranged_apply_way(e.apply_way)){*ranged}else{*normal};
                    let neural=self.world.element[t as usize].until[1]>self.play_time;
                    self.deal_buff_damage(o,t,if neural{damage.mul(*burst)}else{damage},if neural{DamageType::Elemental}else{DamageType::Magical});
                }else if self.play_time>*end{self.equipment_talent_hosts_runtime.wave54.poison.remove(&pair);}
            }
        }
    }
    pub(crate) fn wave54_spell(&mut self,o:Uid,targets:&[Uid]) {
        if targets.is_empty(){return;}
        for (s,k) in self.wave54_plans(){
            let K::RandomArts{chance,scale,count,slow}=k else{continue;};if s!=o{continue;}
            self.rng_rolls+=1;if self.rng.next_f64()>=chance{continue;}
            // Text gives distinct random recipients but no priority order.
            // Shuffle the ordinary legal target pool with the battle RNG.
            let mut pool=self.select_operator_targets(o,usize::MAX);
            for index in 0..count.min(pool.len()) {
                self.rng_rolls+=1;let j=index+((self.rng.next_f64()*(pool.len()-index)as f64)as usize).min(pool.len()-index-1);pool.swap(index,j);
                let t=pool[index];self.deal_buff_damage(o,t,self.world.stats[o as usize].atk.mul(scale),DamageType::Magical);self.literal_cc_status(o,t,"sluggish",slow);
            }
        }
    }
    pub(crate) fn wave54_damage(&mut self,src:Option<Uid>,dst:Uid,normal:bool,amount:Fp) {
        if amount>Fp::ZERO{self.equipment_talent_hosts_runtime.wave54.hurt.insert(dst,self.play_time);}
        if self.world.enemy[dst as usize].is_none(){return;}
        if let Some(o)=src{self.wave54_wolf_hit(o,dst,normal,amount);}
        if let Some(o)=src.filter(|&o|self.world.side[o as usize]!=self.world.side[dst as usize]) {
            for e in self.equipment_trait_effects(o){if let crate::equipment_trait_hosts::Effect::NeuralDamage{ratio}=e{if amount>Fp::ZERO{self.element_add(o,dst,1,amount.mul(ratio),ratio);}}}
        }
        if !normal{return;}
        for (o,k) in self.wave54_plans(){if src==Some(o){match k {
            K::Recycle{scale,..}=>{let n=self.equipment_talent_hosts_runtime.wave54.recycled.get(&o).copied().unwrap_or(0);if n>0{self.deal_buff_damage(o,dst,self.world.stats[o as usize].atk.mul(scale).mul(Fp::from_int(n as i64)),DamageType::Magical);}},
            K::NecrosisDot{interval,..}if self.world.element[dst as usize].until[4]>self.play_time=>{self.equipment_talent_hosts_runtime.wave54.dots.entry((o,dst)).or_insert(self.play_time+interval);},
            K::Poison{duration,..}=>{let next=self.equipment_talent_hosts_runtime.wave54.poison.get(&(o,dst)).map_or(self.play_time+Fp::ONE,|v|v.1);self.equipment_talent_hosts_runtime.wave54.poison.insert((o,dst),(self.play_time+duration,next));},
            _=>{},
        }}}
    }
    pub(crate) fn wave54_pen(&self,o:Uid,t:Uid,dtype:DamageType)->Fp {
        if dtype!=DamageType::Physical||self.world.blocked_by[t as usize]!=Some(o){return Fp::ZERO;}
        self.wave54_plans().into_iter().filter_map(|(s,k)|match k{K::BlockPen{ratio}if s==o=>Some(ratio),_=>None}).max().unwrap_or(Fp::ZERO)
    }
    pub(crate) fn wave54_hp_floor(&mut self,o:Uid,next:Fp)->Fp {
        if let Some(&end)=self.equipment_talent_hosts_runtime.wave54.immortal.get(&o){return if self.play_time<end{next.max(Fp::ONE)}else{next};}
        if next>Fp::ZERO{return next;}
        for(s,k)in self.wave54_plans(){if s==o{if let K::Immortal{duration,..}=k{self.equipment_talent_hosts_runtime.wave54.immortal.insert(o,self.play_time+duration);return Fp::ONE;}}}
        next
    }
    pub(crate) fn wave54_born(&mut self,o:Uid) {
        if !self.world.unit_meta[o as usize].actual_character{return;}
        for (s,k) in self.wave54_plans(){if s==o||self.equipment_talent_hosts_runtime.wave54.next_deploy.contains(&s){continue;}
            if let K::GroundRefund{cost}=k {
                self.equipment_talent_hosts_runtime.wave54.next_deploy.insert(s);
                let ti=self.world.op[o as usize].as_ref().unwrap().template as usize;
                if self.ops[ti].melee {let before=self.cost;self.cost=(self.cost+cost).min(self.max_cost_ceil);self.emit_cost_change(Some(o),"module_ground_refund",before,self.cost);}
            }
        }
        let id=self.world.unit_meta[o as usize].id.clone();
        for(_,_,source,p)in self.equipment_host_sources(){let Some(s)=source else{continue;};if let Host::Wave54(K::CopySp{born,..})=p.kind {
            if born>Fp::ZERO&&p.members.contains(&id)&&self.equipment_talent_hosts_runtime.wave54.copied.iter().any(|(&t,c)|c==&id&&self.world.alive[t as usize]&&self.world.unit_meta[t as usize].token_host==Some(s)){self.modify_entity_sp(o,born,true,"module_copied_card_born_sp");}
        }}
    }
    pub(crate) fn wave54_copied(&mut self,token:Uid,id:&str) {
        self.equipment_talent_hosts_runtime.wave54.copied.insert(token,id.into());
        let host=self.world.unit_meta[token as usize].token_host;
        for(_,_,source,p)in self.equipment_host_sources(){if source!=host{continue;}if let Host::Wave54(K::CopySp{copy,..})=p.kind{if copy>Fp::ZERO&&p.members.contains(id){self.modify_entity_sp(host.unwrap(),copy,true,"module_copy_sp");}}}
    }
    fn wave54_stolen(&self,o:Uid)->Fp{self.equipment_talent_hosts_runtime.wave54.stolen.iter().filter(|((s,_),_)|*s==o).map(|(_,v)|*v).fold(Fp::ZERO,|a,b|a+b)}
    fn wave54_stolen_targets(&self,o:Uid)->Vec<(Uid,Fp)>{self.equipment_talent_hosts_runtime.wave54.stolen.iter().filter_map(|(&(s,t),&v)|(s==o).then_some((t,v))).collect()}
    fn wave54_wolf_hit(&mut self,o:Uid,t:Uid,normal:bool,amount:Fp) {
        if amount<=Fp::ZERO{return;}
        let own=self.wave54_plans().into_iter().find_map(|(s,k)|match k{K::WolfSteal{each,cap}if s==o&&normal&&self.world.blocked_by[t as usize].is_some_and(|w|self.world.unit_meta[w as usize].token_host==Some(o))=>Some((each,cap)),_=>None});
        let token=self.module_token_effects(o).into_iter().find_map(|e|match e{crate::equipment_token_hosts::Effect::WolfSteal{each,cap}if self.world.blocked_by[t as usize]==Some(o)=>Some((each,cap)),_=>None});
        if let Some((each,cap))=own.or(token){let gain=each.min((cap-self.wave54_stolen(o)).max(Fp::ZERO));*self.equipment_talent_hosts_runtime.wave54.stolen.entry((o,t)).or_default()+=gain;}
    }
    pub(super) fn wave54_wolf_token_tick(&mut self,o:Uid,wanted:&mut BTreeSet<(Uid,Uid,&'static str)>) {
        self.module_token_hold((o,o,"module_wolf_stolen_def"),vec![(Attr::Def,F::FinalAddition,self.wave54_stolen(o))],wanted);
        for(t,value)in self.wave54_stolen_targets(o){if self.world.alive[t as usize]{self.module_token_hold((o,t,"module_wolf_target_def"),vec![(Attr::Def,F::FinalAddition,-value)],wanted);}}
    }
}
