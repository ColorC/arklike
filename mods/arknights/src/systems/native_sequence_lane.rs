//! PC91 AbilitySequenceGroup callback lane, including nested groups and loops. Children run through
//! the actual CastingBuff leaf Cast/Spell/Finish Host; no future child timer
//! or nominal group duration is a substitute for a child FinishCallback.
use crate::{
    battle::Battle,
    enemy_casting_buff::{Cast, NativeFinish, NativeSequence, NativeLeafClock, Plan, SequenceCallback},
    event::Sink,
    fp::Fp,
    world::Uid,
};
use std::sync::Arc;

impl<S: Sink> Battle<S> {
    /// Start a sequence child through the ordinary cast lifecycle, then bind
    /// the source callback to that concrete child key. Zero-time children use
    /// the shared coroutine queue so their authored spell and finish happen
    /// in the same scheduler phase as native EmptyAnimator leaves.
    pub(super) fn casting_start_attached_sequence(
        &mut self,
        owner: Uid,
        key: usize,
        target: Option<Uid>,
        plan: Arc<Plan>,
        callback: SequenceCallback,
    ) -> bool {
        if let Err(why)=self.casting_cleanup_for_next_cast(owner,key,&plan){
            self.refuse(crate::backend::Mech::EnemySkill,why);return false;
        }
        if !self.casting_start_attached(owner, key, target, plan.clone()) {
            return false;
        }
        let Some(cast_id) = self
            .enemy_casting_held
            .casts
            .get(&(owner, key))
            .map(|cast| cast.id)
        else {
            return false;
        };
        self.enemy_casting_held
            .native_sequence_callbacks
            .insert((owner, key), callback);
        let clock=if plan.children.is_empty()&&plan.hit_count<=1&&plan.active_buff.is_none()&&plan.extra.is_none()&&plan.line.is_none()&&plan.movement.is_none()&&plan.tile.is_none() {
            match self.native_sequence_clock(owner,&plan){Ok(v)=>v,Err(why)=>{self.refuse(crate::backend::Mech::EnemySkill,why);self.casting_stop_exact(owner,key,NativeFinish{reason:1,reset_cd:false});return false;}}
        }else{None};
        if let Some(clock)=clock {
            let values=match self.native_sequence_clock_values(owner,clock){Ok(v)=>v,Err(why)=>{self.refuse(crate::backend::Mech::EnemySkill,why);self.casting_stop_exact(owner,key,NativeFinish{reason:1,reset_cd:false});return false;}};
            let timeout=if clock.waits_event(){values.duration}else{values.pre_delay};
            let frames=match crate::common_ability::wait_frames(timeout,self.dt.as_f32()){Ok(v)=>v,Err(why)=>{self.refuse(crate::backend::Mech::EnemySkill,why);return false;}};
            self.enemy_casting_held.native_leaf_clocks.insert((owner,key),NativeLeafClock{clock,start:self.play_time,duration:values.duration,frames_left:frames,event_position:0.0,event_speed:values.event_speed,event_received:false});
        }
        if clock.is_some() || plan.children.is_empty()&&plan.pre_delay==Fp::ZERO&&plan.duration==Fp::ZERO {
            self.native_next_coroutine = self.native_next_coroutine.wrapping_add(1);
            let routine = self.native_next_coroutine;
            self.enemy_casting_held
                .native_zero_waits
                .insert((owner, key), (routine, cast_id, false));
            self.native_coroutines.push((
                routine,
                crate::common_ability::NativeCoroutineTarget::CastingLeaf {
                    owner,
                    key,
                    cast_id,
                },
            ));
        }
        true
    }

    /// Stop a concrete cast while retaining the sequence callback contract.
    /// `casting_stop` derives the native completion reason from the cast clock
    /// and invokes `native_sequence_child_finished` after cleanup.
    pub(super) fn casting_stop_exact(
        &mut self,
        owner: Uid,
        key: usize,
        finish: NativeFinish,
    ) {
        self.enemy_casting_held.native_zero_waits.remove(&(owner, key));
        self.enemy_casting_held.native_leaf_clocks.remove(&(owner,key));
        self.casting_stop_reason(owner, key, Some(finish));
    }

    /// Native Ability.CleanupForNextCast602120 stops owned coroutines,
    /// clears m_onCastedOnce/isCasting/castStartFrame; Standard5fc500 clears
    /// m_castTargets/isPredelay. Empty DoCast.Dispose51df60 emits no Finish.
    /// Native identity is owner+path+class, independent of transport Cast key.
    pub(super) fn casting_cleanup_for_next_cast(&mut self,owner:Uid,key:usize,plan:&Plan)->Result<(),String>{
        if !matches!(plan.class.as_str(),"MeleeAttack"|"RangedAttack"|"MultiMeleeAttack"|"MultiRangedAttack"|"AnimatedActionToOwnerAbility"|"AnimatedActionToTargetAbility"|"EmptyAnimatedAbility"|"ActiveBuffAbility"|"SummonEnemyToTileAbility"|"ChannelingMeleeAttack"|"CrossRangedAttack"|"PycjmpJumpAbility"|"SpawnTokenOnTileAbility"|"AbilitySequenceGroup"|"AbilityParallelGroup"|"AbilityFirstSucceedGroup"|"AbilityRandomGroup"|"AbilitySelectableGroup") {
            return Err("Sequence leaf CleanupForNextCast virtual Host unavailable".into());
        }
        let old=self.enemy_casting_held.casts.iter().filter(|((u,_),c)|*u==owner&&c.plan.path==plan.path&&c.plan.class==plan.class).map(|((_,k),c)|(*k,c.id)).collect::<Vec<_>>();
        for (k,id) in old {
            self.enemy_casting_held.casts.remove(&(owner,k));
            self.enemy_casting_held.native_zero_waits.remove(&(owner,k));
            self.enemy_casting_held.native_leaf_clocks.remove(&(owner,k));
            self.enemy_casting_held.native_sequences.remove(&(owner,k));
            self.enemy_casting_held.native_sequence_callbacks.remove(&(owner,k));
            self.native_coroutines.retain(|(_,target)|!matches!(target,crate::common_ability::NativeCoroutineTarget::CastingLeaf{owner:u,key:k0,cast_id}if*u==owner&&*k0==k&&*cast_id==id));
        }
        self.enemy_casting_held.cast_targets.targets.remove(&(owner,plan.path.clone()));
        let _=key;Ok(())
    }

