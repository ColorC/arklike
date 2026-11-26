//! Native CommonAbilities casting, independent from Enemy Attack/Combat FSM.
use crate::battle::Battle;
use crate::common_ability::{Behaviour, Cast, Lifecycle, NativeCoroutineTarget, Phase, Plan, STANDARD_EVENTS, wait_frames};
use crate::component::CKind;
use crate::event::Sink;
use crate::fp::Fp;
use crate::world::Uid;

/// Native null action getters, independent of whether a simulator consumer
/// currently uses the resulting mask. Non-null list Hosts are not invented.
struct EmptyPurposeHost { force: bool }
impl crate::ability_purpose::Host for EmptyPurposeHost {
    type List = std::num::NonZeroUsize;
    type Node = std::num::NonZeroUsize;
    fn enter(&mut self,_token:u32)->Result<(),String>{Ok(())}
    fn event_actions(&mut self,_event:u8)->Result<Option<Self::List>,String>{
        // +5f0 -> slot75 -> EmptyAnimated (virtual-dispatch). Full120B
        // ARM2e3c770..2e3c7e8: ordinary x0 stays the null hotfix pointer.
        self.enter(0x06016085)?;Ok(None)
    }
    fn projectile_actions(&mut self,_event:u8,_projectile:Option<usize>)->Result<Option<Self::List>,String>{
        // +420 -> slot46 -> EmptyAnimated (virtual-dispatch). Full128B
        // ARM2e3c6f0..2e3c770 likewise returns the null ordinary pointer.
        self.enter(0x06016084)?;Ok(None)
    }
    fn list_count(&mut self,_:Self::List)->Result<i32,String>{
        Err("Common non-null purpose IList.Count Host missing".into())
    }
    fn item_source_node(&mut self,_:Self::List,_:i32)->Result<Option<Self::Node>,String>{
        Err("Common purpose IList item/IDamageOrHealSourceNode cast Host missing".into())
    }
    fn node_purpose(&mut self,_:Self::Node)->Result<u32,String>{
        Err("Common IDamageOrHealSourceNode.get_purposeMask Host missing".into())
    }
    fn virtual_purpose_mask(&mut self)->Result<u32,String>{
        // +710 -> slot93 -> Standard (virtual-dispatch), inherited by
        // this exact class. Other leaves/overrides are not admitted here.
        crate::ability_purpose::generate_standard(self)
    }
    // Check ARM255d1c8: the exact authored +d1 bool, no default.
    fn force_damage_or_heal(&mut self)->Result<bool,String>{Ok(self.force)}
}

struct CommonEventHost<'a,S:Sink>{battle:&'a mut Battle<S>,owner:Uid,ability:usize,index:Option<usize>}
impl<S:Sink> crate::standard_event::Host for CommonEventHost<'_,S>{
    fn enter(&mut self)->Result<(),String>{Ok(())}
    fn run_actions(&mut self,event:i32)->Result<(),String>{
        self.battle.native_ability_event_actions(event,crate::systems::ability_context::Owner::Common{owner:self.owner,ability:self.ability})
    }
    fn behaviour_count(&mut self)->Result<usize,String>{
        let t=self.battle.comp_tpl(self.owner).ok_or("Common event owner template missing")?;
        let path=&self.battle.comp_ability(t,self.ability).path;
        Ok(crate::common_ability::event_slots(path)?.len())
    }
    fn behaviour_event(&mut self,index:usize,event:i32)->Result<(),String>{
        let event=u8::try_from(event).map_err(|_|"Common native Event argument outside hosted enum")?;
        let t=self.battle.comp_tpl(self.owner).ok_or("Common event owner template missing")?;
        let path=&self.battle.comp_ability(t,self.ability).path;
        match crate::common_ability::event_slots(path)?.get(index).ok_or("Common native Behaviour index missing")? {
            crate::common_ability::EventSlot::Compiled(bi)=>{
                let cast=self.index.ok_or("Common persistent Behaviour SetData fields producer missing")?;
                self.battle.common_behaviour_event(cast,*bi,event)
            },
            //  full336B ARM2f39d04..2f39e54: every event first
            // walks +50 and invokes each entry +1c0. Missing production of
            // that list is not a null/empty-list result or a no-op event4.
            crate::common_ability::EventSlot::UberEffectEmitter=>Err(
                "Common UberEffectEmitter.OnEvent entry-list(+50) producer/entry Host missing (06017170)".into()),
        }
    }
}

