//! PC BasicSkill modifier and authored ActiveBuff pre/post wait lifecycle.
use crate::{battle::Battle, event::Sink, fp::Fp, world::Uid};
use crate::active_buff_wait::{Host, Kind, Wait, Yield};

#[derive(Clone, Debug)]
pub(crate) struct Pending {
    pub id: u64,
    pub spec: u32,
    pub post: bool,
    pub wait: Wait,
    pub finished_buff: Option<(u32, &'static str)>,
    timing: Option<Timing>,
    child_frames: u32,
    check_buffs: bool,
    buff_instances: Vec<u32>,
}

#[derive(Clone,Debug)]
struct Timing { pre:Fp, duration:Fp, start:Fp, early:bool }

// Native fixed yields or EasyToStart FP waits. Animation-event and target
// validity branches are rejected explicitly before publishing a coroutine.
struct FrameYield<'a> { timing:Option<&'a Timing>, now:Fp }
impl Host for FrameYield<'_> {
    fn enter(&mut self, _:u32)->Result<(),String>{Ok(())}
    fn wait_for_casting(&mut self)->Result<bool,String>{Ok(self.timing.is_some())}
    fn fixed_yield(&mut self)->Result<Yield,String>{Ok(Yield::FixedUpdate)}
    fn check_early_finish(&mut self)->Result<bool,String>{self.timing.map(|t|t.early).ok_or("ActiveBuff timing missing".into())}
    fn base_pre(&mut self)->Result<Yield,String>{Ok(Yield::BasePre)}
    fn base_post(&mut self)->Result<Yield,String>{Ok(Yield::BasePost)}
    fn duration_snapshot(&mut self)->Result<Fp,String>{self.timing.map(|t|t.duration).ok_or("ActiveBuff timing missing".into())}
    fn fixed_time(&mut self)->Result<Fp,String>{Ok(self.now)}
    fn real_start(&mut self)->Result<Fp,String>{self.timing.map(|t|t.start).ok_or("ActiveBuff timing missing".into())}
    fn wait_while_buffs(&mut self,left:Fp)->Result<Yield,String>{Ok(Yield::WhileBuffs(left))}
}

impl Pending {
    fn begin_wait(&mut self,now:Fp)->Result<(),String>{
        let y=self.wait.move_next(&mut FrameYield{timing:self.timing.as_ref(),now})?
            .ok_or("ActiveBuff initial wait did not yield")?;
        self.check_buffs=matches!(y,Yield::WhileBuffs(_));
        let time=match y {
            Yield::FixedUpdate=>{self.child_frames=1;return Ok(());},
            Yield::BasePre=>self.timing.as_ref().ok_or("ActiveBuff pre timing missing")?.pre,
            Yield::BasePost=>{let t=self.timing.as_ref().ok_or("ActiveBuff post timing missing")?;(t.duration-(now-t.start)).max(Fp::ZERO)},
            Yield::WhileBuffs(time)=>time,
        };
        // AsyncUtil FP wait always yields once, even for a zero duration.
        self.child_frames=crate::g3f::round_fp_to_i32(time.div(crate::battle::FIXED_DELTA_TIME)).max(1) as u32;
        Ok(())
    }
}

impl<S:Sink> Battle<S> {
    pub(crate) fn basic_skill_modifier_mask(&self, u:Uid)->u32 {
        if !self.basic_skill_registered.contains(&u) {return 0;}
        let recover=self.skill_state(u).and_then(|s|self.ops[s.def as usize].skill.as_ref())
            .and_then(|s|s.recover_sp_when_affecting());
        if recover==Some(false) {crate::buff::ABN_SP_RECOVER_STOPPED} else {0}
    }

    fn basic_skill_register(&mut self,u:Uid,on:bool){
        let changed=if on {self.basic_skill_registered.insert(u)} else {self.basic_skill_registered.remove(&u)};
        if changed {
            let pre=self.world.attrs[u as usize];
            self.recompute_attrs(u,&pre);
        }
    }

    /// OnCastSucceed995da0: the skill itself is the modifier identity.
    pub(crate) fn basic_skill_cast_succeeded(&mut self,u:Uid){
        let Some(s)=self.skill_state(u)else{return;};
        let recover=self.ops[s.def as usize].skill.as_ref().and_then(|s|s.recover_sp_when_affecting());
        let used_up=!self.skill_limit_ready(u);
        if recover==Some(false)||used_up {self.basic_skill_register(u,true);}
        if used_up {
            self.sync_sp_recovery_rate(u);
            if let Some(t)=self.world.sp_recovery_timer[u as usize].as_mut(){
                // SpController.MarkInvalid73b6c0 -> PeriodicTimer.MarkInvalid.
                t.period=-Fp::ONE;t.remaining=-Fp::ONE;
            }
        }
        // BuffDuringSkill.OnSkillStart belongs to BasicSkill.OnCastSucceed,
        // before the primary ability's pre-delay and OnSpellStart.
        let t=s.def as usize;
        let count=self.ops[t].skill.as_ref().and_then(|d|d.prefab.as_ref()).map_or(0,|p|p.skill_start.len());
        for spec in self.skill_buff_specs[t].iter().take(count).copied().collect::<Vec<_>>() {
            if let Some(buff)=self.add_buff(spec,u,Some(u)){self.basic_skill_buffs.entry(u).or_default().push(buff);}
        }
        self.skill_subtalents_changed(u,true);
    }