    fn native_sequence_clock(&self,owner:Uid,plan:&Plan)->Result<Option<crate::enemy_slot_clock::Clock>,String>{
        // The current UnitMode is an actual native hook producer. A detached
        // mode cannot be replaced with mode0 merely because it has a clip.
        let mode=self.world.comp[owner as usize].as_ref().filter(|s|s.mode_known&&s.mode_present)
            .map(|s|s.mode as usize).ok_or("native Sequence attached mode missing")?;
        crate::enemy_slot_clock::for_sequence(&plan.path,&plan.class,mode)
    }

    fn native_sequence_clock_values(&self,owner:Uid,clock:crate::enemy_slot_clock::Clock)->Result<crate::enemy_slot_clock::Values,String>{
        let attack=if clock.time_mode==0 {self.world.attack[owner as usize].as_ref().ok_or("native Sequence owner attackTime missing")?.timer.period}else{Fp::ZERO};
        let (slow,anim)=if clock.affected(){(self.entity_slow_down(owner)?,self.entity_anim_slow_down(owner)?)}else{(Fp::ONE,Fp::ONE)};
        clock.values(attack,slow,anim)
    }

    /// Bind virtual cooldown and animation hooks from the actual owner.
    /// The serialized parent duration never replaces child FinishCallbacks.
    pub(super) fn native_sequence_bound_plan(&self,owner:Uid,plan:&Arc<Plan>)->Result<Arc<Plan>,String>{
        let mut bound=(**plan).clone();
        bound.children=plan.children.iter().map(|c|self.native_sequence_bound_plan(owner,c)).collect::<Result<_,_>>()?;
        if let Some(cfg)=&plan.native_sequence {
            bound.native_period=if cfg.time_mode==0 {
                self.world.attack[owner as usize].as_ref().ok_or("native Sequence owner attackTime missing")?.timer.period
            }else if let Some(timer)=self.enemy_casting_held.native_child_timers.get(&(owner,plan.path.clone())) {timer.period}
            else if !cfg.update_after_attach {plan.native_period}
            else {plan.native_group_clock.as_ref().ok_or("native Sequence group clock missing")?.cached_period(&bound.children)?};
        }else if let Some(cfg)=&plan.native_group_clock {
            bound.native_period=if cfg.owner_attack_time&&cfg.time_mode==0 {
                self.world.attack[owner as usize].as_ref().ok_or("native group owner attackTime missing")?.timer.period
            }else if let Some(timer)=self.enemy_casting_held.native_child_timers.get(&(owner,plan.path.clone())) {timer.period}
            else if cfg.update_after_attach {cfg.cached_period(&bound.children)?}
            else {plan.native_period};
        }else if let Some(clock)=self.native_sequence_clock(owner,plan)? {
            let values=self.native_sequence_clock_values(owner,clock)?;
            bound.native_period=values.cooldown;
            // Special payloads retain their independently owned completion.
            if plan.extra.is_none()&&plan.line.is_none()&&plan.movement.is_none()&&plan.tile.is_none() {
                let old=bound.pre_delay;bound.duration=values.duration;bound.pre_delay=values.pre_delay;
                if !matches!(plan.class.as_str(),"MultiMeleeAttack"|"MultiRangedAttack") {
                    for t in &mut bound.spell_times {if *t==old{*t=values.pre_delay;}}
                }
            }
        }
        Ok(Arc::new(bound))
    }

    /// Ability.DoAttach/Reset runs for each actual identity, recursively.
    /// SetData's duplicate references share the same timer and attachment.
    pub(crate) fn native_sequence_attach(&mut self,owner:Uid,plan:&Arc<Plan>)->Result<(),String>{
        if plan.native_group_clock.is_none(){return Ok(())}
        self.native_sequence_detach(owner,&plan.path);
        let bound=self.native_sequence_bound_plan(owner,plan)?;
        fn attach<S:Sink>(battle:&mut Battle<S>,owner:Uid,source:&Arc<Plan>,bound:&Arc<Plan>){
            for (s,b) in source.children.iter().zip(&bound.children){attach(battle,owner,s,b);}
            battle.enemy_casting_held.native_child_timers.entry((owner,source.path.clone())).or_default().reset_period(bound.native_period,false);
            battle.enemy_casting_held.native_attached_plans.insert((owner,source.path.clone()),source.clone());
            if source.native_sequence.is_some(){battle.enemy_casting_held.native_plan_attachments.insert((owner,source.path.clone()));}
        }
        attach(self,owner,plan,&bound);Ok(())
    }

