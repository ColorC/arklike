//! Bounded BurstAttackGroup normal-child runtime. No mode/owner ID dispatch.
use crate::{battle::Battle,event::Sink,world::Uid};
use std::sync::Arc;

impl<S:Sink> Battle<S>{
    pub(crate) fn native_burst_plan(&self,owner:Uid)->Result<Option<Arc<crate::burst_attack::Plan>>,String>{
        let Some(op)=self.world.op[owner as usize].as_ref()else{return Ok(None);};
        let Some(plan)=self.ops[op.template as usize].skill.as_ref().and_then(|s|s.prefab.as_ref()).and_then(|p|p.native_burst.clone())else{return Ok(None);};
        let state=self.world.comp[owner as usize].as_ref().filter(|s|s.mode_present&&s.mode_known).ok_or("Burst actual mode field unproduced")?;
        if state.mode!=plan.mode{return Ok(None);}
        if !self.ammo_active(owner){return Err("Burst native progress/count producer uninitialized".into());}
        Ok(Some(plan))
    }

    /// BuffToOwner is before BehaviourLink's linked counter in the original
    /// child's component order. Its GetRemainingCount snapshot precedes the
    /// countEvent4 consumer; the existing count Host consumes once afterward.
    pub(crate) fn native_burst_spell_before_count(&mut self,owner:Uid)->Result<(),String>{
        let Some(plan)=self.native_burst_plan(owner)?else{return Ok(());};
        for buff in &plan.spell_buffs{
            let spec=crate::systems::components::spec_of(buff,crate::buff::SourceKind::Skill,&mut self.programs);
            let id=self.buffs.register(spec);
            if !buff.peek.is_empty(){self.spec_peek.insert(id,buff.peek.clone());}
            let before=self.node_refusal_epoch;
            self.add_buff(id,owner,Some(owner));
            if self.node_refusal_epoch!=before{return Err("Burst original normal-child Buff callback refused".into());}
        }
        Ok(())
    }

    /// UseDiscardAbility9a7c50 routes to the separate _burstAttack config.
    /// The normal contract may not substitute the former instantaneous volley.
    pub(crate) fn native_burst_close(&self,owner:Uid)->Result<bool,String>{
        if self.native_burst_plan(owner)?.is_none(){return Ok(false);}
        Err("BurstAttackGroup closing child coroutine/targets/projectile Host pending (fdf220/9a7c50)".into())
    }
}
