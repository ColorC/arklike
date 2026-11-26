use crate::{active_buff::{Host, Plan, State}, battle::Battle, event::Sink, world::Uid};
use crate::active_buff_wait::{Kind as WaitKind, Pending, Stage, Wait, Yield};

struct WaitHost<'a> { plan: &'a Plan, now: crate::fp::Fp }
impl crate::active_buff_wait::Host for WaitHost<'_> {
    fn enter(&mut self, _token:u32)->Result<(),String>{Ok(())}
    fn wait_for_casting(&mut self)->Result<bool,String>{
        crate::active_buff_wait::original_bool(self.plan.input,"_waitForCasting")
    }
    fn check_early_finish(&mut self)->Result<bool,String>{
        crate::active_buff_wait::original_bool(self.plan.input,"_checkBuffEarlyFinish")
    }
    fn fixed_yield(&mut self)->Result<Yield,String>{
        // Yields.cctor @254f81c..254f850 allocates the verified
        // WaitForFixedUpdate and stores static+0 (field04010a31).
        Ok(Yield::FixedUpdate)
    }
    fn base_pre(&mut self)->Result<Yield,String>{Err("ActiveBuff EasyToStart pre-wait owner/event Host missing".into())}
    fn base_post(&mut self)->Result<Yield,String>{Err("ActiveBuff EasyToStart post-wait snapshot Host missing".into())}
    fn duration_snapshot(&mut self)->Result<crate::fp::Fp,String>{Err("ActiveBuff EasyToStart.OnCastStart duration snapshot producer missing".into())}
    fn fixed_time(&mut self)->Result<crate::fp::Fp,String>{Ok(self.now)}
    fn real_start(&mut self)->Result<crate::fp::Fp,String>{Err("ActiveBuff EasyToStart pre-wait realStartTime producer missing".into())}
    fn wait_while_buffs(&mut self,_remaining:crate::fp::Fp)->Result<Yield,String>{Err("ActiveBuff ObjectPtr predicate/conditional wait Host missing".into())}
}

struct SpellHost<'a, S: Sink> {
    battle: &'a mut Battle<S>,
    owner: Uid,
    skill: usize,
    plan: Plan,
    specs: Vec<crate::buff::SpecId>,
}

struct SpellEventHost<'a,S:Sink> { input: &'static crate::active_buff_lifetime::Input,battle:&'a mut Battle<S>,owner:Uid,skill:usize }
impl<S:Sink> crate::standard_event::Host for SpellEventHost<'_,S> {
    fn enter(&mut self)->Result<(),String>{Ok(())}
    fn run_actions(&mut self,event:i32)->Result<(),String>{
        self.battle.native_ability_event_actions(event,crate::systems::ability_context::Owner::Active{owner:self.owner,skill:self.skill,input:self.input})
    }
    fn behaviour_count(&mut self)->Result<usize,String>{
        if crate::active_buff::has_plain_event_list(self.input){Ok(0)}
        else{Err("ActiveBuff original Behaviour array producer/dispatch Host missing".into())}
    }
    fn behaviour_event(&mut self,_:usize,_:i32)->Result<(),String>{
        Err("ActiveBuff concrete Behaviour.OnEvent Host missing".into())
    }
}

