//! Animated target casts use the ordinary skill orders, SP, Buff and damage paths.
use crate::{battle::Battle, event::Sink, fp::Fp, world::Uid};

impl<S:Sink> Battle<S> {
    fn target_skill_plan(&self, uid:Uid)->Option<std::sync::Arc<crate::target_skill::Plan>> {
        let s=self.skill_state(uid)?;
        self.ops[s.def as usize].skill.as_ref()?.prefab.as_ref()?.target_cast.clone()
    }
    fn target_skill_targets(&mut self, uid:Uid, plan:&crate::target_skill::Plan)->Result<Vec<Uid>,String> {
        let s=self.skill_state(uid).ok_or("target skill state absent")?;
        let range=self.ops[s.def as usize].skill_range.clone().ok_or("target skill range data absent")?;
        self.set_range_grid(uid,&range);
        let result=self.find_selector_targets_rng(uid,uid,&plan.selector,&[]);
        self.rebuild_range(uid);
        result
    }
    pub(crate) fn target_skill_ready(&mut self, uid:Uid)->bool {
        let Some(plan)=self.target_skill_plan(uid) else {return true;};
        match self.target_skill_targets(uid,&plan) {
            Ok(targets)=>!targets.is_empty(),
            Err(e)=>{self.refuse(crate::backend::Mech::SkillCastOther,e);false}
        }
    }
    pub(crate) fn start_target_skill(&mut self, uid:Uid, spec:u32)->bool {
        let Some(plan)=self.target_skill_plan(uid) else {return false;};
        let u=uid as usize;
        let dir=self.world.op[u].as_ref().expect("target skill owner").range_dir;
        let timing=match plan.timing(dir) {Ok(t)=>t,Err(e)=>{self.refuse(crate::backend::Mech::SkillCastOther,e);return false;}};
        let period=self.world.attack[u].expect("target skill attack time").timer.period;
        let (duration,hit)=timing.times_first(period,true);
        // [STUB CastSkill] A-9806: the source ability owns the hit and end
        // delays. Preserve the normal attack cooldown; only interrupt its cast.
        self.world.op_cast[u]=None;
        self.world.op_state[u]=crate::systems::combat::OP_SKILL;
        self.world.op_skill_cast[u]=Some((3,self.frame,hit));
        self.env_skill_event(uid,true);
        let Some(mut state)=self.skill_state(uid) else{return false;};
        state.active=self.add_buff(spec,uid,Some(uid));
        self.set_skill_state(uid,state);
        self.skill_active_since.insert(uid,self.frame);
        let ids=self.skill_buff_specs[state.def as usize].clone();
        for id in ids.into_iter().take(plan.owner_buffs) {
            if let Some(b)=self.add_buff(id,uid,Some(uid)) {
                self.world.op[u].as_mut().unwrap().skill_buffs.push(b);
            }
        }
        // Keep the total source duration in the active skill instance. It
        // ends after the post-delay; an unrelated Buff cannot finish the cast.
        if let Some(b)=state.active {self.buffs.insts[b as usize].remaining=Some(duration);}
        true
    }
    pub(crate) fn step_target_skill(&mut self, uid:Uid)->bool {
        let Some(plan)=self.target_skill_plan(uid) else {return false;};
        let u=uid as usize;
        let Some((stage,at,left))=self.world.op_skill_cast[u] else{return false;};
        if stage!=3 && stage!=4 {return false;}
        self.op_cooldown_tick(uid);
        if self.frame<=at{return true;}
        let active=self.skill_state(uid).and_then(|s|s.active);
        if active.is_none() || !self.world.alive[u] {
            self.world.op_skill_cast[u]=None;
            self.world.op_state[u]=crate::systems::combat::OP_IDLE;
            return true;
        }
        if stage==3 {
            let left=left-self.dt;
            if left>Fp::ZERO {self.world.op_skill_cast[u]=Some((3,self.frame,left));return true;}
            // _selectTargetTiming=1 selects again on the first OnAttack.
            let targets=match self.target_skill_targets(uid,&plan) {
                Ok(t)=>t,Err(e)=>{self.refuse(crate::backend::Mech::SkillCastOther,e);Vec::new()}
            };
            let state=self.skill_state(uid).unwrap();
            let ids=self.skill_buff_specs[state.def as usize].clone();
            for target in targets {
                for &id in ids.iter().skip(plan.owner_buffs) {
                    let epoch=self.node_refusal_epoch;
                    self.add_buff(id,target,Some(uid));
                    if self.node_refusal_epoch!=epoch {return true;}
                }
            }
            self.world.op_skill_cast[u]=Some((4,self.frame,Fp::ZERO));
        }
        true
    }
}
