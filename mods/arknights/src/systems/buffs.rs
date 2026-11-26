//! Buff glue: the only path that changes a unit's buffs. Every add,
//! remove, stack and refresh emits `buff_add` / `buff_remove` /
//! `buff_stack` / `buff_refresh` with the owner's touched attributes before
//! and after (m1-plan §5 per-event comparison), then re-derives the cached
//! components from the attribute chain (backend `BuffAttributeSync`).

use crate::attributes::{Attr, AttrSet, ALL_ATTRS};
use crate::battle::Battle;
use crate::buff::{AddOutcome, BuffUid, SpecId, TickOutcome};
use crate::event::{BuffAttributeState, BuffEvent, Kind, Payload, Sink};
use crate::fp::Fp;
use crate::systems::scheduler::attack_interval;
use crate::world::{Stats, Uid};

impl<S: Sink> Battle<S> {
    /// Attach an effect owned by an independent ability, even if a damage or
    /// birth callback is currently running another Buff's action graph.
    /// [STUB AuraAbility/CDynamicAbilityNew] The carrier owns this attachment;
    /// genuine CreateBuff descendants within its start graph still inherit it.
    pub fn add_independent_buff(&mut self, spec: SpecId, owner: Uid, source: Option<Uid>) -> Option<BuffUid> {
        let _origin = self.evidence_scope(None);
        self.add_buff(spec, owner, source)
    }

    fn literal_anti_mask(&self,owner:Uid)->u32 {
        self.buffs.by_owner.get(owner as usize).into_iter().flatten().fold(0,|mask,&id|{
            let b=self.buffs.insts[id as usize];
            if b.finished||!b.enabled{mask}else{mask|self.buffs.specs[b.spec as usize].graph.as_ref().map_or(0,|g|g.literal_anti)}
        })
    }
    /// Add a buff from `spec` to `owner`. Returns the instance that now
    /// carries it (new, stacked or refreshed), None when dropped.
    pub fn add_buff(&mut self, spec: SpecId, owner: Uid, source: Option<Uid>) -> Option<BuffUid> {
        if self.support_kind(owner,crate::trait_support::Kind::Bard) && self.buffs.specs[spec as usize].key.starts_with("inspire_") {return None;}
        let flags=self.buffs.specs[spec as usize].abnormal;
        if flags & self.literal_anti_mask(owner)!=0{return None;}
        let filtered=self.small_b_incoming_status(owner,source,flags);
        let spec=if filtered!=flags {
            let mut copy=self.buffs.specs[spec as usize].clone();
            copy.abnormal=filtered;
            // [STUB CounterStun] A cancelled STUNNED/FROZEN input must also
            // leave the native counters. Retain all other flags and input errors.
            let removed=flags & !filtered;
            let native_removed=(if removed & crate::buff::ABN_STUNNED!=0 {1i64} else {0})
                | (if removed & crate::buff::ABN_FROZEN!=0 {1i64<<16} else {0});
            copy.native_abnormal_flags=copy.native_abnormal_flags.map(|mask|mask & !native_removed);
            self.buffs.register(copy)
        }else{spec};
        // [STUB ControlSourceTime] Extend only this source's native STUN;
        // the target's existing resistance still controls its countdown.
        let scale=self.equipment_talent_stun_time_scale(source,owner,spec);
        let spec=if scale>Fp::ONE{let mut copy=self.buffs.specs[spec as usize].clone();copy.life=copy.life.map(|life|life.mul(scale));self.buffs.register(copy)}else{spec};
        // Dynamic ordinary buffs must also receive their graph events.
        if let Some(graph)=self.buffs.specs[spec as usize].graph.as_ref(){self.graph_ev_mask|=graph.ev_mask();}
        self.global_talent_prepare_buff(spec);
        if !self.active_field_can_affect(source,owner){return None;}
        //  L52-133: source selector before either compatibility add path.
        if let Some(result) = self.source_buff_new(spec, owner) { return result; }
        {
            if let Some(error) = self.buffs.specs[spec as usize].event_priority_error.clone() {
                self.refuse(crate::backend::Mech::BuffLifetime, error);
                return None;
            }
        }
        {
            let result=self.add_buff_native_lifecycle(spec, owner, source);
            if let Some(buff)=result{self.global_talent_buff_added(spec,owner,source);self.lifecycle_status_started(buff);}
            return result;
        }

    }

    /// Finish one buff now (consumed, aura leave, owner death,...).
    pub fn remove_buff(&mut self, uid: BuffUid, reason: &'static str) {
        {
            self.mark_buff_finished_native(uid, reason, true);
            return;
        }

    }