impl<S: Sink> Host for SpellHost<'_, S> {
    fn enter(&mut self, _token: u32) -> Result<(), String> {
        // Existing native ordinary-path contract; this adapter admits no
        // XLua replacement and does not claim the unhosted outer cast.
        Ok(())
    }
    fn update_lifetime_on_spell(&mut self) -> Result<bool, String> {
        Ok(self.plan.input.flags.update_on_spell)
    }
    fn set_lifetime(&mut self, state: &mut State) -> Result<(), String> {
        crate::active_buff_lifetime::set_lifetime_in_place(self.plan.input, Some(&self.plan.board), &mut state.lifetime)
    }
    fn owner_is_null(&mut self) -> Result<bool, String> {
        if self.battle.world.alive.get(self.owner as usize) != Some(&true) {
            return Err("ActiveBuff Unity owner existence Host missing; isAlive=false is not Unity-null".into());
        }
        Ok(false)
    }
    fn finish_if_not(&mut self, _reason: u8, _reset_cd: bool) -> Result<(), String> {
        Err("ActiveBuff FinishIfNot owner-null Host missing (06016360)".into())
    }
    fn buff_count(&mut self) -> Result<usize, String> {
        self.plan.input.buffs.as_array().map(Vec::len).ok_or_else(|| "ActiveBuff original null BuffData array".into())
    }
    fn add_buff(&mut self, index: usize, _state: &mut State) -> Result<Option<u32>, String> {
        let slot = self.plan.buff_slots.get(index).copied().flatten()
            .ok_or("ActiveBuff original BuffData entry has no Entity.AddBuff Host")?;
        let spec = *self.specs.get(slot).ok_or("ActiveBuff original BuffData/spec identity missing")?;
        // Existing Entity.AddBuff adapter carries source=owner and the exact
        // ability blackboard bound into this original array entry. Any
        // unsupported buff/context branch must propagate its actual refusal.
        let before = self.battle.refused.len();
        let result = self.battle.add_buff(spec, self.owner, Some(self.owner));
        if self.battle.refused.len() != before {
            return Err("ActiveBuff Entity.AddBuff dependency refused".into());
        }
        // The shared native BuffContainer adapter returns None for a buff
        // finished by OnStart/IMMEDIATELY, and for a dropped addition. Native
        //  records only non-null returns; do not reconstruct an ID
        // by looking at recently allocated or already-finished buff records.
        Ok(result)
    }
    fn on_event(&mut self, event: u8, run_action: bool, _state: &mut State) -> Result<(), String> {
        {
            // DoOnSpellStart L120 explicitly passes(4,false).
            // Empty array is proved from original same-object classes;
            // other arrays/true action contexts are required fallible Hosts.
            return crate::standard_event::dispatch(event as i32,run_action,
                &mut SpellEventHost{input:self.plan.input,battle:self.battle,owner:self.owner,skill:self.skill});
        }

    }
}

struct OptionsHost<'a>{input:&'a crate::active_buff_lifetime::Input}
impl crate::ability_options::Host for OptionsHost<'_>{
    fn owner_pointer(&mut self,owner:Option<Uid>)->Result<crate::ability_context::Pointer,String>{
        //  L59-62 -> materialized7af858c, independently
        // initializes the generic class before the shared ctor. Entity UID
        // here identifies the receiver only; it is never cachedUid.
        crate::object_ptr::from_object(owner.map(|owner|crate::ability_context::Reference::Entity{owner}),
            &mut crate::object_ptr::Missing)
    }
    fn generate_prefix(&mut self,_:&crate::ability_options::Board,_:&str)->Result<crate::ability_options::Board,String>{
        Err("ActiveBuff Blackboard.GenerateBlackboardWithPrefix string/Assign Host missing (06007880)".into())
    }
    fn selector_is_null(&mut self)->Result<bool,String>{
        match self.input.other_fields.get("_selector"){
            Some(serde_json::Value::Null)=>Ok(true),Some(serde_json::Value::Object(_))=>Ok(false),
            _=>Err("ActiveBuff original selector reference missing/invalid".into()),
        }
    }
    fn selector_set_data(&mut self,_:crate::ability_options::Board)->Result<(),String>{
        Err("ActiveBuff selector.SetData blackboard Host missing (0600f655)".into())
    }
}

struct StartHost<'a, S: Sink> {
    battle: &'a mut Battle<S>, owner: Uid, skill: usize, plan: &'a Plan,
    lifetime: Option<crate::fp::Fp>,
}

