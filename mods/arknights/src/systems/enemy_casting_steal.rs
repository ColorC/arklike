//! [STUB StealAttributeAbility/ON_BEFORE_TARGET_APPLY_MODIFIER] One real
//! damage-source callback transfers the native amount through ordinary Buff
//! channels; the already-calculated packet retains its original damage.
use crate::{battle::Battle,buff::{BuffSpec,SourceKind},enemy_casting_steal::{Entry,Plan,Target},event::Sink,
    fp::Fp,nodes::{Graph,RtInit},systems::nodes::{Ctx,ModInfo},world::Uid};
use std::sync::Arc;
impl<S:Sink> Battle<S>{
    pub(crate) fn casting_steal_before_target(&mut self,source:Option<Uid>,target:Uid,info:ModInfo)->bool{
        let Some(source)=source else{return true;};
        let ids=self.buffs.by_owner.get(source as usize).cloned().unwrap_or_default();
        let epoch=self.node_refusal_epoch;
        for buff in ids{
            let inst=self.buffs.insts[buff as usize];if inst.finished||!inst.enabled{continue;}
            let ops=self.buffs.specs[inst.spec as usize].graph.as_ref().map(|g|g.before_target_modifier.clone()).unwrap_or_default();
            if ops.is_empty(){continue;}
            // Buff.OnBeforeTargetApplyModifier runs event0x3d on the
            // actual modifier: a CancelModifier there (duelwal_t[to_all]
            // UNHURTABLE) cancels this packet before it reaches the target.
            let cx=Ctx{buff:Some(buff),source:inst.source,target:Some(inst.owner),modifier:Some((Some(source),target)),modk:Some(info),packet_base:Some(info.value),..Default::default()};
            let saved=self.packet_value.replace(info.value);
            self.run_list(&cx,&ops);
            self.packet_value=saved;
            if self.node_refusal_epoch!=epoch{return false;}
            if self.live_modifier_cancelled(Some(source),target){return false;}
        }
        true
    }
    fn casting_steal_new_buff(&mut self,owner:Uid,source:Uid,p:&Plan,self_buff:bool)->Result<u32,String>{
        let side=if self_buff{"self"}else{"target"};
        let key=format!("steal_attr_{side}[{}]",p.attribute.bb_key());
        let mut spec=BuffSpec::simple(key,SourceKind::EnemyTalent,None,vec![]);
        spec.native_ability_events_empty=true;
        spec.trigger_actions_known_empty=true;
        spec.independent_source=true;
        spec.override_key=format!("steal_attr_{side}[{}]:{}",p.attribute.bb_key(),p.path);
        spec.graph=Some(Arc::new(Graph{rt_keys:vec![format!("{}_real",p.attribute.bb_key())],rt:vec![RtInit{init:Some(0.),own:true}],..Default::default()}));
        let spec=self.buffs.register(spec);
        self.add_buff(spec,owner,Some(source)).ok_or("StealAttributeAbility real transfer Buff insertion failed".into())
    }
    fn casting_steal_set(&mut self,buff:u32,p:&Plan,value:Fp){
        let mut channels=[Fp::ZERO,Fp::ZERO,Fp::ZERO,Fp::ONE];channels[p.formula as usize]=value;
        self.node_set_attribute_channels(buff,p.attribute,channels);
        self.bb_set(buff,0,value.as_f32());
    }
    pub(crate) fn casting_steal_named_target(&mut self,owner:Uid,name:&str,target:Option<Uid>)->Option<bool>{
        let t=self.comp_tpl(owner)?;
        let i=(0..self.comp_n(t)).find(|&i|self.comp_active(owner,t,i)&&self.comp_ability(t,i).class=="StealAttributeAbility"&&self.comp_ability(t,i).alias.eq_ignore_ascii_case(name))?;
        let path=self.comp_ability(t,i).path.clone();
        let result=(||->Result<bool,String>{
            let Some(target)=target else{return Ok(false);};
            if !self.world.alive[owner as usize]||!self.world.alive[target as usize]||owner==target{return Ok(false);}
            let raw=self.level.enemies.get(t).ok_or("enemy steal owning template missing")?;
            let p=crate::prefab::get().enemy(&raw.prefab).ok_or("enemy steal prefab missing")?;
            let a=p.at(&path).find(|a|a.class=="StealAttributeAbility").ok_or("enemy steal ability identity missing")?;
            let plan=crate::enemy_casting_steal::compile_ability(raw,p,a)?;
            let key=(owner,path.clone());
            let mut entry=self.enemy_casting_steals.entries.remove(&key).unwrap_or_else(||Entry{plan:plan.clone(),owner_buff:None,total:Fp::ZERO,targets:Default::default()});
            let result=(||->Result<bool,String>{
                let old=entry.targets.get(&target).copied().filter(|v|!self.buffs.insts[v.buff as usize].finished);
                let available=(plan.max-old.map_or(Fp::ZERO,|v|v.amount)).max(Fp::ZERO);
                let current=self.world.attrs[target as usize].get(plan.attribute);
                let target_available=(current-if plan.keep_one{Fp::ONE}else{Fp::ZERO}).max(Fp::ZERO);
                let amount=plan.once.min(available).min(target_available);
                if amount<=Fp::ZERO{return Ok(false);}
                let own=match entry.owner_buff.filter(|&b|!self.buffs.insts[b as usize].finished){Some(b)=>b,None=>{let b=self.casting_steal_new_buff(owner,owner,&plan,true)?;entry.owner_buff=Some(b);b}};
                let taken=match old{Some(v)=>v,None=>Target{buff:self.casting_steal_new_buff(target,owner,&plan,false)?,amount:Fp::ZERO}};
                let next=Target{buff:taken.buff,amount:taken.amount+amount};
                self.casting_steal_set(next.buff,&plan,-next.amount);
                entry.total+=amount;self.casting_steal_set(own,&plan,entry.total.min(plan.max));
                entry.targets.insert(target,next);Ok(true)
            })();
            self.enemy_casting_steals.entries.insert(key,entry);result
        })();
        Some(match result{Ok(v)=>v,Err(why)=>{self.refuse(crate::backend::Mech::Component,format!("[STUB StealAttributeAbility] {why}"));false}})
    }
    pub(crate) fn casting_steal_on_leave(&mut self,owner:Uid){
        let keys:Vec<_>=self.enemy_casting_steals.entries.keys().filter(|(u,_)|*u==owner).cloned().collect();
        for key in keys{if let Some(entry)=self.enemy_casting_steals.entries.remove(&key){
            if entry.plan.finish_target{for target in entry.targets.values(){if !self.buffs.insts[target.buff as usize].finished{self.remove_buff(target.buff,"steal_source_left");}}}
            if let Some(buff)=entry.owner_buff.filter(|&b|!self.buffs.insts[b as usize].finished){self.remove_buff(buff,"steal_ability_left");}
        }}
    }
    pub(crate) fn casting_steal_tick(&mut self){
        let keys:Vec<_>=self.enemy_casting_steals.entries.keys().cloned().collect();
        for (owner,path) in keys{
            let active=self.world.alive.get(owner as usize).copied().unwrap_or(false)&&!self.world.disappeared[owner as usize]
                &&self.comp_tpl(owner).is_some_and(|t|(0..self.comp_n(t)).any(|i|self.comp_active(owner,t,i)&&self.comp_ability(t,i).path==path));
            if !active{self.casting_steal_on_leave(owner);continue;}
            let key=(owner,path);let Some(mut entry)=self.enemy_casting_steals.entries.remove(&key)else{continue;};
            let invalid:Vec<_>=entry.targets.keys().copied().filter(|&uid|!self.world.alive[uid as usize]||self.world.disappeared[uid as usize]).collect();
            for uid in invalid{if let Some(t)=entry.targets.remove(&uid){
                if entry.plan.finish_target&&!self.buffs.insts[t.buff as usize].finished{self.remove_buff(t.buff,"steal_target_left");}
                if entry.plan.finish_owner_on_target_invalid{entry.total=(entry.total-t.amount).max(Fp::ZERO);}
            }}
            if entry.plan.finish_owner_on_target_invalid{if let Some(buff)=entry.owner_buff.filter(|&b|!self.buffs.insts[b as usize].finished){self.casting_steal_set(buff,&entry.plan,entry.total.min(entry.plan.max));}}
            self.enemy_casting_steals.entries.insert(key,entry);
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests{
    use super::*;
    use crate::{attributes::{Attr,AttrSet,N_ATTR},event::{NullSink,Side},world::EnemyComp,data::DamageType};
    fn unit(b:&mut Battle<NullSink>,side:Side,atk:i64)->Uid{
        let mut raw=[Fp::ZERO;N_ATTR];raw[Attr::MaxHp.idx()]=Fp::from_int(10000);raw[Attr::Atk.idx()]=Fp::from_int(atk);
        raw[Attr::AttackSpeed.idx()]=Fp::from_int(100);raw[Attr::BaseAttackTime.idx()]=Fp::ONE;
        let u=b.world.spawn(side,1,(Fp::ONE,Fp::ONE),AttrSet::new(raw));b.buffs.ensure_owner(u);u
    }
    fn field(cap:f64,target_atk:i64)->(Battle<NullSink>,Uid,Uid,Uid,u32){
        let mut b=Battle::new(crate::c10e_tests::data().unwrap(),&crate::c13_tests::basic(),NullSink,false).unwrap();b.deploy_queue.clear();
        let t=&mut b.level.enemies[0];t.prefab="enemy_10210_muwiz".into();
        t.talent_bb=vec![("StealAtk.steal_atk".into(),50.,None),("StealAtk.steal_atk_max".into(),cap,None)];
        t.comp=Default::default();
        let p=crate::prefab::get().enemy(&t.prefab).unwrap();
        let mut out=crate::component::CompPlan::default();
        let paths=crate::enemy_casting_steal::prepare(t,p,&mut out);
        assert_eq!(paths.len(),1);assert!(out.refused.is_empty(),"{:?}",out.refused);t.comp=out;
        b.register_comp_specs();
        let source=unit(&mut b,Side::Enemy,100);b.world.unit_meta[source as usize].native_kind="Enemy";
        b.world.enemy[source as usize]=Some(EnemyComp{template:0,block_cost:1,apply_way:2,range_radius:Fp::from_int(3),life_point_reduce:1,
            flying:false,unblockable:false,unharmful:false,always_count_as_killed:false});
        b.live_enemies.push(source);b.sched.wave_live+=1;b.comp_on_spawn(source);
        let target=unit(&mut b,Side::Ally,target_atk);let other=unit(&mut b,Side::Ally,target_atk);
        let behaviour=crate::enemy_casting_buff::compile(p,"enemy_10210_muwiz/Skills/LockDamage",&|_|None).unwrap();
        let trigger=&behaviour[0].buffs[0];assert_eq!(trigger.key,"enemy_muwiz_steal[atk]");
        let spec=super::super::components::spec_of(trigger,SourceKind::EnemyTalent,&mut b.programs);
        let spec=b.buffs.register(spec);let buff=b.add_buff(spec,source,Some(source)).unwrap();
        (b,source,target,other,buff)
    }
    fn hit(b:&mut Battle<NullSink>,source:Uid,target:Uid){
        let atk=b.world.stats[source as usize].atk;
        b.deal_buff_damage(source,target,atk,DamageType::Magical);
    }
    #[test]
    // TEXT enemy_10210_muwiz StealAtk.steal_atk "期间偷取目标一定攻击力": each ordinary damage packet transfers the original50ATK only to/from its actual source/target; the already computed packet is not retroactively rescaled.
    fn real_before_target_modifier_event_casts_the_owning_steal_ability(){
        let (mut b,source,target,other,trigger)=field(2050.,1000);
        let epoch=b.node_refusal_epoch;
        hit(&mut b,source,target);
        assert_eq!(b.world.stats[source as usize].atk,Fp::from_int(150));
        assert_eq!(b.world.stats[target as usize].atk,Fp::from_int(950));
        assert_eq!(b.world.stats[other as usize].atk,Fp::from_int(1000));
        assert!((b.world.hp[target as usize].to_f64()-9900.).abs()<0.0001);
        hit(&mut b,source,target);
        assert_eq!(b.world.stats[source as usize].atk,Fp::from_int(200));
        assert_eq!(b.world.stats[target as usize].atk,Fp::from_int(900));
        assert!((b.world.hp[target as usize].to_f64()-9750.).abs()<0.0001);
        b.remove_buff(trigger,"text_channel_interrupt");b.flush_finished_buffs_native(source);
        hit(&mut b,source,target);assert_eq!(b.world.stats[target as usize].atk,Fp::from_int(900));
        assert_eq!(b.world.stats[source as usize].atk,Fp::from_int(200));
        b.finish_unit(source,None,"damage");
        assert_eq!(b.world.stats[target as usize].atk,Fp::from_int(1000));
        assert_eq!(b.node_refusal_epoch,epoch,"{:?}",b.refused);
    }
    #[test]
    // TEXT StealAttributeAbility steal_atk_max/_keepTargetAttributeAtLeastOneAfterSteal "偷取目标一定攻击力": blackboard cap limits total stolen ATK and the authored keep-one option never reduces the target below1ATK.
    fn transfer_honors_the_real_cap_and_target_floor(){
        let (mut b,source,target,_,_)=field(120.,1000);
        for _ in 0..4{hit(&mut b,source,target);}
        assert_eq!(b.world.stats[source as usize].atk,Fp::from_int(220));assert_eq!(b.world.stats[target as usize].atk,Fp::from_int(880));
        let (mut b,source,target,_,_)=field(2050.,121);
        for _ in 0..4{hit(&mut b,source,target);}
        assert_eq!(b.world.stats[target as usize].atk,Fp::ONE);assert_eq!(b.world.stats[source as usize].atk,Fp::from_int(220));
    }
    #[test]
    // TEXT StealAttributeAbility steal_atk_max "偷取目标一定攻击力": each donor has its own bound, while the owner's final additive gain stays capped across donors.
    fn multiple_donors_keep_separate_losses_and_cap_only_owner_gain(){
        let (mut b,source,target,other,_)=field(120.,1000);
        for _ in 0..3{hit(&mut b,source,target);}
        hit(&mut b,source,other);
        assert_eq!(b.world.stats[source as usize].atk,Fp::from_int(220));
        assert_eq!(b.world.stats[target as usize].atk,Fp::from_int(880));
        assert_eq!(b.world.stats[other as usize].atk,Fp::from_int(950));
    }
    #[test]
    // TEXT StealAttributeAbility _finishOwnerBuffWhenTargetInvalid "偷取": the original false flag retains the stolen owner ATK when its target leaves, while the source's own departure restores every surviving donor.
    fn target_loss_keeps_the_authored_owner_gain_and_source_leave_restores_donors(){
        let (mut b,source,target,other,_)=field(2050.,1000);
        hit(&mut b,source,target);b.finish_unit(target,None,"damage");b.casting_steal_tick();
        assert_eq!(b.world.stats[source as usize].atk,Fp::from_int(150));
        hit(&mut b,source,other);assert_eq!(b.world.stats[source as usize].atk,Fp::from_int(200));
        assert_eq!(b.world.stats[other as usize].atk,Fp::from_int(950));
        b.finish_unit(source,None,"reach_exit");
        assert_eq!(b.world.stats[other as usize].atk,Fp::from_int(1000));
    }
}