    /// Count down the owner's buffs (start of its Units-phase slot).
    pub fn tick_buffs(&mut self, owner: Uid) {
        {
            self.tick_buffs_native_lifecycle(owner);
            return;
        }

    }

    /// Drop every buff a dead unit carries (no attribute work: it is gone).
    pub(crate) fn clear_buffs_on_death(&mut self, owner: Uid) {
        self.clear_buffs(owner, "owner_dead");
    }

    /// Every buff of the owner ends (death; C7 fake death).
    pub(crate) fn clear_buffs(&mut self, owner: Uid, reason: &'static str) {
        {
            // BuffContainer.Clear -> _FinishBuff(updateOverrideMap=false).
            // A container sweep never enables the next waiting group member.
            let list = self.buffs.by_owner.get(owner as usize).cloned().unwrap_or_default();
            for b in list {
                self.mark_buff_finished_native(b, reason, false);
                self.flush_finished_buff_native(b);
            }
            return;
        }

    }

    /// Re-fold the owner's attributes and derive the cached components.
    /// C11 Buff.DecStackCntOrMarkFinish(updateOverrideMap, isTimeUp false,
    /// decCnt) (rule-spec spec): stack = max(stack - n, 0); a
    /// stack left -> remaining = lifetime, the stack updates (attributes
    /// recomputed), else the buff finishes.
    pub(crate) fn dec_stack_or_finish(&mut self, uid: BuffUid, n: i64, reason: &'static str) {
        if self.buffs.insts[uid as usize].finished {
            return;
        }
        let owner = self.buffs.insts[uid as usize].owner;
        if i64::from(self.buffs.insts[uid as usize].stack) > n {
            let pre = self.world.attrs[owner as usize];
            let life = self.buffs.life_of(uid);
            let inst = &mut self.buffs.insts[uid as usize];
            let sp = inst.stack;
            inst.stack -= n as i32;
            inst.remaining = life;
            self.recompute_attrs(owner, &pre);
            self.emit_buff(Kind::BuffStack, uid, reason, sp, &pre, None);
        } else {
            self.remove_buff(uid, reason);
        }
    }