struct AudioHost<'a, 'b, S: Sink> { start: &'a mut StartHost<'b, S> }
impl<S: Sink> crate::ability_audio::PositionHost for AudioHost<'_, '_, S> {
    type Transform = std::num::NonZeroUsize;
    fn enter_position(&mut self)->Result<(),String>{Ok(())}
    fn component_transform(&mut self,_:Uid)->Result<Option<Self::Transform>,String>{
        // Core full60B ARM97a0ec0..97a0efc resolves/caches and
        // tail-calls UnityEngine.Component::get_transform. The simulator
        // does not yet produce that Unity scene handle. Owner UID is NOT a
        // transform handle; do not infer one from FP/tile/Entity.isAlive.
        Err("ActiveBuff VisualObject.worldPosition UnityEngine.Component::get_transform icall Host missing (06013032/Core06000962)".into())
    }
    fn transform_position(&mut self,_:Self::Transform)->Result<crate::ability_audio::Position,String>{
        // Core full92B loaded ARM97afa28..97afa84 and
        // Core full68B @97afa84 share cached icall slot+0xc48;
        // get_position calls the injected backend before reading its out
        // Vector3. Its initial stack zeros are NOT a successful position.
        Err("ActiveBuff UnityEngine.Transform::get_position_Injected scene Host missing (Core06000b9e/06000c06)".into())
    }
}
impl<S: Sink> crate::ability_audio::Host for AudioHost<'_, '_, S> {
    fn enter(&mut self,_:u32)->Result<(),String>{Ok(())}
    fn signal_id(&mut self)->Result<Option<String>,String>{
        self.start.battle.active_buff_signal_id(self.start.owner,self.start.skill)
    }
    fn owner(&mut self)->Result<Option<Uid>,String>{
        // Existing ordinary live-owner contract only. Unknown/destroyed
        // ObjectPtr states must propagate the dependency error, not None.
        crate::ability_start::Host::owner(self.start).map(Some)
    }
    fn owner_exists(&mut self,owner:Option<Uid>)->Result<bool,String>{
        match owner {
            None=>Ok(false),
            Some(owner)=>crate::ability_start::Host::owner_exists(self.start,owner),
        }
    }
    fn world_position(&mut self,owner:Uid)->Result<crate::ability_audio::Position,String>{
        crate::ability_audio::world_position(owner,self)
    }
    fn play_audio_at_pos(&mut self,_:&str,_:Option<&str>,_:crate::ability_audio::Position,_:Option<Uid>)->Result<(),String>{
        //  L70-171 still needs actual map/view layer, the owner
        // +810 -> slot109 -> Enemy.TryHookAudio (virtual-dispatch), and
        // audio dispatch. No scene, layer0 or audio-no-op is supplied here.
        Err("ActiveBuff BattleController.PlayAudioAtPos layer/TryHookAudio/dispatch Host missing (0600fcea)".into())
    }
}
impl<S: Sink> crate::ability_start::Host for StartHost<'_, S> {
    type Owner = Uid;
    type Callback = ();
    fn enter(&mut self,_:u32)->Result<(),String>{Ok(())}
    fn fixed_frame(&mut self)->Result<u32,String>{
        // StartCastingInternal L43 reads fixedFrameCnt,
        // shared with the existing native Common cast-frame producer.
        Ok(self.battle.frame)
    }
    fn own_playback(&mut self,_:u8,out:&mut f32,_:&mut crate::ability_start::State)->Result<bool,String>{
        // +6f0 -> slot91 -> Standard.UpdatePlaybackSpeed
        // (virtual-dispatch). Full current136B ARM @255d12c writes out=1.0;
        // x0 remains the zero hotfix pointer, so returned bool is false.
        *out=1.0;Ok(false)
    }
    fn behaviour_count(&mut self)->Result<usize,String>{
        if crate::active_buff::has_plain_event_list(self.plan.input){Ok(0)}
        else{Err("ActiveBuff original Behaviour playback array Host missing".into())}
    }
    fn behaviour_playback(&mut self,_:usize,_:u8,_:&mut f32,_:&mut crate::ability_start::State)->Result<bool,String>{
        Err("ActiveBuff Behaviour.UpdatePlaybackSpeed Host missing".into())
    }
    fn set_playback(&mut self,_:f32,_:&mut crate::ability_start::State)->Result<(),String>{
        Err("ActiveBuff Standard.set_playbackSpeed dependency Host missing".into())
    }
    fn owner(&mut self)->Result<Uid,String>{
        if self.battle.world.alive.get(self.owner as usize)==Some(&true){Ok(self.owner)}
        else{Err("ActiveBuff start owner ObjectPtr/Unity existence Host missing; !alive is not null".into())}
    }
    fn emit_start_audio(&mut self,state:&mut crate::ability_start::State)->Result<(),String>{
        {
            let mut locals=crate::ability_audio::Locals::default();
            let result=crate::ability_audio::emit_cast_start(&mut locals,&mut AudioHost{start:self});
            if let Some(signal)=&locals.signal_id{state.audio_signal=Some(signal.clone());}
            state.audio_locals=Some(locals);
            return result;
        }

    }
    fn owner_exists(&mut self,owner:Uid)->Result<bool,String>{
        if self.battle.world.alive.get(owner as usize)==Some(&true){Ok(true)}
        else{Err("ActiveBuff start Unity-null Host missing; !alive is not null".into())}
    }
    fn subscribe(&mut self,_:Uid,_:u8,_:usize,_:&mut crate::ability_start::State)->Result<(),String>{
        Err("ActiveBuff start owner EventPool.Add callback Host missing".into())
    }
    fn owner_start(&mut self,owner:Uid,_:&mut crate::ability_start::State)->Result<(),String>{
        // Entity L39-42 -> BuffContainer complete ARM.
        // The shared proven zero-subscriber branch still performs cleanup.
        self.battle.common_ability_event_contract(owner)?;
        self.battle.common_flush_finished_native(owner);Ok(())
    }
    fn start_callback(&mut self,_:&mut crate::ability_start::State)->Result<Option<()>,String>{
        //  reads +18. EnemySkill._OnCastStart is readable,
        // but its actual delegate producer/Behaviour binding is not hosted.
        Err("ActiveBuff Ability.OnCastStart delegate producer/EnemySkill Behaviour Host missing (0600f675/06010314)".into())
    }
    fn invoke_start_callback(&mut self,_:(),_:&mut crate::ability_start::State)->Result<(),String>{
        Err("ActiveBuff EnemySkill._OnCastStart Behaviour invocation Host missing".into())
    }
    fn duration(&mut self,_:&mut crate::ability_start::State)->Result<crate::fp::Fp,String>{
        // ActiveBuff L37-43 -> cooldown. Existing lifetime
        // input is produced by DoSetData/SetLifeTime, never trigger cooldown.
        self.lifetime.ok_or_else(||"ActiveBuff native SetLifeTime/GetDuration producer missing".into())
    }
}