/// Ordinary Tick methods of every original Common Behaviour slot. Unlike
/// Uber.OnEvent, Uber and its AbstractEffectEmitter parent have no OnTick
/// override (metadata / +210 slot13); they inherit the full120B base return.
struct CommonTickHost<'a,S:Sink>{battle:&'a mut Battle<S>,owner:Uid,ability:usize}
impl<S:Sink> crate::standard_tick::Host for CommonTickHost<'_,S>{
    fn enter(&mut self,_token:u32)->Result<(),String>{Ok(())}
    fn base_tick(&mut self,delta:Fp)->Result<(),String>{
        self.enter(0x0600f679)?;
        //  L39-50: +190 -> slot5 -> PeriodicTimer.Update
        // (exact metadata signature). No casting/readiness gate here.
        let clock=self.battle.common_clock_mut(self.owner,self.ability)?;
        clock.known_timer()?;
        clock.timer.update(delta);
        Ok(())
    }
    fn behaviour_count(&mut self)->Result<usize,String>{
        Ok(self.battle.common_tick_slots(self.owner,self.ability)?.len())
    }
    fn behaviour_tick(&mut self,index:usize,_delta:Fp)->Result<(),String>{
        let slots=self.battle.common_tick_slots(self.owner,self.ability)?;
        match slots.get(index).ok_or("Common Tick original Behaviour element missing")? {
            crate::common_ability::EventSlot::Compiled(bi)=>{
                let a=self.battle.common_tick_ability(self.owner,self.ability)?;
                let CKind::CommonAnimated{plan}=&a.kind else{return Err("Common Tick plan missing".into());};
                // Both exact classes inherit. Do not accept an
                // absent compiled identity as an empty/no-op behaviour.
                match plan.behaviours.get(*bi).ok_or("Common Tick compiled Behaviour identity missing")? {
                    Behaviour::During{..}|Behaviour::ToOwner{..}=>{},
                }
            }
            crate::common_ability::EventSlot::UberEffectEmitter=>{},
        }
        //  full120B ARM255e2c0..255e338: ordinary path returns
        // without fields, lists or owner access. Only this proven base
        // method is empty; Uber.Init/OnEvent remain independent gaps.
        self.enter(0x0600f6f9)
    }
}

impl<S: Sink> Battle<S> {

    /// Actual true-event producer, also used before any cast at OnAttached.
    /// This subchain keeps all preceding Attach/start/end writes on Err.
    pub(crate) fn common_action_event(&mut self,owner:Uid,ability:usize,index:Option<usize>,event:u8)->Result<(),String>{
        let t=self.comp_tpl(owner).ok_or("Common event owner template missing")?;
        if (crate::enemy_target_range_selector_hosts::is_fixed_empty(&self.comp_ability(t,ability).path) || crate::predefined_animated::owns(&self.comp_ability(t,ability).path)) {
            // [STUB EmptyAnimatedAbility] Literal fixed-time, empty-action
            // leaf: only its authored During/ToOwner callbacks have effects.
            // Execute those through real BuffStore specs; no native ambient
            // Context or animation signal is manufactured for this contract.
            let plan=self.common_plan(owner,ability).ok_or("fixed empty plan missing")?;
            if let Some(index)=index {for bi in 0..plan.behaviours.len(){self.common_behaviour_event(index,bi,event)?;}}
            return Ok(());
        }
        {}
        let result=crate::standard_event::dispatch(event as i32,true,&mut CommonEventHost{battle:self,owner,ability,index});
        match index{Some(i)=>self.common_event_failure(i,result),None=>result}
    }

    pub(crate) fn common_clock(&self, owner: Uid, ability: usize) -> Result<&crate::common_clock::Clock, String> {
        {}
        let clock = self.common_lifecycle(owner, ability)?.clock.as_ref().ok_or("Common Ability Reset/timer producer missing")?;
        clock.known_timer()?;
        Ok(clock)
    }

    pub(crate) fn common_purpose_mask(&self,owner:Uid,ability:usize)->Result<u32,String>{
        {}
        self.common_lifecycle(owner,ability)?.purpose.known_mask()
    }
    pub(crate) fn common_is_damage_or_heal(&self,owner:Uid,ability:usize)->Result<bool,String>{
        {}
        self.common_lifecycle(owner,ability)?.purpose.known_damage_or_heal()
    }

    /// Ability.get_isCooledDown L37-45 -> timer slot4/.
    /// This does not include the separate isCastable/isAffecting predicates.
    pub(crate) fn common_is_cooled_down(&self, owner: Uid, ability: usize) -> Result<bool, String> {
        Ok(self.common_clock(owner, ability)?.timer.is_ready())
    }

    fn common_clock_mut(&mut self, owner: Uid, ability: usize) -> Result<&mut crate::common_clock::Clock, String> {
        self.common_lifecycle_mut(owner, ability)?.clock.as_mut().ok_or_else(|| "Common Ability Reset/timer producer missing".into())
    }

    /// +0x250 -> slot17 -> AbstractAnimatedAbility.get_cooldown
    /// (virtual-dispatch), L47-115. Only read the owner fields used by that branch.
    fn common_cooldown(&self, owner: Uid, plan: &Plan) -> Result<Fp, String> {
        match plan.time_mode {
            0 => self.world.attack.get(owner as usize).and_then(Option::as_ref).map(|a| a.timer.period)
                .ok_or_else(|| "Common cooldown owner.attackTime Host missing".into()),
            1 if plan.affected_by_slow_down => {
                if self.entity_slow_down(owner)? == Fp::ONE { return Ok(Fp::from_f32(plan.cooldown)); }
                let anim = self.entity_anim_slow_down(owner)?.as_f32();
                if !anim.is_finite() || anim <= 0.0 { return Err("Common cooldown animSlowDown conversion Host missing".into()); }
                Ok(Fp::from_f32(plan.cooldown / anim))
            }
            1..=3 => Ok(Fp::from_f32(plan.cooldown)),
            _ => Err("Common cooldown unsupported time mode".into()),
        }
    }

