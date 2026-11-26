//! [STUB PassiveBuffAbility/GlobalAuraAbility/ON_UNIT_DIED]
//! Source-owned counters and ordinary additive/final attribute consumers.
use crate::{attributes::{Attr,FormulaItem as F},battle::Battle,data::DamageType,equipment_talent_hosts::Kind as H,equipment_wave48_c::Kind as K,event::{Side,Sink},fp::Fp,world::{Uid,World}};
use std::collections::{BTreeMap,BTreeSet};

#[derive(Default)]
pub(super) struct Runtime {
    initialized:BTreeSet<Uid>,
    token_paid:BTreeSet<usize>,
    known:BTreeMap<(Uid,usize),BTreeSet<String>>,
    stacks:BTreeMap<(Uid,usize),u32>,
    expiry:BTreeMap<(Uid,usize),Fp>,
    stolen:BTreeMap<(Uid,usize,Uid),(Fp,Fp)>,
    token_hurt:BTreeMap<Uid,Fp>,
    token_next:BTreeMap<Uid,Fp>,
    heal_chains:BTreeMap<Uid,Vec<Uid>>,
    normal_heals:BTreeMap<Uid,u32>,
    trait_buffs:BTreeMap<Uid,(u32,Fp)>,
}
impl<S:Sink> Battle<S>{
    pub(crate) fn equipment_wave48_c_trait_tick(&mut self){
        let mut wanted=BTreeSet::new();
        for o in self.live_ops.clone(){if !self.world.alive[o as usize]{continue;}
            let n=self.live_hostiles().iter().copied().filter(|&t|self.world.alive[t as usize]&&!self.world.disappeared[t as usize]&&self.equipment_host_contains(o,t,false)).count();
            let speed=self.equipment_trait_effects(o).iter().filter_map(|e|match e{crate::equipment_trait_hosts::Effect::Wave48C(crate::equipment_wave48_c::Trait::CrowdSpeed{count,speed})if n>=*count=>Some(*speed),_=>None}).max();
            let Some(speed)=speed else{continue;};wanted.insert(o);
            if self.equipment_talent_hosts_runtime.wave48_c.trait_buffs.get(&o).is_some_and(|(b,old)|*old==speed&&!self.buffs.insts[*b as usize].finished){continue;}
            if let Some((b,_))=self.equipment_talent_hosts_runtime.wave48_c.trait_buffs.remove(&o){self.remove_buff(b,"module_crowd_speed_update");}
            let spec=self.buffs.register(crate::buff::BuffSpec::simple("module_crowd_speed",crate::buff::SourceKind::Talent,None,vec![(Attr::AttackSpeed,F::Addition,speed)]));
            if let Some(b)=self.add_buff(spec,o,Some(o)){self.equipment_talent_hosts_runtime.wave48_c.trait_buffs.insert(o,(b,speed));}
        }
        let stale=self.equipment_talent_hosts_runtime.wave48_c.trait_buffs.keys().copied().filter(|o|!wanted.contains(o)).collect::<Vec<_>>();
        for o in stale{if let Some((b,_))=self.equipment_talent_hosts_runtime.wave48_c.trait_buffs.remove(&o){self.remove_buff(b,"module_crowd_speed_condition_off");}}
    }
    /// [STUB DeviceNetwork/TokenTargetValidator] Each real device's authored
    /// forward range is one tile. An intervening allied device relays its
    /// effect to that device's recipient. Cycles never manufacture a recipient.
    pub(crate) fn equipment_wave48_c_network_recipient(&self,token:Uid)->Option<Uid>{
        let owner=self.world.unit_meta[token as usize].token_host?;
        if !self.equipment_host_sources().iter().any(|(_,_,source,p)|*source==Some(owner)&&matches!(p.kind,H::Wave48C(K::DeviceNetwork))){return None;}
        let mut current=token;let mut seen=BTreeSet::new();
        while seen.insert(current){
            let op=self.world.op[current as usize].as_ref()?;
            let(dr,dc)=super::deploy::rotate(0,1,op.range_dir);
            let next=self.live_ops.iter().copied().find(|&t|self.world.alive[t as usize]&&self.world.side[t as usize]==self.world.side[token as usize]&&{let c=World::cell_of(self.world.pos[t as usize]);c.row==op.tile.row+dr&&c.col==op.tile.col+dc})?;
            if self.world.unit_meta[next as usize].actual_character&&self.world.unit_meta[next as usize].token_host.is_none(){return Some(next);}
            if self.world.unit_meta[next as usize].token_host!=Some(owner){return None;}
            current=next;
        }None
    }
    pub(crate) fn equipment_wave48_c_heal_targets(&mut self,o:Uid,targets:&mut Vec<Uid>){
        self.equipment_talent_hosts_runtime.wave48_c.heal_chains.remove(&o);
        let extra=self.equipment_host_sources().iter().filter_map(|(_,_,source,p)|if *source==Some(o){if let H::Wave48C(K::ReconstructChain{extra})=p.kind{Some(extra)}else{None}}else{None}).max().unwrap_or(0);
        if extra==0||!targets.iter().any(|&t|self.world.unit_meta[t as usize].token_host==Some(o)){return;}
        let Some(p)=self.support_trait(o).filter(|p|p.kind==crate::trait_support::Kind::Chain).cloned()else{return;};
        let cap=targets.len()+extra;
        while targets.len()<cap {
            let last=*targets.last().unwrap();let a=World::cell_of(self.world.pos[last as usize]);
            let next=self.live_ops.iter().copied().filter(|t|!targets.contains(t)&&self.world.alive[*t as usize]&&self.world.side[*t as usize]==self.world.side[o as usize]&&self.world.hp[*t as usize]<self.world.stats[*t as usize].max_hp&&self.support_heal_allowed(Some(o),*t)&&self.small_b_heal_allowed(Some(o),*t)&&{let b=World::cell_of(self.world.pos[*t as usize]);p.jump_grids.contains(&(b.row-a.row,b.col-a.col))}).min_by_key(|t|self.world.hp[*t as usize].div(self.world.stats[*t as usize].max_hp));
            let Some(t)=next else{break;};targets.push(t);
        }
        self.equipment_talent_hosts_runtime.wave48_c.heal_chains.insert(o,targets.clone());
    }
    pub(crate) fn equipment_wave48_c_chain_scale(&self,o:Uid,target:Uid,jump:usize,ratio:Fp)->Fp{
        let Some(chain)=self.equipment_talent_hosts_runtime.wave48_c.heal_chains.get(&o)else{return (0..jump).fold(Fp::ONE,|a,_|a.mul(ratio));};
        let Some(index)=chain.iter().position(|&t|t==target)else{return (0..jump).fold(Fp::ONE,|a,_|a.mul(ratio));};
        // The reconstruction itself receives its normal incoming scale;
        // its extra outgoing jump and the following jump do not attenuate.
        (1..=index).fold(Fp::ONE,|scale,n|if self.world.unit_meta[chain[n-1]as usize].token_host==Some(o)||n>=2&&self.world.unit_meta[chain[n-2]as usize].token_host==Some(o){scale}else{scale.mul(ratio)})
    }
    pub(crate) fn equipment_wave48_c_reconstruct_handles(&self,src:Option<Uid>,target:Uid)->bool{
        src.is_some_and(|o|self.world.unit_meta[target as usize].token_host==Some(o)&&self.equipment_talent_hosts_runtime.wave48_c.normal_heals.get(&o).is_some_and(|n|*n>0)&&self.equipment_host_sources().iter().any(|(_,_,source,p)|*source==Some(o)&&matches!(p.kind,H::Wave48C(K::ReconstructChain{..}))))
    }
    /// [STUB ChainHeal/HitBehaviour] Normal heal provenance survives real
    /// projectile arrival. Skill/direct heals still use the existing extra hop.
    pub(crate) fn equipment_wave48_c_normal_heal(&mut self,o:Uid,t:Uid,amount:Fp){
        *self.equipment_talent_hosts_runtime.wave48_c.normal_heals.entry(o).or_default()+=1;
        self.heal(o,t,amount);
        let n=self.equipment_talent_hosts_runtime.wave48_c.normal_heals.get_mut(&o).unwrap();*n-=1;
    }
    pub(crate) fn equipment_wave48_c_chain_end(&mut self,o:Uid){self.equipment_talent_hosts_runtime.wave48_c.heal_chains.remove(&o);}
    pub(crate) fn equipment_wave48_c_note_scale(&self,o:Uid,t:Uid)->Fp{
        let Some(op)=self.world.op[o as usize].as_ref()else{return Fp::ONE;};
        let Some(p)=self.trait_combat_plan(o).filter(|p|p.kind==crate::trait_combat::Kind::Lord)else{return Fp::ONE;};
        if self.world.blocked_by[t as usize]==Some(o)||self.ops[op.template as usize].split_skill_unscaled&&op.skill.is_some_and(|s|s.active.is_some()){Fp::ONE}else{p.scale}
    }
    pub(crate) fn equipment_wave48_c_token_cost_delta(&self,o:Uid)->i64{
        let Some(ti)=self.world.op[o as usize].as_ref().map(|op|op.template as usize)else{return 0;};
        if self.equipment_talent_hosts_runtime.wave48_c.token_paid.contains(&ti){return 0;}
        self.equipment_host_sources().iter().filter_map(|(_,_,source,p)|if *source==Some(o){if let H::Wave48C(K::FirstTokenDiscount{amount})=p.kind{Some(amount)}else{None}}else{None}).min().unwrap_or(0)
    }
    pub(crate) fn equipment_wave48_c_token_paid(&mut self,o:Uid){
        if let Some(ti)=self.world.op[o as usize].as_ref().map(|op|op.template as usize){self.equipment_talent_hosts_runtime.wave48_c.token_paid.insert(ti);}
    }
    pub(super) fn equipment_wave48_c_token_spawn(&mut self,t:Uid,k:&crate::equipment_wave48_c::Token){
        if matches!(k,crate::equipment_wave48_c::Token::UnlimitedLifetime){
            self.set_crowd_token_end(t,None);
        }
        if matches!(k,crate::equipment_wave48_c::Token::QuietBarrier{..}){self.equipment_talent_hosts_runtime.wave48_c.token_hurt.insert(t,self.play_time);}
    }
    pub(super) fn equipment_wave48_c_token_tick(&mut self,t:Uid,k:&crate::equipment_wave48_c::Token){
        let crate::equipment_wave48_c::Token::QuietBarrier{interval,cooldown,each,cap}=*k else{return;};
        let last=self.equipment_talent_hosts_runtime.wave48_c.token_hurt.get(&t).copied().unwrap_or(self.world.op[t as usize].as_ref().map_or(self.play_time,|op|op.deployed_at));
        // [STUB NoDamageTimeToggleChecker/PeriodicTimer] 假设：文字的
        // “5秒内未受到伤害后每秒获得”从冷却条件满足后开始累计一秒，
        // 因而第一层在第6秒，而非在第5秒预支首个每秒增量。
        let first=last+cooldown+interval;
        let at=self.equipment_talent_hosts_runtime.wave48_c.token_next.entry(t).or_insert(first);
        if self.play_time<last+cooldown{*at=first;return;}
        if self.play_time<*at{return;}*at+=interval;
        let hp=self.world.stats[t as usize].max_hp;
        // [STUB WholeBarrier] Regenerate the existing own Whole pool. A birth
        // barrier above this module's 20% cap is preserved, never reduced.
        if let Err(e)=self.small_b_whole_barrier_stack(t,hp.mul(each),hp.mul(cap)){
            self.refuse(crate::backend::Mech::CharPotentialTrustModule,e);
        }
    }
    pub(crate) fn equipment_wave48_c_hurt(&mut self,t:Uid,amount:Fp){
        if amount>Fp::ZERO&&self.module_token_effects(t).iter().any(|e|matches!(e,crate::equipment_token_hosts::Effect::Wave48C(crate::equipment_wave48_c::Token::QuietBarrier{..}))){self.equipment_talent_hosts_runtime.wave48_c.token_hurt.insert(t,self.play_time);}
    }
    pub(crate) fn equipment_wave48_c_attack_scale(&self,o:Uid,t:Uid)->Fp{
        let blocked=self.world.blocked_by[t as usize].is_some_and(|by|by==o||self.world.unit_meta[by as usize].token_host==Some(o));
        if !blocked{return Fp::ONE;}
        self.equipment_host_sources().iter().filter_map(|(_,_,source,p)|if *source==Some(o){if let H::Wave48C(K::TokenBlockedAttack{scale})=p.kind{Some(scale)}else{None}}else{None}).max().unwrap_or(Fp::ONE)
    }
    pub(super) fn equipment_wave48_c_tick(&mut self,ti:usize,i:usize,source:Option<Uid>,k:&K,wanted:&mut BTreeSet<(usize,usize,Uid,u8)>){
        let Some(o)=source else{return;};
        if let K::InitialLiberator{attack}=k{if self.equipment_talent_hosts_runtime.wave48_c.initialized.insert(o){self.support_liberator_init(o,*attack);}return;}
        let mods=match *k {
            K::DeviceNetwork=>{
                let p=self.ops[ti].skill.as_ref().and_then(|s|s.prefab.as_ref()).and_then(|p|p.other_lz_tokens.clone());
                if let Some(p)=p.filter(|p|p.kind==crate::prefab_other_lz_tokens::Kind::DeviceGuard){
                    let active=self.skill_state(o).is_some_and(|s|s.active.is_some());
                    let mut recipients=BTreeMap::<Uid,u32>::new();
                    for t in self.live_ops.iter().copied().filter(|&t|self.world.alive[t as usize]&&self.world.unit_meta[t as usize].token_host==Some(o)){
                        let Some(op)=self.world.op[t as usize].as_ref()else{continue;};let(dr,dc)=super::deploy::rotate(0,1,op.range_dir);
                        let forwards_device=self.live_ops.iter().copied().any(|q|q!=t&&self.world.alive[q as usize]&&self.world.unit_meta[q as usize].token_host==Some(o)&&{let c=World::cell_of(self.world.pos[q as usize]);c.row==op.tile.row+dr&&c.col==op.tile.col+dc});
                        if forwards_device{if let Some(a)=self.equipment_wave48_c_network_recipient(t){*recipients.entry(a).or_default()+=1;}}
                    }
                    for(a,n)in recipients{
                        // 假设：同类装置“共同提供效果”各贡献一次其原有
                        // 数值；直接装置由原Host提供，只补经另一装置中继者。
                        let n=Fp::from_int(n as i64);let mut mods=vec![(Attr::Def,F::Multiplier,if active{p.v("talent@def")}else{p.t("trait@def")}.mul(n))];
                        if active{mods.push((Attr::BlockCnt,F::Addition,n));}
                        self.equipment_host_mod((ti,i,a,3),Some(o),mods,wanted);
                    }
                }vec![]
            },
            K::SubstituteHp{value} if self.small_b_idle_no_attack(o)=>vec![(Attr::MaxHp,F::Multiplier,value)],
            K::DelayedAmmo{delay,attack,..} if self.world.op[o as usize].as_ref().is_some_and(|op|self.play_time-op.deployed_at>=delay)=>vec![(Attr::Atk,F::Multiplier,attack)],
            K::ElementStacks{attack,cap,threshold,speed}=>{
                let n=self.equipment_talent_hosts_runtime.wave48_c.stacks.get(&(o,i)).copied().unwrap_or(0).min(cap);
                let mut mods=vec![(Attr::Atk,F::Multiplier,attack.mul(Fp::from_int(n as i64)))];
                if n>=threshold{mods.push((Attr::AttackSpeed,F::Addition,speed));}mods
            },
            K::NearbyDeathAttack{attack,..} if self.equipment_talent_hosts_runtime.wave48_c.expiry.get(&(o,i)).is_some_and(|&until|self.play_time<until)=>vec![(Attr::Atk,F::Multiplier,attack)],
            K::Steal{..}=>{
                let stolen=self.equipment_talent_hosts_runtime.wave48_c.stolen.iter().filter(|((owner,index,_),_)|*owner==o&&*index==i).map(|(&(a,b,t),&v)|((a,b,t),v)).collect::<Vec<_>>();
                let mut attack=Fp::ZERO;let mut defense=Fp::ZERO;
                for ((_,_,t),(atk,def)) in stolen {
                    attack+=atk;defense+=def;
                    if self.world.alive[t as usize]{self.equipment_host_mod((ti,i,t,1),Some(o),vec![(Attr::Atk,F::Addition,-atk),(Attr::Def,F::Addition,-def)],wanted);}
                }
                vec![(Attr::Atk,F::Addition,attack),(Attr::Def,F::Addition,defense)]
            },
            _=>vec![],
        };
        self.equipment_host_mod((ti,i,o,0),Some(o),mods,wanted);
    }
    pub(crate) fn equipment_wave48_c_killed(&mut self,victim:Uid){
        if self.world.enemy[victim as usize].is_none(){return;}
        let at=World::cell_of(self.world.pos[victim as usize]);
        for(_,i,source,p)in self.equipment_host_sources(){let Some(o)=source else{continue;};
            match p.kind {
                H::Wave48C(K::NearbySpeciesPen{..})=>{
                    let from=World::cell_of(self.world.pos[o as usize]);
                    if (from.row-at.row).abs()+(from.col-at.col).abs()==1{
                        let Some(name)=self.world.enemy[victim as usize].and_then(|e|self.level.enemies.get(e.template as usize)).map(|e|e.name.clone()).filter(|s|!s.is_empty())else{self.refuse(crate::backend::Mech::OperatorTalent,"nearby-death same-name target has no authored enemy name".into());continue;};
                        self.equipment_talent_hosts_runtime.wave48_c.known.entry((o,i)).or_default().insert(name);
                    }
                },
                H::Wave48C(K::NearbyDeathAttack{attack,duration})=>{
                    let near=self.equipment_host_contains(o,victim,false)||self.live_ops.iter().copied().any(|token|self.world.alive[token as usize]&&self.world.unit_meta[token as usize].token_host==Some(o)&&self.module_token_effects(token).iter().any(|e|matches!(e,crate::equipment_token_hosts::Effect::Wave48C(crate::equipment_wave48_c::Token::SharedNearbyDeath{attack:a,duration:d}) if *a==attack&&*d==duration))&&self.equipment_host_contains(token,victim,false));
                    if near{self.equipment_talent_hosts_runtime.wave48_c.expiry.insert((o,i),self.play_time+duration);}
                },
                _=>{},
            }
        }
    }
    pub(crate) fn equipment_wave48_c_burst(&mut self,target:Uid,element:usize){
        if element!=4||self.world.enemy[target as usize].is_none(){return;}
        for(_,i,source,p)in self.equipment_host_sources(){let Some(o)=source else{continue;};
            if self.world.side[o as usize]==self.world.side[target as usize]{continue;}
            if let H::Wave48C(K::ElementStacks{cap,..})=p.kind{let n=self.equipment_talent_hosts_runtime.wave48_c.stacks.entry((o,i)).or_default();*n=(*n+1).min(cap);}
        }
    }
    pub(crate) fn equipment_wave48_c_normal_hit(&mut self,src:Option<Uid>,dst:Uid,normal:bool){
        let Some(o)=src.filter(|&s|normal&&self.world.enemy[dst as usize].is_some()&&self.world.side[s as usize]!=self.world.side[dst as usize])else{return;};
        for(_,i,source,p)in self.equipment_host_sources(){if source!=Some(o){continue;}
            let H::Wave48C(K::Steal{attack,attack_cap,defense,defense_cap})=p.kind else{continue;};
            let a=World::cell_of(self.world.pos[o as usize]);let b=World::cell_of(self.world.pos[dst as usize]);
            let n=Fp::from_int(if(a.row-b.row).abs()<=1&&(a.col-b.col).abs()<=1{2}else{1});
            let(used_atk,used_def)=self.equipment_talent_hosts_runtime.wave48_c.stolen.iter().filter(|((owner,index,_),_)|*owner==o&&*index==i).fold((Fp::ZERO,Fp::ZERO),|(a,b),(_,v)|(a+v.0,b+v.1));
            let atk=attack.mul(n).min((attack_cap-used_atk).max(Fp::ZERO));
            let def=defense.mul(n).min((defense_cap-used_def).max(Fp::ZERO));
            let v=self.equipment_talent_hosts_runtime.wave48_c.stolen.entry((o,i,dst)).or_default();v.0+=atk;v.1+=def;
        }
    }
    pub(crate) fn equipment_wave48_c_pen(&self,src:Uid,dst:Uid,dtype:DamageType)->Fp{
        if dtype!=DamageType::Physical{return Fp::ZERO;}
        self.equipment_host_sources().iter().filter_map(|(_,i,o,p)|{
            if *o!=Some(src){return None;}
            if let H::Wave48C(K::NearbySpeciesPen{ratio})=p.kind{
                if self.world.enemy[dst as usize].and_then(|e|self.level.enemies.get(e.template as usize)).is_some_and(|e|self.equipment_talent_hosts_runtime.wave48_c.known.get(&(src,*i)).is_some_and(|s|s.contains(&e.name))){return Some(ratio);}
            }None
        }).max().unwrap_or(Fp::ZERO)
    }
    pub(crate) fn equipment_wave48_c_ammo_bonus(&self,target:Uid)->u32{
        // Read for every live operator every frame (global_talent_sync_ammo);
        // equipment_host_sources clones every template's host plans, and only
        // a DelayedAmmo host among them can contribute.
        if !self.ops.iter().any(|t|t.equipment_talent_hosts.iter().any(|p|matches!(p.kind,H::Wave48C(K::DelayedAmmo{..})))){return 0;}
        self.equipment_host_sources().iter().filter_map(|(_,_,source,p)|{
            let o=(*source)?;
            let H::Wave48C(K::DelayedAmmo{delay,own,other,..})=p.kind else{return None;};
            if self.world.side[target as usize]!=Side::Ally||self.world.op[o as usize].as_ref().is_none_or(|op|self.play_time-op.deployed_at<delay){return None;}
            if o==target{Some(own)}else if p.members.contains(&self.world.unit_meta[target as usize].id){Some(other)}else{None}
        }).sum()
    }
}