    pub(crate) fn native_sequence_detach(&mut self,owner:Uid,path:&str){
        let casts=self.enemy_casting_held.casts.iter().filter(|((u,_),c)|*u==owner&&(c.plan.path==path||c.plan.path.starts_with(&format!("{path}/")))).map(|(key,_)|key.1).collect::<Vec<_>>();
        for key in casts {self.casting_stop_exact(owner,key,NativeFinish{reason:1,reset_cd:false});}
        let belongs=|key:&(Uid,String)|key.0==owner&&(key.1==path||key.1.starts_with(&format!("{path}/")));
        self.enemy_casting_held.native_plan_attachments.retain(|k|!belongs(k));
        self.enemy_casting_held.native_attached_plans.retain(|k,_|!belongs(k));
        self.enemy_casting_held.native_child_timers.retain(|k,_|!belongs(k));
        let retired=self.enemy_casting_held.native_retired_sequences.iter().filter(|((u,_),c)|*u==owner&&(c.plan.path==path||c.plan.path.starts_with(&format!("{path}/")))).map(|(k,_)|*k).collect::<Vec<_>>();
        for key in retired {self.enemy_casting_held.native_retired_sequences.remove(&key);self.enemy_casting_held.native_sequences.remove(&key);}
    }

    /// StopAffect is a separate virtual method from Finish/OnCastEnd.
    /// In particular a normal Finish must not dispose retained child buffs.
    pub(crate) fn native_sequence_stop_affect(&mut self,owner:Uid,plan:&Plan){
        let keys=self.enemy_casting_held.casts.iter().filter(|((u,_),c)|*u==owner&&c.plan.path==plan.path).map(|(k,_)|k.1).collect::<Vec<_>>();
        for key in keys {self.casting_stop_exact(owner,key,NativeFinish{reason:1,reset_cd:false});}
        self.casting_payload_end(owner,plan,true);
        if plan.native_sequence.as_ref().is_some_and(|cfg|cfg.stop_children_affect){
            for child in &plan.children {self.native_sequence_stop_affect(owner,child);}
        }
    }

    /// Sequence.get_isAffectingf8fca0 reads its own timer then every child
    /// virtual isAffecting; retaining an ActiveBuff outlives its cast record.
    pub(crate) fn native_sequence_is_affecting(&self,owner:Uid,plan:&Plan)->bool{
        if plan.native_sequence.is_some()&&self.enemy_casting_held.native_child_timers.get(&(owner,plan.path.clone())).is_some_and(|t|!t.is_ready()){return true;}
        self.enemy_casting_held.casts.iter().any(|((u,_),c)|*u==owner&&c.plan.path==plan.path)
            ||self.enemy_casting_held.affecting.contains_key(&(owner,plan.path.clone()))
            ||plan.children.iter().any(|c|self.native_sequence_is_affecting(owner,c))
    }

    fn native_sequence_reset_cooldown(&mut self,owner:Uid,plan:&Plan,wait:bool)->Result<(),String>{
        self.enemy_casting_held.native_child_timers.get_mut(&(owner,plan.path.clone())).ok_or("native Sequence reset timer missing")?.reset(wait);
        if plan.native_sequence.as_ref().is_some_and(|c|c.reset_children){
            for child in &plan.children {self.native_sequence_reset_cooldown(owner,child,wait)?;}
        }
        Ok(())
    }

    pub(crate) fn native_sequence_start(
        &mut self,
        owner: Uid,
        key: usize,
        target: Option<Uid>,
        plan: Arc<Plan>,
        first_attack: bool,
    ) -> Result<bool, String> {
        if !self.enemy_casting_held.native_plan_attachments.contains(&(owner,plan.path.clone())) {
            self.native_sequence_attach(owner,&plan)?;
        }
        let plan=self.native_sequence_bound_plan(owner,&plan)?;
        let cfg = plan.native_sequence.as_ref().ok_or("native Sequence config missing")?.clone();
        if self.enemy_casting_held.casts.contains_key(&(owner, key)) {
            return Ok(false);
        }
        self.enemy_casting_held.native_retired_sequences.remove(&(owner,key));
        if plan.children.is_empty() {
            return Ok(false);
        }
        for child in &plan.children {
            if !self
                .enemy_casting_held
                .native_child_timers
                .contains_key(&(owner, child.path.clone()))
            {
                return Err(format!(
                    "{} native child attachment timer missing",
                    child.path
                ));
            }
        }
        self.enemy_casting_held.next = self.enemy_casting_held.next.wrapping_add(1);
        let id = self.enemy_casting_held.next;
        // Register the parent callback identity before attempting the first
        // child. Parent casting/start events are committed only on success.
        self.enemy_casting_held.native_sequences.insert(
            (owner, key),
            NativeSequence {
                cast_id: id,
                current: 0,
                first_attack,
                started: false,
                active_child: None,
                config: cfg.clone(),
            },
        );
        self.enemy_casting_held.casts.insert(
            (owner, key),
            Cast {
                id,
                plan: plan.clone(),
                target,
                action_state: if plan.family_mask & 3 == 0 {
                    None
                } else {
                    Some(if plan.family_mask & 2 != 0 { 3 } else { 2 })
                },
                spell_at: self.play_time,
                end_at: Fp::from_raw(i64::MAX),
                spelled: true,
                remaining: 0,
                children: Vec::new(),
            },
        );
        let initial = match self.native_sequence_cast_current(owner, key, id) {
            Ok(value) => value,
            Err(why) => {
                self.enemy_casting_held
                    .native_sequences
                    .remove(&(owner, key));
                self.enemy_casting_held.casts.remove(&(owner, key));
                return Err(why);
            }
        };
        if !initial {
            // Initial false is NOT forceNext: clear callback and return false.
            self.enemy_casting_held
                .native_sequences
                .remove(&(owner, key));
            self.enemy_casting_held.casts.remove(&(owner, key));
            return Ok(false);
        }
        let Some(state) = self
            .enemy_casting_held
            .native_sequences
            .get_mut(&(owner, key))
            .filter(|s| s.cast_id == id)
        else {
            return Ok(true);
        };
        state.started = true;
        self.native_sequence_reset_cooldown(owner,&plan,true)?;
        if cfg.fire_cast_start && !self.casting_event(owner, &plan, 2) {
            return Err(format!(
                "{} native Sequence start callback refused",
                plan.path
            ));
        }
        Ok(true)
    }