/// Plain ActiveBuff ordinary-path adapter. The original component census
/// proves the Behaviour array empty; derived/unknown components stay refused.
struct CastHost<'a, S: Sink> {
    battle: &'a mut Battle<S>, owner: Uid, skill: usize,
    plan: &'a Plan, pending: &'a mut Pending,
}
impl<S: Sink> crate::standard_cast::Host for CastHost<'_, S> {
    fn enter(&mut self)->Result<(),String>{Ok(())}
    fn behaviours_start(&mut self,_:&mut crate::standard_cast::Cast)->Result<(),String>{
        if crate::active_buff::has_plain_event_list(self.plan.input) {Ok(())}
        else {Err("ActiveBuff original Behaviour.OnCastStart array Host missing".into())}
    }
    fn event(&mut self,event:u8,run_action:bool,_:&mut crate::standard_cast::Cast)->Result<(),String>{
        {
            // _DoCast L69/254 calls event2/5,true. A null action
            // list does not skip the real Context/guard producer.
            return crate::standard_event::dispatch(event as i32,run_action,
                &mut SpellEventHost{input:self.plan.input,battle:self.battle,owner:self.owner,skill:self.skill});
        }

    }
    fn before_spell(&mut self,_:&mut crate::standard_cast::Cast)->Result<(),String>{
        if self.battle.world.alive.get(self.owner as usize)!=Some(&true) {
            return Err("ActiveBuff owner.OnBeforeAbilitySpellOn existence Host missing".into());
        }
        // Entity L39-42 -> BuffContainer ARM
        // @2604ad4..2604ae0 tests event84 BEFORE context/cleanup. The shared
        // contract proves zero subscribers; do not flush finished buffs here.
        self.battle.common_ability_event_contract(self.owner)
            .map_err(|why|format!("ActiveBuff OnBeforeAbilitySpellOn: {why}"))
    }
    fn selection_timing(&mut self)->Result<i32,String>{
        // +590 -> slot69 -> Standard.get_selectTargetTiming
        // (virtual-dispatch), current81 full100B/FDE: @2555e50 loads hotfix pointer
        // into x0, cbz at54 reaches6c..74 without changing zero. ActiveBuff
        // inherits this method; do not invent a serialized timing field.
        Ok(0)
    }
    fn search_targets(&mut self,_:bool)->Result<bool,String>{Err("ActiveBuff selector search Host missing".into())}
    fn cast_target_alive(&mut self)->Result<bool,String>{Err("ActiveBuff castTarget ObjectPtr Host missing".into())}
    fn refresh_cast_target_from_first(&mut self)->Result<(),String>{Err("ActiveBuff target-list snapshot Host missing".into())}
    fn spell(&mut self,_:&mut crate::standard_cast::Cast)->Result<bool,String>{
        self.battle.active_buff_spell_leaf(self.owner,self.pending.template,self.skill)
    }
    fn is_casting(&mut self)->Result<bool,String>{
        self.battle.active_buff_is_casting(self.owner,self.skill)
    }
    fn another_spell(&mut self,_:i32)->Result<bool,String>{
        // +6e0 -> slot90 -> Standard.CheckAnotherSpell (virtual-dispatch).
        // Full current120B ARM @255d088..b8 ordinary path returns zero x0.
        Ok(false)
    }
    fn owner_exists(&mut self)->Result<bool,String>{Err("ActiveBuff outer Unity owner existence Host missing".into())}
    fn owner_alive(&mut self)->Result<bool,String>{Err("ActiveBuff outer Entity.isAlive Host missing".into())}
    fn ignore_owner_dead(&mut self)->Result<bool,String>{
        crate::active_buff_wait::original_bool(self.plan.input,"_ignoreIfOwnerDead")
    }
    fn wait(&mut self,kind:crate::standard_cast::Yield,_:&mut crate::standard_cast::Cast)->Result<(),String>{
        let (stage,kind)=match kind {
            crate::standard_cast::Yield::Pre=>(Stage::Pre,WaitKind::Pre),
            crate::standard_cast::Yield::Post=>(Stage::Post,WaitKind::Post),
            crate::standard_cast::Yield::TriggerDelta=>return Err("ActiveBuff trigger-delta child Host missing".into()),
        };
        // This virtual call creates the child only. RuntimeHandler descends
        // AFTER the parent's yield state has been written by MoveNext.
        self.pending.stage=stage;self.pending.wait=Wait::new(kind);
        Ok(())
    }
    fn finish(&mut self,_:u8,_:bool,_:&mut crate::standard_cast::Cast)->Result<(),String>{
        Err("ActiveBuff outer FinishIfNot/OnCastEnd Host missing".into())
    }
    fn battle_cast_end_event(&mut self,_:u8)->Result<(),String>{Err("ActiveBuff Battle eventPool.Send(15) Host missing".into())}
}