    /// BuffContainer.NewBuff: OnStart precedes group insertion and
    /// the first Enable. An instance ended by its start actions is never enabled.
    fn add_buff_native_lifecycle(&mut self, spec: SpecId, owner: Uid, source: Option<Uid>) -> Option<BuffUid> {
        // A pending OnFinish may create another buff. Keep this call's
        // inheritance out of the shared CreateBuff slot across that reentry,
        // and consume it even if the store stacks, refreshes or drops input.
        let parent_bb = self.rt_parent.take();
        let parent_strings = self.rt_parent_strings.take();
        self.flush_finished_buffs_native(owner);
        if !self.world.alive[owner as usize] {
            return None;
        }
        let pre = self.world.attrs[owner as usize];
        // An initialized owner with listeners needs the incoming instance to
        // run OnStart before an override group can consume it.
        let start_before_override = self.world.inited[owner as usize]
            && !self.buffs.specs[spec as usize].override_key.is_empty()
            && self.has_other_buff_start_listener(owner, self.buffs.specs[spec as usize].status_resistable);
        match self.buffs.add_with_start_order(spec, owner, source, start_before_override) {
            AddOutcome::New { uid, suppressed, .. } => {
                self.evidence_stamp(uid, spec, owner, source);
                self.buffs.defer_new_enable(uid, &suppressed);
                self.buff_started_at.insert(uid,self.play_time);
                if let Some(g) = self.buffs.specs[spec as usize].graph.as_ref().filter(|g| !g.rt.is_empty()) {
                    let mut v: Box<[Option<f32>]> = g.rt.iter().map(|r| r.init).collect();
                    if let Some(p) = parent_bb {
                        for (n, r) in g.rt.iter().enumerate() {
                            if !r.own && n < p.len() {
                                v[n] = p[n];
                            }
                        }
                    }
                    self.rt_bb.insert(uid, v);
                }
                // [STUB ApplyCacheAtkDamageFromBuff] Cache at Buff creation,
                // before ON_BUFF_START can modify the source's attributes.
                if let Some(slot)=self.buffs.specs[spec as usize].graph.as_ref().and_then(|g|g.rt_keys.iter().position(|k|k=="__payload_cached_atk")) {
                    if let Some(source)=source {self.bb_set(uid,slot as u8,self.world.stats[source as usize].atk.as_f32());}
                }
                self.initialize_buff_data_pairs(uid,spec);
                if let Some(graph)=self.buffs.specs[spec as usize].graph.as_ref(){if !graph.bound_strings.is_empty(){self.rt_strings.insert(uid,graph.bound_strings.iter().cloned().collect());}}
                // A6 g9j: inherited string pairs; the child's own bound
                // strings win, as its own numeric slots do above.
                if let Some(parent)=parent_strings.filter(|p|!p.is_empty()) {
                    let own=self.rt_strings.entry(uid).or_default();
                    for (k,v) in parent { own.entry(k).or_insert(v); }
                }
                let sp = &self.buffs.specs[spec as usize];
                let immediate = sp.life == Some(Fp::ZERO) && !sp.limited_zero
                    && (sp.graph.is_some() || (sp.finish_immediately));
                let deferred = !self.world.inited[owner as usize];
                if deferred { self.buffs.pending_starts.insert(uid); }
                else { self.run_buff_start_native(uid); }
                if !deferred && immediate && !self.buffs.insts[uid as usize].finished {
                    self.mark_buff_finished_native(uid, "immediately", true);
                }
                if self.buffs.insts[uid as usize].finished {
                    self.flush_finished_buff_native(uid);
                    return None;
                }
                if start_before_override {
                    if let Some(outcome) = self.buffs.merge_started(uid) {
                        self.mark_buff_finished_native(uid, "merged_by_override", false);
                        self.flush_finished_buff_native(uid);
                        return self.emit_buff_merge(outcome, owner, source, &pre);
                    }
                }
                let (enabled, suppressed) = self.buffs.register_deferred(uid);
                for b in suppressed {
                    self.set_buff_enabled_native(b, false);
                    self.emit_buff(Kind::BuffRefresh, b, "suppressed_by_override", 0, &pre, None);
                }
                if enabled {
                    self.set_buff_enabled_native(uid, true);
                }
                self.recompute_attrs(owner, &pre);
                let i = self.buffs.insts[uid as usize];
                if !deferred { self.emit_buff(Kind::BuffAdd, uid, if i.enabled { "added" } else { "added_waiting" }, 0, &pre, Some(source)); }
                if i.finished {
                    self.flush_finished_buff_native(uid);
                    None
                } else {
                    if !deferred { self.node_trigger_start(uid); }
                    Some(uid)
                }
            }
            outcome => self.emit_buff_merge(outcome, owner, source, &pre),
        }
    }

    fn emit_buff_merge(&mut self, outcome: AddOutcome, owner: Uid, source: Option<Uid>, pre: &AttrSet) -> Option<BuffUid> {
        match outcome {
            AddOutcome::Stacked { uid, pre: stack, .. } => {
                self.recompute_attrs(owner, pre);
                self.emit_buff(Kind::BuffStack, uid, "stack", stack, pre, Some(source));
                Some(uid)
            }
            AddOutcome::Refreshed { uid, .. } => {
                self.emit_buff(Kind::BuffRefresh, uid, "refresh", 0, pre, Some(source));
                Some(uid)
            }
            AddOutcome::Dropped { .. } => None,
            AddOutcome::New { .. } => unreachable!("new buff handled by its start lifecycle"),
        }
    }

    fn run_buff_start_native(&mut self, uid: BuffUid) {
        // : run own actions, then notify the Entity. The incoming
        // Buff is in m_buffs but an immediate start precedes its first enable.
        self.run_buff_graph(uid, crate::nodes::Ev::BuffStart);
        self.fan_other_buff_start(uid);
    }

    /// Buff._UpdateIsEnabledIfNotFinished and OnEnable/OnDisable
    /// /c: write the real state and attribute layer before the graph.
    fn set_buff_enabled_native(&mut self, uid: BuffUid, enabled: bool) {
        let i = self.buffs.insts[uid as usize];
        if enabled && !i.finished {
            let flags=self.buffs.spec_of(uid).graph.as_ref().map(|g|g.disable_on_status.clone()).unwrap_or_default();
            if !flags.is_empty(){match self.native_buff_any_flag(i.owner,&flags){
                Ok(true)=>{self.buffs.status_disabled.insert(uid);return;},
                Ok(false)=>{},Err(why)=>{self.refuse(crate::backend::Mech::BuffLifetime,why);return;}
            }}
        }
        if i.enabled == enabled || (enabled && i.finished) {
            return;
        }
        let pre = self.world.attrs[i.owner as usize];
        self.buffs.insts[uid as usize].enabled = enabled;
        self.recompute_attrs(i.owner, &pre);
        self.run_buff_graph(uid, if enabled { crate::nodes::Ev::BuffEnable } else { crate::nodes::Ev::BuffDisable });
        if enabled && !self.buffs.insts[uid as usize].finished { self.buff_late_enable.insert(uid); }
        else { self.buff_late_enable.remove(&uid); }
    }