    fn native_sequence_cast_current(
        &mut self,
        owner: Uid,
        key: usize,
        id: u64,
    ) -> Result<bool, String> {
        let Some(state) = self
            .enemy_casting_held
            .native_sequences
            .get(&(owner, key))
            .filter(|s| s.cast_id == id)
            .cloned()
        else {
            return Ok(false);
        };
        let Some(parent) = self
            .enemy_casting_held
            .casts
            .get(&(owner, key))
            .or_else(||self.enemy_casting_held.native_retired_sequences.get(&(owner,key)))
            .filter(|c| c.id == id)
            .cloned()
        else {
            return Ok(false);
        };
        if !state.config.always_next&&state.config.stop_when_not_casting&&state.current!=0&&!self.enemy_casting_held.casts.contains_key(&(owner,key)){return Ok(false);}
        let Some(child) = parent.plan.children.get(state.current).cloned() else {
            return Ok(false);
        };
        // All admitted leaf classes inherit AbstractAnimatedAbility.category4.
        // Source class guards at compile time exclude other category producers.
        let timer = *self
            .enemy_casting_held
            .native_child_timers
            .get(&(owner, child.path.clone()))
            .ok_or("native child timer missing")?;
        if state.started && state.config.check_can_use && (!self.world.alive[owner as usize] || self.world.abnormal[owner as usize]&(crate::buff::ABN_STUNNED|crate::buff::ABN_FROZEN|crate::buff::ABN_PALSY|crate::buff::ABN_LEVITATE|crate::buff::ABN_SLEEP)!=0) {return Ok(false);}
        if state.config.cast_to_input_pos && parent.target.is_some_and(|t|!self.world.alive[t as usize]) {
            return Err(format!("{} native Sequence CastToPosition input Host pending",parent.plan.path));
        }
        if !child.enabled || !timer.is_ready() {
            return Ok(false);
        }
        if !child.allow_no_target && !child.self_target && parent.target.is_none() {
            return Ok(false);
        }
        if !child.allow_no_target
            && !self.casting_has_payload_targets(owner, &child, parent.target)?
        {
            return Ok(false);
        }
        // A dedicated key protects actual child identity from sibling skills,
        // nested action callbacks and later casts of this parent.
        let child_key = usize::MAX / 4 + self.enemy_casting_held.next as usize;
        let callback = SequenceCallback {
            parent_key: key,
            parent_id: id,
            child_index: state.current,
            path: child.path.clone(),
            first_attack: state.first_attack,
        };
        if let Some(s) = self
            .enemy_casting_held
            .native_sequences
            .get_mut(&(owner, key))
        {
            s.active_child = Some(child_key);
        }
        let epoch = self.node_refusal_epoch;
        if !self.casting_start_attached_sequence(owner, child_key, parent.target, child.clone(), callback) {
            // Failed early validation never registered a new once callback.
            // Post-registration failures retire their actual Cast themselves.
            if let Some(s) = self
                .enemy_casting_held
                .native_sequences
                .get_mut(&(owner, key))
            {
                s.active_child = None;
            }
            if self.node_refusal_epoch != epoch {
                return Err(format!("{} native child Cast Host refused", child.path));
            }
            return Ok(false);
        }
        self.enemy_casting_held
            .native_child_timers
            .get_mut(&(owner, child.path.clone()))
            .ok_or("native child timer disappeared")?
            .reset(true);
        Ok(true)
    }

    /// Actual child completion arrives AFTER its native cleanup. Every
    /// outcome retains reason/resetCd and callback identity from registration.
    pub(super) fn native_sequence_child_finished(
        &mut self,
        owner: Uid,
        callback: SequenceCallback,
        finish: NativeFinish,
    ) -> Result<(), String> {
        let Some(state) = self
            .enemy_casting_held
            .native_sequences
            .get(&(owner, callback.parent_key))
            .filter(|s| s.cast_id == callback.parent_id && s.current == callback.child_index)
            .cloned()
        else {
            return Ok(());
        };
        if !state.config.always_next && finish.reason != 0 {
            return self.native_sequence_finish(
                owner,
                callback.parent_key,
                callback.parent_id,
                finish,
            );
        }
        let target = self
            .enemy_casting_held
            .casts
            .get(&(owner, callback.parent_key))
            .or_else(||self.enemy_casting_held.native_retired_sequences.get(&(owner,callback.parent_key)))
            .and_then(|c| c.target);
        if state.config.interrupt_if_target_dead {
            let valid = match target {
                Some(t) => self.unit_is_valid(t)?,
                None => false,
            };
            if !valid {
                return self.native_sequence_finish(
                    owner,
                    callback.parent_key,
                    callback.parent_id,
                    NativeFinish {
                        reason: 3,
                        reset_cd: finish.reset_cd,
                    },
                );
            }
        }
        // f8f260 checks the finished index before incrementing it. Every
        // authored loop entry is eligible; no terminal-child restriction.
        let repeat=state.config.loops.iter().any(|(i,v)|*i==state.current&&self.aura_validator_matches(owner,owner,v));
        if !repeat {self.enemy_casting_held.native_sequences.get_mut(&(owner,callback.parent_key)).unwrap().current+=1;}
        loop {
            let Some(parent) = self
                .enemy_casting_held
                .casts
                .get(&(owner, callback.parent_key))
                .or_else(||self.enemy_casting_held.native_retired_sequences.get(&(owner,callback.parent_key)))
                .filter(|c| c.id == callback.parent_id)
            else {
                return Ok(());
            };
            let current =
                self.enemy_casting_held.native_sequences[&(owner, callback.parent_key)].current;
            if current >= parent.plan.children.len() {
                return self.native_sequence_finish(
                    owner,
                    callback.parent_key,
                    callback.parent_id,
                    NativeFinish {
                        reason: 0,
                        reset_cd: finish.reset_cd,
                    },
                );
            }
            if self.native_sequence_cast_current(owner, callback.parent_key, callback.parent_id)? {
                return Ok(());
            }
            if !state.config.force_next {
                // f8f56e restores incoming resetCd from DIL into R9D.
                return self.native_sequence_finish(
                    owner,
                    callback.parent_key,
                    callback.parent_id,
                    NativeFinish {
                        reason: 1,
                        reset_cd: finish.reset_cd,
                    },
                );
            }
            // Equivalent recursive callback with SAME reason/resetCd.
            if !state.config.always_next && finish.reason != 0 {
                return self.native_sequence_finish(
                    owner,
                    callback.parent_key,
                    callback.parent_id,
                    finish,
                );
            }
            let index=self.enemy_casting_held.native_sequences[&(owner,callback.parent_key)].current;
            if state.config.loops.iter().any(|(i,v)|*i==index&&self.aura_validator_matches(owner,owner,v)) {
                return Err("native Sequence forceNext recursion repeats a failed loop child".into());
            }
            self.enemy_casting_held.native_sequences.get_mut(&(owner,callback.parent_key)).unwrap().current+=1;
        }
    }