    fn common_timing_values(&self, owner: Uid, plan: &Plan) -> Result<(Fp, Fp), String> {
        let slow = self.entity_slow_down(owner)?;
        let anim = self.entity_anim_slow_down(owner)?;
        let attack_time = if plan.time_mode == 0 {
            self.world.attack[owner as usize].map(|a| a.timer.period).ok_or("CommonAbility source attackTime Host missing")?
        } else { Fp::ZERO };
        plan.times(attack_time, slow, anim)
    }

    /// Original same-object array, shared with OnEvent. Its name does not
    /// make it an event-only list: both native methods read Ability+100.
    fn common_tick_ability(&self,owner:Uid,ability:usize)->Result<&crate::component::CAbility,String>{
        let t=self.comp_tpl(owner).ok_or("Common Tick owner template missing")?;
        if ability>=self.comp_n(t){return Err("Common Tick ability identity missing".into());}
        let a=self.comp_ability(t,ability);
        if !matches!(a.kind,CKind::CommonAnimated{..}){return Err("Common Tick ability type missing".into());}
        Ok(a)
    }
    fn common_tick_slots(&self,owner:Uid,ability:usize)->Result<Vec<crate::common_ability::EventSlot>,String>{
        crate::common_ability::event_slots(&self.common_tick_ability(owner,ability)?.path)
    }

    /// The method itself has no attached/alive/first-frame guard. Those
    /// belong to its Entity caller. Missing timer/array/element stays Err.
    pub(crate) fn common_standard_tick(&mut self,owner:Uid,ability:usize,delta:Fp)->Result<(),String>{
        {}
        crate::standard_tick::on_tick(delta,&mut CommonTickHost{battle:self,owner,ability})
    }

    /// Entity L82-105 -> Standard -> Ability.
    /// The existing caller guards and duplicate-tail protection stay here,
    /// outside the shared method. This does not implement general attached
    /// container order; all currently admitted Common Tick callbacks inherit
    /// the proven ordinary base method, including the original Uber slot.
    pub(crate) fn common_clock_tick(&mut self, owner: Uid) -> Result<(), String> {
        if !self.world.alive[owner as usize] { return Ok(()); }
        let Some(state) = self.world.comp[owner as usize].as_ref() else { return Ok(()); };
        let abilities: Vec<_> = state.standard_lifecycle.iter().filter(|(_,l)|l.registered)
            .map(|(&i,l)|(i,l.cast_frame)).collect();
        for (ability, cast_frame) in abilities {
            if self.frame == cast_frame {
                //  L40-45: this guard does not dereference a timer.
                let frame = self.frame;
                if let Some(clock) = &mut self.common_lifecycle_mut(owner, ability)?.clock { clock.last_tick = Some(frame); }
                continue;
            }
            let (frame, delta) = (self.frame, self.dt);
            {
                // Adapter deduplication belongs to the Entity tail, not to
                // Standard.OnTick or PeriodicTimer.Update. Query errors
                // before last_tick so a prior failure remains an error.
                if self.common_clock(owner,ability)?.last_tick==Some(frame){continue;}
                self.common_clock_mut(owner,ability)?.last_tick=Some(frame);
                if let Err(why)=self.common_standard_tick(owner,ability,delta){
                    // Keep the executed timer/callback prefix but quarantine
                    // subsequent ticks; no fabricated Finish or replay.
                    if let Ok(clock)=self.common_clock_mut(owner,ability){clock.unresolved=Some(why.clone());}
                    return Err(why);
                }
            }
        }
        Ok(())
    }

    fn common_finish_clock(&mut self, owner: Uid, ability: usize, reason: u8) -> Result<(), String> {
        let plan = self.common_plan(owner, ability).ok_or("Common finish clock plan missing")?;
        let strategy = plan.reset_cd_strategy.ok_or("Common original reset strategy missing")?;
        let cooldown = self.common_cooldown(owner, &plan)?;
        let need_reset = self.common_clock(owner, ability)?.need_easy_reset(strategy, cooldown,
            // [STUB GlobalConsts.HALF_FIXED_DELTA_TIME_FP] 假设：半帧取当前逻辑步长的一半。
            || Ok(self.dt.div(crate::fp::Fp::from_int(2))),
            //  calls get_deltaPlayTimeFP, not Unity's fixed dt.
            || Ok(self.dt))?;
        let clock = self.common_clock_mut(owner, ability)?;
        //  L39-47: AFTER Standard.OnCastEnd (including event3).
        if need_reset { clock.timer.reset(false); }
        // _DoCast / InterruptIfNot pass resetCd=false.
        clock.finish_cooldown(reason, false);
        Ok(())
    }

    pub(crate) fn common_lifecycle(&self, owner: Uid, ability: usize) -> Result<&Lifecycle, String> {
        self.world.comp.get(owner as usize).and_then(Option::as_ref)
            .and_then(|s| s.standard_lifecycle.get(&ability))
            .ok_or_else(|| format!("CommonAbility {owner}/{ability}: Attach lifecycle producer missing"))
    }

    fn common_lifecycle_mut(&mut self, owner: Uid, ability: usize) -> Result<&mut Lifecycle, String> {
        self.world.comp.get_mut(owner as usize).and_then(Option::as_mut)
            .and_then(|s| s.standard_lifecycle.get_mut(&ability))
            .ok_or_else(|| format!("CommonAbility {owner}/{ability}: Attach lifecycle producer missing"))
    }

