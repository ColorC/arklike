//! [STUB DeckBuffTalent/FilterBuffToggleChecker/ProfessionCntToggleChecker]
//! Conditions use the ordinary skill state, applied-status stack host and
//! elemental burst windows. Recipient selection never counts summons as cards.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,data::DamageType,equipment_native_conditions_remaining::Kind,equipment_talent_hosts::{Kind as Host,Mods,Plan},event::Sink,fp::Fp,world::Uid};
impl<S:Sink> Battle<S>{
    fn native_conditions_character(&self,o:Uid)->bool{
        self.world.alive[o as usize]&&!self.world.disappeared[o as usize]&&self.world.unit_meta[o as usize].actual_character
            &&self.world.op[o as usize].as_ref().is_some_and(|x|crate::talent_small_a::category(&self.ops[x.template as usize].profession)&639!=0)
    }
    fn native_conditions_member(&self,o:Uid,p:&Plan)->bool{
        p.members.contains(&self.world.unit_meta[o as usize].id)||self.world.unit_meta[o as usize].filter_tags.contains(&p.tag)
    }
    pub(super) fn native_conditions_mods(&self,source:Option<Uid>,p:&Plan,k:&Kind)->Vec<(Uid,Mods)>{
        match k{
            Kind::StudentAttack{each,cap}=>{
                let count=self.live_ops.iter().copied().filter(|&o|self.native_conditions_character(o)&&self.native_conditions_member(o,p)&&self.skill_state(o).is_some_and(|s|s.active.is_some())).count();
                let value=each.mul(Fp::from_int(count as i64)).min(*cap);
                self.live_ops.iter().copied().filter(|&o|self.native_conditions_character(o)&&self.native_conditions_member(o,p)&&self.world.side[o as usize]==crate::event::Side::Ally).map(|o|(o,vec![(Attr::Atk,FormulaItem::Multiplier,value)])).collect()
            },
            Kind::FullStackAttack{key,atk,cap}=>{
                let Some(o)=source else{return vec![];};
                let full=self.buffs.by_owner.get(o as usize).into_iter().flatten().any(|&b|!self.buffs.insts[b as usize].finished&&self.buffs.spec_of(b).key==*key)
                    ||self.global_talent_stack_count(o,crate::talent_global_aura::Kind::SlowStacks)>=*cap;
                if full{vec![(o,vec![(Attr::Atk,FormulaItem::Multiplier,*atk)])]}else{vec![]}
            },
            Kind::BurningMagic{..}=>vec![],
        }
    }
    pub(crate) fn native_conditions_magic_scale(&self,src:Option<Uid>,dst:Uid,ty:DamageType)->Fp{
        let Some(src)=src else{return Fp::ONE;};
        if ty!=DamageType::Magical||self.world.side[src as usize]==self.world.side[dst as usize]||self.world.element[dst as usize].until[3]<=self.play_time{return Fp::ONE;}
        let mut result=Fp::ONE;
        for (_,_,source,p) in self.equipment_host_sources(){
            let (Some(o),Host::NativeConditions(Kind::BurningMagic{count,scale,global}))=(source,&p.kind)else{continue;};
            if self.world.side[src as usize]!=self.world.side[o as usize]{continue;}
            let n=self.live_ops.iter().copied().filter(|&t|self.native_conditions_character(t)&&self.world.side[t as usize]==self.world.side[o as usize]).count();
            if n<*count as usize{continue;}
            let third_mode=p.skill_index==2&&self.skill_state(o).is_some_and(|s|s.active.is_some());
            if *global&&third_mode&&self.native_conditions_character(src)||!*global&&!third_mode&&src==o{result=result.max(*scale);}
        }
        result
    }
}