    pub(crate) fn native_sequence_finish(
        &mut self,
        owner: Uid,
        key: usize,
        id: u64,
        finish: NativeFinish,
    ) -> Result<(), String> {
        let Some(state) = self
            .enemy_casting_held
            .native_sequences
            .get(&(owner, key))
            .filter(|s| s.cast_id == id)
            .cloned()
        else {
            return Ok(());
        };
        self.enemy_casting_held
            .native_sequences
            .remove(&(owner, key));
        if self.enemy_casting_held.native_retired_sequences.get(&(owner,key)).is_some_and(|c|c.id==id) {
            self.enemy_casting_held.native_retired_sequences.remove(&(owner,key));
            return Ok(());
        }
        let Some(parent) = self
            .enemy_casting_held
            .casts
            .get(&(owner, key))
            .filter(|c| c.id == id)
            .cloned()
        else {
            return Ok(());
        };
        // Retire parent before callbacks can reenter it. Interrupt only the
        // configured current index; dufrbl's authored list is empty.
        if finish.reason == 1
            && state.config.also_interrupt
            && state.config.interrupt_indices.contains(&state.current)
        {
            if let Some(child_key) = state.active_child {
                self.casting_stop_exact(
                    owner,
                    child_key,
                    NativeFinish {
                        reason: 1,
                        reset_cd: false,
                    },
                );
            }
        }
        // OnCastEndf8e650 always ResetCooldown(false) on all children,
        // independently of _alsoResetSubAbilityCooldown. StopAffectf8ec70
        // alone consults _alsoStopSubAbilityAffect.
        for child in &parent.plan.children {
            self.native_sequence_reset_cooldown(owner,child,false)?;
        }
        let continue_detached=state.active_child.is_some_and(|k|self.enemy_casting_held.casts.contains_key(&(owner,k)))
            &&(state.config.always_next||!state.config.stop_when_not_casting);
        self.casting_stop_exact(owner,key,finish);
        if continue_detached&&!self.enemy_casting_held.native_sequences.contains_key(&(owner,key)) {
            self.enemy_casting_held.native_retired_sequences.insert((owner,key),parent.clone());
            self.enemy_casting_held.native_sequences.insert((owner,key),state.clone());
        }
        if finish.reset_cd {self.native_sequence_reset_cooldown(owner,&parent.plan,true)?;}
        self.enemy_casting_held
            .native_sequence_finishes
            .push((owner, key, id, finish));
        Ok(())
    }

    /// Native Ability.OnTick owns each child's independent timer even while a
    /// different child is casting. Tick once from the owner's ability phase.
    pub(super) fn native_sequence_timers_tick(&mut self, owner: Uid) {
        let plans=self.enemy_casting_held.native_attached_plans.iter().filter(|((u,_),_)|*u==owner).map(|(_,p)|p.clone()).collect::<Vec<_>>();
        for plan in plans {
            if plan.mode.is_some_and(|m|self.world.comp[owner as usize].as_ref().is_none_or(|s|s.mode!=m)){continue;}
            let bound=match self.native_sequence_bound_plan(owner,&plan){Ok(p)=>p,Err(why)=>{self.refuse(crate::backend::Mech::EnemySkill,why);return;}};
            if let Some(timer)=self.enemy_casting_held.native_child_timers.get_mut(&(owner,plan.path.clone())) {
                if timer.period!=bound.native_period {crate::enemy_slot_clock::reset_progress(timer,bound.native_period);}
                timer.update_with_epsilon(self.dt,false);
            }
        }
    }

}


impl<S:Sink> Battle<S>{
    /// Actual authored OnAttack input advances in the existing shared
    /// late-event phase. Speed changes preserve the source event position;
    /// native PRE/POST timeout snapshots keep their original durations.
    pub(crate) fn native_sequence_late_events(&mut self){
        let keys=self.enemy_casting_held.native_leaf_clocks.keys().copied().collect::<Vec<_>>();
        for key in keys {
            if !self.enemy_casting_held.casts.contains_key(&key){self.enemy_casting_held.native_leaf_clocks.remove(&key);continue;}
            let clock=self.enemy_casting_held.native_leaf_clocks[&key].clock;
            let values=match self.native_sequence_clock_values(key.0,clock){Ok(v)=>v,Err(why)=>{self.refuse(crate::backend::Mech::EnemySkill,why);continue;}};
            let state=self.enemy_casting_held.native_leaf_clocks.get_mut(&key).unwrap();
            state.event_speed=values.event_speed;
            if clock.waits_event()&&!state.event_received {
                if let Some(event)=clock.event(){state.event_position+=self.dt.as_f32()*state.event_speed;state.event_received=state.event_position>=event;}
            }
        }
    }