    /// [STUB BuffData status switches] Dirty notification changes real Buff
    /// enable state; OnDisable/OnEnable retain their ordinary mode callbacks.
    pub(crate) fn sync_buff_status_switches(&mut self,owner:Uid){
        let ids=self.buffs.by_owner.get(owner as usize).cloned().unwrap_or_default();
        for uid in ids {
            let inst=self.buffs.insts[uid as usize];
            if inst.finished {self.buffs.status_disabled.remove(&uid);continue;}
            let flags=self.buffs.spec_of(uid).graph.as_ref().map(|g|g.disable_on_status.clone()).unwrap_or_default();
            if flags.is_empty(){continue;}
            match self.native_buff_any_flag(owner,&flags){
                Ok(true) if inst.enabled=>{self.buffs.status_disabled.insert(uid);self.set_buff_enabled_native(uid,false);},
                Ok(false) if self.buffs.status_disabled.contains(&uid)=>{
                    let spec=self.buffs.spec_of(uid);
                    let occupied=!spec.override_key.is_empty() && self.buffs.by_owner[owner as usize].iter().any(|&other|{let other=self.buffs.insts[other as usize];let os=&self.buffs.specs[other.spec as usize];!other.finished&&other.enabled&&os.override_key==spec.override_key&&(!spec.independent_source||other.source==inst.source)});
                    if !occupied{self.buffs.status_disabled.remove(&uid);self.set_buff_enabled_native(uid,true);}
                },
                Ok(_)=>{},Err(why)=>{self.refuse(crate::backend::Mech::BuffLifetime,why);}
            }
        }
    }
    /// MarkFinish: Disable -> finished -> derived cleanup ->
    /// override-map update. OnFinish is a later container cleanup operation.
    fn mark_buff_finished_native(&mut self, uid: BuffUid, reason: &'static str, update_override: bool) {
        let i = self.buffs.insts[uid as usize];
        if i.finished {
            return;
        }
        let pre = self.world.attrs[i.owner as usize];
        self.set_buff_enabled_native(uid, false);
        // A Disable action can finish this same instance recursively. The
        // outer MarkFinish still updates its override group ( has
        // no second finished check); only the finish receipt is deduplicated.
        let nested_finished = self.buffs.insts[uid as usize].finished;
        self.buffs.status_disabled.remove(&uid);
        if !nested_finished {
            self.buffs.mark_finished_disabled(uid, reason);
            self.finish_derived(uid);
        }
        if update_override {
            if let Some(p) = self.buffs.promotion_after_finish(uid) {
                self.set_buff_enabled_native(p, true);
                self.emit_buff(Kind::BuffRefresh, p, "promoted_by_override", 0, &pre, None);
            }
        }
        if !nested_finished {
            self.emit_buff(Kind::BuffRemove, uid, reason, 0, &pre, None);
            self.lifecycle_status_finished(uid);
            self.enemy_damage_events.records.retain(|(buff,_),_|*buff!=uid);
        }
    }

    pub(crate) fn flush_finished_buff_native(&mut self, uid: BuffUid) {
        // Taking the receipt before the graph is OnFinish's handled flag:
        // nested NewBuff / Clear cannot run the same finish list twice.
        let Some(reason) = self.buffs.pending_finishes.remove(&uid) else { return };
        self.buffs.pending_starts.remove(&uid);
        let owner = self.buffs.insts[uid as usize].owner;
        self.on_buff_finished(uid, reason);
        self.buff_triggers.remove(&uid);
        self.buff_trigger_counts.remove(&uid);
        self.buffs.remove_owner_entry(owner, uid);
    }

    pub(crate) fn flush_finished_buffs_native(&mut self, owner: Uid) {
        let guard = self.buffs.owner_event_iter_reversed(owner);
        for b in guard.iter() {
            self.flush_finished_buff_native(b);
        }
    }