    ///  L39-48 / L99-106: idempotent Attach and the actual
    /// attached write. Existing Common compilation admits no passive payload.
    pub(crate) fn common_attach(&mut self, owner: Uid, ability: usize) -> Result<bool, String> {
        let state = self.world.comp.get_mut(owner as usize).and_then(Option::as_mut)
            .ok_or("CommonAbility Attach owner missing")?;
        let life = state.standard_lifecycle.entry(ability).or_default();
        if life.attached { return Ok(false); }
        if life.transitioning { return Err("CommonAbility reentrant Attach lifecycle Host missing".into()); }
        life.registered = true; //  L42, before attached=true.
        {
            let plan = self.common_plan(owner, ability).ok_or("Common Attach plan missing")?;
            let cooldown = self.common_cooldown(owner, &plan)?;
            let life = self.common_lifecycle_mut(owner, ability)?;
            //  L49 calls Reset before attached=true. This contract
            // has no selector; Reset's selector branch is therefore absent.
            match &mut life.clock {
                Some(clock) => clock.reset_for_attach(cooldown),
                None => life.clock = Some(crate::common_clock::Clock::attached(cooldown)),
            }
        }
        self.common_lifecycle_mut(owner, ability)?.attached = true;
        {
            // OnAttached L39 -> playback timing0. Abstract
            // L53-57 returns immediately for timing1/2, including cast-start;
            // never recompute this cached GetDuration at every cast instead.
            let plan = self.common_plan(owner, ability).ok_or("Common Attach timing plan missing")?;
            let timing = self.common_timing_values(owner, &plan)?;
            self.common_clock_mut(owner, ability)?.cast_timing = Some(timing);
        }
        {
            let plan=self.common_plan(owner,ability).ok_or("Common OnAttached purpose plan missing")?;
            // OnAttached L39/43-45: AFTER playback timing0,
            // +700 -> slot92 -> Standard.Check writes mask,
            // then the caller writes +108 isDmgOrHeal (virtual-dispatch).
            // This cache subchain does not claim the general event0 Host.
            self.common_lifecycle_mut(owner,ability)?.purpose.cache_for_attach(
                &mut EmptyPurposeHost{force:plan.force_as_damage_or_heal})?;
        }
        {
            // OnAttached L45: event0,true AFTER playback/purpose.
            // No per-cast record exists; persistent Behaviour fields remain
            // required if the preceding Context producer ever succeeds.
            self.common_action_event(owner,ability,None,0)?;
        }
        Ok(true)
    }

    ///  L40-44 / L38-51: StopAllBattleCoroutines is scoped
    /// to the ability MonoBehaviour, not every cast on its owner. The actual
    /// native queue and casting record are invalidated, including pending work.
    /// This Common contract has no targets or per-cast delegate callbacks.
    fn common_cleanup(&mut self, owner: Uid, ability: usize) -> Result<(), String> {
        self.common_lifecycle(owner, ability)?;
        for cast in &mut self.common_casts {
            if cast.owner == owner && cast.ability as usize == ability { cast.live = false; }
        }
        self.native_coroutines.retain(|(_, target)| !matches!(target,
            NativeCoroutineTarget::Common { owner: o, ability: a } if *o == owner && *a as usize == ability));
        self.common_lifecycle_mut(owner, ability)?.cast_frame = 0;
        Ok(())
    }

    //  L98-131 / L60-105 remove events before finish/event1.
    fn common_unsubscribe(&mut self, owner: Uid, ability: usize) -> Result<(), String> {
        let life = self.common_lifecycle_mut(owner, ability)?;
        for event in STANDARD_EVENTS { life.subscriptions.remove(&event); }
        Ok(())
    }
    fn common_plan(&self, uid: Uid, ability: usize) -> Option<Plan> {
        let t = self.comp_tpl(uid)?;
        match &self.comp_ability(t, ability).kind {
            CKind::CommonAnimated { plan } => Some(plan.clone()),
            _ => None,
        }
    }

    pub(crate) fn common_cast_is_live(&self, id: u64, owner: Uid, ability: u16) -> bool {
        self.common_casts.iter().any(|c| c.live && c.failure.is_none() && c.id == id && c.owner == owner && c.ability == ability)
    }

    pub(crate) fn common_cast_failed(&self,id:u64,owner:Uid,ability:u16)->bool{
        self.common_casts.iter().any(|c|c.id==id && c.owner==owner && c.ability==ability && c.failure.is_some())
    }

    fn common_state(&self, owner: Uid, ability: usize) -> Option<usize> {
        self.common_casts.iter().position(|c| c.live && c.owner == owner && c.ability as usize == ability)
    }