    pub(crate) fn native_zero_leaf_tick(&mut self,owner:Uid,key:usize,cast_id:u64,routine:u64)->Result<(),String>{
        let Some((id,cast,post))=self.enemy_casting_held.native_zero_waits.get(&(owner,key)).copied()else{return Ok(())};
        if id!=routine||cast!=cast_id{return Ok(())}
        let Some(current)=self.enemy_casting_held.casts.get(&(owner,key)).filter(|c|c.id==cast_id).cloned()else{self.enemy_casting_held.native_zero_waits.remove(&(owner,key));return Ok(())};
        if let Some(clock)=self.enemy_casting_held.native_leaf_clocks.get_mut(&(owner,key)) {
            let ready=clock.frames_left<=1 || !post&&clock.clock.waits_event()&&clock.event_received;
            if !ready {clock.frames_left-=1;return Ok(());}
        }
        if post {
            // Native Finish runs after POST even when the attack event and
            // elapsed duration differ from the compile-time template plan.
            if let Some(c)=self.enemy_casting_held.casts.get_mut(&(owner,key)){c.end_at=self.play_time;}
            self.casting_stop_exact(owner,key,NativeFinish{reason:0,reset_cd:false});return Ok(())
        }
        if !current.plan.allow_no_target&&!self.casting_has_payload_targets(owner,&current.plan,current.target)?{
            self.casting_stop_exact(owner,key,NativeFinish{reason:3,reset_cd:false});return Ok(())
        }
        if let Err(why)=self.casting_spell(owner,&current.plan,current.target,0,true){
            self.enemy_casting_held.native_sequence_callbacks.remove(&(owner,key));
            self.casting_stop_exact(owner,key,NativeFinish{reason:1,reset_cd:false});return Err(why)
        }
        if !current.plan.native_ignore_owner_dead&&!self.world.alive[owner as usize]{
            self.casting_stop_exact(owner,key,NativeFinish{reason:2,reset_cd:false});
        }else if self.enemy_casting_held.casts.get(&(owner,key)).is_some_and(|c|c.id==cast_id){
            self.enemy_casting_held.native_zero_waits.insert((owner,key),(routine,cast_id,true));
            if let Some(clock)=self.enemy_casting_held.native_leaf_clocks.get_mut(&(owner,key)) {
                clock.frames_left=crate::common_ability::wait_frames((clock.duration-(self.play_time-clock.start)).max(Fp::ZERO),self.dt.as_f32())?;
            }
            if let Some(c)=self.enemy_casting_held.casts.get_mut(&(owner,key)){c.remaining=0;c.spelled=true;}
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod e1e_tests {
    use super::*;
    use crate::{battle::BattleOpts,event::NullSink};
    #[test]
    fn e1e_plain_mode_start_uses_its_real_family_and_restores_the_outer_context(){
        use crate::{buff::{BuffSpec,SourceKind},nodes::{Graph,Ev,Op,Role},enemy_casting_owner_action_hosts::Node};
        let data=crate::c10e_tests::data().expect("gamedata");
        let mut b=Battle::new_with(data,&crate::c13_tests::basic(),NullSink,false,BattleOpts::default()).unwrap();
        while b.live_enemies.is_empty(){b.tick();assert!(b.frame<1000);}
        let owner=b.live_enemies[0];
        let mut spec=BuffSpec::simple("e1e_controlled_start_subscriber",SourceKind::EnemyTalent,None,vec![]);
        spec.graph=Some(Arc::new(Graph{events:vec![(Ev::AbilityStart,vec![Op::OwnerAction(Box::new(Node::Family(3))),Op::ModifyCost{src:Role::BuffOwner,delta:7}])],ability_events_hosted:true,..Default::default()}));
        let id=b.buffs.register(spec);b.add_buff(id,owner,Some(owner));b.cost=10;
        b.owner_action_family=Some((owner,16));
        b.comp_cast_event(owner,2,2);
        assert_eq!(b.cost,17,"one actual ordinary COMBAT start callback");
        assert_eq!(b.owner_action_family,Some((owner,16)));
        b.enemy_ability_start_event(owner,"controlled_skill_host",Some(4)).unwrap();
        assert_eq!(b.cost,17,"SKILL must not match ATTACK_OR_COMBAT");
        assert!(b.enemy_ability_start_event(owner,"missing_family_producer",None).is_err());
        assert_eq!(b.cost,17,"missing original family cannot execute a later action");
    }
    #[test]
    fn e1e_operator_start_subscribers_remain_refused_until_their_callers_are_hosted(){
        let raw=serde_json::json!({"eventToActions":{"ON_ABILITY_START":[{"$type":"Torappu.Battle.Action.Nodes+AlwaysNext"}]}});
        assert!(crate::nodes::with_owner_side(false,||crate::nodes::compile("controlled_operator_start",&raw,&|_|None,&|_|None)).is_err());
    }
    #[test]
    fn e1e_actual_dufrbl_sequence_and_dusocr_summon_reach_start_event() {
        let data=crate::c10e_tests::data().expect("gamedata");
        let mut snap=crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_4-5","rogue_1");
        snap.squad=[("char_102_texas",1),("char_136_hsguma",0),("char_147_shining",2),("char_172_svrash",2),("char_103_angel",2),("char_180_amgoat",2)].into_iter().map(|(id,skill)|crate::c10o_tests::top(data,id,skill)).collect();
        let setup=Battle::new_with(data,&snap,NullSink,false,BattleOpts::default()).unwrap();
        snap.deploy_script=crate::sweep::auto_deploy(&setup.level,&setup.ops);
        let mut b=Battle::new_with(data,&snap,NullSink,false,BattleOpts::default()).unwrap();
        let(mut sequence,mut stopped,mut summoned,mut children)=(false,false,false,0u8);
        while b.outcome.is_none()&&b.frame<10000 {
            b.tick();sequence|=!b.enemy_casting_held.native_sequences.is_empty();
            for state in b.enemy_casting_held.native_sequences.values(){children|=1u8<<state.current;}
            for &u in &b.live_enemies {
                if b.world.unit_meta[u as usize].id.contains("dufrbl") {
                    summoned=true;stopped|=b.buffs.contains_enabled(u,"dufrbl_t[stop_weaken]",None);
                }
            }
        }
        assert!(summoned,"real Dusocr must summon Dufrbl");
        assert!(sequence,"actual callback-driven sequence must run");
        assert!(stopped,"native ATTACK family index0 must match the mask and stop weakening");
        assert_eq!(children&7,7,"all three authored children must be reached through their callbacks");
        assert!(b.refused.is_empty(),"{:?}",b.refused);
    }
}


#[cfg(all(test, feature = "repo-tests"))]
mod r1_sequence_tests {
    use super::*;
    use crate::{battle::BattleOpts,event::NullSink};

    fn enemy(id:&str)->crate::data::EnemyTemplate {
        let data=crate::c10e_tests::data().expect("installed gamedata");
        let mut t=crate::data::Level::load(data,&crate::c13_tests::basic()).unwrap().enemies.remove(0);
        let db:serde_json::Value=serde_json::from_str(&std::fs::read_to_string(data.root.join("levels/enemydata/enemy_database.json")).unwrap()).unwrap();
        let row=&db["enemies"].as_array().unwrap().iter().find(|e|e["key"]==id).unwrap()["value"][0]["enemyData"];
        t.key=id.into();t.prefab=id.into();t.skills_raw=row["skills"].as_array().unwrap().clone();
        t.talent_bb=row["talentBlackboard"].as_array().unwrap().iter().map(|v|(v["key"].as_str().unwrap().into(),v["value"].as_f64().unwrap(),v["valueStr"].as_str().map(str::to_string))).collect();
        t.skills.clear();t.skill_objects.clear();t.skill_refused.clear();t
    }

    fn field()->(Battle<NullSink>,Uid) {
        let data=crate::c10e_tests::data().unwrap();
        let mut b=Battle::new_with(data,&crate::c13_tests::basic(),NullSink,false,BattleOpts::default()).unwrap();
        while b.live_enemies.is_empty(){b.tick();assert!(b.frame<1000);}
        let owner=b.live_enemies[0];
        let state=b.world.comp[owner as usize].as_mut().unwrap();state.mode=0;state.mode_known=true;state.mode_present=true;
        (b,owner)
    }

    #[test]
    fn r1_sequence_regression_callers_compile_through_the_shared_class() {
        for path in [
            "enemy_2037_sygirl/Talents/Reborn","enemy_1532_minima/Talents/Reborn",
            "enemy_1172_dugago/Abilities/Switch2Fly","enemy_1172_dugago_2/Abilities/Switch2Fly","enemy_1255_lybgpa/Skill/Punch",
            "enemy_1255_lybgpa_2/Skill/Punch","enemy_2066_skzlcp/Skills/OngoingApoptosis",
            "enemy_1275_dwlock/Skills/DeathEye","enemy_2077_skklz2/Skills/SwapM3",
            "enemy_1342_frtuna/Modes/Reload/Body/Skills/Charge","enemy_1393_dhele_2/Skills/Drink",
            "enemy_10123_uareap/Modes/Default/Body/Skills/SkyProjectile",
            "enemy_2119_dyshhj/Skills/Bombard","enemy_2119_dyshhj/Skills/HpTriggerBoombard",
            "enemy_2119_dyshhj/Skills/SuicideBoombard","enemy_2137_shsdgo/Skills/Jump",
            "enemy_2080_skzlwy/Modes/M2/Body/Skills/Rebuild",
        ] {
            let plan=crate::enemy_casting_buff::compile_component(&enemy(path.split('/').next().unwrap()),path).unwrap_or_else(|why|panic!("{path}: {why}"));
            assert!(plan.native_sequence.is_some(),"{path} must retain its actual class");
        }
    }

    #[test]
    fn r1_sequence_child_clock_uses_mode_hook_and_native_slowdown() {
        let path="enemy_1532_minima/Talents/Reborn/Fall";
        let clock=crate::enemy_slot_clock::for_sequence(path,"EmptyAnimatedAbility",1).unwrap().unwrap();
        let normal=clock.values(Fp::from_int(99),Fp::ONE,Fp::ONE).unwrap();
        assert_eq!(normal.cooldown,Fp::ONE,"DoAttach uses the actual Start_2 clip, not the serialized5");
        assert_eq!(normal.duration,Fp::ONE);
        let slow=clock.values(Fp::from_int(99),Fp::from_f32(0.5),Fp::from_f32(0.5)).unwrap();
        assert_eq!(slow.cooldown,Fp::from_int(2));assert_eq!(slow.duration,Fp::from_int(2));
        assert!(crate::enemy_slot_clock::for_sequence("missing/source","EmptyAnimatedAbility",0).is_err());
    }

    #[test]
    fn r1_sequence_attach_refresh_is_authored_and_resets_every_identity_ready() {
        let mut plan=crate::enemy_casting_buff::compile_component(&enemy("enemy_1532_minima"),"enemy_1532_minima/Talents/Reborn").unwrap();
        let (mut b,owner)=field();
        assert!(!plan.native_sequence.as_ref().unwrap().update_after_attach);
        b.native_sequence_attach(owner,&Arc::new(plan.clone())).unwrap();
        assert_eq!(b.enemy_casting_held.native_child_timers[&(owner,plan.path.clone())].period,plan.native_period);
        plan.native_sequence.as_mut().unwrap().update_after_attach=true;
        b.native_sequence_attach(owner,&Arc::new(plan.clone())).unwrap();
        let sum=plan.children.iter().fold(Fp::ZERO,|sum,c|sum+b.enemy_casting_held.native_child_timers[&(owner,c.path.clone())].period);
        assert_eq!(b.enemy_casting_held.native_child_timers[&(owner,plan.path.clone())].period,sum);
        assert!(b.enemy_casting_held.native_child_timers.iter().filter(|((u,_),_)|*u==owner).all(|(_,timer)|timer.is_ready()));
    }

    #[test]
    fn r1_sequence_finish_resets_all_child_cooldowns_even_when_reset_children_is_false() {
        let mut plan=crate::enemy_casting_buff::compile_component(&enemy("enemy_1532_minima"),"enemy_1532_minima/Talents/Reborn").unwrap();
        plan.native_sequence.as_mut().unwrap().reset_children=false;
        // The controlled call tests Sequence.OnCastEnd, without invoking the
        // separate RebornTalent owner state machine or its event subscribers.
        plan.events.clear();plan.during.clear();
        let plan=Arc::new(plan);let (mut b,owner)=field();b.native_sequence_attach(owner,&plan).unwrap();
        for c in &plan.children{b.enemy_casting_held.native_child_timers.get_mut(&(owner,c.path.clone())).unwrap().reset_period(Fp::from_int(9),true);}
        b.native_sequence_reset_cooldown(owner,&plan,true).unwrap();
        assert!(plan.children.iter().all(|c|!b.enemy_casting_held.native_child_timers[&(owner,c.path.clone())].is_ready()));
        let cfg=plan.native_sequence.clone().unwrap();
        b.enemy_casting_held.native_sequences.insert((owner,801),NativeSequence{cast_id:123,current:0,first_attack:true,started:true,active_child:None,config:cfg});
        b.enemy_casting_held.casts.insert((owner,801),Cast{id:123,plan:plan.clone(),target:None,action_state:None,spell_at:b.play_time,end_at:Fp::from_raw(i64::MAX),spelled:true,remaining:0,children:vec![]});
        b.native_sequence_finish(owner,801,123,NativeFinish{reason:0,reset_cd:false}).unwrap();
        assert!(plan.children.iter().all(|c|b.enemy_casting_held.native_child_timers[&(owner,c.path.clone())].is_ready()));
        assert!(!b.enemy_casting_held.native_sequences.contains_key(&(owner,801)));
    }

    #[test]
    fn r1_sequence_nested_attach_keeps_loop_validator_and_each_real_child_timer() {
        let plan=Arc::new(crate::enemy_casting_buff::compile_component(&enemy("enemy_1255_lybgpa"),"enemy_1255_lybgpa/Skill/Punch").unwrap());
        let nested=plan.children.iter().find(|c|c.native_sequence.is_some()).expect("authored PunchMain sequence");
        assert_eq!(nested.native_sequence.as_ref().unwrap().loops[0].0,3);
        let (mut b,owner)=field();b.native_sequence_attach(owner,&plan).unwrap();
        fn check(b:&Battle<NullSink>,owner:Uid,p:&Plan){
            assert!(b.enemy_casting_held.native_child_timers.contains_key(&(owner,p.path.clone())));
            if p.native_sequence.is_some(){assert!(b.enemy_casting_held.native_plan_attachments.contains(&(owner,p.path.clone())));}
            for c in &p.children{check(b,owner,c);}
        }
        check(&b,owner,&plan);
    }
    #[test]
    fn r1_group_clock_attach_reuses_real_leaf_clock_and_preserves_cached_period() {
        use crate::enemy_casting_buff::GroupCooldown;
        let mut plan=crate::enemy_casting_buff::compile_component(&enemy("enemy_1532_minima"),"enemy_1532_minima/Talents/Reborn").unwrap();
        // The real fixed-clip leaf changes after attachment. This controlled
        // aggregate isolates Group DoSetData/DoAttach, not a new cast program.
        plan.class="AbilityParallelGroup".into();plan.native_sequence=None;
        let cfg=plan.native_group_clock.as_mut().unwrap();cfg.time_mode=1;cfg.owner_attack_time=true;
        cfg.rule=GroupCooldown::Aggregate{active:vec![true;plan.children.len()],longest:true};cfg.update_after_attach=false;
        plan.native_period=Fp::from_int(37);
        let (mut b,owner)=field();
        b.native_sequence_attach(owner,&Arc::new(plan.clone())).unwrap();
        assert_eq!(b.enemy_casting_held.native_child_timers[&(owner,plan.path.clone())].period,Fp::from_int(37));
        plan.native_group_clock.as_mut().unwrap().update_after_attach=true;
        b.native_sequence_attach(owner,&Arc::new(plan.clone())).unwrap();
        let max=plan.children.iter().map(|c|b.enemy_casting_held.native_child_timers[&(owner,c.path.clone())].period).max().unwrap();
        assert_eq!(b.enemy_casting_held.native_child_timers[&(owner,plan.path.clone())].period,max);
        assert_ne!(max,Fp::from_int(37));
    }

}