impl<S: Sink> Battle<S> {

    pub(crate) fn active_buff_signal_id(&self,owner:Uid,skill:usize)->Result<Option<String>,String>{
        self.active_buff_options.get(&(owner,skill)).ok_or("ActiveBuff native Options field producer missing")?.signal_id()
    }
    pub(crate) fn active_buff_prepare_options(&mut self,owner:Uid,template:usize,skill:usize,plan:&Plan)->Result<(),String>{
        {}
        if let Some(state)=self.active_buff_options.get(&(owner,skill)){
            return if state.completed{Ok(())}else{Err(state.failure.clone().ok_or("ActiveBuff failed Options dependency unspecified")?)};
        }
        let t=&self.level.enemies[template];
        let mut matches=t.skill_objects.iter().filter(|b|b.implementation_index==Some(skill));
        let bound=matches.next().ok_or("ActiveBuff original EnemySkill object binding missing")?;
        if matches.next().is_some() || bound.object.class!="EnemySkill" || bound.object.path!=plan.input.path{
            return Err("ActiveBuff native Options object/ability identity ambiguous or derived".into());
        }
        let row=t.skills_raw.get(bound.row_index.ok_or("ActiveBuff original skill data row missing")?)
            .ok_or("ActiveBuff skill data row index missing")?;
        let mut state=crate::ability_options::State::default();
        let result=(||{
            let options=crate::ability_options::enemy_options(&bound.object,row,&t.key,t.native_ability_range_radius)?;
            // This is the source field/value subchain; the enclosing SetData
            // uniqueId/EnemySkill.Init/Attach Host is still explicitly refused.
            {
                state.do_set_data(Some(owner),options,&plan.input.other_fields,&mut OptionsHost{input:plan.input})
            }
        })();
        state.completed=result.is_ok();state.failure=result.as_ref().err().cloned();
        self.active_buff_options.insert((owner,skill),state);result
    }