    /// BuffContainer.Tick calls each OnTick in list order. A
    /// trigger may refresh or finish a later instance before it gets its turn.
    fn tick_buffs_native_lifecycle(&mut self, owner: Uid) {
        let guard = self.buffs.owner_event_iter(owner);
        for uid in guard.iter() {
            if self.buffs.insts[uid as usize].finished {
                continue;
            }
            // PC Buff.OnTick 6d54d0 L55-57: OnStart precedes this tick's
            // trigger and lifetime processing. NewBuff 6b6940 L275-277 only
            // invokes it immediately when BObject.inited is already true.
            if self.buffs.pending_starts.remove(&uid) {
                self.buff_started_at.insert(uid, self.play_time);
                let pre = self.world.attrs[owner as usize];
                self.run_buff_start_native(uid);
                let spec = self.buffs.spec_of(uid);
                if self.buffs.life_of(uid) == Some(Fp::ZERO) && !spec.limited_zero && !self.buffs.insts[uid as usize].finished {
                    self.mark_buff_finished_native(uid, "immediately", true);
                }
                self.emit_buff(Kind::BuffAdd, uid, "started", 0, &pre, None);
                if self.buffs.insts[uid as usize].finished { continue; }
                self.node_trigger_start(uid);
            }
            let dt = if self.buffs.spec_of(uid).status_resistable {
                self.dt.mul(self.literal_field_slow_factor(owner)).div(self.world.attrs[owner as usize].get(Attr::OneMinusStatusResistance).max(Fp::from_f32(0.001)))
            }else{self.dt};
            self.node_trigger_tick_one(uid);
            if !self.world.alive[owner as usize] {
                self.buffs.insts[uid as usize].existing_time+=dt;
                break;
            }
            let i = self.buffs.insts[uid as usize];
            if i.finished {self.buffs.insts[uid as usize].existing_time+=dt;continue;}
            let Some(remaining) = i.remaining else {self.buffs.insts[uid as usize].existing_time+=dt;continue;};
            let remaining = remaining - dt;
            if remaining > Fp::ZERO {
                self.buffs.insts[uid as usize].remaining = Some(remaining);
                self.buffs.insts[uid as usize].existing_time+=dt;
                continue;
            }
            let spec = &self.buffs.specs[i.spec as usize];
            if spec.override_type == crate::buff::OverrideType::Stack && !spec.clear_all_when_time_up && i.stack > 1 {
                let pre = self.world.attrs[owner as usize];
                let life = self.buffs.life_of(uid);
                self.buffs.insts[uid as usize].stack -= 1;
                self.buffs.insts[uid as usize].remaining = life;
                self.recompute_attrs(owner, &pre);
                self.emit_buff(Kind::BuffStack, uid, "time_up_stack_decay", i.stack, &pre, None);
            } else {
                self.buffs.insts[uid as usize].remaining = Some(Fp::ZERO);
                self.mark_buff_finished_native(uid, "time_up", true);
            }
            self.buffs.insts[uid as usize].existing_time+=dt;
        }
        drop(guard);
        self.flush_finished_buffs_native(owner);
    }