    /// AbilityStandard.CastDirectly's supported no-target branch. A runtime
    /// error is propagated to TriggerAbility as refusal/false before mutation.
    pub(crate) fn common_cast_direct(&mut self, uid: Uid, ability: usize) -> Result<bool, String> {
        let u = uid as usize;
        let plan = self.common_plan(uid, ability).ok_or("CommonAbility plan missing")?;
        let t = self.comp_tpl(uid).ok_or("CommonAbility owner Host missing")?;
        if !self.world.alive[u] || !self.comp_active(uid, t, ability) { return Ok(false); }
        {}
        {
            let life = self.common_lifecycle(uid, ability)?;
            if !life.registered { return Ok(false); } // Named attached lookup.
            if life.transitioning { return Err("CommonAbility reentrant CastDirectly during finish/detach Host missing".into()); }
            if !life.attached { return Ok(false); }
        }
        {}
        self.common_ability_event_contract(uid)?;
        if self.common_state(uid, ability).is_some() {
            return Err("CommonAbility reentrant CastDirectly coroutine ownership not hosted".into());
        }
        let (duration, pre) = {
            // begin_cast may repair a prior unknown remaining value, but may
            // not manufacture the OnAttached animation/timing producer.
            self.common_clock_mut(uid, ability)?.cast_timing.ok_or("Common OnAttached timing producer missing")?
        };
        // Current81 get_deltaPlayTime calls get_deltaPlayTimeFP
        //  then FP.AsFloat. All three ARM bodies are read.
        // self.dt is this interpreter's translated deltaPlayTimeFP input.
        let frames_left = wait_frames(pre, self.dt.as_f32() as f32)?;
        { self.common_clock_mut(uid, ability)?.begin_cast(); }
        self.native_next_coroutine = self.native_next_coroutine.wrapping_add(1);
        let id = self.native_next_coroutine;
        let index = self.common_casts.len();
        self.common_casts.push(Cast {
            id, owner: uid, ability: ability as u16, phase: Phase::Pre,
            frames_left, real_start: self.play_time, duration,
            held: vec![Vec::new(); plan.behaviours.len()],
            ran: vec![false; plan.behaviours.len()], live: true, failure:None,
        });
        {
            let frame = self.frame;
            let life = self.common_lifecycle_mut(uid, ability)?;
            life.cast_frame = frame;
            //  L66-97: all four registrations precede OnAbilityStart.
            // Same-ability concurrent/reentrant casts are refused above.
            for event in STANDARD_EVENTS { life.subscriptions.insert(event); }
        }
        // AbilityStandard.OnCastStart notifies Entity/BuffContainer before
        // _DoCast begins iterating Behaviour.OnCastStart (/f705).
        let path=self.comp_ability(t,ability).path.clone();
        let result=self.enemy_ability_start_event(uid,&path,None);
        self.common_event_failure(index,result)?;
        self.common_owner_ability_event(uid)?;
        {
            // EasyToStart L38-44: base start first, then
            // +0x7a0 -> slot102 -> GetDuration (virtual-dispatch).
            self.common_clock_mut(uid, ability)?.duration_snapshot = Some(duration);
        }
        // _DoCast first MoveNext calls every behaviour.OnCastStart before
        // it emits ON_CAST_START=2. DuringCastingFixed adds
        // held buffs here; BuffToOwner's run flag was reset above.
        for (bi, behaviour) in plan.behaviours.iter().enumerate() {
            if let Behaviour::During { first, len } = *behaviour {
                self.common_clear_held(index, bi);
                let specs = self.comp_specs[t][ability].main[first..first + len].to_vec();
                for spec in specs {
                    if let Some(buff) = self.add_buff(spec, uid, Some(uid)) {
                        self.common_casts[index].held[bi].push(buff);
                    }
                    if !self.common_casts[index].live { return Ok(true); }
                }
            }
        }
        self.common_event(index, 2)?;
        // _DoCast first MoveNext yielded before StartCoroutine appends to
        // pending: a callback-created coroutine must precede this entry.
        if self.common_casts[index].live {
            self.native_coroutines.push((id, NativeCoroutineTarget::Common { owner: uid, ability: ability as u16 }));
        }
        Ok(true)
    }

    fn common_clear_held(&mut self, index: usize, behaviour: usize) {
        {
            //  L52-57: RemoveBuffs observes the held list; Clear is
            // later. The supported owner is a still-allocated World entity,
            // even during its death callbacks, not an alive-bit predicate.
            for buff in self.common_casts[index].held[behaviour].clone() {
                self.remove_buff(buff, "during_casting_fixed_clear");
            }
            self.common_casts[index].held[behaviour].clear();
            return;
        }

    }

    fn common_behaviour_event(&mut self,index:usize,bi:usize,event:u8)->Result<(),String>{
        let c=self.common_casts.get(index).ok_or("Common event cast identity missing")?;
        let (owner,ability)=(c.owner,c.ability as usize);
        let plan=self.common_plan(owner,ability).ok_or("Common event original Behaviour array missing")?;
        let behaviour=plan.behaviours.get(bi).ok_or("Common event Behaviour index missing")?;
        // During L38-40 first calls the independently verified empty
        // base OnEvent, then only event1 clears. ToOwner
        // has no base call; the unchanged compiler proves extraCondition0.
        if event==1 && matches!(behaviour,Behaviour::During{..}){
            self.common_casts[index].held.get(bi).ok_or("Common During held-field producer missing")?;
            self.common_clear_held(index,bi);return Ok(());
        }
        let Behaviour::ToOwner{first,len,event:expected,once}=*behaviour else{return Ok(());};
        if expected!=event{return Ok(());}
        let ran=*self.common_casts[index].ran.get(bi).ok_or("Common ToOwner run-field producer missing")?;
        if once && ran{return Ok(());}
        let t=self.comp_tpl(owner).ok_or("Common ToOwner owner template missing")?;
        let end=first.checked_add(len).ok_or("Common ToOwner original buff range overflow")?;
        let specs=self.comp_specs.get(t).and_then(|a|a.get(ability))
            .and_then(|s|s.main.get(first..end)).ok_or("Common ToOwner original buff/spec identity missing")?.to_vec();
        for spec in specs{
            let before=self.refused.len();self.add_buff(spec,owner,Some(owner));
            if self.refused.len()!=before{
                return Err("Common ToOwner Entity.AddBuff dependency refused (06016fdb)".into());
            }
        }
        //  L115-118: write m_run only after _AddBuffs returns.
        self.common_casts[index].ran[bi]=true;Ok(())
    }