    pub(crate) fn active_buff_is_casting(&self,owner:Uid,skill:usize)->Result<bool,String>{
        {
            // Ability.get_isCasting L37 reads the actual +60 field,
            // even if a later OnCastStart dependency threw after its write.
            return self.active_buff_starts.get(&(owner,skill)).and_then(|s|s.is_casting)
                .ok_or_else(||"ActiveBuff Ability.isCasting native field producer missing".into());
        }

    }

    /// Orders the actual wait iterators around the existing spell leaf. The
    /// caller still refuses the unimplemented outer Attach/base Start/Finish.
    pub(crate) fn active_buff_start_waits(&mut self, owner: Uid, template: usize, skill: usize) -> Result<(), String> {
        {}
        //  L48-80 has separate Unity and deterministic schedulers.
        // Never infer Unity fixed/render scheduling from this simulator path.
        let native_start=true;
        {}
        let key=(owner,skill);
        if self.active_buff_waits.contains_key(&key) || self.active_buff_spell_states.contains_key(&key)
            || self.active_buff_spelling.contains(&key) || (self.active_buff_starts.contains_key(&key)) {
            return Err("ActiveBuff wait reentry/outer lifecycle producer missing".into());
        }
        let crate::enemy_skill::EnemySkillImpl::ActiveBuffCooldown { native_spell:Some(plan), life, .. }
            = &self.level.enemies[template].skills[skill] else { return Err("ActiveBuff original wait plan missing".into()); };
        let (plan,lifetime)=(plan.clone(),*life);
        {self.active_buff_prepare_options(owner,template,skill,&plan)?;}
        {
            let mut state=crate::ability_start::State::default();
            let result=state.start_internal(&mut StartHost{battle:self,owner,skill,plan:&plan,lifetime});
            state.completed=result.is_ok();state.failure=result.as_ref().err().cloned();
            self.active_buff_starts.insert(key,state);
            // CastDirectly L113-120 / CastToTarget L141-148:
            // Start must return before the parent coroutine is created.
            // A failure retains casting/frame writes and cannot start the spell.
            result?;
        }
        {}
        self.native_next_coroutine=self.native_next_coroutine.wrapping_add(1);
        let id=self.native_next_coroutine;
        let mut pending=Pending {id,template,stage:Stage::Pre,wait:Wait::new(WaitKind::Pre),failure:None,cast:None};
        // StartCoroutine L44-85 runs the first MoveNext BEFORE append.
        let result={
            let mut cast=crate::standard_cast::Cast::new();
            let result=cast.move_next(&mut CastHost{battle:self,owner,skill,plan:&plan,pending:&mut pending});
            pending.cast=Some(cast);
            result.and_then(|value| {
                if value!=Some(crate::standard_cast::Yield::Pre) {
                    return Err("ActiveBuff initial parent iterator did not yield pre wait".into());
                }
                match pending.wait.move_next(&mut WaitHost{plan:&plan,now:self.play_time})? {
                    Some(Yield::FixedUpdate)=>Ok(()),
                    _=>Err("ActiveBuff initial parent child scheduler Host missing".into()),
                }
            })
        };
        match result {
            Ok(()) => {
                self.active_buff_waits.insert(key,pending);
                self.native_coroutines.push((id,crate::common_ability::NativeCoroutineTarget::ActiveBuff {owner,skill}));
                Ok(())
            }
            other => {
                let why=other.err().unwrap_or_else(||"ActiveBuff initial wait scheduler Host missing".into());
                pending.stage=Stage::Failed;pending.failure=Some(why.clone());
                self.active_buff_waits.insert(key,pending);Err(why)
            }
        }
    }

    pub(crate) fn active_buff_wait_is_live(&self,id:u64,owner:Uid,skill:usize)->bool {
        self.active_buff_waits.get(&(owner,skill)).is_some_and(|p|p.id==id && p.waiting())
    }

