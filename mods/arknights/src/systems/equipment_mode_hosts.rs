//! [STUB CheckGameMode/AuraAbility/DeckBuffTalent] Ordinary hosts for selected
//! special-mode module clauses. All plans have already passed the mode gate.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{self,BuffSpec,SourceKind},data::{DamageType,GameData},equipment_mode_hosts::Plan,event::Sink,fp::Fp,snapshot::Snapshot,world::{Uid,World}};
use std::collections::{BTreeMap,BTreeSet};

#[derive(Clone)]
struct Rain{source:Uid,marked:Uid,center:(Fp,Fp),atk:Fp,next:Fp,end:Fp,left:u32,interval:Fp,stun:Fp}
#[derive(Clone)]
struct Protected{source:Uid,end:Fp,next:Fp,base:Fp,extra:Fp,slow:Fp}
#[derive(Default)]
pub struct Runtime{
    pub(super) remaining:super::equipment_mode_remaining::Runtime,
    clocks:BTreeMap<(Uid,usize),Fp>,
    cold_since:BTreeMap<(Uid,Uid),Fp>,
    rains:Vec<Rain>,
    protected:BTreeMap<Uid,Protected>,
    used:BTreeSet<Uid>,
    doll_seen:BTreeSet<Uid>,
    shields:BTreeSet<Uid>,
    first:BTreeSet<(usize,Uid)>,
    deck_hosts:BTreeMap<usize,Uid>,
    started:BTreeSet<Uid>,
    pending_cold:Vec<(Uid,Uid,Fp,Fp)>,
    slow:BTreeMap<(Uid,Uid),u32>,
    groups:BTreeMap<String,BTreeSet<String>>,
    control_seen:BTreeMap<(Uid,usize,Uid),u8>,
    guard:bool,
}
impl<S:Sink> Battle<S>{
    pub(super) fn mode_plans(&self,o:Uid)->Vec<(usize,Plan)>{
        self.world.op.get(o as usize).and_then(Option::as_ref).and_then(|op|self.ops.get(op.template as usize))
            .map(|t|t.equipment_mode_plans.iter().cloned().enumerate().collect()).unwrap_or_default()
    }
    fn mode_owner(&self,o:Uid)->Uid{self.world.unit_meta[o as usize].token_host.unwrap_or(o)}
    fn mode_mass(&self,t:Uid)->i64{self.effective_enemy_mass(t)}
    fn mode_near(&self,a:Uid,b:Uid)->bool{
        let a=World::cell_of(self.world.pos[a as usize]);let b=World::cell_of(self.world.pos[b as usize]);
        (a.row-b.row).abs()<=1&&(a.col-b.col).abs()<=1
    }
    pub(crate) fn equipment_mode_init(&mut self,d:&GameData,_snap:&Snapshot){
        for(id,c)in d.character_table.as_object().into_iter().flat_map(|m|m.iter()){
            for tag in ["nationId","groupId","teamId"].iter().filter_map(|k|c[*k].as_str()){
                self.equipment_mode_runtime.groups.entry(tag.into()).or_default().insert(id.clone());
            }
        }
        // AssignGoldToBlackboard's source is the carried run's current ingots.
        // The snapshot seam preserves this input explicitly as `gold`; absence
        // stays unknown and refuses only the clause that actually reads it.
        if self.ops.iter().any(|o|o.equipment_mode_plans.iter().any(|p|matches!(p,Plan::MerchantGoldCap{..})))&&self.current_run_gold().is_none(){
            self.refuse(crate::backend::Mech::OperatorTalent,"AssignGoldToBlackboard: current run gold input missing".into());
        }
    }
    pub(crate) fn equipment_mode_output(&self,src:Option<Uid>,dst:Uid,dtype:DamageType)->Fp{
        let Some(src)=src else{return Fp::ONE;};let src=self.mode_owner(src);
        if !matches!(dtype,DamageType::Physical|DamageType::Magical){return Fp::ONE;}
        self.mode_plans(src).into_iter().fold(Fp::ONE,|v,(_,p)|v.mul(match p{
            Plan::TypedScale{output,..}=>output,
            Plan::HeavyPhysical{mass,scale}if dtype==DamageType::Physical&&self.mode_mass(dst)>=mass=>scale,
            _=>Fp::ONE,
        }))
    }
    pub(crate) fn equipment_mode_taken(&self,dst:Uid,dtype:DamageType)->Fp{
        if !matches!(dtype,DamageType::Physical|DamageType::Magical){return Fp::ONE;}
        self.mode_plans(self.mode_owner(dst)).into_iter().fold(Fp::ONE,|v,(_,p)|v.mul(match p{Plan::TypedScale{taken,..}=>taken,_=>Fp::ONE}))
    }
    pub(crate) fn equipment_mode_unavoidable(&self,src:Uid,dst:Uid,dtype:DamageType)->bool{
        dtype==DamageType::Physical&&self.mode_plans(src).into_iter().any(|(_,p)|matches!(p,Plan::HeavyPhysical{mass,..}if self.mode_mass(dst)>=mass))
    }
    pub(crate) fn equipment_mode_fragile(&self,dst:Uid,dtype:DamageType)->Fp{
        if !matches!(dtype,DamageType::Physical|DamageType::Magical){return Fp::ONE;}
        let flags=self.world.abnormal[dst as usize];if flags&(buff::ABN_COLD|buff::ABN_FROZEN)==0{return Fp::ONE;}
        let mut result=Fp::ONE;
        for source in self.live_ops.iter().copied().filter(|&o|self.world.alive[o as usize]){
            for (_,p) in self.mode_plans(source){
                if let Plan::ColdFragile{cold,frozen_multiplier,growth,cap}=p{
                    let age=self.equipment_mode_runtime.cold_since.get(&(source,dst)).map_or(Fp::ZERO,|t|self.play_time-*t);
                    // The readable template grows base_cold, then multiplies
                    // that entire bonus for frozen before applying `max`.
                    let bonus=cold-Fp::ONE+growth.mul(Fp::from_int(age.floor_int().max(0)));
                    let scale=Fp::ONE+bonus.mul(if flags&buff::ABN_FROZEN!=0{frozen_multiplier}else{Fp::ONE});
                    result=result.max(scale.min(cap));
                }
            }
        }
        result
    }
    pub(crate) fn equipment_mode_extra_targets(&self,owner:Uid,skill:bool,base:usize)->usize{
        self.mode_plans(owner).into_iter().fold(base,|n,(_,p)|match p{Plan::ExtraTargets{attack,skill:s}=>n.max(if skill{s}else{attack}),_=>n})
    }
    pub(crate) fn equipment_mode_extra_heal_targets(&self,owner:Uid,base:usize)->usize{
        self.mode_plans(owner).into_iter().fold(base,|n,(_,p)|match p{Plan::ExtraHealTargets{count}=>n.max(count),_=>n})
    }
    pub(crate) fn equipment_mode_card_cost_scale(&self,template:usize)->Fp{
        self.ops[template].equipment_mode_plans.iter().fold(Fp::ONE,|s,p|match p{Plan::CardCost{scale}=>s.mul(*scale),_=>s})
    }
    pub(crate) fn equipment_mode_merchant_payment(&self,owner:Uid,base:i64)->i64{
        self.mode_plans(owner).into_iter().fold(base,|v,(_,p)|match p{Plan::MerchantCost{scale,..}=>Fp::from_int(v).mul(scale).floor_int().max(0),_=>v})
    }
    pub(crate) fn equipment_mode_coin_capacity(&self,owner:Uid,base:u32)->u32{
        self.mode_plans(owner).into_iter().fold(base,|v,(_,p)|match p{Plan::MerchantCoins{capacity,..}=>v.saturating_add(capacity),_=>v})
    }
    /// The base coin/stack host still owns the counters. This changes its
    /// payment's extra coin count, stack increment and authored cap together.
    pub(crate) fn equipment_mode_coin_terms(&self,owner:Uid,base_stacks:u32,base_cap:u32)->Result<(u32,u32,u32),String>{
        let(mut stacks,mut cap,mut extra)=(base_stacks,base_cap,0);
        for (_,p)in self.mode_plans(owner){match p{
            Plan::MerchantCoins{stacks:s,extra:e,..}=>{stacks=s;extra=e;},
            Plan::MerchantGoldCap{cap:max}=>{let gold=self.current_run_gold().ok_or("AssignGoldToBlackboard current run gold missing")?;cap=base_cap.saturating_add(gold).min(max);},
            _=>{},
        }}Ok((stacks,cap,extra))
    }
    pub(crate) fn equipment_mode_cost_paid(&mut self,owner:Uid,paid:i64){
        if paid<=0{return;}
        let ratio=self.mode_plans(owner).into_iter().filter_map(|(_,p)|match p{Plan::MerchantCost{respawn_per_cost,..}=>Some(respawn_per_cost),_=>None}).max();
        let Some(ratio)=ratio else{return;};
        // Each point names the current shortest remaining redeploy timer.
        for _ in 0..paid{
            let card=match self.next_respawning_card(){Ok(Some(card))=>card,Ok(None)=>break,Err(why)=>{self.refuse(crate::backend::Mech::Component,why);break;}};
            if let Err(why)=self.reduce_card_respawn(card,ratio){self.refuse(crate::backend::Mech::Component,why);break;}
        }
    }
    pub(crate) fn equipment_mode_token_spawned(&mut self,host:Uid,token:Uid){
        if self.mode_plans(host).into_iter().any(|(_,p)|matches!(p,Plan::TokenShield))||self.mode_plans(token).into_iter().any(|(_,p)|matches!(p,Plan::TokenShield)){
            self.equipment_mode_runtime.shields.insert(token);
        }
    }
    pub(crate) fn equipment_mode_shield(&mut self,target:Uid,amount:Fp)->Fp{
        if amount>Fp::ZERO&&self.equipment_mode_runtime.shields.remove(&target){Fp::ZERO}else{amount}
    }
    pub(crate) fn equipment_mode_skill_start(&mut self,caster:Uid){
        for (_,p)in self.mode_plans(caster){if let Plan::FirstSkillStats{hp,atk,def}=p{
            if self.equipment_mode_runtime.started.insert(caster){
                let spec=BuffSpec::simple("module_first_skill_stats",SourceKind::Talent,None,vec![(Attr::MaxHp,FormulaItem::FinalScaler,hp),(Attr::Atk,FormulaItem::FinalScaler,atk),(Attr::Def,FormulaItem::FinalScaler,def)]);
                let spec=self.buffs.register(spec);self.add_buff(spec,caster,Some(caster));
            }
        }}
        for source in self.live_ops.clone(){if source==caster||!self.world.alive[source as usize]||!self.world.unit_meta[caster as usize].actual_character||self.world.unit_meta[caster as usize].token_host.is_some(){continue;}
            for (_,p)in self.mode_plans(source){if let Plan::AllySkillCold{duration,delay,tags}=p{
                // Group selector's authored tags are alternatives.
                if tags.iter().any(|tag|self.equipment_mode_runtime.groups.get(tag).is_some_and(|ids|ids.contains(&self.world.unit_meta[caster as usize].id))){self.equipment_mode_runtime.pending_cold.push((source,caster,self.play_time+delay,duration));}
            }}
        }
    }
    pub(crate) fn equipment_mode_status_applied(&mut self,target:Uid,key:&str){
        if !matches!(key,"sluggish"|"stun"){return;}
        for source in self.live_ops.clone(){if !self.world.alive[source as usize]{continue;}
            for (index,p) in self.mode_plans(source){if let Plan::ArrowRain{scale,cooldown,hits,hit_interval,stun,life}=p{
                let marked=self.live_hostiles().iter().copied().filter(|&t|self.world.alive[t as usize]).max_by_key(|&t|(self.mode_mass(t),std::cmp::Reverse(t)));
                let ready=self.equipment_mode_runtime.clocks.get(&(source,index)).copied().unwrap_or(Fp::ZERO);
                if marked!=Some(target){continue;}
                let bit=if key=="stun"{1}else{2};let seen=self.equipment_mode_runtime.control_seen.entry((source,index,target)).or_default();
                if *seen&bit!=0{continue;}*seen|=bit;
                if self.play_time<ready{continue;}
                self.equipment_mode_runtime.clocks.insert((source,index),self.play_time+cooldown);
                self.equipment_mode_runtime.rains.push(Rain{source,marked:target,center:self.world.pos[target as usize],atk:self.world.stats[source as usize].atk.mul(scale),next:self.play_time,end:self.play_time+life,left:hits,interval:hit_interval,stun});
            }}
        }
    }
    pub(crate) fn equipment_mode_normal_hit(&mut self,source:Option<Uid>,target:Uid,normal:bool){
        if !normal||self.equipment_mode_runtime.guard{return;}
        let Some(source)=source else{return;};
        for (_,p)in self.mode_plans(source){if let Plan::AttackCold{duration}=p{self.literal_cc_status(source,target,"cold",duration);}}
        if let Some(host)=self.world.unit_meta[source as usize].token_host{
            for (_,p)in self.mode_plans(host){if let Plan::TokenArts{scale}=p{
                let host=self.world.op[host as usize].as_ref().and_then(|o|self.cards.get(o.template as usize)).and_then(|c|c.on_field).filter(|&o|self.world.alive[o as usize]).unwrap_or(host);
                self.equipment_mode_runtime.guard=true;
                self.deal_buff_damage(host,target,self.world.stats[host as usize].atk.mul(scale),DamageType::Magical);
                self.equipment_mode_runtime.guard=false;
            }}
        }
    }
    // [STUB DeckBuffTalent/OnAbilitySpell] Every actual basic spell counts once,
    // including a spell whose packet is subsequently evaded.
    pub(crate) fn equipment_mode_normal_spell(&mut self,source:Uid,targets:&[Uid]){
        let Some(&target)=targets.first()else{return;};
        if self.world.unit_meta[source as usize].actual_character&&self.world.unit_meta[source as usize].token_host.is_none(){
            let callers:Vec<_>=self.ops.iter().enumerate().flat_map(|(ti,o)|o.equipment_mode_plans.iter().filter_map(move|p|match p{Plan::SquadFirstSummon{life}=>Some((ti,*life)),_=>None})).collect();
            for (ti,life)in callers{
                if !self.equipment_mode_runtime.first.insert((ti,source)){continue;}
                let cell=World::cell_of(self.world.pos[target as usize]);
                if !self.level.tile(cell).is_some_and(|t|t.height_type==0&&t.buildable&1!=0){continue;}
                let host=self.equipment_mode_deck_host(ti);
                let Some(plan)=self.passive_token_profile(host).map(|p|p.summon.clone()) else{self.refuse(crate::backend::Mech::OperatorTalent,"DeckBuffTalent token profile absent".into());continue;};
                let dir=self.world.op[source as usize].as_ref().map_or(crate::snapshot::Direction::Right,|o|o.range_dir);
                self.spawn_crowd_token(host,cell,dir,&plan,Some(self.play_time+life));
            }
        }
    }
    /// [STUB DeckBuffTalent] A card's talent has a real typed source even
    /// before its operator is deployed. It is an unlocated deck entity, excluded
    /// from live_ops, target category and actual-character queries; its stats
    /// come from the already compiled card, never a fabricated observed unit.
    fn equipment_mode_deck_host(&mut self,template:usize)->Uid{
        if let Some(o)=self.cards.get(template).and_then(|c|c.on_field).filter(|&o|self.world.alive[o as usize]){return o;}
        if let Some(&o)=self.equipment_mode_runtime.deck_hosts.get(&template){return o;}
        let t=&self.ops[template];let mut raw=[Fp::ZERO;crate::attributes::N_ATTR];
        for (a,v)in [(Attr::MaxHp,t.max_hp),(Attr::Atk,t.atk),(Attr::Def,t.def),(Attr::MagicResistance,t.res),(Attr::AttackSpeed,t.attack_speed),(Attr::BaseAttackTime,t.base_attack_time),(Attr::SpRecoverRatio,Fp::ONE),(Attr::SlowDown,Fp::ONE)]{raw[a.idx()]=v;}
        let id=t.char_id.clone();
        let o=self.world.spawn(crate::event::Side::Ally,(self.level.enemies.len()+template) as u16,(Fp::from_int(-1000),Fp::from_int(-1000)),crate::attributes::AttrSet::new(raw));
        self.buffs.ensure_owner(o);
        self.world.unit_meta[o as usize]=crate::world::UnitMeta{native_kind:"Deck",player_side:0,category:0,filter_tags:vec![],id,created_time:self.play_time,token_host:None,actual_character:false,predefined:true};
        self.world.op[o as usize]=Some(crate::world::OperatorComp{template:template as u16,tile:crate::data::Cell{row:-1000,col:-1000},melee:false,deploy_seq:0,range_bits:Default::default(),range_dir:crate::snapshot::Direction::Right,range_extend:0,skill:None,fly_first:false,selector:crate::world::Selector::Advanced,deployed_at:self.play_time,cond:vec![],skill_buffs:vec![]});
        self.equipment_mode_runtime.deck_hosts.insert(template,o);o
    }
    /// Called before writing a lethal HP result. This uses the ordinary
    /// substitute carrier and keeps the protected recipient at one HP.
    pub(crate) fn equipment_mode_hp_floor(&mut self,target:Uid,post:Fp)->Fp{
        if self.equipment_mode_runtime.protected.get(&target).is_some_and(|p|p.end>self.play_time){return post.max(Fp::ONE);}
        if post>Fp::ZERO{return post;}
        let Some(op)=self.world.op[target as usize].as_ref()else{return post;};
        if !self.world.unit_meta[target as usize].actual_character||!self.level.tile(op.tile).is_some_and(|t|t.height_type==0){return post;}
        for source in self.live_ops.clone(){
            if !self.small_a_is_doll(source)&&self.equipment_mode_runtime.doll_seen.remove(&source){self.equipment_mode_runtime.used.remove(&source);}
            if source==target||!self.world.alive[source as usize]||self.world.side[source as usize]!=self.world.side[target as usize]||self.small_a_is_doll(source)||self.equipment_mode_runtime.used.contains(&source)||!self.mode_near(source,target){continue;}
            for (_,p)in self.mode_plans(source){if let Plan::DollProtect{duration,base_scale,extra_scale,slow}=p{
                self.equipment_mode_runtime.used.insert(source);
                self.equipment_mode_runtime.protected.insert(target,Protected{source,end:self.play_time+duration,next:self.play_time+Fp::ONE,base:base_scale,extra:extra_scale,slow});
                let mut spec=BuffSpec::simple("module_substitute_undeadable",SourceKind::Talent,Some(duration),vec![]);spec.abnormal=buff::ABN_UNDEADABLE;spec.native_abnormal_flags=Ok(1<<6);
                let spec=self.buffs.register(spec);self.add_buff(spec,target,Some(source));return Fp::ONE;
            }}
        }post
    }
    fn equipment_mode_dot(&mut self,source:Uid,center:Uid,scale:Fp){
        for t in self.live_hostiles(){if self.world.alive[t as usize]&&self.mode_near(center,t){self.deal_buff_damage(source,t,self.world.stats[source as usize].atk.mul(scale),DamageType::Magical);}}
    }
    pub(crate) fn equipment_mode_tick(&mut self){
        self.equipment_mode_remaining_tick();
        let now=self.play_time;let mut cold_active=BTreeSet::new();let mut slow_wanted=BTreeSet::new();let mut control_active=BTreeSet::new();
        for source in self.live_ops.clone(){if !self.world.alive[source as usize]{continue;}
            let doll=self.small_a_is_doll(source);
            if doll{self.equipment_mode_runtime.doll_seen.insert(source);}else if self.equipment_mode_runtime.doll_seen.remove(&source){self.equipment_mode_runtime.used.remove(&source);}
            for (index,p)in self.mode_plans(source){match p{
                Plan::ColdDot{interval,scale}=>{
                    let next=*self.equipment_mode_runtime.clocks.entry((source,index)).or_insert(now+interval);
                    if now>=next{self.equipment_mode_runtime.clocks.insert((source,index),next+interval);for t in self.live_hostiles(){if self.world.alive[t as usize]&&self.world.abnormal[t as usize]&(buff::ABN_COLD|buff::ABN_FROZEN)!=0{self.deal_buff_damage(source,t,self.world.stats[source as usize].atk.mul(scale),DamageType::Magical);}}}
                },
                Plan::ColdFragile{..}=>for t in self.live_hostiles(){if self.world.alive[t as usize]&&self.world.abnormal[t as usize]&(buff::ABN_COLD|buff::ABN_FROZEN)!=0{cold_active.insert((source,t));self.equipment_mode_runtime.cold_since.entry((source,t)).or_insert(now);}},
                Plan::DollExtra{scale}=>{
                    if doll{let next=*self.equipment_mode_runtime.clocks.entry((source,index)).or_insert(now+Fp::ONE);if now>=next{self.equipment_mode_runtime.clocks.insert((source,index),next+Fp::ONE);self.equipment_mode_dot(source,source,scale);}}
                    else{self.equipment_mode_runtime.clocks.remove(&(source,index));}
                },
                Plan::ArrowRain{..}=>{
                    if let Some(marked)=self.live_hostiles().iter().copied().filter(|&t|self.world.alive[t as usize]).max_by_key(|&t|(self.mode_mass(t),std::cmp::Reverse(t))){
                        let key=(source,index,marked);control_active.insert(key);
                        let flags=self.world.abnormal[marked as usize];
                        let sluggish=self.buffs.by_owner[marked as usize].iter().any(|&b|{let i=&self.buffs.insts[b as usize];let k=&self.buffs.spec_of(b).key;!i.finished&&i.enabled&&(k=="sluggish"||k.ends_with("_sluggish"))});
                        let mask=u8::from(flags&buff::ABN_STUNNED!=0)|if sluggish{2}else{0};
                        let seen=self.equipment_mode_runtime.control_seen.get(&key).copied().unwrap_or(0);
                        if mask&1!=0&&seen&1==0{self.equipment_mode_status_applied(marked,"stun");}
                        if mask&2!=0&&seen&2==0{self.equipment_mode_status_applied(marked,"sluggish");}
                        self.equipment_mode_runtime.control_seen.insert(key,mask);
                    }
                },
                _=>{},
            }}
        }
        self.equipment_mode_runtime.cold_since.retain(|key,_|cold_active.contains(key));
        self.equipment_mode_runtime.control_seen.retain(|key,_|control_active.contains(key));
        for target in self.equipment_mode_runtime.protected.keys().copied().collect::<Vec<_>>(){
            let p=self.equipment_mode_runtime.protected[&target].clone();
            if now>=p.end||!self.world.alive[target as usize]{self.equipment_mode_runtime.protected.remove(&target);if self.world.alive[p.source as usize]{self.small_a_try_doll(p.source);}continue;}
            for t in self.live_hostiles(){if !self.world.alive[t as usize]||!self.mode_near(target,t){continue;}
                let key=(target,t);slow_wanted.insert(key);
                if !self.equipment_mode_runtime.slow.contains_key(&key){let s=self.buffs.register(BuffSpec::simple("module_protected_doll_slow",SourceKind::Talent,None,vec![(Attr::MoveSpeed,FormulaItem::FinalScaler,p.slow)]));if let Some(b)=self.add_buff(s,t,Some(p.source)){self.equipment_mode_runtime.slow.insert(key,b);}}
            }
            if now>=p.next{self.equipment_mode_runtime.protected.get_mut(&target).unwrap().next+=Fp::ONE;self.equipment_mode_dot(p.source,target,p.base);self.equipment_mode_dot(p.source,target,p.extra);}
        }
        for key in self.equipment_mode_runtime.slow.keys().copied().filter(|k|!slow_wanted.contains(k)).collect::<Vec<_>>(){let b=self.equipment_mode_runtime.slow.remove(&key).unwrap();self.remove_buff(b,"module_protected_doll_left");}
        let pending=std::mem::take(&mut self.equipment_mode_runtime.pending_cold);
        for (source,caster,due,life)in pending{if now<due{self.equipment_mode_runtime.pending_cold.push((source,caster,due,life));continue;}if !self.world.alive[source as usize]||!self.world.alive[caster as usize]{continue;}for t in self.live_hostiles(){if self.world.alive[t as usize]&&self.multi_target_in_range(caster,t){self.literal_cc_status(caster,t,"cold",life);}}}
        let rains=std::mem::take(&mut self.equipment_mode_runtime.rains);
        for mut rain in rains{
            if now>rain.end||rain.left==0{continue;}
            // "目标周围" follows the marked target while it exists; after
            // death keep its last position for the already launched rain.
            if self.world.alive[rain.marked as usize]{rain.center=self.world.pos[rain.marked as usize];}
            if now>=rain.next{
                // Text leaves the surrounding radius unspecified: use the
                // ordinary one-tile neighborhood, random picks with replacement.
                let targets:Vec<_>=self.live_hostiles().iter().copied().filter(|&t|self.world.alive[t as usize]&&crate::route::distance(rain.center,self.world.pos[t as usize])<=Fp::from_data(1.5)).collect();
                if !targets.is_empty(){self.rng_rolls+=1;let i=(self.rng.next_f64()*targets.len() as f64).floor() as usize;let t=targets[i.min(targets.len()-1)];self.deal_normal_damage_ex(rain.source,t,rain.atk,DamageType::Physical,Fp::ZERO,Fp::ZERO,false);self.literal_cc_status(rain.source,t,"stun",rain.stun);rain.left-=1;}
                rain.next+=rain.interval;
            }
            if rain.left>0{self.equipment_mode_runtime.rains.push(rain);}
        }
    }
    pub(crate) fn equipment_mode_depart(&mut self,owner:Uid){
        self.equipment_mode_runtime.clocks.retain(|(o,_),_|*o!=owner);self.equipment_mode_runtime.started.remove(&owner);self.equipment_mode_runtime.used.remove(&owner);self.equipment_mode_runtime.doll_seen.remove(&owner);
        self.equipment_mode_runtime.shields.remove(&owner);
    }
}
