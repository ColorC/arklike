//! [STUB ProjectileAuraAbility/ModifyCharacterSkillAbilityBlackboard]
//! Read the real healing selector and the three existing alchemy carriers.
use crate::{battle::Battle,equipment_talent_extensions::Kind,equipment_talent_hosts::Kind as Host,event::Sink,fp::Fp,world::Uid};
impl<S:Sink> Battle<S>{
    fn equipment_extensions(&self,o:Uid)->Vec<Kind>{
        if !self.world.alive[o as usize]||self.world.disappeared[o as usize]{return vec![];}
        self.world.op[o as usize].as_ref().map_or_else(Vec::new,|c|self.ops[c.template as usize].equipment_talent_hosts.iter().filter_map(|p|if let Host::Extension(k)=&p.kind{Some(k.clone())}else{None}).collect())
    }
    pub(crate) fn equipment_talent_heal_targets(&self,o:Uid,base:usize)->usize{
        let base=self.equipment_mode_extra_heal_targets(o,base);
        self.equipment_extensions(o).into_iter().fold(base,|n,k|if let Kind::HealTargets{count}=k{n.max(count)}else{n})
    }
    pub(crate) fn equipment_talent_alchemy_sp(&self,o:Uid)->Fp{
        // GlobalRange + _onlySourceIsMe=false: any friendly real alchemy
        // projectile qualifies, including one cast by another friendly source.
        if !(self.area_has_friendly_alchemy(o)||self.replacement_has_friendly_alchemy(o)||self.healing_has_friendly_alchemy(o)){return Fp::ZERO;}
        self.equipment_extensions(o).into_iter().fold(Fp::ZERO,|n,k|if let Kind::AlchemySp{value}=k{n.max(value)}else{n})
    }
}