    /// Character.OnTickaa4570 calls BasicSkill.Tick after Entity's SP and
    /// ability updates. UpdateSpRecovery998830 alone removes this modifier.
    pub(crate) fn basic_skill_tick(&mut self,u:Uid){
        if !self.world.alive[u as usize] {return;}
        let Some(s)=self.skill_state(u)else{return;};
        let recover=self.ops[s.def as usize].skill.as_ref().and_then(|s|s.recover_sp_when_affecting());
        if recover==Some(false)&&self.skill_limit_ready(u){
            let affecting=s.active.is_some()||(self.world.op_skill_cast[u as usize].is_some()&&!self.basic_skill_chants.contains_key(&u))
                ||self.world.comp[u as usize].as_ref().and_then(|s|s.appear_cast.as_ref()).is_some_and(|p|p.phase!=crate::predefined_summon::AppearPhase::Begin)
                ||self.basic_skill_casts.contains_key(&u)||self.skill_cast_holds.contains_key(&u);
            self.basic_skill_register(u,affecting);
        }
        // CastSkill.OnTick9ae2d0: automatic use follows BasicSkill.OnTick,
        // independently of the attack FSM and its cooldown.
        if !self.skill_locked(u) && self.world.abnormal[u as usize]&crate::buff::ABN_STUNNED==0 {
            self.skill_auto(u);
        }
    }

    pub(crate) fn start_active_buff_fixed_yields(&mut self,u:Uid,spec:u32)->Result<bool,String>{
        let def=self.skill_state(u).and_then(|s|self.ops[s.def as usize].skill.as_ref()).ok_or("BasicSkill owner/definition missing")?;
        if def.prefab.as_ref().is_some_and(|p| p.custom_recover_sp.is_some()) {
            return Ok(false);
        }
        let native=def.prefab_id.as_deref().ok_or_else(||"BasicSkill.prefabId producer missing".into())
            .and_then(crate::opskill::active_buff_fixed_yields_asset);
        match native {
            Ok(true)=>{},
            Ok(false)=>return Ok(false), // another primary class or its animation wait
            Err(why)=>return Err(why),
        }
        let prefab=def.prefab_id.as_deref().ok_or("BasicSkill.prefabId missing")?;
        let input=crate::opskill::active_buff_cast_asset(prefab)?.ok_or("ActiveBuff component missing")?;
        let timing=if crate::active_buff_wait::original_bool(input,"_waitForCasting")? {
            if crate::active_buff_wait::original_bool(input,"_waitForAttackEvent")? {
                return Err(format!("{prefab}: EasyToStart animation event19 Host pending"));
            }
            if crate::active_buff_wait::original_bool(input,"_interuptIfTargetDead")? {
                return Err(format!("{prefab}: EasyToStart target-validity wait Host pending"));
            }
            let pre=input.other_fields.get("_preDelay").and_then(serde_json::Value::as_f64)
                .filter(|v|v.is_finite()).ok_or("ActiveBuff original _preDelay missing")? as f32;
            let board=def.native_blackboard.as_ref().map_err(Clone::clone)?;
            Some(Timing{pre:Fp::from_f32(pre),duration:crate::active_buff_lifetime::set_lifetime(input,Some(board))?,
                start:self.play_time,early:crate::active_buff_wait::original_bool(input,"_checkBuffEarlyFinish")?})
        }else{None};
        self.native_next_coroutine=self.native_next_coroutine.wrapping_add(1);
        let id=self.native_next_coroutine;
        let mut pending=Pending{id,spec,post:false,wait:Wait::new(Kind::Pre),finished_buff:None,timing,
            child_frames:0,check_buffs:false,buff_instances:Vec::new()};
        pending.begin_wait(self.play_time)?;
        self.basic_skill_casts.insert(u,pending);
        self.native_coroutines.push((id,crate::common_ability::NativeCoroutineTarget::OperatorSkill(u)));
        Ok(true)
    }

