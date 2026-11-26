//! [STUB Talent/DeckBuffTalent/SkillSyncedTalent] Ordinary Buff/SP/heal hosts.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{BuffSpec,SourceKind},data::DamageType,equipment_talent_hosts::{Kind,Mods,Plan},event::Sink,fp::Fp,world::{Uid,World}};
use std::collections::{BTreeMap,BTreeSet};
type Key=(usize,usize,Uid,u8);
#[derive(Default)]
pub(crate) struct Runtime {
    pub(super) sandbox54:super::module_runtime_wave54_sandbox::Runtime,
    pub(super) remaining54:super::module_runtime_wave54_remaining::Runtime,
    pub(super) rosmon54:super::module_runtime_wave54_rosmon::Runtime,
    pub(super) phoenix54:super::module_runtime_wave54_phoenix::Runtime,
    pub(super) shadow54:super::module_runtime_wave54_shadow::Runtime,
    pub(super) irene54:super::module_runtime_wave54_irene::Runtime,
    pub(super) goal54:super::module_runtime_wave54_goal::Runtime,
    pub(super) mode54:super::module_runtime_wave54_modes::Runtime,
    pub(super) wave54:super::module_runtime_wave54::Runtime,
    pub(super) wave53:super::module_runtime_wave53::Runtime,
    pub(super) runtime_next:super::module_runtime_effects::Runtime,
    pub(super) wave48_c:super::equipment_wave48_c::Runtime,
    pub(super) wave48_b:super::equipment_wave48_b::Runtime,
    pub(super) wave48_a:super::equipment_wave48_a::Runtime,
    pub(super) wave47:super::equipment_wave47::Runtime,
    pub(super) next_hosts:super::equipment_next::Runtime,
    pub(super) damage:super::equipment_talent_damage::Runtime,
    pub(super) lifecycle:super::equipment_talent_lifecycle::Runtime,
    pub(super) native:super::equipment_native_helpers::Runtime,
    held:BTreeMap<Key,(u32,Mods)>,
    active:BTreeMap<Uid,bool>,
    random:BTreeMap<(Uid,usize),usize>,
    stacks:BTreeMap<(Uid,usize),u32>,
    expiry:BTreeMap<(Uid,usize),Fp>,
    next:BTreeMap<(Uid,usize),Fp>,
    finished:BTreeSet<Uid>,
    first:BTreeSet<usize>,
    first_skill:BTreeSet<Uid>,
}
impl<S:Sink> Battle<S>{
    pub(super) fn equipment_host_sources(&self)->Vec<(usize,usize,Option<Uid>,std::sync::Arc<Plan>)> {
        let mut out=vec![];
        for (ti,t) in self.ops.iter().enumerate().filter(|(_,t)|t.profession!="TOKEN") {
            let uid=self.live_ops.iter().copied().find(|&o|self.world.alive[o as usize]&&!self.world.disappeared[o as usize]&&!self.equipment_talent_hosts_runtime.finished.contains(&o)&&self.world.op[o as usize].as_ref().is_some_and(|c|c.template as usize==ti));
            for (i,p) in t.equipment_talent_hosts.iter().enumerate(){
                if uid.is_some()||matches!(p.kind,Kind::Stats{squad:true,..}|Kind::BornSp{..}|Kind::DeckStats{..}|Kind::DeckFirstSkill{..})||matches!(&p.kind,Kind::Next(k) if crate::equipment_next::squad(k))||matches!(&p.kind,Kind::NativeConditions(k) if crate::equipment_native_conditions_remaining::squad(k)){out.push((ti,i,uid,p.clone()));}
            }
        }
        out
    }
    pub(super) fn equipment_host_contains(&self,o:Uid,t:Uid,default:bool)->bool{
        let Some(op)=self.world.op[o as usize].as_ref()else{return false;};
        let cell=World::cell_of(self.world.pos[t as usize]);
        if default {
            let origin=World::cell_of(self.world.pos[o as usize]);
            return self.ops[op.template as usize].range.iter().any(|&(r,c)|{let (r,c)=super::deploy::rotate(r,c,op.range_dir);cell.row==origin.row+r&&cell.col==origin.col+c});
        }
        if cell.row<0||cell.col<0||cell.row>=self.level.height||cell.col>=self.level.width{return false;}
        let bit=(cell.row*self.level.width+cell.col) as usize;
        op.range_bits.get(bit/64).is_some_and(|x|x&(1u64<<(bit%64))!=0)
    }
    fn equipment_host_recipient(&self,t:Uid,p:&Plan)->bool {
        self.world.alive[t as usize]&&(p.profession.is_empty()||self.world.op[t as usize].as_ref().is_some_and(|c|self.ops[c.template as usize].profession==p.profession))
            &&(p.tag.is_empty()||p.members.contains(&self.world.unit_meta[t as usize].id)||self.world.unit_meta[t as usize].filter_tags.contains(&p.tag))
    }
    pub(super) fn equipment_host_mod(&mut self,key:Key,source:Option<Uid>,mods:Mods,wanted:&mut BTreeSet<Key>){
        self.equipment_host_mod_bound(key, source, mods, wanted, None);
    }
    pub(super) fn equipment_host_mod_bound(&mut self,key:Key,source:Option<Uid>,mods:Mods,wanted:&mut BTreeSet<Key>,binding:Option<crate::evidence::EffectBinding>){
        if mods.is_empty(){return;}wanted.insert(key);
        if let Some((b,old))=self.equipment_talent_hosts_runtime.held.get(&key){if !self.buffs.insts[*b as usize].finished&&*old==mods{return;}}
        if let Some((b,_))=self.equipment_talent_hosts_runtime.held.remove(&key){self.remove_buff(b,"module_talent_update");}
        let mut spec=BuffSpec::simple(format!("module_talent_host:{}:{}:{}",key.0,key.1,key.3),SourceKind::Talent,None,mods.clone());spec.independent_source=true;
        spec.evidence=binding;
        let id=self.buffs.register(spec);
        if let Some(b)=self.add_buff(id,key.2,source){self.equipment_talent_hosts_runtime.held.insert(key,(b,mods));}
    }
    pub(crate) fn tick_equipment_talent_hosts(&mut self){
        let sources=self.equipment_host_sources();let mut wanted=BTreeSet::new();let mut sp:BTreeMap<Uid,Fp>=BTreeMap::new();let mut starts:BTreeMap<Uid,Fp>=BTreeMap::new();let mut active_now=BTreeMap::new();let mut choices:BTreeMap<(usize,Uid),(Fp,Fp,Fp)>=BTreeMap::new();let mut regen:BTreeMap<(usize,Uid),Fp>=BTreeMap::new();let mut defense:BTreeMap<(usize,Uid),(Option<Uid>,Fp,Fp)>=BTreeMap::new();
        let allies:Vec<_>=self.world.registered_units.iter().copied().filter(|&o|self.world.alive[o as usize]&&!self.world.disappeared[o as usize]).collect();
        for (ti,i,source,p) in sources {
            let active=source.is_some_and(|o|self.skill_state(o).is_some_and(|s|s.active.is_some()));
            if let Some(o)=source{active_now.insert(o,active);}
            match &p.kind {
                Kind::Wave54Sandbox(k)=>self.sandbox54_host_tick(ti,i,source,k,&mut wanted),
                Kind::Wave54Phoenix(k)=>self.phoenix54_tick(ti,i,source,k,&mut wanted),
                Kind::Wave54Modes(k)=>self.mode54_tick(ti,i,source,k,&mut wanted),
                Kind::Wave54(k)=>self.wave54_tick(ti,i,source,k,&mut wanted),
                Kind::Wave53(k)=>self.wave53_tick(ti,i,source,k,&mut wanted),
                Kind::RuntimeNext(k)=>self.runtime_module_tick(ti,i,source,&p,k,&mut wanted),
                Kind::Wave48A(k)=>self.equipment_wave48_a_tick(ti,i,source,k,&mut wanted),
                Kind::Wave48B(k)=>self.equipment_wave48_b_tick(ti,i,source,k,&mut wanted),
                Kind::Wave48C(k)=>self.equipment_wave48_c_tick(ti,i,source,k,&mut wanted),
                Kind::Wave47(k)=>self.equipment_wave47_tick(ti,i,source,k,&mut wanted),
                Kind::Wave46(k)=>self.equipment_wave46_talent_tick(ti,i,source,&p,k,&mut wanted),
                Kind::Next(k)=>self.equipment_next_tick(ti,i,source,&p,k,&mut wanted),
                Kind::Native(_)=>if let Some(o)=source{self.equipment_native_tick(ti,i,o,&p,&mut wanted);},
                Kind::NativeConditions(k)=>{for(a,mods)in self.native_conditions_mods(source,&p,k){self.equipment_host_mod((ti,i,a,0),source,mods,&mut wanted);}},
                Kind::DeckStats{mods,sp:recover}=>for &a in &allies{
                    if self.world.side[a as usize]!=crate::event::Side::Ally||!self.equipment_host_recipient(a,&p){continue;}
                    self.equipment_host_mod((ti,i,a,0),source,mods.clone(),&mut wanted);
                    if *recover>Fp::ZERO{sp.entry(a).and_modify(|old|*old=(*old).max(*recover)).or_insert(*recover);}
                },
                Kind::DeckFirstSkill{speed,..}=>for &a in &allies{
                    if self.world.side[a as usize]==crate::event::Side::Ally&&self.equipment_host_recipient(a,&p)&&self.equipment_talent_hosts_runtime.first_skill.contains(&a)&&*speed>Fp::ZERO{
                        self.equipment_host_mod((ti,i,a,0),source,vec![(Attr::AttackSpeed,FormulaItem::Addition,*speed)],&mut wanted);
                    }
                },
                Kind::ProfessionDefense{aura,own}=>if let Some(o)=source{for &a in &allies{
                    if !self.equipment_host_recipient(a,&p)||self.world.side[a as usize]!=self.world.side[o as usize]{continue;}
                    let entry=defense.entry((ti,a)).or_insert((Some(o),Fp::ZERO,Fp::ZERO));entry.1=entry.1.max(*aura);if a==o{entry.2=entry.2.max(*own);}
                }},
                Kind::Stats{mods,own_extra,squad:_,range,double_skill,skill_regen,source_regen,delay,resist}=>{
                    if *delay>Fp::ZERO&&source.is_none_or(|o|self.world.op[o as usize].as_ref().is_none_or(|c|self.play_time-c.deployed_at<*delay)){continue;}
                    for &a in &allies{
                        if !self.equipment_host_recipient(a,&p)||source.map_or(self.world.side[a as usize]!=crate::event::Side::Ally,|o|self.world.side[a as usize]!=self.world.side[o as usize])||*range&&source.is_none_or(|o|!self.equipment_host_contains(o,a,false)){continue;}
                        let mut values=mods.clone();
                        if *double_skill&&active{for (_,_,v)in &mut values{*v=v.mul(Fp::from_int(2));}}
                        if source==Some(a){values.extend(own_extra.iter().cloned());}
                        if active&&*skill_regen>Fp::ZERO{values.push((Attr::HpRecoveryPerSecByMaxHpRatio,FormulaItem::Addition,*skill_regen));}
                        if let Some(o)=source{if *source_regen>Fp::ZERO{values.push((Attr::HpRecoveryPerSec,FormulaItem::Addition,self.world.stats[o as usize].atk.mul(*source_regen)));}}
                        if *resist{values.push((Attr::OneMinusStatusResistance,FormulaItem::Multiplier,Fp::from_data(-0.5)));}
                        self.equipment_host_mod((ti,i,a,0),source,values,&mut wanted);
                    }
                },
                Kind::SpAura{base,inside,own}=>if let Some(o)=source{for &a in &allies{
                    if !self.equipment_host_recipient(a,&p)||self.world.side[a as usize]!=self.world.side[o as usize]{continue;}
                    let v=if a==o&&*own>Fp::ZERO{*own}else if *inside>Fp::ZERO&&self.equipment_host_contains(o,a,false){(*base).max(*inside)}else{*base};
                    sp.entry(a).and_modify(|old|*old=(*old).max(v)).or_insert(v);
                }},
                Kind::EnemySlow{inside,outside}=>if let Some(o)=source{for a in self.live_hostiles(){if self.world.alive[a as usize]&&self.world.side[a as usize]!=self.world.side[o as usize]{let v=if self.equipment_host_contains(o,a,true){*inside}else{*outside};self.equipment_host_mod((ti,i,a,0),Some(o),vec![(Attr::MoveSpeed,FormulaItem::FinalScaler,v)],&mut wanted);}}},
                _=>if let Some(o)=source{
                    let mut mods=vec![];
                    match &p.kind {
                        Kind::RankSp{mask,value} if self.live_hostiles().iter().copied().any(|t|self.world.alive[t as usize]&&self.world.side[t as usize]!=self.world.side[o as usize]&&self.multi_target_in_range(o,t)&&self.world.enemy[t as usize].and_then(|e|self.level.enemies.get(e.template as usize)).is_some_and(|e|(0..=2).contains(&e.level_type)&&mask&(1u8<<e.level_type)!=0))=>mods.push((Attr::SpRecoveryPerSec,FormulaItem::Addition,*value)),
                        Kind::Extension(crate::equipment_talent_extensions::Kind::AlchemySp{..})=>{let sp=self.equipment_talent_alchemy_sp(o);if sp>Fp::ZERO{mods.push((Attr::SpRecoveryPerSec,FormulaItem::Addition,sp));}},
                        Kind::SelfStats{permanent,active:when}=>{mods=permanent.clone();if active{mods.extend(when.iter().cloned());}},
                        Kind::SkillRecovery{regen,start,..}=>{
                            if active{mods.push((Attr::HpRecoveryPerSecByMaxHpRatio,FormulaItem::Addition,*regen));if !self.equipment_talent_hosts_runtime.active.get(&o).copied().unwrap_or(false){starts.entry(o).and_modify(|old|*old=(*old).max(*start)).or_insert(*start);}}
                        },
                        Kind::ConditionalRegen{value,below,unblocked} if *unblocked&&self.world.blocker[o as usize].is_none_or(|b|b.used==0)||self.world.hp[o as usize]<self.world.stats[o as usize].max_hp.mul(*below)=>{regen.entry((ti,o)).and_modify(|old|*old=(*old).max(*value)).or_insert(*value);},
                        Kind::RandomSelf{choices}=>{
                            // 假设：文字未给三项权重，等概率选一次；使用战斗随机数。
                            let choice=if let Some(&n)=self.equipment_talent_hosts_runtime.random.get(&(o,i)){n}else{self.rng_rolls+=1;let n=((self.rng.next_f64()*choices.len() as f64)as usize).min(choices.len()-1);self.equipment_talent_hosts_runtime.random.insert((o,i),n);n};mods=choices[choice].clone();
                        },
                        Kind::SkillChoice{speed,attack,sp:recover,..}=>{
                            let c=choices.entry((ti,o)).or_default();c.0=c.0.max(*speed);if p.skill_index==1{c.1=c.1.max(*attack);}if p.skill_index==2{c.2=c.2.max(*recover);}
                        },
                        Kind::NearbyDeathHp{value,..}=>{let n=self.equipment_talent_hosts_runtime.stacks.get(&(o,i)).copied().unwrap_or(0);if n>0{mods.push((Attr::MaxHp,FormulaItem::Addition,value.mul(Fp::from_int(n as i64))));}},
                        Kind::AllyCountSpeed{speed,stars} if allies.iter().any(|&a|self.world.side[a as usize]==self.world.side[o as usize]&&self.world.op[a as usize].as_ref().is_some_and(|c|self.ops[c.template as usize].stars==i64::from(*stars)))=>mods.push((Attr::AttackSpeed,FormulaItem::Addition,*speed)),
                        Kind::KillStats{mods:each,..}=>{let n=Fp::from_int(self.equipment_talent_hosts_runtime.stacks.get(&(o,i)).copied().unwrap_or(0) as i64);mods=each.iter().map(|&(a,item,v)|(a,item,v.mul(n))).collect();},
                        Kind::KillSpRegen{value,..} if self.equipment_talent_hosts_runtime.expiry.get(&(o,i)).is_some_and(|&end|self.play_time<end)=>mods.push((Attr::SpRecoveryPerSec,FormulaItem::Addition,*value)),
                        Kind::TimedSp{value,interval,chance,extra}=>{
                            let due=*self.equipment_talent_hosts_runtime.next.entry((o,i)).or_insert(self.world.op[o as usize].as_ref().unwrap().deployed_at+*interval);
                            if self.play_time>=due{self.equipment_talent_hosts_runtime.next.insert((o,i),due+*interval);self.modify_entity_sp(o,*value,false,"module_periodic_sp");self.rng_rolls+=1;if self.rng.next_f64()<*chance{self.modify_entity_sp(o,*extra,false,"module_periodic_sp_extra");}}
                        },
                        _=>{},
                    }
                    self.equipment_host_mod((ti,i,o,0),Some(o),mods,&mut wanted);
                },
            }
        }
        // [STUB spRecover] Global/range SP auras explicitly take the highest
        // contribution; their same family never adds multiple copies.
        for (a,v)in sp{self.equipment_host_mod((usize::MAX,0,a,1),Some(a),vec![(Attr::SpRecoveryPerSec,FormulaItem::Addition,v)],&mut wanted);}
        for ((ti,o),(speed,atk,sp))in choices{let mut mods=vec![];if speed>Fp::ZERO{mods.push((Attr::AttackSpeed,FormulaItem::Addition,speed));}if atk>Fp::ZERO{mods.push((Attr::Atk,FormulaItem::Multiplier,atk));}if sp>Fp::ZERO{mods.push((Attr::SpRecoveryPerSec,FormulaItem::Addition,sp));}self.equipment_host_mod((ti,usize::MAX,o,2),Some(o),mods,&mut wanted);}
        for ((ti,o),v)in regen{self.equipment_host_mod((ti,usize::MAX,o,3),Some(o),vec![(Attr::HpRecoveryPerSec,FormulaItem::Addition,v)],&mut wanted);}
        // Parallel native resource parts describe one profession aura and one
        // owner addition. They never install the same aura twice.
        for ((ti,a),(source,aura,own))in defense{self.equipment_host_mod((ti,usize::MAX,a,4),source,vec![(Attr::Def,FormulaItem::Multiplier,aura+own)],&mut wanted);}
        let old:Vec<_>=self.equipment_talent_hosts_runtime.held.keys().filter(|k|!wanted.contains(k)).copied().collect();
        for k in old{if let Some((b,_))=self.equipment_talent_hosts_runtime.held.remove(&k){self.remove_buff(b,"module_talent_condition_off");}}
        for (o,ratio)in starts{if ratio>Fp::ZERO{self.heal_ex(Some(o),o,self.world.stats[o as usize].max_hp.mul(ratio),false);}}
        self.equipment_talent_hosts_runtime.active=active_now;
        self.tick_equipment_talent_lifecycle();
        self.tick_module_stage_hosts();
        self.equipment_wave48_b_dust_heal();
        self.irene54_tick();
        self.rosmon54_tick();
        self.sandbox54_tick();
        self.remaining54_tick();
    }
    /// [STUB GlobalAuraAbility/CheckBuildableType] The existing ammo consumer
    /// combines this probability with unequipped native auras before one roll.
    pub(crate) fn equipment_talent_spare_ammo_prob(&self,t:Uid)->Fp{
        let Some(target)=self.world.op[t as usize].as_ref().map(|c|&self.ops[c.template as usize])else{return Fp::ZERO;};
        let mut value=Fp::ZERO;
        for (_,_,source,p) in self.equipment_host_sources(){let Some(o)=source else{continue;};
            if self.world.side[o as usize]!=self.world.side[t as usize]{continue;}
            if let Kind::SpareAmmo{own,sniper,ranged}=p.kind{let v=if o==t{own}else if target.profession=="SNIPER"{sniper}else if !target.melee{ranged}else{Fp::ZERO};value=value.max(v);}
        }
        value
    }
    pub(crate) fn equipment_talent_heal_scale(&self,dst:Uid)->Fp{
        let mut scale=self.equipment_talent_damage_heal_scale(dst).mul(self.equipment_wave48_b_heal_scale(dst));
        for (_,_,source,p) in self.equipment_host_sources(){
            if p.heal_received==Fp::ONE||!self.equipment_host_recipient(dst,&p){continue;}
            if let Kind::Stats{range,..}=p.kind{if source.is_some_and(|o|self.world.side[o as usize]==self.world.side[dst as usize]&&(!range||self.equipment_host_contains(o,dst,false))){scale=scale.mul(p.heal_received);}}
        }
        scale
    }
    pub(crate) fn equipment_talent_healed(&mut self,src:Option<Uid>,dst:Uid,amount:Fp){
        let Some(src)=src.filter(|&src|amount>Fp::ZERO&&self.world.side[src as usize]==self.world.side[dst as usize])else{return;};
        for (_,_,o,p) in self.equipment_host_sources(){if o!=Some(src){continue;}if let Kind::HealSp{normal,group}=p.kind{let value=if self.equipment_host_recipient(dst,&p){group}else{normal};self.modify_entity_sp(dst,value,false,"module_heal_sp");}}
    }
    pub(crate) fn equipment_talent_evade(&mut self,src:Option<Uid>,dst:Uid,dtype:DamageType)->bool{
        let mut prob=self.equipment_talent_lifecycle_evade_chance(dst,dtype).max(self.equipment_wave48_a_evade(dst,dtype)).max(self.wave53_evade_chance(dst,dtype));
        for (_,_,source,p)in self.equipment_host_sources(){if source!=Some(dst){continue;}match p.kind{
            Kind::SkillChoice{evade,..}if p.skill_index==0&&matches!(dtype,DamageType::Physical|DamageType::Magical)=>prob=prob.max(evade),
            Kind::SkillRecovery{melee_evade,..}if dtype==DamageType::Physical&&self.skill_state(dst).is_some_and(|s|s.active.is_some())&&src.is_some_and(|a|self.world.enemy[a as usize].is_some_and(|e|e.apply_way==1))=>prob=prob.max(melee_evade),
            _=>{},
        }}
        if dtype==DamageType::Physical {let extra=self.shadow54_evade_prob(dst);if extra>0. {self.rng_rolls+=1;if self.rng.next_f64()<extra{return true;}}}
        if prob<=0.0{return false;}self.rng_rolls+=1;self.rng.next_f64()<prob
    }
    pub(crate) fn equipment_talent_killed(&mut self,victim:Uid,by:Option<Uid>){
        self.equipment_next_killed(victim,by);
        self.equipment_wave48_c_killed(victim);
        if self.world.enemy[victim as usize].is_none(){return;}
        self.wave53_killed(victim,by);
        self.runtime_module_killed(by);
        let cell=World::cell_of(self.world.pos[victim as usize]);
        for (_,i,source,p) in self.equipment_host_sources(){let Some(o)=source else{continue;};match p.kind{
            Kind::NearbyDeathHp{max,..}=>{let origin=World::cell_of(self.world.pos[o as usize]);if (origin.row-cell.row).abs()+(origin.col-cell.col).abs()==1{let n=self.equipment_talent_hosts_runtime.stacks.entry((o,i)).or_default();*n=(*n+1).min(max);}},
            Kind::KillSpRegen{duration,..}if by==Some(o)=>{self.equipment_talent_hosts_runtime.expiry.insert((o,i),self.play_time+duration);},
            Kind::KillStats{max,include_tokens,..}if by.is_some_and(|a|a==o||include_tokens&&self.world.unit_meta[a as usize].token_host==Some(o))=>{let n=self.equipment_talent_hosts_runtime.stacks.entry((o,i)).or_default();*n=(*n+1).min(max);},
            _=>{},
        }}
    }
    pub(crate) fn equipment_talent_finish(&mut self,o:Uid){self.sandbox54_finish(o);self.shadow54_finish(o);self.equipment_talent_hosts_runtime.finished.insert(o);self.tick_equipment_talent_hosts();}
    /// [STUB DeckBuffTalent/ON_SKILL_START] First actual skill activation
    /// creates the permanent attack-speed buff; later activations do not stack.
    pub(crate) fn equipment_talent_skill_started(&mut self,o:Uid){
        self.equipment_wave46_tick();
        if self.equipment_host_sources().iter().any(|(_,_,_,p)|matches!(p.kind,Kind::DeckFirstSkill{..})&&self.equipment_host_recipient(o,p)){
            self.equipment_talent_hosts_runtime.first_skill.insert(o);
            self.tick_equipment_talent_hosts();
        }
    }
    pub(crate) fn equipment_talent_born(&mut self,o:Uid){
        self.wave53_born(o);
        self.wave54_born(o);
        self.goal54_born(o);
        self.phoenix54_born(o);
        self.sandbox54_born(o);
        self.runtime_module_born(o);
        self.equipment_next_born(o);
        self.equipment_birth_discounts(o);
        self.equipment_talent_hosts_runtime.finished.remove(&o);
        let Some(template)=self.world.op[o as usize].as_ref().map(|c|c.template as usize)else{return;};
        let first=self.equipment_talent_hosts_runtime.first.insert(template);
        for (ti,_,source,p) in self.equipment_host_sources(){
            if let Kind::DeckFirstSkill{sp,..}=&p.kind{if self.equipment_host_recipient(o,&p){self.modify_entity_sp(o,*sp,false,"module_deck_born_sp");}}
            if let Kind::BornSp{deck,own,first:initial,owner_born_all,other_born}=p.kind{
            if self.equipment_host_recipient(o,&p){self.modify_entity_sp(o,deck,false,"module_deck_born_sp");}
            if ti==template {
                let value=own+if first{initial}else{Fp::ZERO};if value>Fp::ZERO{self.modify_entity_sp(o,value,false,"module_owner_born_sp");}
                for a in self.live_ops.clone(){if self.equipment_host_recipient(a,&p){self.modify_entity_sp(a,owner_born_all,false,"module_owner_born_ally_sp");}}
            }else if source.is_some()&&self.equipment_host_recipient(o,&p){self.modify_entity_sp(o,other_born,false,"module_field_born_sp");}
        }}
        self.tick_equipment_talent_hosts();
    }
}
