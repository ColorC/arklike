//! [STUB BuffDuringCastingFixed] Shared cast ownership, using the same
//! AddBuff/returned-UID/RemoveBuff path as common_ability.
use crate::{battle::Battle, buff::SourceKind, event::Sink, world::Uid};

impl<S: Sink> Battle<S> {
    fn casting_link_ready(&mut self,owner:Uid,plan:&crate::enemy_casting_buff::Plan,input:Option<Uid>)->Result<bool,String>{
        use crate::enemy_casting_extra::Kind;
        if plan.extra.as_ref().is_some_and(|p|matches!(p.kind,Kind::Lasso{..}|Kind::LinkDamage{..}|Kind::LinkBuff{..})) {
            if plan.selector.is_none()&&!plan.self_target&&input.is_none() {
                if let Some(extra)=plan.extra.as_ref().filter(|p|p.select.is_some()) {
                    return Ok(!self.enemy_casting_extra_targets(owner,extra).is_empty());
                }
            }
            return self.casting_has_payload_targets(owner,plan,input);
        }
        Ok(true)
    }
    fn casting_payload_start(
        &mut self,
        owner: Uid,
        plan: &crate::enemy_casting_buff::Plan,
        input: Option<Uid>,
    ) -> Result<Option<crate::fp::Fp>, String> {
        if plan.exclude_success==Some(true) {
            if let Some(s)=&plan.selector {self.enemy_casting_held.selector_succeeded.remove(&(owner,s.range_path.clone()));}
        }
        let overridden_duration=self.bridge_cast_duration(owner,&plan.path);
        if plan.unique_buff.is_some(){return Ok(overridden_duration);}
        let targets = if plan.self_target {vec![owner]} else if let Some(s) = &plan.selector {
            self.attack_payload_skill_targets(owner,plan,s)?
        } else if input.is_none() {
            // Carry selector-owned allied recipients into the actual link.
            plan.extra.as_ref().filter(|extra|extra.select.is_some()).map(|extra|self.enemy_casting_extra_targets(owner,extra)).unwrap_or_default()
        } else {
            input.into_iter().collect()
        };
        self.cast_targets_start(owner, plan, &targets)?;
        if let Some(extra) = &plan.extra {
            let mut actual=(**extra).clone();
            if let Some(duration)=overridden_duration{actual.duration=duration;}
            return self
                .enemy_casting_extra_start(owner, std::sync::Arc::new(actual), &targets)
                .map(Some);
        }
        if let Some(line) = &plan.line {
            self.enemy_casting_line_start(owner, line.clone(), &targets)?;
            return Ok(Some(line.duration));
        }
        if let Some(m) = &plan.movement {
            return self
                .enemy_casting_move_start(owner, m.clone(), input)
                .map(Some);
        }
        if let Some(tile) = &plan.tile {
            if !self.enemy_casting_tile_eligible(owner, tile) {
                return Err(format!("{} tile condition unavailable", plan.path));
            }
            let targets = self.enemy_casting_tile_targets(owner, tile, &targets)?;
            return self
                .enemy_casting_tile_start(owner, tile.clone(), &targets)
                .map(|duration|Some(duration.max(plan.duration)));
        }
        Ok(overridden_duration)
    }
    pub(super) fn casting_payload_end(
        &mut self,
        owner: Uid,
        plan: &crate::enemy_casting_buff::Plan,
        interrupt: bool,
    ) {
        self.cast_targets_end(owner, plan, interrupt);
        self.enemy_casting_held.finish_normal.insert((owner,plan.path.clone()),!interrupt);
        if plan.active_buff.as_ref().is_some_and(|p|interrupt||p.wait) {
            self.enemy_active_buff_stop(owner,Some(&plan.path));
        }
        let result = if let Some(w) = &plan.wrapper {
            self.enemy_casting_wrapper_end(owner, w)
        } else if plan.extra.is_some() {
            self.enemy_casting_extra_end(owner, Some(&plan.path))
        } else if plan.line.is_some() {
            self.enemy_casting_line_end(owner, Some(&plan.path), false)
        } else if plan.movement.is_some() {
            self.enemy_casting_move_end(owner, Some(&plan.path))
        } else if plan.tile.is_some() {
            self.enemy_casting_tile_end(owner, Some(&plan.path), interrupt)
        } else {
            Ok(())
        };
        if let Err(why) = result {
            self.refuse(crate::backend::Mech::EnemySkill, why);
        }
    }
    pub(super) fn casting_child_deadline(
        &mut self,
        owner: Uid,
        skill: usize,
        id: u64,
        index: usize,
        end: crate::fp::Fp,
    ) {
        let Some(cast) = self
            .enemy_casting_held
            .casts
            .get_mut(&(owner, skill))
            .filter(|c| c.id == id)
        else {
            return;
        };
        let child = &cast.children[index];
        let old = child.end_at;
        let delta = end - old;
        let path = child.plan.path.clone();
        if delta == crate::fp::Fp::ZERO {
            return;
        }
        if cast.plan.class == "AbilityParallelGroup" && cast.plan.children.iter().any(|c|c.path==path) {
            cast.children[index].end_at=end;
            cast.end_at=cast.children.iter().filter(|c|cast.plan.children.iter().any(|p|p.path==c.plan.path))
                .map(|c|c.end_at).reduce(|a,b|if cast.plan.group.finish_first {a.min(b)}else{a.max(b)}).unwrap_or(end);
            return;
        }
        for (j, c) in cast.children.iter_mut().enumerate() {
            if j == index {
                c.end_at = end;
            } else if path.starts_with(&format!("{}/", c.plan.path)) {
                c.end_at += delta;
            } else if !c.plan.path.starts_with(&format!("{path}/")) && c.start_at >= old {
                c.start_at += delta;
                c.spell_at += delta;
                c.end_at += delta;
            }
        }
        cast.end_at += delta;
    }
    // [STUB AbilitySelectableGroup] A real failed trigger is not a missing
    // mechanism. Keep the original config order and choose exactly one child.
    fn casting_selectable_child(&mut self, owner: Uid, group: &crate::enemy_casting_buff::Plan) -> Result<Option<std::sync::Arc<crate::enemy_casting_buff::Plan>>, String> {
        for child in &group.children {
            if !child.enabled { continue; }
            if let Some(predicate)=&child.predicate {if self.enemy_casting_trigger_search(owner,predicate)?.is_none(){continue;}}

            if group.class == "AbilityFirstSucceedGroup" {
                let Some(selector) = &child.selector else {
                    if child.allow_no_target || child.self_target { return Ok(Some(child.clone())); }
                    return Err(format!("first-succeed child {} has no native selector", child.path));
                };
                if !self.find_selector_targets_rng(owner, owner, selector, &[])?.is_empty() { return Ok(Some(child.clone())); }
                continue;
            }
            if child.min_targets == 0 { return Ok(Some(child.clone())); }
            let count = if let Some(tile) = &child.tile {
                self.enemy_casting_tile_targets(owner, tile, &[])?.len()
            } else if let Some(extra) = &child.extra {
                self.enemy_casting_extra_targets(owner, extra).len()
            } else if let Some(selector) = child.selector.as_ref().or(child.trigger.as_ref()) {
                self.find_selector_targets_rng(owner, owner, selector, &[])?.len()
            } else { return Err(format!("selectable child {} lacks its actual trigger selector", child.path)); };
            if count as i64 >= child.min_targets { return Ok(Some(child.clone())); }
        }
        Ok(None)
    }
    fn casting_children(
        plan: &crate::enemy_casting_buff::Plan,
        start: crate::fp::Fp,
    ) -> Vec<crate::enemy_casting_buff::SubCast> {
        let mut out = Vec::new();
        if matches!(plan.class.as_str(), "AbilitySelectableGroup" | "AbilityFirstSucceedGroup") || plan.group.random.is_some() { return out; }
        let mut at = start;
        for child in &plan.children {
            out.push(crate::enemy_casting_buff::SubCast {
                plan: child.clone(),
                start_at: at,
                spell_at: at + child.pre_delay,
                end_at: child.cast_end_at(at),
                started: false,
                finished: false,
                remaining: child.hit_count,
            });
            out.extend(Self::casting_children(child, at));
            // [STUB AbilityParallelGroup] Parallel children share the start;
            // the parent duration is the longest live child's duration.
            if plan.class != "AbilityParallelGroup" {at += child.duration;}
        }
        out
    }