    fn common_event_failure(&mut self,index:usize,result:Result<(),String>)->Result<(),String>{
        if let Err(why)=&result {
            if let Some(c)=self.common_casts.get_mut(index){c.failure=Some(why.clone());}
        }
        result
    }

    fn common_event(&mut self,index:usize,event:u8)->Result<(),String>{
        {}
        let c=self.common_casts.get(index).ok_or("Common event cast identity missing")?;
        if let Some(why)=&c.failure{return Err(why.clone());}
        let (owner,ability)=(c.owner,c.ability as usize);
        self.common_action_event(owner,ability,Some(index),event)
    }

    /// Standard.OnSpellStart L106 calls OnEvent(4,false).
    /// This dispatch subchain does not stand in for its preceding context,
    /// owner checks/target queries or subsequent audio/DoCastOnTargets.
    pub(crate) fn common_spell_event(&mut self,index:usize)->Result<(),String>{
        {}
        if let Some(why)=self.common_casts.get(index).and_then(|c|c.failure.as_ref()){return Err(why.clone());}
        let c=self.common_casts.get(index).ok_or("Common event cast identity missing")?;
        let (owner,ability)=(c.owner,c.ability as usize);
        let t=self.comp_tpl(owner).ok_or("Common spell owner missing")?;
        if (crate::enemy_target_range_selector_hosts::is_fixed_empty(&self.comp_ability(t,ability).path) || crate::predefined_animated::owns(&self.comp_ability(t,ability).path)){return self.common_action_event(owner,ability,Some(index),4);}
        let result=crate::standard_event::dispatch(4,false,&mut CommonEventHost{battle:self,owner,ability,index:Some(index)});
        self.common_event_failure(index,result)
    }

    pub(crate) fn common_native_coroutine_tick(&mut self, id: u64, owner: Uid, ability: u16) {
        let Some(index) = self.common_state(owner, ability as usize) else { return; };
        if self.common_casts[index].failure.is_some(){return;}
        if self.common_casts[index].id != id { return; }
        // RuntimeHandler snapshot executes exactly one resumed yield step.
        // Counter1 completes on this resume; a newly installed POST wait is
        // not consumed again in this same snapshot.
        if self.common_casts[index].frames_left > 1 {
            self.common_casts[index].frames_left -= 1;
            return;
        }
        match self.common_casts[index].phase {
            Phase::Pre => {
                {
                    match self.common_clock_mut(owner, ability as usize) {
                        Ok(clock) => clock.spell_count = 0,
                        Err(why) => { self.refuse(crate::backend::Mech::CastEventPath, why); return; }
                    }
                }
                // Container.OnBeforeAbilitySpellOn first checks
                // event84; the proved empty subscription branch returns
                // before context push and before finished cleanup.
                if let Err(why) = self.common_ability_event_contract(owner) {
                    self.refuse(crate::backend::Mech::CastEventPath,why);
                    self.common_finish_cast(owner,ability as usize,1);
                    return;
                }
                if let Err(why)=self.common_spell_event(index){
                    self.refuse(crate::backend::Mech::CastEventPath,why);return;
                }
                if !self.common_casts[index].live { return; }
                if let Err(why) = self.common_owner_ability_event(owner) {
                    self.refuse(crate::backend::Mech::CastEventPath,why);
                    self.common_finish_cast(owner,ability as usize,1);
                    return;
                }
                // EmptyAnimatedAbility has no damage/action leaf and permits
                // no targets. Base DoCastOnTargets reaches the output tail.
                {
                    match self.common_clock_mut(owner, ability as usize) {
                        //  after successful spell, before event5.
                        Ok(clock) => clock.spell_count = clock.spell_count.wrapping_add(1),
                        Err(why) => { self.refuse(crate::backend::Mech::CastEventPath, why); return; }
                    }
                }
                if let Err(why)=self.common_event(index,5){
                    self.refuse(crate::backend::Mech::CastEventPath,why);return;
                }
                if !self.common_casts[index].live { return; }
                let remaining = (self.common_casts[index].duration
                    - (self.play_time - self.common_casts[index].real_start)).max(Fp::ZERO);
                match wait_frames(remaining, self.dt.as_f32() as f32) {
                    Ok(count) => { self.common_casts[index].phase = Phase::Post; self.common_casts[index].frames_left = count; }
                    Err(why) => {
                        self.refuse(crate::backend::Mech::CastEventPath, why);
                        self.common_finish_cast(owner, ability as usize, 1);
                    }
                }
            }
            Phase::Post => { self.common_finish_cast(owner, ability as usize, 0); }
        }
    }