    /// `_timeMode` of the operator's current attack slot (actual mode, the
    /// `_combat` reference in COMBAT), None for anything else.
    fn op_attack_time_mode(&self, uid: Uid) -> Option<i64> {
        let u = uid as usize;
        let ti = self.world.op[u].as_ref()?.template as usize;
        let mode = self.world.comp[u].as_ref().filter(|c| c.mode_present && c.mode_known)?.mode as usize;
        let combat = self.world.op_state[u] == crate::systems::combat::OP_COMBAT;
        crate::attack_timing::record_for_slot(&self.ops[ti].char_id, mode, combat).ok().flatten().map(|r| r.time_mode)
    }
    pub(crate) fn recompute_attrs(&mut self, owner: Uid, pre: &AttrSet) {
        let anti=self.literal_anti_mask(owner);
        if anti!=0 {
            let targets:Vec<_>=self.buffs.by_owner.get(owner as usize).into_iter().flatten().copied().filter(|&id|{
                let b=self.buffs.insts[id as usize];!b.finished&&self.buffs.specs[b.spec as usize].abnormal&anti!=0
            }).collect();
            for id in targets {if !self.buffs.insts[id as usize].finished{self.remove_buff(id,"literal_abnormal_anti");}}
        }
        let u = owner as usize;
        let mut a = self.world.attrs[u];
        a.recompute(self.buffs.owner_mods(owner));
        self.runtime_module_attribute_floor(owner,&mut a);
        self.world.attrs[u] = a;
        self.sync_sp_recovery_rate(owner);
        let ab_pre = self.world.abnormal[u];
        let native_modifiers=self.basic_skill_modifier_mask(owner)|self.reborn_state_modifier_mask(owner);
        self.world.abnormal[u] = (self.buffs.owner_abnormal_with_extra(owner,native_modifiers) & !self.world.state_immune[u]) | self.world.state_abn[u];
        self.world.abnormal[u] = self.hold_body_project_abnormal(owner,self.world.abnormal[u]);
        if S::ENABLED && crate::buff::abn_visible(ab_pre) != crate::buff::abn_visible(self.world.abnormal[u]) {
            let ab = crate::buff::abn_visible(self.world.abnormal[u]);
            self.emit_abnormal_change(owner, crate::buff::abn_visible(ab_pre), ab);
        }
        let old = self.world.stats[u];
        let new = Stats::from_attrs(&a);
        // 假设： (backend `MaxHpChange`): a max HP change keeps the HP
        // ratio.
        if new.max_hp != old.max_hp && old.max_hp > Fp::ZERO {
            // Normalize first: HP * maxHP can overflow FP even for valid boss/roguelike HP.
            self.world.hp[u] = self.world.hp[u].div(old.max_hp).mul(new.max_hp);
        }
        self.world.stats[u] = new;
        if a.get(Attr::BaseAttackTime) != pre.get(Attr::BaseAttackTime) || a.get(Attr::AttackSpeed) != pre.get(Attr::AttackSpeed) {
            // Entity.OnAttributeDirty (attributes 7 / 8) calls each
            // Ability's OnAttackTimeChanged (slot 60) with the new interval;
            // AbstractAnimatedAbility f90d80 with `_timeMode` 0 then runs
            // PeriodicTimer.ResetButKeepProgress 1e4ae20 with get_cooldown
            // (slot 17, the owner's attack time): the elapsed fraction is
            // kept (RangedAttack f6a750 calls this base first, then its
            // in-flight projectiles). P3 c6-orchid: S1 at 1441 shortens the interval mid
            // cooldown and the device starts at 1475 (A7 D9), not 1483.
            // (Its DoUpdatePlaybackSpeed on a cast in progress is not
            // hosted here.)
            let period = attack_interval(a.get(Attr::BaseAttackTime), a.get(Attr::AttackSpeed)).max(Fp::ZERO);
            let keep_progress = self.op_attack_time_mode(owner) == Some(0);
            if let Some(atk) = self.world.attack[u].as_mut() {
                if keep_progress {
                    crate::enemy_slot_clock::reset_progress(&mut atk.timer, period);
                } else {
                    // 假设： (backend `AttackPeriodChange`): other slots (no
                    // operator `_timeMode` 0 record) take the new period
                    // from the next Next; the running countdown stays.
                    atk.timer.period = period;
                }
            }
        }
        if a.get(Attr::MoveSpeed) != pre.get(Attr::MoveSpeed) {
            let mm = self.level.options.move_multiplier;
            let dt = self.dt;
            if let Some(mv) = self.world.mover[u].as_mut() {
                mv.speed_per_tick = a.get(Attr::MoveSpeed).mul(mm).mul(dt);
            }
        }
        if a.get(Attr::BlockCnt) != pre.get(Attr::BlockCnt) {
            if let Some(b) = self.world.blocker[u].as_mut() {
                b.capacity = a.get(Attr::BlockCnt).floor_int();
            }
            // 假设： capacity below the blocked load releases the most
            // recently blocked enemies first (`BlockCntChange`).
            while let Some(b) = self.world.blocker[u] {
                if b.used <= b.capacity {
                    break;
                }
                let last = self
                    .live_enemies
                    .iter()
                    .copied()
                    .filter(|&e| self.world.blocked_by[e as usize] == Some(owner))
                    .max_by_key(|&e| self.world.block_seq[e as usize]);
                match last {
                    Some(e) => self.release_block_by_blocker(e),
                    None => break,
                }
            }
        }
        if a.get(Attr::AbilityRangeForwardExtend) != pre.get(Attr::AbilityRangeForwardExtend) {
            self.rebuild_range(owner);
        }
        if ab_pre!=self.world.abnormal[u]{
            self.passive_talent_flags_changed(owner,ab_pre,self.world.abnormal[u]);
            self.aura_flags_changed(owner,ab_pre,self.world.abnormal[u]);
            self.casting_abnormal_dirty(owner);
            self.lifecycle_flags(owner,ab_pre,self.world.abnormal[u]);
            if (ab_pre ^ self.world.abnormal[u]) & crate::buff::ABN_SILENCED != 0 {
                self.sync_component_silence(owner);
            }
        }
    }