    fn casting_children_tick(
        &mut self,
        owner: Uid,
        skill: usize,
        id: u64,
        target: Option<Uid>,
    ) -> Result<(), String> {
        // [STUB AbilityParallelGroup] All children due in this parallel
        // batch are dispatched before a child's replacement of its own parent
        // is committed. Otherwise the first self-trigger erases its siblings.
        let previous=self.enemy_casting_held.parallel_owner;
        let parallel=self.enemy_casting_held.casts.get(&(owner,skill)).filter(|c|c.id==id)
            .is_some_and(|c|c.children.iter().any(|s|s.plan.class=="AbilityParallelGroup"&&!s.finished&&s.start_at<=self.play_time));
        if parallel{self.enemy_casting_held.parallel_owner=Some(owner);}
        let result=self.casting_children_tick_inner(owner,skill,id,target);
        self.enemy_casting_held.parallel_owner=previous;
        if previous.is_none(){
            let pending=std::mem::take(&mut self.enemy_casting_held.parallel_skills);
            result?;
            for (uid,ability,interrupt,target) in pending {
                if !self.trigger_enemy_skill_targeted(uid,ability,interrupt,target){return Err("parallel child replacement skill failed".into());}
            }
            Ok(())
        }else{result}
    }
    fn casting_children_tick_inner(
        &mut self,
        owner: Uid,
        skill: usize,
        id: u64,
        target: Option<Uid>,
    ) -> Result<(), String> {
        let n = self
            .enemy_casting_held
            .casts
            .get(&(owner, skill))
            .filter(|c| c.id == id)
            .map_or(0, |c| c.children.len());
        for index in 0..n {
            if let Some(c) = self
                .enemy_casting_held
                .casts
                .get(&(owner, skill))
                .filter(|c| c.id == id)
            {
                let child = &c.children[index];
                let deadline = if child.started
                    && !child.finished
                    && self
                        .enemy_casting_moves
                        .completed
                        .get(&owner)
                        .is_some_and(|(p, _)| *p == child.plan.path)
                {
                    Some(self.play_time)
                } else {
                    self.enemy_casting_extras
                        .casts
                        .get(&(owner, child.plan.path.clone()))
                        .map(|e| e.end)
                };
                if let Some(end) = deadline {
                    self.casting_child_deadline(owner, skill, id, index, end);
                }
            }
            let Some(mut child) = self
                .enemy_casting_held
                .casts
                .get(&(owner, skill))
                .filter(|c| c.id == id)
                .map(|c| c.children[index].clone())
            else {
                return Ok(());
            };
            if child.finished || self.play_time < child.start_at {
                continue;
            }
            if child.plan.interrupt_if_target_dead && target.is_some_and(|t|!self.world.alive[t as usize]) {
                self.casting_cancel_child_group(owner,skill,id,index);
                continue;
            }
            if !child.started && child.plan.group.random.is_some() {
                let chosen=self.casting_random_plan(owner,&child.plan)?;
                let children=Self::casting_children(&chosen,child.start_at);
                self.casting_child_deadline(owner,skill,id,index,child.start_at+chosen.duration);
                let cast=self.enemy_casting_held.casts.get_mut(&(owner,skill)).unwrap();
                cast.children[index].plan=chosen;
                // Insert after this container so ordinary child start/stop
                // order and ownership are preserved on subsequent ticks.
                cast.children.splice(index+1..index+1,children);
                return self.casting_children_tick(owner,skill,id,target);
            }
            if !child.started && matches!(child.plan.class.as_str(), "AbilitySelectableGroup" | "AbilityFirstSucceedGroup") {
                let Some(chosen) = self.casting_selectable_child(owner, &child.plan)? else {
                    self.casting_stop(owner, skill);
                    return Ok(());
                };
                self.casting_child_deadline(owner, skill, id, index, child.start_at + chosen.duration);
                let Some(cast) = self.enemy_casting_held.casts.get_mut(&(owner, skill)).filter(|c| c.id == id) else { return Ok(()); };
                let state = &mut cast.children[index];
                state.plan = chosen.clone();
                state.spell_at = state.start_at + chosen.pre_delay;
                state.remaining = chosen.hit_count;
                child = state.clone();
            }
            if !child.started {
                self.enemy_casting_held
                    .casts
                    .get_mut(&(owner, skill))
                    .unwrap()
                    .children[index]
                    .started = true;
                if !self.casting_event(owner, &child.plan, 2) {
                    return Err(format!("{} sequence child start refused", child.plan.path));
                }
                if let Some(duration) = self.casting_payload_start(owner, &child.plan, target)? {
                    self.casting_child_deadline(owner, skill, id, index, child.start_at + duration);
                }
            }
            loop {
                let Some(child) = self
                    .enemy_casting_held
                    .casts
                    .get(&(owner, skill))
                    .filter(|c| c.id == id)
                    .map(|c| c.children[index].clone())
                else {
                    return Ok(());
                };
                if child.remaining == 0
                    || self.play_time < child.spell_at
                    || child.spell_at > child.end_at
                {
                    break;
                }
                let state = &mut self
                    .enemy_casting_held
                    .casts
                    .get_mut(&(owner, skill))
                    .unwrap()
                    .children[index];
                if let Some(interval) = child.plan.channel_interval {
                    state.spell_at += interval;
                } else {
                    state.remaining -= 1;
                    state.spell_at += child.plan.spell_delta(child.plan.hit_count-child.remaining);
                }
                self.casting_spell(
                    owner,
                    &child.plan,
                    target,
                    child.plan.hit_count - child.remaining,
                    child.remaining == 1,
                )?;
            }
            // [STUB AbilitySequenceGroup] A leaf's finish callbacks and
            // owned-Buff cleanup precede the next child's start callbacks.
            // Container finishes remain in reverse order after their leaves.
            if let Some(child)=self.enemy_casting_held.casts.get(&(owner,skill))
                .filter(|c|c.id==id).map(|c|c.children[index].clone()) {
                if child.started&&!child.finished&&child.plan.children.is_empty()&&self.play_time>=child.end_at {
                    self.enemy_casting_held.casts.get_mut(&(owner,skill)).unwrap().children[index].finished=true;
                    self.casting_payload_end(owner,&child.plan,false);
                    self.casting_event(owner,&child.plan,6);
                    if child.plan.channel_interval.is_some(){self.casting_event(owner,&child.plan,5);}
                    if !self.casting_event(owner,&child.plan,3){return Err(format!("{} child finish refused",child.plan.path));}
                    self.casting_repeat_child(owner,skill,id,index)?;
                }
            }
        }
        for index in (0..n).rev() {
            let Some(child) = self
                .enemy_casting_held
                .casts
                .get(&(owner, skill))
                .filter(|c| c.id == id)
                .map(|c| c.children[index].clone())
            else {
                return Ok(());
            };
            if child.started && !child.finished && self.play_time >= child.end_at {
                self.enemy_casting_held
                    .casts
                    .get_mut(&(owner, skill))
                    .unwrap()
                    .children[index]
                    .finished = true;
                self.casting_payload_end(owner, &child.plan, false);
                self.casting_event(owner, &child.plan, 6);
                if child.plan.channel_interval.is_some() {
                    self.casting_event(owner, &child.plan, 5);
                }
                if !self.casting_event(owner, &child.plan, 3) {
                    return Err(format!("{} sequence child finish refused", child.plan.path));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn casting_specs(
        &mut self,
        owner: Uid,
        path: &str,
        slot: usize,
        buffs: &[crate::component::CBuff],
    ) -> Vec<crate::buff::SpecId> {
        let t = self.world.enemy[owner as usize].unwrap().template as usize;
        let key = (t, path.to_string(), slot);
        if let Some(specs) = self.enemy_casting_held.payload_specs.get(&key) {
            return specs.clone();
        }
        let mut ids = Vec::new();
        for b in buffs {
            let spec =
                crate::systems::components::spec_of(b, SourceKind::EnemyTalent, &mut self.programs);
            if let Some(graph)=&spec.graph {self.graph_ev_mask|=graph.ev_mask();}
            let id = self.buffs.register(spec);
            if !b.peek.is_empty() {
                self.spec_peek.insert(id, b.peek.clone());
            }
            ids.push(id);
        }
        self.has_programs = !self.programs.is_empty();
        self.enemy_casting_held
            .payload_specs
            .insert(key, ids.clone());
        ids
    }

    pub(super) fn casting_buffs(
        &mut self,
        owner: Uid,
        target: Uid,
        path: &str,
        slot: usize,
        buffs: &[crate::component::CBuff],
    ) -> bool {
        for spec in self.casting_specs(owner, path, slot, buffs) {
            let epoch = self.node_refusal_epoch;
            self.add_buff(spec, target, Some(owner));
            if self.node_refusal_epoch != epoch {
                return false;
            }
        }
        true
    }

    pub(crate) fn enemy_casting_payload_event(
        &mut self,
        owner: Uid,
        path: &str,
        event: u8,
    ) -> bool {
        fn find(
            plan: &std::sync::Arc<crate::enemy_casting_buff::Plan>,
            path: &str,
        ) -> Option<std::sync::Arc<crate::enemy_casting_buff::Plan>> {
            if plan.path == path {
                Some(plan.clone())
            } else {
                plan.children.iter().find_map(|c| find(c, path))
            }
        }
        let plan = self
            .enemy_casting_held
            .casts
            .iter()
            .filter(|((u, _), _)| *u == owner)
            .find_map(|(_, c)| find(&c.plan, path));
        plan.is_none_or(|plan| self.casting_event(owner, &plan, event))
    }
    pub(super) fn casting_event(&mut self,owner:Uid,plan:&crate::enemy_casting_buff::Plan,event:u8)->bool{
        let previous=self.enemy_casting_held.end_context.clone();
        if event==3{let normal=self.enemy_casting_held.finish_normal.get(&(owner,plan.path.clone())).copied().unwrap_or(false);self.enemy_casting_held.end_context=Some((owner,plan.path.clone(),normal));}
        let result=self.casting_event_inner(owner,plan,event);
        self.enemy_casting_held.end_context=previous;
        result
    }
    fn casting_event_inner(
        &mut self,
        owner: Uid,
        plan: &crate::enemy_casting_buff::Plan,
        event: u8,
    ) -> bool {
        let epoch = self.node_refusal_epoch;
        let previous_family=self.owner_action_family;
        // UnitMode SetData stores a family INDEX; EnemySkill carries its authored mask.
        self.owner_action_family=Some((owner,self.native_ability_families.get(&(owner,plan.path.clone())).map(|index|1u32.wrapping_shl(*index)).unwrap_or(plan.family_mask as u32)));
        if event == 2 {
            // [STUB BuffToOwner/ActionToOwner] "only once" is scoped to
            // this cast, including each child cast of an ordinary sequence.
            self.enemy_casting_held.ran.retain(|(u,path,_)|*u!=owner||*path!=plan.path);
            self.enemy_casting_held.finish_normal.remove(&(owner,plan.path.clone()));
            // Standard.OnCastStart5fef90 -> Entity.OnAbilityStart -> container6b7f90.
            // Family context is restored even when a callback refuses.
            if let Err(why)=self.enemy_ability_start_event(owner,&plan.path,(plan.family_mask!=0).then_some(plan.family_mask as u32)){
                self.refuse(crate::backend::Mech::EnemySkill,why);
            }
            if self.node_refusal_epoch!=epoch {self.owner_action_family=previous_family;return false;}
        }
        if event == 3 {
            // [STUB EmptyAnimatedAbility] Reload listeners read this cast's
            // actual NORMAL_EXIT/interrupted result through end_context.
            self.empty_animated_finish_event(owner);
        }
        for (index,(ev,once,actions))in plan.action_events.iter().enumerate(){
            let key=(owner,plan.path.clone(),usize::MAX-index);
            if *ev!=event||(*once&&self.enemy_casting_held.ran.contains(&key)){continue;}
            let cx=crate::systems::nodes::Ctx{source:Some(owner),target:Some(owner),main_target:self.enemy_casting_held.last_input.get(&owner).copied(),..Default::default()};
            // [STUB BlinkNode/ActionToOwner] Blink switches the route state;
            // its relocation commits after this action list. A following
            // FollowMyRoute summon therefore stays at the departure point.
            self.enemy_casting_held.blink_defer+=1;
            self.run_list(&cx,actions);
            self.enemy_casting_held.blink_defer-=1;
            if self.enemy_casting_held.blink_defer==0 {self.enemy_blink_commit();}
            self.enemy_casting_held.ran.insert(key);
        }
        self.enemy_during_event(owner, &plan.path, event);
        if event==4{self.casting_ability_spell_event(owner);}
        if self.node_refusal_epoch != epoch {
            self.owner_action_family=previous_family;
            return false;
        }
        if self.world.alive[owner as usize] {
            for (index, (ev, once, buffs)) in plan.events.iter().enumerate() {
                if *ev != event {
                    continue;
                }
                let key = (owner, plan.path.clone(), index);
                if *once && self.enemy_casting_held.ran.contains(&key) {
                    continue;
                }
                if plan.owner_buff_absent.get(&index).is_some_and(|keys|keys.iter().any(|key|self.buffs.contains_enabled(owner,key,None))){continue;}
                if !self.casting_buffs(owner, owner, &plan.path, index + 1, buffs) {
                    self.owner_action_family=previous_family;
                    return false;
                }
                self.enemy_casting_held.ran.insert(key);
            }
            if event==3 && plan.active_buff.is_none() {
                let normal=self.enemy_casting_held.finish_normal.get(&(owner,plan.path.clone())).copied().unwrap_or(false);
                for (index,only_stop,buffs) in &plan.after_affect {
                    if (normal || *only_stop) && !self.casting_buffs(owner,owner,&plan.path,usize::MAX-*index,buffs) {self.owner_action_family=previous_family;return false;}
                }
            }
        }
        self.owner_action_family=previous_family;
        true
    }

    pub(super) fn casting_spell(&mut self,owner:Uid,plan:&crate::enemy_casting_buff::Plan,input:Option<Uid>,shot:u32,last:bool)->Result<(),String>{
        let previous=self.owner_action_family;
        self.owner_action_family=Some((owner,self.native_ability_families.get(&(owner,plan.path.clone())).map(|index|1u32.wrapping_shl(*index)).unwrap_or(plan.family_mask as u32)));
        let result=self.casting_spell_inner(owner,plan,input,shot,last);
        self.owner_action_family=previous;
        result
    }
    fn casting_spell_inner(
        &mut self,
        owner: Uid,
        plan: &crate::enemy_casting_buff::Plan,
        input: Option<Uid>,
        shot: u32,
        last: bool,
    ) -> Result<(), String> {
        if plan.extra.is_some() {
            return Ok(());
        }
        if !self.casting_event(owner, plan, 4) {
            return Err(format!("{} cast event4 refused", plan.path));
        }
        if let Some(unique)=&plan.unique_buff {
            self.unique_spell(owner,&plan.path,unique)?;
            if last {self.casting_event(owner,plan,5);}
            return Ok(());
        }
        if plan.tile.is_some() {self.enemy_casting_tile_spell(owner,&plan.path)?;}
        if let Some(w) = &plan.wrapper {
            self.enemy_casting_wrapper_start(owner, w)?;
            if last {
                self.casting_event(owner, plan, 5);
            }
            return Ok(());
        }
        if plan.extra.is_some()
            || plan.line.is_some()
            || plan.movement.is_some()
            || plan.tile.is_some()
        {
            if last {
                self.casting_event(owner, plan, 5);
            }
            return Ok(());
        }
        let mut targets = if !plan.target_behaviours.is_empty() {
            self.enemy_casting_held.cast_targets.targets.get(&(owner, plan.path.clone())).cloned()
                .ok_or_else(|| format!("{} cast target set missing", plan.path))?
        } else if plan.self_target || plan.special.as_ref().is_some_and(|d|d.cross) {
            vec![owner]
        } else if let Some(s) = &plan.selector {
            self.attack_payload_skill_targets(owner,plan,s)?
        } else {
            match input {
                Some(target) => vec![target],
                None if plan.damage.is_none() => vec![owner],
                None => vec![],
            }
        };
        if plan.special.as_ref().is_some_and(|d|d.main_target) && !targets.is_empty(){
            // Text: 3/5 distinct targets; with too few, repeat the actual list.
            let selected=targets[shot as usize%targets.len()];targets=vec![selected];
        }
        let mut output = false;
        for target in targets {
            if !self.world.alive[target as usize] || self.world.disappeared[target as usize] {
                continue;
            }
            if matches!(
                plan.class.as_str(),
                "MeleeAttack" | "RangedAttack" | "MultiMeleeAttack" | "MultiRangedAttack"
            ) {
                self.ability_cast_target_event(owner, target, input);
            }
            output = true;
            let feed = (!plan.buff_first && !plan.buff_last)
                || (plan.buff_first && shot == 0)
                || (plan.buff_last && last);
            if let Some(force) = plan.pull {
                self.literal_cc_shift(owner, target, force, true);
            }
            if plan.special.is_some() {
                self.special_ranged_launch(owner,target,plan)?;
            } else if let Some(key) = &plan.projectile {
                let projectile = self
                    .projectile_spec(key)
                    .ok_or_else(|| format!("casting projectile {key} missing"))?;
                let buffs = if plan.deliver_buffs && feed {
                    self.casting_specs(owner, &plan.path, 0, &plan.active)
                } else {
                    vec![]
                };
                let damage = plan.damage.map(|(dt, scale)| {
                    (
                        self.packet_atk(
                            scale,
                            self.world.stats[owner as usize].atk.mul(scale),
                            plan.cached_atk,
                        ),
                        dt,
                        self.attacker_pen_ratio(owner, dt),
                    )
                });
                let (projectile,payload)=if let (Some(hits),Some((atk,dtype,penetrate_ratio)))=(&plan.packet_hits,damage) {
                    let mut ordinary=(*projectile).clone();ordinary.hits=Some(hits.clone());
                    (std::sync::Arc::new(ordinary),crate::systems::projectile::Payload::Packet { element: self.casting_element_payload(owner,plan).map(|(element,ratio,_)|crate::enemy_element_attack_payload_hosts::Hit {element,ratio,cached_atk:plan.cached_atk.then_some(self.world.stats[owner as usize].atk)}),
                        atk,dtype,penetrate_ratio,penetrate_fixed:crate::fp::Fp::ZERO,heal:false,
                        enemy_callbacks:true,own_buffs:Some(Vec::new()),attachment:true,
                    })
                } else {(projectile,crate::systems::projectile::Payload::EnemySkillChild {
                    damage,buffs,attach:plan.deliver_attachments,element:self.casting_element_payload(owner,plan),
                })};
                self.spawn_projectile(
                    projectile,
                    Some(owner),
                    target,
                    self.world.pos[owner as usize],
                    payload,
                );
                if plan.packet_hits.is_none() {self.projectile_extra_init(self.proj_seq,Ok(plan.packet_extra.clone()));}
            } else {
                let added = if plan.class == "ActiveBuffAbility" {
                    self.enemy_active_buff_stop(owner,Some(&plan.path));
                    let mut good = true;
                    let mut ids=Vec::new();
                    for spec in self.casting_specs(owner, &plan.path, 0, &plan.active) {
                        let epoch = self.node_refusal_epoch;
                        if let Some(id) = self.add_buff(spec, target, Some(owner)) {
                            if let Some((attribute,scale))=plan.active_buff.as_ref().and_then(|e|e.dynamic){
                                if let Some(slot)=self.buffs.specs[spec as usize].graph.as_ref().and_then(|g|g.rt_keys.iter().position(|k|k.eq_ignore_ascii_case("dynamic"))){
                                    self.bb_set(id,slot as u8,self.world.attrs[owner as usize].get(attribute).mul(scale).as_f32());
                                }
                            }
                            ids.push(id);
                        }
                        good &= self.node_refusal_epoch == epoch;
                    }
                    if !self.world.alive[owner as usize] {
                        for id in ids {self.remove_buff(id,"active_buff_owner_finished_during_spell");}
                    }else if let Some(effect)=&plan.active_buff {
                        if effect.wait {
                            // The wait begins at the real spell callback,
                            // including a deferred first ability tick.
                            for ((uid,_),cast) in &mut self.enemy_casting_held.casts {
                                if *uid==owner&&cast.plan.path==plan.path {cast.end_at=self.play_time+effect.life+effect.post;}
                            }
                        }
                        self.enemy_casting_held.affecting.insert((owner,plan.path.clone()),crate::enemy_active_buff::Affect{
                            end:self.play_time+if effect.life==crate::fp::Fp::ZERO && plan.active.iter().any(|b|b.life.is_none()) {crate::active_buff_lifetime::INFINITY_TIME}else{effect.life},
                            early_finish:effect.early_finish,ids,after:plan.after_affect.clone(),
                        });
                    }
                    good
                } else {
                    !feed || self.owner_action_buffs(owner, target, plan)
                };
                if !added {
                    if plan.active_buff.is_some(){self.enemy_active_buff_stop(owner,Some(&plan.path));}
                    return Err(format!("{} active buff refused", plan.path));
                }
                // [STUB Heal] heal_scale multiplies the caster's attack;
                // use the ordinary heal consumer, including heal immunity/caps.
                if let Some(scale)=plan.heal {
                    self.heal(owner,target,self.world.stats[owner as usize].atk.mul(scale));
                }
                // [STUB MeleeAttack] Self-directed control casts deliver their
                // owner events/area Buffs; an attack packet cannot hit its caster.
                if let Some((dt, scale)) = plan.damage.filter(|_| target != owner) {
                    // `_splitDamage`: the hit carries 1/k of the calculated
                    // damage (Plan::split).
                    self.packet_split = (plan.split > 1).then_some(i64::from(plan.split));
                    if let Some((element,ratio,attack_type))=self.casting_element_payload(owner,plan) {
                        // [STUB MeleeAttack] "对周围造成法术和神经损伤":
                        // the selector's actual targets share the normal packet path;
                        // a cancelled hit cannot invent elemental accumulation.
                        let atk=self.world.stats[owner as usize].atk;
                        let applied=self.node_damage(crate::systems::damage::NodePacket {
                            src:Some(owner),at:target,dst:target,atk:atk.mul(scale),dtype:dt,
                            attack_type:Some(attack_type),
                            calc:true,skip:false,unhurtable:true,ignore_for_sp:false,
                        });
                        if applied {self.element_add(owner,target,element,atk.mul(ratio),ratio);}
                    } else {self.deal_damage(
                        owner,
                        target,
                        self.world.stats[owner as usize].atk.mul(scale),
                        dt,
                        self.attacker_pen_ratio(owner, dt),
                        crate::fp::Fp::ZERO,
                    );}
                    self.packet_split = None;
                }
            }
            // [STUB MeleeAttack] A pure elemental cast has zero HP attack
            // scale, but still delivers its authored elemental amount.
            if plan.damage.is_none() {if let Some((element,ratio,_))=self.casting_element_payload(owner,plan) {
                let atk=self.world.stats[owner as usize].atk;
                self.element_add(owner,target,element,atk.mul(ratio),ratio);
            }}
            let cx = crate::systems::nodes::Ctx {
                source: Some(owner),
                target: Some(target),
                main_target: input,
                ..Default::default()
            };
            let epoch = self.node_refusal_epoch;
            self.run_list(&cx, &plan.actions);
            if self.node_refusal_epoch != epoch {
                return Err(format!("{} casting actions refused", plan.path));
            }
            // [STUB AdvancedSelectorWithExCludeWhenSucceeded] Only a real
            // emitted/applied shot enters the exclusion set, never readiness.
            if let Some(s)=plan.selector.as_ref().filter(|s|plan.exclude_success.is_some()&&s.class=="AdvancedSelectorWithExCludeWhenSucceeded") {
                self.enemy_casting_held.selector_succeeded.entry((owner,s.range_path.clone())).or_default().insert(target);
            }
        }
        // [STUB AbstractBasicAttack.OnSpellStart] Owner output callbacks run
        // once for an actual attack spell while its during-cast Buffs exist.
        if output && matches!(plan.class.as_str(),"MeleeAttack"|"RangedAttack"|"MultiMeleeAttack"|"MultiRangedAttack") {
            let epoch=self.node_refusal_epoch;self.casting_output_event(owner);
            if epoch!=self.node_refusal_epoch {return Err(format!("{} output callback refused",plan.path));}
        }
        if last && plan.channel_interval.is_none() && !self.casting_event(owner, plan, 5) {
            return Err(format!("{} cast event5 refused", plan.path));
        }
        Ok(())
    }

    pub(crate) fn casting_start(&mut self, owner: Uid, skill: usize, target: Option<Uid>) -> bool {
        let Some(t) = self.world.enemy[owner as usize].map(|e| e.template as usize) else {
            return false;
        };
        let Some(crate::enemy_skill::EnemySkillImpl::CastingBuff { plan }) =
            self.level.enemies[t].skills.get(skill).cloned()
        else {
            return false;
        };
        // [STUB EnemySkill] Explicit NeverTrigger casts still spend their
        // authored SP and restart the same timer/count as automatic casts.
        if !plan.enabled || !self.world.alive[owner as usize] || self.world.enemy_sp[owner as usize] < plan.sp_cost {return false;}
        match self.casting_link_ready(owner,&plan,target) {
            Ok(true)=>{},Ok(false)=>return false,
            Err(why)=>{self.refuse(crate::backend::Mech::EnemySkill,why);return false;}
        }
        if self.world.enemy_skill_cd[owner as usize].len() <= skill {
            self.world.enemy_skill_cd[owner as usize]=self.level.enemies[t].skills.iter()
                .map(|s|(s.initial_cooldown(true),0)).collect();
        }
        let count=self.world.enemy_skill_cd[owner as usize][skill].1;
        let cooldown=self.enemy_casting_bridge.periods.get(&(owner,plan.prefab_key.clone())).copied().unwrap_or(plan.cooldown);
        self.world.enemy_skill_cd[owner as usize][skill]=(cooldown,count.wrapping_add(1));
        if plan.sp_cost>crate::fp::Fp::ZERO {
            let pre=self.world.enemy_sp[owner as usize];self.set_enemy_sp(owner,pre,pre-plan.sp_cost,"enemy_skill_cost");
        }
        self.casting_start_plan(owner, skill, target, plan)
    }

    pub(crate) fn casting_start_plan(
        &mut self,
        owner: Uid,
        skill: usize,
        target: Option<Uid>,
        plan: std::sync::Arc<crate::enemy_casting_buff::Plan>,
    ) -> bool {
        self.casting_start_bound(owner, skill, target, plan, true)
    }
    pub(crate) fn casting_start_attached(
        &mut self,
        owner: Uid,
        key: usize,
        target: Option<Uid>,
        plan: std::sync::Arc<crate::enemy_casting_buff::Plan>,
    ) -> bool {
        self.casting_start_bound(owner, key, target, plan, false)
    }
    fn casting_start_bound(
        &mut self,
        owner: Uid,
        skill: usize,
        target: Option<Uid>,
        plan: std::sync::Arc<crate::enemy_casting_buff::Plan>,
        exclusive: bool,
    ) -> bool {
        if !plan.enabled || !self.world.alive[owner as usize] {
            return false;
        }
        match self.casting_link_ready(owner,&plan,target) {
            Ok(true)=>{},Ok(false)=>return false,
            Err(why)=>{self.refuse(crate::backend::Mech::EnemySkill,why);return false;}
        }
        // [STUB EnemySkill._checkParentActive] An inactive owning mode
        // cannot start a parent-gated skill or publish a successful event.
        if let Some(enemy)=self.world.enemy[owner as usize] {
            let prefab=&self.level.enemies[enemy.template as usize].prefab;
            let gated=crate::enemy_skill_objects::objects(prefab).into_iter().flatten()
                .any(|o|o.path==plan.path && o.settings.check_parent_active!=0);
            if gated && plan.mode.is_some_and(|m|self.world.comp[owner as usize].as_ref().is_none_or(|c|c.mode!=m)) {return false;}
        }
        // Group DoAttach refreshes only its authored child-cooldown cache.
        // Reuse the same owner/mode clock binder as Sequence children;
        // selection and coroutine completion remain with their own classes.
        let plan=if plan.native_group_clock.is_some()&&plan.native_sequence.is_none(){
            match self.native_sequence_bound_plan(owner,&plan){Ok(p)=>p,Err(why)=>{self.refuse(crate::backend::Mech::EnemySkill,why);return false;}}
        }else{plan};
        let selectable=plan.class=="AbilitySelectableGroup";
        let plan = if matches!(plan.class.as_str(), "AbilitySelectableGroup" | "AbilityFirstSucceedGroup") {
            match self.casting_selectable_child(owner, &plan) {
                Ok(Some(child)) => child,
                Ok(None) => return false,
                Err(why) => { self.refuse(crate::backend::Mech::EnemySkill, why); return false; }
            }
        } else { plan };
        if selectable && target.is_none() && !plan.allow_no_target && !plan.self_target && plan.selector.is_none() && plan.tile.is_none(){return false;}
        // [STUB RecoverSpForEnemySkill.OnCastFinish /e1]
        // A genuine no-target failure refunds this skill's SP cost. It does
        // not become a successful cast.
        if plan.group.refund_no_target {
            match self.casting_has_payload_targets(owner,&plan,target) {
                Ok(false)=>{let pre=self.world.enemy_sp[owner as usize];self.set_enemy_sp(owner,pre,pre+plan.sp_cost,"enemy_skill_no_target_refund");return false;},
                Ok(true)=>{},Err(why)=>{self.refuse(crate::backend::Mech::EnemySkill,why);return false;},
            }
        }
        let plan=match self.casting_random_plan(owner,&plan) {
            Ok(p)=>p,Err(why)=>{self.refuse(crate::backend::Mech::EnemySkill,why);return false;}
        };
        let epoch = self.node_refusal_epoch;
        if exclusive {
            self.interrupt_cast(owner);
        } else {
            self.casting_stop(owner, skill);
        }
        if self.node_refusal_epoch != epoch || !self.world.alive[owner as usize] {
            return false;
        }
        self.enemy_casting_held.last_ability.insert(owner,plan.prefab_key.clone());
        self.enemy_casting_held.last_input.remove(&owner);
        if let Some(target)=target {self.enemy_casting_held.last_input.insert(owner,target);}
        if plan.native_sequence.is_some() {
            return match self.native_sequence_start(owner,skill,target,plan,true) {
                Ok(started)=>started,
                Err(why)=>{self.refuse(crate::backend::Mech::EnemySkill,why);false},
            };
        }
        self.enemy_casting_held.next += 1;
        let id = self.enemy_casting_held.next;
        self.enemy_casting_held.casts.insert(
            (owner, skill),
            crate::enemy_casting_buff::Cast {
                id,
                plan: plan.clone(),
                target,
                action_state: if plan.family_mask&3==0 {None} else {Some(if plan.family_mask&2!=0 && (plan.family_mask&1==0 || self.world.blocked_by[owner as usize].is_some()) {3}else{2})},
                spell_at: self.play_time + plan.pre_delay,
                end_at: plan.cast_end_at(self.play_time),
                spelled: plan.hit_count==0 && plan.channel_interval.is_none(),
                remaining: plan.hit_count,
                children: Self::casting_children(&plan, self.play_time),
            },
        );
        self.apply_ability_facing(owner, target.unwrap_or(owner), plan.facing);
        if !self.casting_event(owner, &plan, 2) {
            self.casting_stop(owner, skill);
            return false;
        }
        match self.casting_payload_start(owner, &plan, target) {
            Ok(Some(duration)) => {
                if let Some(c) = self
                    .enemy_casting_held
                    .casts
                    .get_mut(&(owner, skill))
                    .filter(|c| c.id == id)
                {
                    c.end_at = self.play_time + duration;
                }
            }
            Ok(None) => {}
            Err(why) => {
                self.refuse(crate::backend::Mech::EnemySkill, why);
                self.casting_stop(owner, skill);
                return false;
            }
        }
        if !self
            .enemy_casting_held
            .casts
            .get(&(owner, skill))
            .is_some_and(|c| c.id == id)
        {
            return false;
        }
        let me = self.world.uref(owner);
        let skill_id = plan.prefab_key.clone();
        let destination = target.map(|u|self.world.uref(u));
        self.emit(crate::event::Kind::SkillStart, Some(me), destination, || {
            crate::event::Payload::Skill {
                skill_id,
                family: "enemy_casting_buff",
                trigger: "auto",
                sp_pre: crate::fp::Fp::ZERO,
                sp_post: crate::fp::Fp::ZERO,
                charges: 0,
                duration: plan.duration,
                anim: None,
                cast_ticks: 0,
            }
        });
        true
    }

    pub(super) fn casting_stop(&mut self, owner: Uid, skill: usize) {
        self.casting_stop_reason(owner,skill,None);
    }
    pub(super) fn casting_stop_reason(&mut self,owner:Uid,skill:usize,finish:Option<crate::enemy_casting_buff::NativeFinish>) {
        if let Some(state)=self.enemy_casting_held.native_sequences.get(&(owner,skill)).cloned() {
            let reason=finish.unwrap_or(crate::enemy_casting_buff::NativeFinish{reason:1,reset_cd:false});
            if let Err(why)=self.native_sequence_finish(owner,skill,state.cast_id,reason){self.refuse(crate::backend::Mech::EnemySkill,why);}
            return;
        }
        self.enemy_casting_held.native_zero_waits.remove(&(owner,skill));
        self.enemy_casting_held.native_leaf_clocks.remove(&(owner,skill));
        let Some(cast) = self.enemy_casting_held.casts.remove(&(owner, skill)) else {
            return;
        };
        let finish=finish.unwrap_or(crate::enemy_casting_buff::NativeFinish{reason:if self.play_time<cast.end_at{1}else{0},reset_cd:false});
        let interrupted = finish.reason!=0;
        // Entity.OnAbilityFinish727790 emits Interrupted only for reason1.
        if finish.reason==1 {self.bridge_ability_interrupted(owner);}
        for child in cast
            .children
            .iter()
            .rev()
            .filter(|c| c.started && !c.finished)
        {
            self.casting_payload_end(owner, &child.plan, true);
            self.casting_event(owner, &child.plan, 3);
        }
        let plan = cast.plan;
        // [STUB AbilityStandard.OnAttackFinished ] The authored
        // event 6 receiver runs when the logical animation/attack completes.
        if !interrupted && self.play_time >= cast.end_at {self.casting_event(owner,&plan,6);}
        self.casting_payload_end(owner, &plan, interrupted);
        if !interrupted && plan.channel_interval.is_some() && self.play_time >= cast.end_at {
            self.casting_event(owner, &plan, 5);
        }
        self.casting_event(owner, &plan, 3);
        if let Some(callback) = self.enemy_casting_held.native_sequence_callbacks.remove(&(owner, skill)) {
            if let Err(why) = self.native_sequence_child_finished(owner, callback, finish) {
                self.refuse(crate::backend::Mech::EnemySkill, why);
            }
        }
    }

    pub(crate) fn enemy_casting_tick(&mut self, owner: Uid) {
        self.cast_targets_prune(owner);
        use crate::fp::Fp;
        let u = owner as usize;
        self.enemy_active_buff_tick(owner);
        self.special_charge_tick(owner);
        self.native_sequence_timers_tick(owner);
        let Some(t) = self.world.enemy[u].map(|e| e.template as usize) else {
            return;
        };
        if self.world.enemy_skill_cd[u].is_empty() {
            self.world.enemy_skill_cd[u] = self.level.enemies[t]
                .skills
                .iter()
                .map(|s| (s.initial_cooldown(true), 0))
                .collect();
        }
        if let Err(why) = self.enemy_casting_extra_tick(owner) {
            self.refuse(crate::backend::Mech::EnemySkill, why);
        }
        if let Err(why) = self.enemy_casting_line_tick(owner) {
            self.refuse(crate::backend::Mech::EnemySkill, why);
        }
        if let Err(why) = self.enemy_casting_move_tick(owner) {
            self.refuse(crate::backend::Mech::EnemySkill, why);
        }
        for ((uid, _), cast) in self
            .enemy_casting_held
            .casts
            .iter_mut()
            .filter(|((uid, _), _)| *uid == owner)
        {
            // [STUB LassoProjectile] Invalidating the linked target completes
            // this control cast, so event 6 interrupts its named companion.
            if cast.plan.control_lasso && cast.target.is_none_or(|t|!self.world.alive[t as usize]) {
                cast.end_at=self.play_time;
            }
            if let Some(extra) = self
                .enemy_casting_extras
                .casts
                .get(&(*uid, cast.plan.path.clone()))
            {
                cast.end_at = extra.end;
            }
        }
        let mut indices = (0..self.level.enemies[t].skills.len()).collect::<Vec<_>>();
        indices.extend(
            self.enemy_casting_held
                .casts
                .keys()
                .filter(|(u, i)| *u == owner && *i >= self.level.enemies[t].skills.len())
                .map(|(_, i)| *i),
        );
        for i in indices {
            let plan = if let Some(c) = self.enemy_casting_held.casts.get(&(owner, i)) {
                c.plan.clone()
            } else {
                // An earlier callback may remove an attached cast from this
                // tick's captured key list. It is no longer a running cast.
                let Some(crate::enemy_skill::EnemySkillImpl::CastingBuff{plan})=self.level.enemies[t].skills.get(i).cloned() else {continue;};
                plan
            };
            let active = plan
                .mode
                .is_none_or(|m| self.world.comp[u].as_ref().is_some_and(|c| c.mode == m));
            let stopped = !plan.enabled
                || !self.world.alive[u]
                || !active
                || (plan.interrupt_if_target_dead && self.enemy_casting_held.casts.get(&(owner,i))
                    .and_then(|c|c.target).is_some_and(|t|!self.world.alive[t as usize]))
                || (plan.wrapper.is_none()
                    && self.hold_body_cast_control_mask(owner)!=0);
            if stopped {
                if let Some(cast)=self.enemy_casting_held.casts.get(&(owner,i)).filter(|c|c.plan.native_sequence.is_some()).cloned(){
                    if let Err(why)=self.native_sequence_finish(owner,i,cast.id,crate::enemy_casting_buff::NativeFinish{reason:1,reset_cd:false}){self.refuse(crate::backend::Mech::EnemySkill,why);}
                }else{self.casting_stop(owner,i);}
                continue;
            }
            // Sequence completion is driven solely by the current child's callback.
            // EmptyAnimator leaves wait on the shared coroutine phase.
            if plan.native_sequence.is_some() || self.enemy_casting_held.native_zero_waits.contains_key(&(owner,i)){continue;}
            if let Some(done) = self
                .enemy_casting_moves
                .completed
                .get(&owner)
                .filter(|(p, _)| *p == plan.path)
            {
                let _ = done;
                if let Some(c) = self.enemy_casting_held.casts.get_mut(&(owner, i)) {
                    c.end_at = self.play_time;
                }
            }
            if let Some(cast) = self.enemy_casting_held.casts.get(&(owner, i)).cloned() {
                while let Some(current) = self
                    .enemy_casting_held
                    .casts
                    .get(&(owner, i))
                    .cloned()
                    .filter(|c| c.id == cast.id)
                {
                    if current.spelled
                        || self.play_time < current.spell_at
                        || current.spell_at > current.end_at
                        || (plan.channel_interval.is_some() && current.spell_at == current.end_at)
                    {
                        break;
                    }
                    let state = self.enemy_casting_held.casts.get_mut(&(owner, i)).unwrap();
                    if let Some(interval) = plan.channel_interval {
                        state.spell_at += interval;
                    } else {
                        state.remaining -= 1;
                        state.spell_at += plan.spell_delta(plan.hit_count-current.remaining);
                        state.spelled = state.remaining == 0;
                    }
                    if let Err(why) = self.casting_spell(
                        owner,
                        &plan,
                        current.target,
                        plan.hit_count - current.remaining,
                        current.remaining == 1,
                    ) {
                        self.refuse(crate::backend::Mech::EnemySkill, why);
                        self.casting_stop(owner, i);
                        break;
                    }
                }
                if let Err(why) = self.casting_children_tick(owner, i, cast.id, cast.target) {
                    self.refuse(crate::backend::Mech::EnemySkill, why);
                    self.casting_stop(owner, i);
                    continue;
                }
                if self
                    .enemy_casting_held
                    .casts
                    .get(&(owner, i))
                    .is_some_and(|c| c.id == cast.id && self.play_time >= c.end_at)
                {
                    self.casting_stop(owner, i);
                }
                continue;
            }
            if self.reborning(owner) {
                continue;
            }
            let (left, count) = self.world.enemy_skill_cd[u][i];
            let left = (left - self.dt).max(Fp::ZERO);
            self.world.enemy_skill_cd[u][i].0 = left;
            // Assumption: simultaneous ready skills use data order; a running
            // cast retains the owner's action slot until it ends.
            if self
                .enemy_casting_held
                .casts
                .keys()
                .any(|(uid, _)| *uid == owner)
            {
                continue;
            }
            if (!plan.auto && !plan.attack_triggered)
                || self.world.abnormal[u] & crate::buff::ABN_SKILL_NOT_ACTIVATABLE != 0
                || left > Fp::ZERO
                || crate::enemy_skill::is_used_up(plan.max_trigger, count, true)
                || self.world.enemy_sp[u] < plan.sp_cost
                || (!plan.ignore_silence && self.world.abnormal[u] & crate::buff::ABN_SILENCED != 0)
            {
                continue;
            }
            let predicate_target = if let Some(predicate) = &plan.predicate {
                match self.enemy_casting_trigger_search(owner, predicate) {
                    Ok(Some(target)) => target,
                    Ok(None) => continue,
                    Err(why) => { self.refuse(crate::backend::Mech::EnemySkill, why); continue; }
                }
            } else { None };
            // [STUB enemy_nhkodo_t[devour_holder]] "首次被阻挡时吞噬阻挡者".
            // A negative cooldown does not erase this one-shot event skill.
            if crate::enemy_passive_event_hosts::is_devour(&plan) {
                let Some(blocker)=self.world.blocked_by[u]else{continue;};
                if self.world.alive[blocker as usize] && !self.enemy_passive_events.devoured.contains(&owner)
                    && !self.world.unit_meta[blocker as usize].filter_tags.iter().any(|t|t=="DEVOUR_IMMU") {
                    self.casting_start(owner,i,Some(blocker));
                }
                continue;
            }
            if let Some(ready) = &plan.tile_ready {
                match self.enemy_casting_tile_ready(owner, ready) {
                    Ok(true) => {}
                    Ok(false) => continue,
                    Err(why) => {
                        self.refuse(crate::backend::Mech::EnemySkill, why);
                        continue;
                    }
                }
            }
            if let Some(tile) = &plan.tile {
                match self.enemy_casting_tile_targets(owner, tile, &[]) {
                    Ok(v) if (v.len() as i64) >= plan.min_targets => {}
                    Ok(_) => continue,
                    Err(why) => {
                        self.refuse(crate::backend::Mech::EnemySkill, why);
                        continue;
                    }
                }
            }
            if let Some(extra) = &plan.extra {
                if (self.enemy_casting_extra_targets(owner, extra).len() as i64) < plan.min_targets
                {
                    continue;
                }
            }
            let target = match &plan.trigger {
                Some(sel) => match self.find_selector_targets_rng(owner, owner, sel, &[]) {
                    Ok(v) if v.len() as i64 >= plan.min_targets => {
                        // [STUB SelectorTrigger/MeleeAttack] A self selector
                        // tests the caster's mark, not the victim of its attack.
                        // Combat attacks still hit the actual blocker.
                        if sel.self_only && plan.selector.is_none() && matches!(plan.class.as_str(),"MeleeAttack"|"RangedAttack"|"MultiMeleeAttack"|"MultiRangedAttack") {
                            let actual=if plan.family_mask&2!=0 {self.world.blocked_by[u]} else if plan.family_mask&1!=0 {self.enemy_range_target(owner).0} else {None};
                            let Some(actual)=actual else {continue;};Some(actual)
                        } else {v.first().copied()}
                    },
                    Ok(_) => continue,
                    Err(why) => {
                        self.refuse(crate::backend::Mech::EnemySkill, why);
                        continue;
                    }
                },
                None if plan.predicate.is_some() => predicate_target,
                None if plan.attack_triggered => {
                    let blocked = self.world.blocked_by[u];
                    let target = if blocked.is_some() && plan.family_mask & 2 != 0 {
                        blocked
                    } else if plan.family_mask & 1 != 0 {
                        self.enemy_range_target(owner).0
                    } else {
                        None
                    };
                    if target.is_none() {
                        continue;
                    }
                    target
                }
                None => None,
            };
            self.casting_start(owner, i, target);
        }
    }

    pub(crate) fn enemy_during_clear(&mut self, owner: Uid, path: Option<&str>) {
        self.special_charge_clear(owner,path);
        if path.is_none(){self.enemy_casting_held.attack_mode_payloads.caps.retain(|(u,_,_,_)|*u!=owner);}
        if path.is_none() {
            self.enemy_casting_held.ran.retain(|(u, _, _)| *u != owner);
            self.enemy_casting_traces.active.remove(&owner);
        }
        if path.is_none() {
            self.enemy_casting_interrupt(owner, None);
            for result in [
                self.enemy_casting_extra_end(owner, None),
                self.enemy_casting_line_end(owner, None, true),
                self.enemy_casting_move_end(owner, None),
                self.enemy_casting_tile_end(owner, None, true),
            ] {
                if let Err(why) = result {
                    self.refuse(crate::backend::Mech::Component, why);
                }
            }
            self.enemy_casting_held
                .casts
                .retain(|(u, _), _| *u != owner);
        }
        self.enemy_casting_held
            .generation
            .retain(|(u, p), _| *u != owner || path.is_some_and(|want| want != p));
        let keys: Vec<_> = self
            .enemy_casting_held
            .instances
            .keys()
            .filter(|(u, p, _)| *u == owner && path.is_none_or(|want| want == p))
            .cloned()
            .collect();
        for key in keys {
            // Retire before callbacks: a nested interruption must not clear a
            // later cast's list or replay the old list's finish actions.
            if let Some(ids) = self.enemy_casting_held.instances.remove(&key) {
                for id in ids {
                    self.remove_buff(id, "during_casting_fixed_clear");
                }
            }
        }
    }

    /// [STUB ExtraAbilities] Replacing an ATTACK/COMBAT slot interrupts that
    /// slot, while independently triggered side attacks retain their delays.
    pub(crate) fn enemy_casting_interrupt_action(&mut self,owner:Uid){
        let keys=self.enemy_casting_held.casts.iter().filter(|((u,_),c)|*u==owner&&c.action_state.is_some()).map(|((_,i),_)|*i).collect::<Vec<_>>();
        for key in keys{self.casting_stop(owner,key);}
    }
    pub(crate) fn enemy_casting_interrupt(&mut self, owner: Uid, path: Option<&str>) {
        if let Some(path)=path {
            if let Some(plan)=self.enemy_casting_held.native_attached_plans.get(&(owner,path.to_string())).filter(|p|p.native_sequence.is_some()).cloned(){
                self.native_sequence_stop_affect(owner,&plan);return;
            }
        }

        self.enemy_casting_held.selector_succeeded.retain(|(u,p),_|*u!=owner || path.is_some_and(|path|p!=path&&!p.starts_with(&format!("{path}/"))));
        let skills: Vec<_> = self
            .enemy_casting_held
            .casts
            .keys()
            .filter(|(u, _)| *u == owner)
            .map(|(_, i)| *i)
            .collect();
        for skill in skills {
            if self
                .enemy_casting_held
                .casts
                .get(&(owner, skill))
                .is_some_and(|c| path.is_none_or(|want| want == c.plan.path
                    || c.plan.path.starts_with(&format!("{want}/"))))
            {
                self.casting_stop(owner, skill);
            }
        }
        self.enemy_active_buff_stop(owner,path);
    }

    /// [STUB InterruptAbility/AbilitySequenceGroup] Interrupting a named
    /// child ends that child and advances its sequence to the authored tail.
    /// This is how a broken control lasso stops punches but still runs PunchEnd.
    pub(crate) fn attack_payload_interrupt_child(&mut self,owner:Uid,name:&str)->Option<bool> {
        let (skill,id,index,path)=self.enemy_casting_held.casts.iter()
            .filter(|((u,_),_)|*u==owner).find_map(|((_,skill),cast)|cast.children.iter().enumerate()
                .find(|(_,c)|c.started&&!c.finished&&c.plan.path.rsplit('/').next()==Some(name))
                .map(|(i,c)|(*skill,cast.id,i,c.plan.path.clone())))?;
        self.casting_child_deadline(owner,skill,id,index,self.play_time);
        let ended={let cast=self.enemy_casting_held.casts.get_mut(&(owner,skill))?;
            let mut ended=Vec::new();
            for child in &mut cast.children {
                if child.plan.path==path||child.plan.path.starts_with(&format!("{path}/")) {
                    if child.started&&!child.finished {ended.push(child.plan.clone());}
                    child.finished=true;child.remaining=0;
                }
            }
            ended};
        for plan in ended.into_iter().rev(){self.casting_payload_end(owner,&plan,true);self.casting_event(owner,&plan,3);}
        Some(true)
    }

    pub(crate) fn enemy_during_event(&mut self, owner: Uid, path: &str, event: u8) {
        if event == 3 {
            self.enemy_during_clear(owner, Some(path));
            return;
        }
        if !matches!(event, 2 | 4 | 5) || !self.world.alive[owner as usize] {
            return;
        }
        let Some(t) = self.world.enemy[owner as usize].map(|e| e.template as usize) else {
            return;
        };
        let template = &self.level.enemies[t];
        let Some(p) = crate::prefab::get().enemy(&template.prefab) else {
            return;
        };
        if crate::common_ability::is_common(path) {
            return;
        }
        let cache_key = (t, path.to_string());
        if !self.enemy_casting_held.during_compiled.contains_key(&cache_key) {
            let board = crate::enemy_casting_buff::board(template, path);
            let strings = crate::enemy_casting_buff::board_strings(template, path);
            let compiled = {
                let _strings = crate::component::AbilityBbStr::set(strings.clone());
                let bb = |key: &str| {
                    board
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case(key))
                        .map(|x| x.1)
                };
                crate::enemy_casting_buff::compile(p, path, &bb)
            };
            self.enemy_casting_held.during_compiled.insert(cache_key.clone(), (strings, compiled));
        }
        let (strings, compiled) = self.enemy_casting_held.during_compiled[&cache_key].clone();
        let _strings = crate::component::AbilityBbStr::set(strings);
        fn find(
            plan: &std::sync::Arc<crate::enemy_casting_buff::Plan>,
            path: &str,
        ) -> Option<Vec<crate::enemy_casting_buff::Behaviour>> {
            if plan.path == path {
                return Some(plan.during.clone());
            }
            plan.children.iter().find_map(|c| find(c, path))
        }
        let bound = self
            .enemy_casting_held
            .casts
            .iter()
            .filter(|((u, _), _)| *u == owner)
            .find_map(|(_, c)| find(&c.plan, path));
        let behaviours =
            match bound.map_or(compiled, Ok) {
                Ok(v) => v,
                Err(why) => {
                    self.refuse(
                        crate::backend::Mech::Component,
                        format!("{path}:BuffDuringCastingFixed ({why})"),
                    );
                    return;
                }
            };
        if event == 2 { self.enemy_during_clear(owner, Some(path)); }
        let generation_key = (owner, path.to_string());
        let generation = if let Some(&generation) = self.enemy_casting_held.generation.get(&generation_key) {
            generation
        } else {
            self.enemy_casting_held.next += 1;
            let generation = self.enemy_casting_held.next;
            self.enemy_casting_held.generation.insert(generation_key.clone(), generation);
            generation
        };
        for behaviour in &behaviours {
            if behaviour.end == event {
                let key = (owner, path.to_string(), behaviour.component_index);
                if let Some(ids) = self.enemy_casting_held.instances.remove(&key) {
                    for id in ids { self.remove_buff(id, "owner_during_event_end"); }
                }
            }
        }
        for behaviour in behaviours.into_iter().filter(|b| b.start == event) {
            let key = (owner, path.to_string(), behaviour.component_index);
            if let Some(ids) = self.enemy_casting_held.instances.remove(&key) {
                for id in ids { self.remove_buff(id, "owner_during_event_restart"); }
            }
            let spec_key = (t, path.to_string(), behaviour.component_index);
            let specs = if let Some(ids) = self.enemy_casting_held.specs.get(&spec_key) {
                ids.clone()
            } else {
                let mut ids = Vec::new();
                for b in &behaviour.buffs {
                    let spec = crate::systems::components::spec_of(
                        b,
                        SourceKind::EnemyTalent,
                        &mut self.programs,
                    );
                    ids.push(self.buffs.register(spec));
                }
                self.has_programs = !self.programs.is_empty();
                self.enemy_casting_held.specs.insert(spec_key, ids.clone());
                ids
            };
            self.enemy_casting_held
                .instances
                .insert(key.clone(), Vec::new());
            for spec in specs {
                let epoch = self.node_refusal_epoch;
                if let Some(id) = self.add_buff(spec, owner, Some(owner)) {
                    // Death/mode detach may have retired this exact cast while
                    // AddBuff was invoking its ON_BUFF_START actions.
                    if self.enemy_casting_held.generation.get(&generation_key) == Some(&generation)
                    {
                        if let Some(ids) = self.enemy_casting_held.instances.get_mut(&key) {
                            ids.push(id);
                        }
                    } else {
                        self.remove_buff(id, "during_casting_fixed_clear");
                    }
                }
                if self.node_refusal_epoch != epoch
                    || self.enemy_casting_held.generation.get(&generation_key) != Some(&generation)
                {
                    return;
                }
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{attributes::Attr, event::NullSink, fp::Fp};

    fn field() -> (Battle<NullSink>, Uid, usize) {
        let data = crate::c10e_tests::data().expect("installed game tables");
        let mut b = Battle::new(data, &crate::c13_tests::basic(), NullSink, false).unwrap();
        for _ in 0..900 {
            b.tick();
            if !b.live_enemies.is_empty() {
                break;
            }
        }
        let uid = b.live_enemies[0];
        let t = b.world.enemy[uid as usize].unwrap().template as usize;
        b.world.attrs[uid as usize].raw[Attr::Def.idx()] = Fp::from_int(700);
        b.world.attrs[uid as usize].recompute(b.buffs.owner_mods(uid));
        b.level.enemies[t].prefab = "enemy_10203_mumag".into();
        b.level.enemies[t].skills_raw = vec![
            serde_json::json!({"prefabKey":"ChargeRift","cooldown":10.0,
            "initCooldown":0.0,"spCost":0,"blackboard":[{"key":"def","value":2.0},{"key":"duration","value":15.0},{"key":"sp","value":1.0}]}),
        ];
        (b, uid, t)
    }
    #[test]
    // TEXT 莱茵生命工程师 "持续为未激活的R系列动力装甲恢复生命值": a link requires its actual living selected recipient before starting or paying SP.
    fn p014_restorative_link_requires_real_input() {
        let (mut b,owner,t)=field();
        let object=crate::enemy_skill_objects::catalog().enemies["enemy_10203_mumag"].iter().find(|o|o.skill_key=="ChargeRift").unwrap();
        let base=crate::enemy_casting_buff::compile_skill(&b.level.enemies[t],&b.level.enemies[t].skills_raw[0],object).unwrap();
        let mut plan=base;
        let extra=crate::enemy_casting_extra::compile("enemy_1250_lyengs","enemy_1250_lyengs/Skills/Charge",&|k|match k{"hit_duration"=>Some(10.),"hp_ratio"=>Some(0.05),_=>None}).unwrap();
        plan.extra=Some(std::sync::Arc::new(extra));plan.selector=None;plan.self_target=false;
        assert!(b.casting_link_ready(owner,&plan,Some(owner)).unwrap());
        // TEXT "未激活的R系列动力装甲": no valid recipient means no cast, no fabricated hostile recipient and no runtime refusal.
        assert!(!b.casting_link_ready(owner,&plan,None).unwrap());
        assert!(b.refused.is_empty(),"{:?}",b.refused);
    }

    #[test]
    // TEXT AbilitySelectableGroup "位于受病害污染的田地上时，攻击附带法术伤害": actual Drink FirstCheck selects exactly Common or Enhance through ordinary ticks.
    fn real_drink_row_runs_first_check_then_one_native_selectable_branch() {
        use crate::{attributes::{AttrSet, N_ATTR}, data::Cell, event::Side, world::EnemyComp};
        let data = crate::c10e_tests::data().unwrap();
        let database: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(data.root.join("levels/enemydata/enemy_database.json")).unwrap()).unwrap();
        let enemy = database["enemies"].as_array().unwrap().iter().find(|e| e["key"] == "enemy_1393_dhele").unwrap();
        let native = &enemy["value"][0]["enemyData"];
        let row = native["skills"].as_array().unwrap().iter().find(|r| r["prefabKey"] == "Drink").unwrap();
        let object = crate::enemy_skill_objects::catalog().enemies["enemy_1393_dhele"].iter().find(|o| o.path == "enemy_1393_dhele/Skills/Drink").unwrap();
        for polluted in [false, true] {
            let mut b = Battle::new(data, &crate::c13_tests::basic(), NullSink, false).unwrap();
            let ground = b.level.tiles.iter().find(|t| t.height_type == 0 && t.walkable()).unwrap().clone();
            for tile in &mut b.level.tiles { *tile = ground.clone(); }
            let mut template = b.level.enemies[0].clone(); template.prefab = "enemy_1393_dhele".into(); template.skills_raw = vec![row.clone()]; template.talent_bb.clear();
            let plan = std::sync::Arc::new(crate::enemy_casting_buff::compile_skill(&template, row, object).unwrap());
            assert_eq!(plan.children[1].class, "AbilitySelectableGroup"); assert_eq!(plan.children[1].children.len(), 2);
            template.skills = vec![crate::enemy_skill::EnemySkillImpl::CastingBuff { plan: plan.clone() }]; b.level.enemies[0] = template;
            let mut raw = [Fp::ZERO; N_ATTR]; raw[Attr::MaxHp.idx()] = Fp::from_int(10000); raw[Attr::Atk.idx()] = Fp::from_int(100); raw[Attr::AttackSpeed.idx()] = Fp::from_int(100); raw[Attr::BaseAttackTime.idx()] = Fp::ONE;
            let owner = b.world.spawn(Side::Enemy, 1, (Fp::ZERO, Fp::ONE), AttrSet::new(raw));
            let target = b.world.spawn(Side::Ally, 1, (Fp::from_int(3), Fp::ONE), AttrSet::new(raw)); b.world.unit_meta[target as usize].actual_character = true;
            b.buffs.ensure_owner(owner); b.buffs.ensure_owner(target);
            b.world.enemy[owner as usize] = Some(EnemyComp { template:0, block_cost:1, apply_way:1, range_radius:Fp::from_int(3), life_point_reduce:1, flying:false, unblockable:false, unharmful:false, always_count_as_killed:false }); b.world.enemy_skill_cd[owner as usize] = vec![(Fp::ZERO,0)];
            if polluted { b.enemy_casting_tile_add_pollution(Cell { row:1, col:0 }, Fp::ZERO, 10, false).unwrap(); }
            assert!(b.casting_start(owner, 0, Some(target))); b.enemy_casting_tick(owner); b.enemy_casting_tile_tick_all().unwrap();
            assert_eq!(b.enemy_casting_tiles.shots.len(), 1);
            assert!(b.enemy_casting_tiles.shots[0].plan.path.ends_with(if polluted { "/Enhance" } else { "/Common" }));
            assert_eq!(b.buffs.contains_enabled(owner, "enemy_dhele_in_pollute", None), polluted);
            let hp = b.world.hp[target as usize]; b.play_time = Fp::from_data(0.61); b.enemy_casting_tile_tick_all().unwrap(); b.enemy_casting_tick(owner);
            assert!(((hp-b.world.hp[target as usize]).to_f64() - if polluted { 180. } else { 100. }).abs() < 0.02);
            assert!(b.enemy_casting_held.casts.is_empty());
        }
    }

    #[test]
    // TEXT enemy_10203_mumag ChargeRift.def "期间自身防御力提升"
    fn ordinary_callbacks_hold_only_their_own_buff_and_clear_on_end() {
        let (mut b, uid, _) = field();
        let path = "enemy_10203_mumag/Modes/Default/Body/Skills/ChargeRift";
        let before = b.world.attrs[uid as usize].get(Attr::Def);
        b.comp_skill_cast_event(uid, path, 2);
        let held = b
            .enemy_casting_held
            .instances
            .values()
            .flatten()
            .copied()
            .collect::<Vec<_>>();
        assert_eq!(held.len(), 1);
        assert_eq!(
            b.world.attrs[uid as usize].get(Attr::Def),
            before.mul(Fp::from_int(3))
        );
        let mut other_spec = b.buffs.specs[b.buffs.insts[held[0] as usize].spec as usize].clone();
        other_spec.override_key = "text_other_owner_buff".into();
        let other_spec = b.buffs.register(other_spec);
        let other = b.add_buff(other_spec, uid, Some(uid)).unwrap();
        b.comp_skill_cast_event(uid, path, 3);
        assert!(b.buffs.insts[held[0] as usize].finished);
        assert_ne!(other, held[0]);
        assert!(!b.buffs.insts[other as usize].finished);
        assert!(b.enemy_casting_held.instances.is_empty());
        b.comp_skill_cast_event(uid, path, 3);
    }

    #[test]
    // TEXT enemy_10203_mumag ChargeRift.def "期间自身防御力提升"
    fn ordinary_finish_clears_the_buff_for_death_and_exit() {
        let (mut b, uid, _) = field();
        let path = "enemy_10203_mumag/Modes/Default/Body/Skills/ChargeRift";
        let before = b.world.attrs[uid as usize].get(Attr::Def);
        for reason in [
            crate::world::finish::REACH_EXIT,
            crate::world::finish::HP_ZERO,
        ] {
            b.comp_skill_cast_event(uid, path, 2);
            assert!(!b.enemy_casting_held.instances.is_empty());
            b.owner_finish_events(uid, reason);
            assert!(b.enemy_casting_held.instances.is_empty());
            assert_eq!(b.world.attrs[uid as usize].get(Attr::Def), before);
        }
    }

    #[test]
    // TEXT enemy_10203_mumag ChargeRift.duration "持续施法，期间自身防御力提升"
    fn skill_tick_holds_defense_for_the_cast_and_stun_interrupts_it() {
        let (mut b, uid, t) = field();
        let object = &crate::enemy_skill_objects::catalog().enemies["enemy_10203_mumag"][0];
        let mut plan = crate::enemy_casting_buff::compile_skill(
            &b.level.enemies[t],
            &b.level.enemies[t].skills_raw[0],
            object,
        )
        .unwrap();
        assert_eq!(plan.duration, Fp::from_int(15));
        assert_eq!(plan.during.len(), 1);
        assert!(
            plan.damage.is_none(),
            "the authored _atkScale is explicitly zero"
        );
        // Isolate the caster effect from the rift projectile's target effect.
        // The production skill_tick/start/spell/finish path remains in use.
        plan.auto = true;
        plan.trigger = None;
        plan.selector = None;
        plan.active.clear();
        plan.damage = None;
        plan.projectile = None;
        plan.channel_interval = None;
        plan.duration = Fp::ONE;
        plan.max_trigger = 1;
        b.level.enemies[t].skills = vec![crate::enemy_skill::EnemySkillImpl::CastingBuff {
            plan: std::sync::Arc::new(plan),
        }];
        b.world.enemy_skill_cd[uid as usize] = vec![(Fp::ZERO, 0)];
        let mut probe = crate::buff::BuffSpec::simple("text_owned_cast_tick", SourceKind::EnemyTalent, None, vec![]);
        probe.trigger_count = Ok(1000); probe.native_ability_events_empty = true;
        probe.graph = Some(std::sync::Arc::new(crate::nodes::Graph {
            events: vec![(crate::nodes::Ev::BuffTrigger, vec![crate::nodes::Op::BbAdd {
                key:crate::nodes::BbRef::Rt(0),add:None,addition:1,max:None,out:0,float:false,
            }])], trigger:Some((b.dt,b.dt)),trigger_count:Some(1000),
            rt:vec![crate::nodes::RtInit {init:Some(0.),own:true}],rt_keys:vec!["text_tick_count".into()],..Default::default()
        }));
        let probe = b.buffs.register(probe); let probe = b.add_buff(probe, uid, Some(uid)).unwrap();
        b.entity_tick_hooks_ready = true;
        // TEXT BuffDuringCastingFixed Entity.OnTick "持续施法，期间自身防御力提升": the ordinary automatic start and running cast each tick the actual periodic Buff once.
        let before = b.world.attrs[uid as usize].get(Attr::Def);
        b.frame += 1; b.enemy_update(uid);
        assert_eq!(b.rt_bb[&probe][0], Some(1.));
        b.enemy_update(uid); assert_eq!(b.rt_bb[&probe][0], Some(1.), "same frame must not tick Buff twice");
        assert_eq!(
            b.world.attrs[uid as usize].get(Attr::Def),
            before.mul(Fp::from_int(3))
        );
        b.play_time += Fp::from_data(0.5);
        b.frame += 1; b.enemy_update(uid);
        assert_eq!(b.rt_bb[&probe][0], Some(2.));
        assert_eq!(
            b.world.attrs[uid as usize].get(Attr::Def),
            before.mul(Fp::from_int(3))
        );
        b.play_time += Fp::from_data(0.5);
        b.frame += 1; b.enemy_update(uid);
        assert_eq!(b.rt_bb[&probe][0], Some(3.));
        assert_eq!(b.world.attrs[uid as usize].get(Attr::Def), before);
        assert!(b.casting_start(uid, 0, None));
        b.interrupt_cast(uid);
        assert_eq!(b.world.attrs[uid as usize].get(Attr::Def), before);
        assert!(b.casting_start(uid, 0, None));
        let mut spec = crate::buff::BuffSpec::simple(
            "text_casting_stun",
            SourceKind::Abnormal,
            Some(Fp::ONE),
            vec![],
        );
        spec.abnormal = crate::buff::ABN_STUNNED;
        let spec = b.buffs.register(spec);
        b.add_buff(spec, uid, Some(uid));
        b.enemy_update(uid);
        assert_eq!(b.world.attrs[uid as usize].get(Attr::Def), before);
        assert!(b.enemy_casting_held.casts.is_empty());
    }

    #[test]
    // TEXT enemy_10203_mumag ChargeRift.sp "对攻击范围内的泄漏标记持续施法，使其更快产生<泄漏源>"
    fn lasso_delivers_authored_sp_each_period_to_the_chosen_target_until_end() {
        let (mut b, uid, t) = field();
        let object = &crate::enemy_skill_objects::catalog().enemies["enemy_10203_mumag"][0];
        let mut plan = crate::enemy_casting_buff::compile_skill(
            &b.level.enemies[t],
            &b.level.enemies[t].skills_raw[0],
            object,
        )
        .unwrap();
        assert_eq!(
            plan.channel_interval,
            Some(Fp::from_data(0.4000000059604645))
        );
        assert!(plan.projectile.is_none());
        assert!(plan.damage.is_none());
        let target = b
            .live_ops
            .iter()
            .copied()
            .find(|&u| b.skill_state(u).is_some())
            .unwrap();
        let mut state = b.skill_state(target).unwrap();
        state.sp = Fp::ZERO;
        state.charges = 0;
        b.set_skill_state(target, state);
        plan.auto = false;
        plan.trigger = None;
        plan.selector = None;
        plan.duration = Fp::ONE;
        b.level.enemies[t].skills = vec![crate::enemy_skill::EnemySkillImpl::CastingBuff {
            plan: std::sync::Arc::new(plan),
        }];
        b.world.enemy_skill_cd[uid as usize] = vec![(Fp::ZERO, 0)];
        let start = b.play_time;
        let hp = b.world.hp[target as usize];
        let own_sp = b.world.enemy_sp[uid as usize];
        assert!(b.casting_start(uid, 0, Some(target)));
        for (time, want) in [
            (0.0, 1),
            (0.39, 1),
            (0.41, 2),
            (0.81, 3),
            (1.0, 3),
            (1.3, 3),
        ] {
            b.play_time = start + Fp::from_data(time);
            b.enemy_casting_tick(uid);
            assert_eq!(b.skill_state(target).unwrap().sp, Fp::from_int(want));
            assert_eq!(b.world.enemy_sp[uid as usize], own_sp);
            assert_eq!(
                b.world.hp[target as usize], hp,
                "a zero-scale support cast does no damage"
            );
        }
        assert!(b.enemy_casting_held.casts.is_empty());
        assert_eq!(
            b.enemy_casting_held.payload_specs.len(),
            1,
            "repeat casts reuse BuffSpec/program storage"
        );
    }

    #[test]
    // TEXT enemy_1562_cjtaot Draw "每隔一段时间将场上所有的<无谓>吸向自己，技能期间免疫控制效果"
    fn sequence_starts_children_in_order_holds_control_immunity_and_interrupts_child_work() {
        let (mut b, uid, t) = field();
        b.level.enemies[t].prefab = "enemy_1562_cjtaot".into();
        let row = serde_json::json!({"prefabKey":"Draw","cooldown":45.0,"initCooldown":45.0,"spCost":0,
            "blackboard":[{"key":"duration","value":11.333},{"key":"hit_interval","value":5.0},
            {"key":"times","value":3.0},{"key":"force","value":2.0}]});
        b.level.enemies[t].skills_raw = vec![row.clone()];
        let object = crate::enemy_skill_objects::catalog().enemies["enemy_1562_cjtaot"]
            .iter()
            .find(|o| o.skill_key == "Draw")
            .unwrap();
        let mut plan =
            crate::enemy_casting_buff::compile_skill(&b.level.enemies[t], &row, object).unwrap();
        plan.auto = false;
        plan.trigger = None;
        plan.selector = None;
        plan.mode = None;
        let mut turn = (*plan.children[0]).clone();
        turn.selector = None;
        turn.duration = Fp::from_data(0.25);
        turn.pre_delay = Fp::ZERO;
        let mut draw = (*plan.children[1]).clone();
        draw.selector = None;
        draw.duration = Fp::ONE;
        draw.pre_delay = Fp::ZERO;
        draw.hit_interval = Fp::from_data(0.3);
        plan.duration = turn.duration + draw.duration;
        plan.children = vec![std::sync::Arc::new(turn), std::sync::Arc::new(draw)];
        let target = b.live_ops[0];
        let target_pos = b.world.pos[target as usize];
        b.world.pos[uid as usize] = (target_pos.0 + Fp::from_data(0.3), target_pos.1);
        b.level.enemies[t].skills = vec![crate::enemy_skill::EnemySkillImpl::CastingBuff {
            plan: std::sync::Arc::new(plan),
        }];
        b.world.enemy_skill_cd[uid as usize] = vec![(Fp::ZERO, 0)];
        let start = b.play_time;
        assert!(b.casting_start(uid, 0, Some(target)));
        let mut stun = crate::buff::BuffSpec::simple(
            "text_draw_control",
            SourceKind::Abnormal,
            Some(Fp::ONE),
            vec![],
        );
        stun.abnormal = crate::buff::ABN_STUNNED;
        let stun = b.buffs.register(stun);
        let ignored = b.add_buff(stun, uid, Some(uid));
        assert_eq!(b.world.abnormal[uid as usize] & crate::buff::ABN_STUNNED, 0);
        if let Some(buff) = ignored {
            b.remove_buff(buff, "text_control_probe_end");
        }
        b.play_time = start + Fp::from_data(0.2);
        b.enemy_casting_tick(uid);
        b.tick_crowd_displacement();
        assert_eq!(
            b.world.pos[target as usize], target_pos,
            "turn comes before the first pull"
        );
        b.play_time = start + Fp::from_data(0.25);
        b.enemy_casting_tick(uid);
        b.tick_crowd_displacement();
        assert!(
            crate::route::distance(b.world.pos[uid as usize], b.world.pos[target as usize])
                < Fp::from_data(0.3)
        );
        assert_eq!(
            b.enemy_casting_held.casts[&(uid, 0)].children[1].remaining,
            2
        );
        b.interrupt_cast(uid);
        assert!(b.enemy_casting_held.casts.is_empty());
        assert!(b.enemy_casting_held.instances.is_empty());
        b.add_buff(stun, uid, Some(uid));
        assert_ne!(
            b.world.abnormal[uid as usize] & crate::buff::ABN_STUNNED,
            0,
            "control immunity ended with the sequence"
        );
    }

    #[test]
    // TEXT BuffAfterAffecting "建成后转换形态并维持桥梁": after-effects belong to the caster, start at completion and respect the explicit stop-only branch.
    fn after_affecting_uses_the_real_cast_end_and_finite_owner_buff() {
        for (normal, only_stop) in [(true,false),(false,false),(false,true)] {
            let (mut b,owner,t)=field();
            let object=&crate::enemy_skill_objects::catalog().enemies["enemy_10203_mumag"][0];
            let mut plan=crate::enemy_casting_buff::compile_skill(&b.level.enemies[t],&b.level.enemies[t].skills_raw[0],object).unwrap();
            let mut buff=plan.during[0].buffs[0].clone();
            buff.key="text_after_affect_def".into(); buff.override_key=buff.key.clone();
            buff.life=Some(Fp::from_int(2));
            plan.after_affect=vec![(999,only_stop,vec![buff])];
            plan.during.clear(); plan.events.clear(); plan.action_events.clear();
            plan.active.clear(); plan.actions.clear(); plan.selector=None; plan.trigger=None;
            plan.projectile=None; plan.channel_interval=None; plan.damage=None;
            plan.duration=Fp::ONE; plan.pre_delay=Fp::ONE;
            b.level.enemies[t].skills.clear();
            let base=b.world.attrs[owner as usize].get(Attr::Def);
            assert!(b.casting_start_plan(owner,1000,Some(owner),std::sync::Arc::new(plan)));
            assert_eq!(b.world.attrs[owner as usize].get(Attr::Def),base);
            if normal {b.play_time+=Fp::ONE;b.enemy_casting_tick(owner);}
            else {b.enemy_casting_interrupt(owner,None);}
            let wanted=if normal||only_stop {base.mul(Fp::from_int(3))}else{base};
            assert_eq!(b.world.attrs[owner as usize].get(Attr::Def),wanted);
            if normal||only_stop {
                let id=b.buffs.by_owner[owner as usize].iter().copied().find(|&id|b.buffs.spec_of(id).key=="text_after_affect_def").unwrap();
                assert_eq!(b.buffs.insts[id as usize].source,Some(owner));
                assert_eq!(b.buffs.spec_of(id).life,Some(Fp::from_int(2)));
                b.dt=Fp::from_int(3);b.tick_buffs(owner);b.flush_finished_buffs_native(owner);
                assert_eq!(b.world.attrs[owner as usize].get(Attr::Def),base);
            }
        }
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod enemy_ability_groups_tests {
    use super::*;
    use crate::{enemy_ability_groups::tests::{member,field,unit},fp::Fp,event::Side};
    #[test]
    // TEXT AbilitySequenceGroup _abilities "按顺序执行各阶段": child callbacks and exact owned Buffs follow the actual group schedule.
    fn sequence_and_parallel_start_finish_and_interrupt_own_each_child() {
        use std::sync::Arc;
        for parallel in [false,true] {for interrupted in [false,true] {
            let path="enemy_1172_dugago/Abilities/Switch2Fly";let t=member(path);
            let mut root=crate::enemy_casting_buff::compile_component(&t,path).unwrap();
            let leaf=(*root.children[0]).clone();root.duration=Fp::from_int(if parallel{5}else{7});root.pre_delay=Fp::ZERO;
            if parallel{root.class="AbilityParallelGroup".into();}
            root.children.clear();
            for (label,seconds) in [("first",2),("second",5)] {
                let mut c=leaf.clone();c.path=format!("{path}/{label}");c.duration=Fp::from_int(seconds);c.pre_delay=Fp::ZERO;c.active.clear();c.events.clear();c.after_affect.clear();
                let raw=crate::prefab::PrefabBuff{key:label.into(),template:"empty".into(),life_type:2,max_stack:1,max_valid_stack:-1,override_on_event_priority:Some(false),on_event_priority:Some(0.into()),..Default::default()};
                let cb=crate::enemy_casting_buff::bind_literal(&raw,&|_|None,true,true).unwrap().unwrap();
                if label=="second"&&!parallel {
                    let mut probe=cb.clone();probe.key="text_sequence_order".into();probe.life=Some(Fp::ZERO);
                    probe.graph=Some(Arc::new(crate::nodes::Graph{events:vec![(crate::nodes::Ev::BuffStart,vec![
                        crate::nodes::Op::CheckContainsBuff{at:crate::nodes::Role::BuffOwner,keys:vec!["first".into()],all:true,source:None},
                        crate::nodes::Op::IfNot,crate::nodes::Op::ModifyCost{src:crate::nodes::Role::BuffOwner,delta:1}
                    ])],..Default::default()}));c.active.push(probe);
                }
                c.during=vec![crate::enemy_casting_buff::Behaviour{start:2,end:3,component_index:0,buffs:vec![cb]}];
                root.children.push(Arc::new(c));
            }
            let mut b=field(t,|p|p==path);b.cost=0;let owner=unit(&mut b,Side::Enemy,1.);b.comp_on_spawn(owner);
            let end=root.duration;assert!(b.casting_start_plan(owner,77,None,Arc::new(root)));
            b.enemy_casting_tick(owner);
            assert!(b.buffs.contains_enabled(owner,"first",None));
            assert_eq!(b.buffs.contains_enabled(owner,"second",None),parallel);
            if interrupted {b.play_time=Fp::ONE;b.enemy_casting_interrupt(owner,None);}
            else {
                b.play_time=Fp::from_int(2);b.enemy_casting_tick(owner);
                assert!(!b.buffs.contains_enabled(owner,"first",None));assert!(b.buffs.contains_enabled(owner,"second",None));
                assert_eq!(b.cost,if parallel{0}else{1},"the next child observes the previous child's cleanup");
                b.play_time=end;b.enemy_casting_tick(owner);
            }
            assert!(!b.buffs.contains_enabled(owner,"first",None));assert!(!b.buffs.contains_enabled(owner,"second",None));
            assert!(b.enemy_casting_held.casts.is_empty());assert_eq!(b.node_refusal_epoch,0,"{:?}",b.refused);
        }}
    }
    #[test]
    // TEXT enemy_2080_skzlwy SummonSkzhg "立刻使场上一名干员封印于放逐的黑棺中": no eligible Character selects the actual no-target summon; an eligible Character selects only the first child.
    fn first_success_uses_real_target_or_no_target_fallback() {
        let path="enemy_2080_skzlwy/Modes/M2/Body/GeneralAbilities/SummonSkzhg";let t=member(path);
        let root=crate::enemy_casting_buff::compile_component(&t,path).unwrap();
        let mut b=field(t,|p|p==path);let owner=unit(&mut b,Side::Enemy,1.);b.comp_on_spawn(owner);
        if let Some(mode)=root.mode {b.world.comp[owner as usize].as_mut().unwrap().mode=mode;}
        assert!(b.casting_selectable_child(owner,&root).unwrap().unwrap().path.ends_with("/RandomSummon"));
        let target=unit(&mut b,Side::Ally,1.2);
        assert!(b.casting_selectable_child(owner,&root).unwrap().unwrap().path.ends_with("/TryKillOneAlly"));
        assert!(b.casting_start_plan(owner,78,Some(target),std::sync::Arc::new(root)));
        b.enemy_casting_tick(owner);
        assert!(!b.world.alive[target as usize],"{:?}",b.refused);
        assert_eq!(b.live_enemies.len(),1,"first success does not also summon");
        assert_eq!(b.node_refusal_epoch,0,"{:?}",b.refused);
    }
    #[test]
    // TEXT enemy_2080_skzlwy SummonSkzhg "立刻使场上一名干员封印于放逐的黑棺中": without a Character the ordinary fallback spawns the authored casket on a real stage tile.
    fn first_success_fallback_spawns_the_actual_casket_with_its_real_template() {
        let scope:serde_json::Value=serde_json::from_str(include_str!("../../../ak_game/fixtures/text_enemy_ability_groups_members.json")).unwrap();
        let path="enemy_2080_skzlwy/Modes/M2/Body/GeneralAbilities/SummonSkzhg";
        let row=scope["component_objects"].as_array().unwrap().iter().find(|r|r["path"]==path).unwrap();
        let mut snap=crate::c13_tests::basic();snap.level_id=row["level"].as_str().unwrap().into();
        snap.deploy_script.clear();snap.skill_script.clear();snap.retreat_script.clear();
        let mut b=Battle::new(crate::c10e_tests::data().unwrap(),&snap,crate::event::NullSink,false).unwrap();
        let ti=b.level.enemies.iter().position(|t|t.prefab=="enemy_2080_skzlwy").unwrap();
        let root=crate::enemy_casting_buff::compile_component(&b.level.enemies[ti],path).unwrap();
        b.level.enemies[ti].comp.abilities.retain(|a|a.path==path);b.level.enemies[ti].comp.mode_slot.clear();b.register_comp_specs();
        let owner=unit(&mut b,Side::Enemy,1.);b.world.enemy[owner as usize].as_mut().unwrap().template=ti as u16;
        b.comp_on_spawn(owner);b.world.comp[owner as usize].as_mut().unwrap().mode=root.mode.unwrap();
        let before=b.world.len();let epoch=b.node_refusal_epoch;
        assert!(b.casting_start_plan(owner,79,None,std::sync::Arc::new(root)));b.enemy_casting_tick(owner);
        assert_eq!(b.world.len(),before+1,"{:?}",b.refused);
        let summoned=b.world.enemy[before].unwrap();assert_eq!(b.level.enemies[summoned.template as usize].prefab,"enemy_2083_skzhg");
        assert!(summoned.unharmful);assert_eq!(b.world.host[before],Some(owner));assert_eq!(b.node_refusal_epoch,epoch,"{:?}",b.refused);
    }

}