    /// Behaviour.OnCastFinish -> owner.OnAbilityFinish -> OnEvent(3), as
    /// . FinishReason does not gate DuringCastingFixed cleanup.
    pub(crate) fn common_finish_cast(&mut self, owner: Uid, ability: usize, reason: u8) -> bool {
        let Some(index) = self.common_state(owner, ability) else { return false; };
        {
            let prior = match self.common_lifecycle_mut(owner, ability) {
                Ok(life) => { let prior = life.transitioning; life.transitioning = true; prior }
                Err(why) => { self.refuse(crate::backend::Mech::CastEventPath, why); return false; }
            };
            let result = self.common_cleanup(owner, ability)
                .map(|()| self.common_finish_body(index, owner, ability, reason));
            if let Ok(life) = self.common_lifecycle_mut(owner, ability) { life.transitioning = prior; }
            return match result { Ok(v) => v, Err(why) => { self.refuse(crate::backend::Mech::CastEventPath, why); false } };
        }

    }

    fn common_finish_body(&mut self, index: usize, owner: Uid, ability: usize, reason: u8) -> bool {
        self.common_casts[index].live = false;
        let Some(plan) = self.common_plan(owner, ability) else { return false; };
        for (bi, behaviour) in plan.behaviours.iter().enumerate() {
            if matches!(behaviour, Behaviour::During { .. }) { self.common_clear_held(index, bi); }
        }
        {
            if let Err(why) = self.common_unsubscribe(owner, ability) {
                self.refuse(crate::backend::Mech::CastEventPath, why); return false;
            }
        }
        if let Err(why) = self.common_owner_ability_event(owner) {
            self.refuse(crate::backend::Mech::CastEventPath, why);
            return false;
        }
        // OnAbilityInterrupted first CheckBuffsActionValid(42): under this
        // proved empty contract it returns immediately, without a second flush.
        if reason == 1 {
            if let Err(why) = self.common_ability_event_contract(owner) {
                self.refuse(crate::backend::Mech::CastEventPath,why); return false;
            }
        }
        #[cfg(all(test, feature = "repo-tests"))]
        if let Some(observer) = self.common_finish_observer {
            if let Err(why) = observer(self,owner,ability,reason) {
                self.refuse(crate::backend::Mech::CastEventPath,why); return false;
            }
        }
        if let Err(why)=self.common_event(index,3){
            self.refuse(crate::backend::Mech::CastEventPath,why);return false;
        }
        {
            if let Err(why) = self.common_finish_clock(owner, ability, reason) {
                // A failed source dependency does not leave a usable guessed
                // remaining value. Reset(true) on a later cast can restore it.
                if let Ok(clock) = self.common_clock_mut(owner, ability) { clock.unresolved = Some(why.clone()); }
                self.refuse(crate::backend::Mech::CastEventPath, why);
                return false;
            }
        }
        true
    }

    ///  L41-76: false skips InterruptIfNot, but Cleanup is unconditional.
    ///  then unregisters events and dispatches ON_DETACHED=1; attached
    /// is cleared last. The legacy branch preserves the former live coroutine.
    pub(crate) fn common_detach(&mut self, owner: Uid, ability: usize) {
        {
            if self.common_plan(owner, ability).is_none() { return; }
            if let Err(why) = self.common_detach_native(owner, ability) {
                self.refuse(crate::backend::Mech::CastEventPath, why);
            }
            return;
        }

    }

    fn common_detach_native(&mut self, owner: Uid, ability: usize) -> Result<(), String> {
        let plan = self.common_plan(owner, ability).ok_or("CommonAbility detach plan missing")?;
        let life = self.common_lifecycle_mut(owner, ability)?;
        if !life.attached { return Ok(()); } // Ability.Detach L39-47.
        let prior = life.transitioning;
        life.transitioning = true;
        let result = (|| {
            let casting = self.common_state(owner, ability).is_some();
            // Behaviour fields belong to the ability, and may still be
            // observable during a reentrant detach from OnCastFinish.
            let index = self.common_casts.iter().rposition(|c| c.owner == owner && c.ability as usize == ability);
            if plan.interrupt_on_detach && casting && !self.common_finish_cast(owner, ability, 1) {
                return Err("CommonAbility Detach InterruptIfNot failed".into());
            }
            // Valid allocated owner remains a Unity object when alive=false.
            // No world.alive guard replaces the native owner-null predicate.
            //  L65: remove from the Entity container BEFORE cleanup
            // and event1, while isAttached remains true until the final write.
            self.common_lifecycle_mut(owner, ability)?.registered = false;
            self.common_cleanup(owner, ability)?;
            self.common_unsubscribe(owner, ability)?;
            if let Some(index) = index { self.common_event(index, 1)?; }
            self.common_lifecycle_mut(owner, ability)?.attached = false;
            Ok(())
        })();
        self.common_lifecycle_mut(owner, ability)?.transitioning = prior;
        result
    }

    ///  L40-60: base StopAffect -> InterruptIfNot ->
    /// FinishIfNot(reason1, resetCd=false), then Behaviour.OnStopAffect.
    ///  L39-65 has no timer branch for reason1/resetCd=false.
    fn common_stop_affect(&mut self, owner: Uid, ability: usize) -> Result<(), String> {
        let plan = self.common_plan(owner, ability).ok_or("StopAffect Common plan missing")?;
        if self.common_state(owner, ability).is_some() && !self.common_finish_cast(owner, ability, 1) {
            return Err("StopAffect native FinishIfNot dependency failed".into());
        }
        for behaviour in plan.behaviours {
            match behaviour {
                // +0x200 -> slot12 -> Behaviour.OnStopAffect
                // (virtual-dispatch). Both inherit its proved ordinary return; source
                // bytes 255e25c..255e2c0. This is not a substitute for After.
                Behaviour::During { .. } | Behaviour::ToOwner { .. } => {}
            }
        }
        Ok(())
    }