    pub(crate) fn emit_buff(&mut self, kind: Kind, uid: BuffUid, reason: &'static str, stack_pre: i32, pre: &AttrSet, source: Option<Option<Uid>>) {
        if !S::ENABLED {
            return;
        }
        let inst = self.buffs.insts[uid as usize];
        let spec = &self.buffs.specs[inst.spec as usize];
        let post = self.world.attrs[inst.owner as usize];
        let mut attrs: Vec<(Attr, Fp, Fp)> = Vec::new();
        for a in ALL_ATTRS {
            let touched = spec.mods.iter().any(|m| m.0 == a);
            if touched || pre.get(a) != post.get(a) {
                attrs.push((a, pre.get(a), post.get(a)));
            }
        }
        // [STUB Buff._LoadAttributesModifier] Publish the real effective
        // channels, including valid-stack caps and runtime channel overrides.
        // The judge can distinguish summed MULTIPLIER from FINAL_SCALER
        // without guessing a formula from pre/post deltas.
        let entries = if attrs.is_empty() { vec![] } else { self.buffs.owner_mod_entries(inst.owner) };
        let attribute_state = attrs.iter().map(|&(a, _, value)| BuffAttributeState {
            attr: a,
            raw: post.raw[a.idx()],
            value,
            bounds: post.range_overrides[a.idx()].unwrap_or_else(|| crate::attributes::range(a)),
            modifiers: entries.iter().filter(|(_, attr, _, _)| *attr == a)
                .map(|&(uid, _, item, value)| (uid, item, value)).collect(),
        }).collect();
        let ev = BuffEvent {
            buff: uid,
            key: spec.key.clone(),
            source_kind: spec.source_kind.name(),
            override_type: spec.override_type.name(),
            stack_pre: match kind {
                Kind::BuffStack => stack_pre,
                Kind::BuffAdd => 0,
                _ => inst.stack,
            },
            stack_post: if inst.finished { 0 } else { inst.stack },
            remaining: inst.remaining,
            enabled: inst.enabled,
            reason,
            abnormal: spec.abnormal,
            attrs,
            modifiers: spec.mods.clone(),
            attribute_state,
        };
        let owner = self.world.uref(inst.owner);
        let src = source.flatten().or(inst.source).map(|s| self.world.uref(s));
        self.emit(kind, src, Some(owner), || Payload::Buff(Box::new(ev)));
    }

    /// Range bits from the template grid, deploy direction and the forward
    /// extension attribute. 假设： (backend `RangeForwardExtend`): each
    /// row's front-most tile is repeated `n` more columns forward.
    /// C6 AutoLoadBoxRange: the unextended grid of the operator's current
    /// range -- the active duration skill's (or its ready mode's) `rangeId`,
    /// else the phase range.
    pub(crate) fn current_base_range(&self, uid: Uid) -> Option<&Vec<(i32, i32)>> {
        let u = uid as usize;
        let op = self.world.op[u].as_ref()?;
        let tpl = &self.ops[op.template as usize];
        let ready_mode=tpl.skill.as_ref().and_then(|s|s.prefab.as_ref()).filter(|p|!p.ready_abilities.is_empty()).and_then(|p|p.mode.as_ref()).is_some_and(|(mode,_)|self.world.comp[u].as_ref().is_some_and(|c|c.mode_known&&c.mode_present&&c.mode==*mode));
        Some(match (&tpl.skill_range, op.skill.and_then(|s| s.active)) {
            (Some(g),_) if ready_mode=>g,
            (Some(g), Some(_)) => g,
            _ => &tpl.range,
        })
    }

    pub(crate) fn rebuild_range(&mut self, uid: Uid) {
        let u = uid as usize;
        let Some(op) = self.world.op[u].as_ref() else { return };
        let n = self.world.attrs[u].get(Attr::AbilityRangeForwardExtend).floor_int();
        let Some(base) = self.current_base_range(uid) else { return };
        let grid = Self::extend_range(base, n);
        let (cell, dir) = (op.tile, op.range_dir);
        let bits = self.range_bits_of(cell, dir, &grid);
        let op = self.world.op[u].as_mut().unwrap();
        op.range_bits = bits;
        op.range_extend = n;
    }

