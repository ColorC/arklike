//! [STUB ON_OUTPUT_DAMAGE/PassiveAttachmentAbility/CheckOtherCharacterInRange]
//! Uses the ordinary output/heal/deploy receipts and battle clock. Target
//! packets never manufacture another ordinary heal or another ability spell.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{BuffSpec,SourceKind},data::DamageType,equipment_mode_hosts::Plan as Mode,equipment_mode_remaining::Plan,event::Sink,fp::Fp,world::{Uid,World}};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Runtime{
    penetration:BTreeMap<(Uid,usize),(u32,Fp)>,
    healing:BTreeMap<(Uid,Uid,usize),Vec<Pulse>>,
}
struct Pulse{value:Fp,element:Fp,next:Fp,end:Fp}
impl<S:Sink> Battle<S>{
    fn remaining_mode_plans(&self,o:Uid)->Vec<(usize,Plan)>{
        // PassiveBuffAbility detaches at owner finish; its penetration child
        // is derived with finishDerivedBuffIfParentFinish. Attached HoT pulses
        // below live on the recipient and do not consult this owner predicate.
        if !self.world.alive[o as usize]||self.world.disappeared[o as usize]||self.world.unit_meta[o as usize].token_host.is_some(){return vec![];}
        self.mode_plans(o).into_iter().filter_map(|(i,p)|match p{Mode::Remaining(p)=>Some((i,p)),_=>None}).collect()
    }
    pub(crate) fn equipment_mode_remaining_deploy(&mut self,o:Uid){
        for (_,p)in self.remaining_mode_plans(o){
            let mods=match p{
                Plan::DamagePen{speed,..}=>vec![(Attr::AttackSpeed,FormulaItem::Addition,speed)],
                Plan::DeployAlone{atk,speed,grid}=>{
                    let own=World::cell_of(self.world.pos[o as usize]);
                    let blocked=self.live_ops.iter().copied().any(|t|{
                        if t==o||!self.world.alive[t as usize]||self.world.side[t as usize]!=self.world.side[o as usize]{return false;}
                        let c=World::cell_of(self.world.pos[t as usize]);
                        grid.contains(&(c.row-own.row,c.col-own.col))
                    });
                    if blocked{continue;}
                    vec![(Attr::Atk,FormulaItem::Multiplier,atk),(Attr::AttackSpeed,FormulaItem::Addition,speed)]
                },
                Plan::NormalHot{..}=>continue,
            };
            let s=self.buffs.register(BuffSpec::simple("module_remaining_deploy",SourceKind::Talent,None,mods));
            self.add_buff(s,o,Some(o));
        }
    }
    /// ON_OUTPUT_DAMAGE runs after this packet's formula and before target
    /// evasion. Its new layer is visible to the next formula, including another
    /// hit in the same real multi-hit ability. BUFF damage is not filtered.
    pub(crate) fn equipment_mode_remaining_output(&mut self,source:Option<Uid>){
        let Some(o)=source else{return;};
        for(i,p)in self.remaining_mode_plans(o){if let Plan::DamagePen{cap,life,..}=p{
            let state=self.equipment_mode_runtime.remaining.penetration.entry((o,i)).or_insert((0,Fp::ZERO));
            if self.play_time>=state.1{state.0=0;}
            state.0=state.0.saturating_add(1).min(cap);state.1=self.play_time+life;
        }}
    }
    pub(crate) fn equipment_mode_remaining_pen(&self,source:Option<Uid>,ty:DamageType)->Fp{
        let Some(o)=source.filter(|_|ty==DamageType::Physical)else{return Fp::ZERO;};
        self.remaining_mode_plans(o).into_iter().filter_map(|(i,p)|match p{
            Plan::DamagePen{each,..}=>self.equipment_mode_runtime.remaining.penetration.get(&(o,i)).filter(|(_,until)|self.play_time<*until).map(|(n,_)|each.mul(Fp::from_int(*n as i64))),_=>None,
        }).fold(Fp::ZERO,|a,b|a+b)
    }
    pub(crate) fn equipment_mode_remaining_normal_heal(&mut self,o:Uid,t:Uid,amount:Fp){
        if !self.world.alive[t as usize]||self.world.side[o as usize]!=self.world.side[t as usize]||self.world.abnormal[t as usize]&crate::buff::ABN_HEAL_FREE!=0{return;}
        for(i,p)in self.remaining_mode_plans(o){if let Plan::NormalHot{scale,life,cap,element}=p{
            let list=self.equipment_mode_runtime.remaining.healing.entry((o,t,i)).or_default();
            list.retain(|s|s.end>self.play_time);
            if list.len()>=cap as usize{list.remove(0);}
            list.push(Pulse{value:amount.mul(scale),element:amount.mul(scale).mul(element),next:self.play_time+Fp::ONE,end:self.play_time+life});
        }}
    }
    pub(crate) fn equipment_mode_remaining_tick(&mut self){
        let now=self.play_time;
        self.equipment_mode_runtime.remaining.penetration.retain(|_,(_,end)|now<*end);
        let all=std::mem::take(&mut self.equipment_mode_runtime.remaining.healing);
        for((o,t,i),list)in all{
            if !self.world.alive[t as usize]{continue;}
            let mut keep=vec![];
            for mut s in list{
                if now>=s.next&&s.next<=s.end{
                    self.heal_from(Some(o),t,s.value);
                    if self.world.abnormal[t as usize]&crate::buff::ABN_HEAL_FREE==0{self.healing_element(o,t,s.element);}
                    s.next+=Fp::ONE;
                }
                if s.next<=s.end{keep.push(s);}
            }
            if !keep.is_empty(){self.equipment_mode_runtime.remaining.healing.insert((o,t,i),keep);}
        }
    }
}