    /// Native named attached lookup for the current Common contract. Multiple
    /// matching identities need the native container order and are refused.
    /// None only lets the old plain-interrupt wrapper path handle other classes.
    pub(crate) fn common_named_control(&mut self, owner: Uid, name: &str, stop: bool) -> Option<Result<bool, String>> {
        let t = match self.comp_tpl(owner) { Some(t) => t, None => return Some(Ok(false)) };
        let mut matches = Vec::new();
        let mut known_common = false;
        for i in 0..self.comp_n(t) {
            let a = self.comp_ability(t, i);
            if a.alias != name { continue; }
            let common = matches!(a.kind, CKind::CommonAnimated { .. });
            known_common |= common;
            if common {
                //  L51-68: requireActive=false in, so use
                // actual attachment, not current mode / enabled as a proxy.
                match self.common_lifecycle(owner, i) {
                    Ok(life) if !life.registered => continue,
                    Ok(_) => {}
                    Err(why) => return Some(Err(why)),
                }
            }
            matches.push((i, common));
        }
        let common_match = matches.iter().any(|(_, common)| *common);
        if !stop && !common_match && !known_common { return None; }
        // A native named object rejected by compilation is still a dependency,
        // not evidence that TryFindFirstAttachedAbility found nothing.
        if let Some(template) = self.level.enemies.get(t) {
            let Some(prefab) = crate::prefab::get().enemy(&template.prefab) else {
                return Some(Err("Stop/Interrupt original ability identities missing".into()));
            };
            for raw in prefab.comps.iter().filter(|c| c.kind == "ability") {
                // Ability.get_searchName L38-43: alias or Object.name.
                let search = raw.alias.as_deref().filter(|s| !s.is_empty())
                    .unwrap_or_else(|| raw.path.rsplit('/').next().unwrap_or(""));
                if search == name && !template.comp.abilities.iter().any(|a| a.path == raw.path && a.class == raw.class) {
                    return Some(Err(format!("Stop/Interrupt {name}: original ability {} has no compiled lifecycle Host", raw.path)));
                }
            }
        } else {
            return Some(Err("Stop/Interrupt operator attached-ability lookup Host missing".into()));
        }
        if !stop && !common_match {
            return if matches.is_empty() { Some(Ok(false)) } else { None };
        }
        if matches.is_empty() { return Some(Ok(false)); }
        if matches.len() != 1 { return Some(Err(format!("Stop/Interrupt {name}: attached ability order Host missing"))); }
        let (ability, common) = matches[0];
        if !common { return Some(Err(format!("StopAffect {name}: native lifecycle Host missing"))); }
        Some(if stop { self.common_stop_affect(owner, ability).map(|()| true) }
            else { Ok(self.common_finish_cast(owner, ability, 1)) })
    }

    pub(crate) fn common_owner_killed(&mut self, owner: Uid) {
        let abilities: Vec<usize> = self.common_casts.iter().filter(|c| c.live && c.owner == owner)
            .map(|c| c.ability as usize).collect();
        for ability in abilities { self.common_finish_cast(owner, ability, 2); }
    }

    /// Call from the original owner PALSY event producer, alongside the
    /// Enemy/Character normal-ability interrupt consumers. EmptyAnimated's
    /// native getter ignores PALSY; other getters require their own contract.
    pub(crate) fn common_owner_palsy(&mut self, owner: Uid) {
        let abilities: Vec<usize> = self.common_casts.iter().filter(|c| c.live && c.owner == owner)
            .map(|c| c.ability as usize).collect();
        for ability in abilities {
            if self.common_plan(owner,ability).is_some_and(|p| !p.ignore_palsy_interrupt) {
                self.common_finish_cast(owner, ability, 4);
            }
        }
    }

    /// Supported native BuffContainer contract: every live enabled buff is
    /// proven by its complete original template to have no Ability callback
    /// action lists. Unknown/manual/subscribed data cannot be made successful
    /// merely because the current graph interpreter lacks that event enum.
    pub(crate) fn common_ability_event_contract(&self, owner: Uid) -> Result<(), String> {
        for &id in self.buffs.by_owner.get(owner as usize).into_iter().flatten() {
            let inst = &self.buffs.insts[id as usize];
            if inst.finished || !inst.enabled { continue; }
            let spec = &self.buffs.specs[inst.spec as usize];
            if !spec.native_ability_events_empty && !spec.graph.as_ref().is_some_and(|g|g.ability_events_hosted) {
                return Err(format!("CommonAbility owner buff {} has unknown/subscribed native Ability events (16/17/18/19/42/84)",spec.key));
            }
        }
        Ok(())
    }

    /// BuffContainer/8e/91: push ability, enumerate the ordered
    /// active list, test each Buff._IsActionValid, pop ability, then
    /// _CheckFinishedBuffs. Under the checked zero-subscriber contract no
    /// action can observe the temporary context stack or iteration order.
    /// The final native finish cleanup is still executed through the shared
    /// lifecycle primitive, including its real callbacks/override promotions.
    fn common_owner_ability_event(&mut self, owner: Uid) -> Result<(), String> {
        self.common_ability_event_contract(owner)?;
        self.common_flush_finished_native(owner);
        Ok(())
    }
}