    /// Unit.OnSwitchMode restarts the running FSM. When a skill's
    /// already-cast owner Buff requests it, the reentered SkillState has no
    /// remaining start request. BasicSkill._DoStartSkill returns to
    /// Idle while the attached ability keeps its independent duration wait.
    /// A fixed-yield cast already releases the state on its next callback.
    pub(crate) fn restart_active_buff_skill_state(&mut self, owner: Uid, buff: Option<u32>) {
        let u = owner as usize;
        if self.world.op_state[u] != crate::systems::combat::OP_SKILL
            || self.world.op_skill_cast[u].is_none()
            || !self.basic_skill_casts.get(&owner).is_some_and(|pending|
                pending.post && pending.timing.is_some())
            || !self.skill_state(owner).is_some_and(|state| state.active.is_some())
        {
            return;
        }
        let Some(buff) = buff else { return };
        let inst = self.buffs.insts[buff as usize];
        if inst.owner == owner && inst.source == Some(owner)
            && self.buffs.specs[inst.spec as usize].source_kind == crate::buff::SourceKind::Skill
        {
            self.world.op_skill_cast[u] = None;
            self.world.op_state[u] = crate::systems::combat::OP_IDLE;
        }
    }

    pub(crate) fn begin_skill_spell(&mut self,u:Uid,spec:u32)->bool{
        match self.start_active_buff_fixed_yields(u,spec){
            Ok(true)=>true,
            Ok(false)=>{self.skill_spell(u,spec);true},
            Err(why)=>{self.refuse(crate::backend::Mech::OperatorSkillState,why);false}
        }
    }

    pub(crate) fn basic_skill_coroutine_tick(&mut self,id:u64,u:Uid){
        if !self.basic_skill_casts.get(&u).is_some_and(|p|p.id==id){return;}
        if !self.world.alive[u as usize]{self.basic_skill_casts.remove(&u);return;}
        let mut p=self.basic_skill_casts.remove(&u).unwrap();
        // WaitWhile checks actual returned Buff ObjectPtrs before incrementing
        // its integer frame counter; a finished object never keeps it alive.
        let waiting=p.check_buffs&&p.buff_instances.iter().any(|&b|!self.buffs.insts[b as usize].finished);
        p.child_frames=p.child_frames.saturating_sub(1);
        if p.child_frames>0&&(!p.check_buffs||waiting){self.basic_skill_casts.insert(u,p);return;}
        match p.wait.move_next(&mut FrameYield{timing:p.timing.as_ref(),now:self.play_time}){
            Ok(None)=>{},
            other=>{self.basic_skill_casts.insert(u,p);self.refuse(crate::backend::Mech::OperatorSkillState,format!("ActiveBuff resumed fixed yield: {other:?}"));return;}
        }
        if p.post {
            if self.world.op_skill_cast[u as usize].is_some() {
                self.world.op_skill_cast[u as usize]=None;
                if self.world.op_state[u as usize]==crate::systems::combat::OP_SKILL {
                    self.world.op_state[u as usize]=crate::systems::combat::OP_IDLE;
                }
            }
            if let Some((buff,why))=p.finished_buff {self.skill_buff_finished(buff,why);}
            return;
        }
        p.post=true;p.wait=Wait::new(Kind::Post);
        let spec=p.spec;
        // Publish casting before spell callbacks, including instant Buffs.
        self.basic_skill_casts.insert(u,p);
        self.skill_spell(u,spec);
        let Some(mut p)=self.basic_skill_casts.remove(&u).filter(|p|p.id==id)else{return;};
        if p.timing.as_ref().is_some_and(|t|t.early) {
            match self.active_buff_cast_instances(u){
                Ok(ids)=>p.buff_instances=ids,
                Err(why)=>{self.refuse(crate::backend::Mech::OperatorSkillState,why);return;}
            }
        }
        if let Err(why)=p.begin_wait(self.play_time){self.refuse(crate::backend::Mech::OperatorSkillState,why);return;}
        self.basic_skill_casts.insert(u,p);
    }

    fn active_buff_cast_instances(&self,u:Uid)->Result<Vec<u32>,String>{
        let def=self.skill_state(u).and_then(|s|self.ops[s.def as usize].skill.as_ref()).ok_or("ActiveBuff skill definition missing")?;
        let input=crate::opskill::active_buff_cast_asset(def.prefab_id.as_deref().ok_or("prefabId missing")?)?.ok_or("ActiveBuff original input missing")?;
        let mut ids=Vec::new();
        for raw in input.buffs.as_array().ok_or("ActiveBuff BuffData[] missing")? {
            let key=raw.get("buffKey").and_then(serde_json::Value::as_str).ok_or("ActiveBuff original buffKey missing")?;
            let instances:Vec<_>=self.world.op[u as usize].as_ref().ok_or("ActiveBuff owner missing")?.skill_buffs.iter().copied()
                .filter(|&b|self.buffs.spec_of(b).key==key).collect();
            if instances.is_empty(){return Err(format!("ActiveBuff returned Buff ObjectPtr Host missing: {key}"));}
            ids.extend(instances);
        }
        Ok(ids)
    }
}