    pub(crate) fn active_buff_wait_tick(&mut self,id:u64,owner:Uid,skill:usize) -> Result<(),String> {
        if !self.active_buff_wait_is_live(id,owner,skill) {return Ok(());}
        let key=(owner,skill);
        let mut pending=self.active_buff_waits.remove(&key).unwrap();
        let result=(||->Result<(),String>{
            if self.world.alive.get(owner as usize)!=Some(&true) {
                return Err("ActiveBuff owner finish/coroutine cancellation Host missing; alive=false is not Unity-null".into());
            }
            let crate::enemy_skill::EnemySkillImpl::ActiveBuffCooldown {native_spell:Some(plan),..}
                = &self.level.enemies[pending.template].skills[skill] else {return Err("ActiveBuff resumed wait identity missing".into());};
            let plan=plan.clone();
            // RuntimeHandler L85-136 resumes the parent immediately
            // after the touched wait iterator completes. A new fixed yield
            // returns to SimulateTick; it is not consumed twice in this call.
            if pending.wait.move_next(&mut WaitHost{plan:&plan,now:self.play_time})?.is_some() {
                return Err("ActiveBuff nested wait scheduler Host missing".into());
            }
            if let Some(mut cast)=pending.cast.take() {
                let result=cast.move_next(&mut CastHost{battle:self,owner,skill,plan:&plan,pending:&mut pending});
                // Preserve state=-1, waiting flag and count writes even on Err.
                pending.cast=Some(cast);
                if result?.is_some() {
                    match pending.wait.move_next(&mut WaitHost{plan:&plan,now:self.play_time})? {
                        Some(Yield::FixedUpdate)=>{},
                        _=>return Err("ActiveBuff resumed parent child scheduler Host missing".into()),
                    }
                } else {
                    pending.stage=Stage::WaitsComplete;
                    self.refuse(crate::backend::Mech::EnemySkill,
                        "ActiveBuff parent iterator complete; owning Attach/OnTick/StopAffect Host missing".into());
                }
                return Ok(());
            }
            match pending.stage {
                Stage::Pre => {
                    if !self.active_buff_spell_leaf(owner,pending.template,skill)? {
                        return Err("ActiveBuff failed spell parent FinishIfNot Host missing".into());
                    }
                    pending.stage=Stage::Post;pending.wait=Wait::new(WaitKind::Post);
                    match pending.wait.move_next(&mut WaitHost{plan:&plan,now:self.play_time})? {
                        Some(Yield::FixedUpdate)=>Ok(()),
                        _=>Err("ActiveBuff post wait scheduler Host missing".into()),
                    }
                }
                Stage::Post => {
                    pending.stage=Stage::WaitsComplete;
                    // This completes only the two iterator objects. No fake
                    // isCasting=false, Finish event, timer tick or StopAffect.
                    self.refuse(crate::backend::Mech::EnemySkill,
                        "ActiveBuff wait iterators complete; native outer FinishIfNot/OnCastEnd Host missing".into());
                    Ok(())
                }
                _=>Err("ActiveBuff unexpected active wait state".into()),
            }
        })();
        if let Err(why)=&result {
            pending.stage=Stage::Failed;pending.failure=Some(why.clone());
            self.refuse(crate::backend::Mech::EnemySkill,why.clone());
        }
        self.active_buff_waits.insert(key,pending);
        result
    }

    /// Actual EnemySkill invocation of the native leaf, while the enclosing
    /// historical caller remains explicitly refused by systems/skills.rs.
    /// No lifetime deadline, isAffecting substitute or native Tick is created.
    pub(crate) fn active_buff_spell_leaf(&mut self, owner: Uid, template: usize, skill: usize) -> Result<bool, String> {
        {}
        let crate::enemy_skill::EnemySkillImpl::ActiveBuffCooldown { native_spell: Some(plan), life: Some(life), .. }
            = &self.level.enemies[template].skills[skill] else {
                return Err("ActiveBuff original spell/lifetime producer missing".into());
            };
        let (plan, life) = (plan.clone(), *life);
        let key = (owner, skill);
        if self.active_buff_spelling.contains(&key) {
            return Err("ActiveBuff reentrant same-instance spell Host missing".into());
        }
        if self.active_buff_spell_states.contains_key(&key) {
            return Err("ActiveBuff next cast requires unresolved native continuation/Attach/Reset Host".into());
        }
        self.active_buff_spelling.insert(key);
        let mut state = State::from_lifetime(life);
        let specs = self.enemy_skill_specs[template][skill].clone();
        let result = state.on_spell_start(&mut SpellHost { battle: self, owner, skill, plan, specs });
        // Keep the executed prefix, including held IDs when a dependency fails.
        self.active_buff_spell_states.insert(key, state);
        self.active_buff_spelling.remove(&key);
        result
    }
}