    /// T10a: set the owner's current range to `grid` (rotated by its deploy
    /// direction) for a token cast's AutoLoadBoxRange selection.
    pub(crate) fn set_range_grid(&mut self, uid: Uid, grid: &[(i32, i32)]) {
        let Some(op) = self.world.op[uid as usize].as_ref() else { return };
        let (cell, dir) = (op.tile, op.range_dir);
        // [STUB AutoLoadBoxRange/ABILITY_RANGE_FORWARD_EXTEND] A persistent
        // range extension survives a direct skill/mode range replacement.
        let n=self.world.attrs[uid as usize].get(Attr::AbilityRangeForwardExtend).floor_int();
        let extended=Self::extend_range(grid,n);
        let bits = self.range_bits_of(cell, dir, &extended);
        self.world.op[uid as usize].as_mut().unwrap().range_bits = bits;
    }

    pub(crate) fn extend_range(base: &[(i32, i32)], n: i64) -> Vec<(i32, i32)> {
        let mut grid = base.to_vec();
        if n > 0 {
            let mut front: std::collections::BTreeMap<i32, i32> = Default::default();
            for &(r, c) in base {
                let e = front.entry(r).or_insert(c);
                *e = (*e).max(c);
            }
            for (r, c) in front {
                for k in 1..=n as i32 {
                    grid.push((r, c + k));
                }
            }
        }
        grid
    }

    fn range_bits_of(&self, cell: crate::data::Cell, dir: crate::snapshot::Direction, grid: &[(i32, i32)]) -> crate::grid_range::GridRange {
        crate::grid_range::GridRange::from_grid(self.level.width,self.level.height,cell,dir,grid)
    }
}

impl<S: crate::event::Sink> crate::battle::Battle<S> {
    /// Use the shared native lifecycle cleanup after a proved empty callback list.
    pub(crate) fn common_flush_finished_native(&mut self, owner: crate::world::Uid) {
        self.flush_finished_buffs_native(owner);
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod status_duration_lifecycle {
    use crate::{
        buff::{BuffSpec, SourceKind},
        event::Side,
        fp::Fp,
        nodes,
    };
    use serde_json::json;
    use std::sync::Arc;

    #[test]
    fn deferred_other_start_uses_the_first_tick_and_can_notify_an_unstarted_listener() {
        let (mut battle, enemy) = crate::c21_tests::battle_with_enemy().expect("enemy fixture");
        let u = enemy as usize;
        let owner = battle.world.spawn_unborn(Side::Enemy, battle.world.class[u], battle.world.pos[u], battle.world.attrs[u]);
        battle.dt = Fp::ONE;
        let graph = json!({"eventToActions":{"ON_OTHER_BUFF_START":[
            {"$type":"Torappu.Battle.Action.Nodes+CheckMainBuffId, Assembly-CSharp", "_idToFilter":"deferred_status"},
            {"$type":"Torappu.Battle.Action.Nodes+SetBuffLifeTimeAndRemainingTime, Assembly-CSharp",
             "_buffType":"MAIN_BUFF", "_lifeTimeKey":"duration"}
        ]}});
        let mut listener = BuffSpec::simple("deferred_listener", SourceKind::Relic, None, vec![]);
        listener.graph = Some(Arc::new(nodes::with_fan_row(|| {
            nodes::compile("deferred_listener", &graph, &|key| (key == "duration").then_some(5.0), &|_| None)
        }).unwrap()));
        listener.fan_row = true;
        let listener = battle.buffs.register(listener);
        let listener = battle.add_buff(listener, owner, Some(owner)).unwrap();
        let mut status = BuffSpec::simple("deferred_status", SourceKind::Abnormal, Some(Fp::from_int(2)), vec![]);
        status.on_event_priority = 100;
        let status = battle.buffs.register(status);
        let status = battle.add_buff(status, owner, Some(enemy)).unwrap();

        assert!(battle.buffs.pending_starts.contains(&listener));
        assert!(battle.buffs.pending_starts.contains(&status));
        assert_eq!(battle.buffs.life_of(status), Some(Fp::from_int(2)));
        battle.world.inited[owner as usize] = true;
        battle.tick_buffs(owner);
        assert!(!battle.buffs.pending_starts.contains(&listener));
        assert!(!battle.buffs.pending_starts.contains(&status));
        assert_eq!(battle.buffs.life_of(status), Some(Fp::from_int(5)));
        assert_eq!(battle.buffs.insts[status as usize].remaining, Some(Fp::from_int(4)));
        battle.tick_buffs(owner);
        assert_eq!(battle.buffs.insts[status as usize].remaining, Some(Fp::from_int(3)));
    }
}
