//! [STUB CreateCardBuff/LegionModeOnly*] Shared real deck/respawn adapter.
use crate::{
    battle::Battle,
    enemy_casting_card::{CardEffect, Plan},
    event::Sink,
    nodes::BbRef,
    systems::nodes::Ctx,
};
impl<S: Sink> Battle<S> {
    fn casting_card_execute(&mut self, cx: &Ctx, p: &Plan) -> Result<bool, String> {
        match p {
            Plan::NativeCardBuff{target,life,ratio,key,only_in_hand,empty,max_stack,stack_max,runtime}=>{
                let Some(owner)=cx.buff else{return Ok(false);};
                let Some(uid)=self.node_role(cx,*target)else{return Ok(false);};
                let Some(ti)=self.world.op.get(uid as usize).and_then(Option::as_ref).map(|o|o.template as usize).filter(|&i|i<self.cards.len())else{return Ok(false);};
                self.do_create_card_buff(cx,owner,ti,*life,*ratio,key,*only_in_hand,*empty,*max_stack,*stack_max,runtime)?;
                Ok(true)
            },
            // A6 g9e: Nodes.CreateCardBuffMarkInAbilityBlackboard.Execute
            // 10d1190 (rule-spec). snapshot.buff null -> false; source =
            // GetActionTarget(_sourceType) as Character, null -> false; empty
            // _abilityName -> false; TryFindFirstAttachedAbility fails -> false;
            // then every Deck(0) card except TOKEN(0x80)/TRAP(0x100)
            // profession whose UInt2Str(uniqueId) the ability blackboard
            // ContainsKey (presence, not value) gets DoCreateCardBuff(buff,
            // execute blackboard, card); returns true.
            Plan::MarkRemembered{source,ability,life,ratio,key,only_in_hand,max_stack,stack_max,runtime}=>{
                let Some(owner)=cx.buff else{return Ok(false);};
                let Some(source)=self.node_role(cx,*source)else{return Ok(false);};
                if ability.is_empty(){return Ok(false);}
                // 猜想: the attached-ability lookup is the same compiled alias
                // table HideCharacterOrTokenNotInAbilityBlackboard uses; an
                // owner without a component table has no such ability.
                let Some(t)=self.comp_tpl(source)else{return Ok(false);};
                if !(0..self.comp_n(t)).any(|i|self.comp_ability(t,i).alias==*ability){return Ok(false);}
                // The ability blackboard is the PassengerStorage store written
                // by SetCharacterInfoToAbilityBlackboardAsKey (key = card ti).
                let saved=self.enemy_casting_cards.remembered.get(&(source,ability.clone())).cloned().unwrap_or_default();
                // Deck(0) order = squad card order (as HideUnremembered).
                for ti in 0..self.n_squad.min(self.cards.len()){
                    if matches!(self.ops[ti].profession.as_str(),"TOKEN"|"TRAP"){continue;}
                    if !saved.contains_key(&ti){continue;}
                    self.do_create_card_buff(cx,owner,ti,*life,*ratio,key,*only_in_hand,false,*max_stack,*stack_max,runtime)?;
                }
                Ok(true)
            },
            // [STUB ModifyCostIncreaseTime] “在场时，我方自然回费速率下降”:
            // delta_cost_increase_time multiplies the existing natural-cost
            // interval and ON_BUFF_FINISH divides it back through this Host.
            Plan::CostInterval{source,value,fallback,multiply}=>{
                if self.node_role(cx,*source).is_none(){return Ok(false);}
                let value=match value {BbRef::Lit(v)=>v.map(f64::from),BbRef::Rt(_)=>cx.buff.and_then(|id|self.bb_get(id,*value)).map(f64::from)}.unwrap_or(*fallback);
                if !value.is_finite()||value<=0.{return Err("cost interval multiplier must be positive".into());}
                let value=crate::fp::Fp::from_data(value);
                let previous = self.level.options.cost_increase_time;
                let period = if *multiply { previous.mul(value) } else { previous.div(value) };
                // BattleCostManager.ModifyCostIncreaseTime
                // resets the timer while retaining the elapsed fraction.
                if previous > crate::fp::Fp::ZERO {
                    let progress = self.cost_timer.div(previous).clamp(crate::fp::Fp::ZERO, crate::fp::Fp::ONE);
                    self.cost_timer = period.mul(progress);
                }
                self.level.options.cost_increase_time = period;
                Ok(true)
            },
            // [STUB HideCharacterOrTokenNotInAbilityBlackboard] 棒喝 removes
            // uncarried Characters from the field and the available deck;
            // the actual PassengerStorage board is shared with the card host.
            Plan::HideUnremembered{owner,ability}=>{
                let Some(owner)=self.node_role(cx,*owner) else{return Ok(false)};
                let Some(t)=self.comp_tpl(owner) else{return Err("hidden Character owner table missing".into())};
                if !(0..self.comp_n(t)).any(|i|self.comp_ability(t,i).alias==*ability){return Err(format!("hidden Character storage {ability} missing"));}
                let saved=self.enemy_casting_cards.remembered.get(&(owner,ability.clone())).cloned().unwrap_or_default();
                for ti in 0..self.n_squad.min(self.cards.len()) {
                    if saved.get(&ti).is_some_and(|v|*v!=0.){continue;}
                    if let Some(uid)=self.cards[ti].on_field {self.withdraw_node(uid,false,true,true);}
                    self.enemy_casting_cards.clocks.entry(ti).or_insert(crate::enemy_casting_card::CardClock{ordinary:self.cards[ti].ready_frame,written:self.cards[ti].ready_frame});
                    self.enemy_casting_cards.locks.entry(ti).or_default().push(crate::enemy_casting_card::CardLock{key:ability.clone(),source:Some(owner),end:crate::fp::Fp::from_raw(i64::MAX),frame:u32::MAX});
                }
                // Summoned Characters have their own token-card entries.
                let saved_units=self.enemy_casting_cards.remembered_units.get(&(owner,ability.clone())).cloned().unwrap_or_default();
                let tokens=self.live_ops.iter().copied().filter(|&u|self.world.alive[u as usize]&&self.world.op[u as usize].as_ref().is_some_and(|o|o.template as usize>=self.n_squad)&&!saved_units.get(&u).is_some_and(|v|*v!=0.)).collect::<Vec<_>>();
                for uid in tokens {self.withdraw_node(uid,false,true,true);}
                for token in &self.token_cards {if let Some(key)=&token.key {
                    if saved.iter().any(|(ti,value)|*value!=0.&&self.ops.get(*ti).is_some_and(|op|op.char_id==*key)){continue;}
                    self.enemy_casting_cards.token_locks.entry(key.clone()).or_default().push(crate::enemy_casting_card::CardLock{key:ability.clone(),source:Some(owner),end:crate::fp::Fp::from_raw(i64::MAX),frame:u32::MAX});
                }}
                self.casting_card_tick();Ok(true)
            },
            Plan::CopyRemembered{source,source_ability,target,target_ability,host}=>{
                let(Some(mut source),Some(target))=(self.node_role(cx,*source),self.node_role(cx,*target))else{return Ok(false)};
                if *host{let Some(h)=self.world.host[source as usize].or(self.world.unit_meta[source as usize].token_host)else{return Ok(false)};source=h;}
                let Some(values)=self.enemy_casting_cards.remembered.get(&(source,source_ability.clone())).cloned()else{return Ok(false)};
                if let Some(units)=self.enemy_casting_cards.remembered_units.get(&(source,source_ability.clone())).cloned(){self.enemy_casting_cards.remembered_units.entry((target,target_ability.clone())).or_default().extend(units);}
                self.enemy_casting_cards.remembered.entry((target,target_ability.clone())).or_default().extend(values);Ok(true)
            },
            Plan::Marker{target,key,cost}=>{
                let Some(uid)=self.node_role(cx,*target)else{return Ok(false);};
                let Some(ti)=self.world.op[uid as usize].as_ref().map(|o|o.template as usize).filter(|&i|i<self.cards.len())else{return Ok(false);};
                let key=key.clone().or_else(||cx.buff.map(|b|self.buffs.spec_of(b).key.clone())).ok_or("card marker source missing")?;
                if let Some(modifier)=self.read_native_card_cost_modifier(cx,cost){
                    let handle=self.add_native_card_cost_modifier(ti,modifier)?;
                    self.enemy_casting_cards.cost_modifiers.entry(ti).or_default().push(crate::native_card_cost::OwnedCost{key:key.clone(),source:cx.source,handle,until_spawn:false});
                }
                self.enemy_casting_cards.markers.entry(ti).or_default().insert(key);Ok(true)
            },
            Plan::PersistentLock{target,key}=>{
                let key=if key.is_empty(){cx.buff.map(|b|self.buffs.spec_of(b).key.clone()).ok_or("persistent deck source Buff missing")?}else{key.clone()};
                let Some(uid)=self.node_role(cx,*target)else{return Ok(false)};
                let Some(ti)=self.world.op[uid as usize].as_ref().map(|o|o.template as usize).filter(|&i|i<self.cards.len())else{return Ok(false)};
                let source=cx.buff.map(|b|self.buffs.insts[b as usize].owner).or(cx.source);
                self.enemy_casting_cards.clocks.entry(ti).or_insert(crate::enemy_casting_card::CardClock{ordinary:self.cards[ti].ready_frame,written:self.cards[ti].ready_frame});
                let locks=self.enemy_casting_cards.locks.entry(ti).or_default();locks.retain(|l|l.key!=key||l.source!=source);
                locks.push(crate::enemy_casting_card::CardLock{key:key.clone(),source,end:crate::fp::Fp::from_raw(i64::MAX),frame:u32::MAX});
                self.casting_card_tick();Ok(true)
            },
            Plan::RememberCard{owner,target,ability,value}=>{
                let(Some(owner),Some(target))=(self.node_role(cx,*owner),self.node_role(cx,*target))else{return Ok(false)};
                let Some(ti)=self.world.op[target as usize].as_ref().map(|o|o.template as usize)else{return Ok(false)};
                self.enemy_casting_cards.remembered_units.entry((owner,ability.clone())).or_default().insert(target,*value);
                self.enemy_casting_cards.remembered.entry((owner,ability.clone())).or_default().insert(ti,*value);Ok(true)
            },
            Plan::ReleaseRemembered{owner,ability,key}=>{
                let Some(owner)=self.node_role(cx,*owner)else{return Ok(false)};
                let Some(cards)=self.enemy_casting_cards.remembered.get(&(owner,ability.clone())).cloned()else{return Ok(false)};
                for(ti,value)in cards{if value!=0.{if let Some(locks)=self.enemy_casting_cards.locks.get_mut(&ti){locks.retain(|l|l.key!=*key);}}}
                self.casting_card_tick();Ok(true)
            },
            Plan::FinishKey{key,ignore_owner,only_owner}=>{
                let owner=self.node_role(cx,crate::nodes::Role::BuffOwner);
                let card=owner.and_then(|u|self.world.op.get(u as usize).and_then(Option::as_ref).map(|o|o.template as usize));
                if card.is_none()&&!*ignore_owner{return Ok(false);}
                if *only_owner&&card.is_none(){return Ok(true);}
                let filter=if *only_owner{card}else{None};
                self.finish_native_card_buffs_by_key(key,filter)?;
                for(&ti,locks)in &mut self.enemy_casting_cards.locks{if filter.is_none_or(|c|c==ti){locks.retain(|l|l.key!=*key);}}
                if filter.is_none(){for locks in self.enemy_casting_cards.token_locks.values_mut(){locks.retain(|l|l.key!=*key);}}
                for(&ti,markers)in &mut self.enemy_casting_cards.markers{if filter.is_none_or(|c|c==ti){markers.remove(key);}}
                for(&ti,effects)in &mut self.enemy_casting_cards.effects{if filter.is_none_or(|c|c==ti){effects.retain(|e|e.key!=*key);}}
                let mut removed=Vec::new();for(&ti,entries)in &mut self.enemy_casting_cards.cost_modifiers{if filter.is_none_or(|c|c==ti){entries.retain(|e|{if e.key==*key{removed.push((ti,e.handle));false}else{true}});}}
                for(ti,id)in removed{self.remove_native_card_cost_modifier(ti,id)?;}
                self.casting_card_tick();Ok(true)
    },
            Plan::Lock{key,duration,only_target,target,only_in_hand,manual_state}=>{
                let value=match duration{BbRef::Lit(v)=>*v,BbRef::Rt(_)=>cx.buff.and_then(|id|self.bb_get(id,*duration))}
                    .ok_or("limited card effect live duration missing")?;
                if !value.is_finite()||value<0.{return Err("limited card effect invalid duration".into());}
                if self.dt<=crate::fp::Fp::ZERO{return Err("limited card effect nonpositive tick".into());}
                let duration=crate::fp::Fp::from_f32(value);
                let ticks=crate::enemy_casting_card::limited_card_ticks(duration)?;
                let end=self.play_time+duration;
                let frame=self.frame.checked_add(ticks).ok_or("limited card effect frame overflow")?;
                let source=cx.source.or_else(||cx.buff.and_then(|id|self.buffs.insts[id as usize].source));
                let lock=crate::enemy_casting_card::CardLock{key:key.clone(),source,end,frame};
                let target_slot=if *only_target {
                    let Some(uid)=self.node_role(cx,*target)else{return Ok(false)};
                    self.world.op.get(uid as usize).and_then(Option::as_ref).map(|op|op.template as usize)
                }else{None};
                if *only_target&&target_slot.is_none(){return Ok(false);}
                for ti in 0..self.n_squad.min(self.cards.len()){
                    if *only_target&&target_slot!=Some(ti){continue;}
                    if *only_in_hand&&!self.native_card_is_in_hand(ti)?{continue;}
                    if let Some(state)=manual_state{self.native_card_change_state(ti,*state)?;}
                    self.enemy_casting_cards.clocks.entry(ti).or_insert_with(||crate::enemy_casting_card::CardClock{ordinary:self.cards[ti].ready_frame,written:self.cards[ti].ready_frame});
                    let locks=self.enemy_casting_cards.locks.entry(ti).or_default();
                    locks.retain(|l|l.key!=*key||l.source!=source);locks.push(lock.clone());
                }
                if !*only_target {
                    for card in self.token_cards.iter().filter(|c|c.cnt>0){if let Some(card)=&card.key{
                        let locks=self.enemy_casting_cards.token_locks.entry(card.clone()).or_default();
                        locks.retain(|l|l.key!=*key||l.source!=source);locks.push(lock.clone());
                    }}
                }
                self.casting_card_tick();Ok(true)
            },
            Plan::Area{buff,derived,ignore_trap,ignore_token,exclude}=>{
                let parent=cx.buff.ok_or("specified-area Buff parent missing")?;
                let source=self.buffs.insts[parent as usize].source;
                let spec=self.node_child_spec(buff,parent);
                let targets=self.live_ops.iter().copied().filter(|&uid|{
                    let u=uid as usize;if !self.world.alive[u]||self.world.op[u].is_none(){return false;}
                    let meta=&self.world.unit_meta[u];
                    let allowed=(!*ignore_trap||!meta.is_trap())&&(!*ignore_token||!meta.predefined);
                    // [STUB CreateBuffToCharacterInSpecifiedArea] The fixed
                    // declaration has no grid-column restriction: the stated
                    // field is the current map's real Character/Token set.
                    allowed&&!*exclude
                }).collect::<Vec<_>>();
                for target in targets{
                    self.rt_parent=self.rt_bb.get(&parent).cloned();
                    if let Some(child)=self.add_buff(spec,target,source){if *derived{self.derived_buffs.entry(parent).or_default().push(child);}}
                }
                Ok(true)
            },

            Plan::Respawn {
                cost,
                absolute,
                target,
                value,
                ratio,
                only_in_hand,
                key,
            } => {
                let Some(uid) = self.node_role(cx, *target) else {
                    return Ok(false);
                };
                let Some(ti) = self
                    .world
                    .op
                    .get(uid as usize)
                    .and_then(Option::as_ref)
                    .map(|o| o.template as usize)
                else {
                    return Ok(false);
                };
                if ti >= self.n_squad || ti >= self.cards.len() {
                    return Ok(false);
                };
                if *only_in_hand && !self.native_card_is_in_hand(ti)? {
                    return Ok(false);
                };
                let source = cx.buff.ok_or("CreateCardBuff source Buff missing")?;
                let key = key.clone().unwrap_or_else(|| {
                    self.buffs.specs[self.buffs.insts[source as usize].spec as usize]
                        .key
                        .clone()
                });
                if let Some(modifier)=self.read_native_card_cost_modifier(cx,cost){
                    let handle=self.add_native_card_cost_modifier(ti,modifier)?;
                    self.enemy_casting_cards.cost_modifiers.entry(ti).or_default().push(crate::native_card_cost::OwnedCost{key:key.clone(),source:cx.source,handle,until_spawn:true});
                }
                self.enemy_casting_cards
                    .effects
                    .entry(ti)
                    .or_default()
                    .push(CardEffect {
                        absolute: *absolute,
                        key,
                        value: *value,
                        ratio: *ratio,
                    });
                Ok(true)
            }
            Plan::Count {
                slot,
                card,
                only_in_hand,
            } => {
                if !self.enemy_casting_cards.legion {
                    return Ok(false);
                };
                let buff = cx
                    .buff
                    .ok_or("Legion card count needs live Buff blackboard")?;
                if self
                    .rt_bb
                    .get(&buff)
                    .is_none_or(|bb| bb.get(*slot as usize).is_none())
                {
                    return Err("Legion card count runtime storage missing".into());
                }
                // The ordinary token inventory is the available hand. The
                // optional all-cards branch also counts its deployed bodies.
                let mut count = self
                    .token_cards
                    .iter()
                    .filter(|c| c.key.as_deref() == Some(card))
                    .try_fold(0i64, |n, c| {
                        n.checked_add(c.cnt).ok_or("Legion card count overflow")
                    })?;
                count += self
                    .cards
                    .iter()
                    .enumerate()
                    .take(self.n_squad)
                    .filter(|(i, c)| {
                        self.ops[*i].char_id == *card && (!*only_in_hand || c.on_field.is_none())
                    })
                    .count() as i64;
                if !*only_in_hand {
                    count += self
                        .live_ops
                        .iter()
                        .filter(|&&u| {
                            self.world.alive[u as usize]
                                && self.world.unit_meta[u as usize].id == *card
                                && self.world.op[u as usize]
                                    .as_ref()
                                    .is_none_or(|o| o.template as usize >= self.n_squad)
                        })
                        .count() as i64;
                }
                self.bb_set(buff, *slot, count as f32);
                Ok(true)
            }
            Plan::Gold { value, fallback } => {
                if !self.enemy_casting_cards.legion {
                    return Ok(false);
                };
                let amount = match value {
                    BbRef::Lit(v) => *v,
                    BbRef::Rt(_) => cx.buff.and_then(|b| self.bb_get(b, *value)),
                }
                .map(|n| n as f64)
                .unwrap_or(*fallback as f64);
                if !amount.is_finite()
                    || amount.floor() < i64::MIN as f64
                    || amount.floor() >= i64::MAX as f64
                {
                    return Err("Legion gold amount outside int64".into());
                }
                self.enemy_casting_cards.gold = self
                    .enemy_casting_cards
                    .gold
                    .checked_add(amount.floor() as i64)
                    .ok_or("Legion gold overflow")?;
                Ok(true)
            }
            Plan::Trap { key, once } => {
                if !self.enemy_casting_cards.legion {
                    return Ok(false);
                };
                if *once && self.enemy_casting_cards.once.contains(key) {
                    return Ok(false);
                };
                // The same real-source token-card deployment host consumes
                // this inventory. Missing future native declarations remain
                // errors rather than empty deployable cards.
                if !crate::enemy_casting_tokens::has_card_source(key) {
                    return Err(format!(
                        "Legion trap {key}: real token-card deployment source unavailable"
                    ));
                }
                if let Some(card) = self.token_cards.iter_mut().find(|c| {
                    c.key.as_deref() == Some(key) && c.level.is_none() && c.skill.is_none()
                }) {
                    card.cnt = card
                        .cnt
                        .checked_add(1)
                        .ok_or("Legion trap count overflow")?;
                } else {
                    self.token_cards.push(crate::relic::TokenCard {
                        key: Some(key.clone()),
                        level: None,
                        skill: None,
                        cnt: 1,
                    });
                }
                if *once {
                    self.enemy_casting_cards.once.insert(key.clone());
                }
                Ok(true)
            }
        }
    }
    /// BaseCreateCardBuff.DoCreateCardBuff 10c5dc0: _filterIsInHand and
    /// max-stack gates, then CreateCardBuffWithBlackboard. `empty` is
    /// CreateCardBuff's _donotInheritBlackboard choice of blackboard.
    #[allow(clippy::too_many_arguments)]
    fn do_create_card_buff(&mut self,cx:&Ctx,owner:crate::buff::BuffUid,ti:usize,life:crate::native_card_misc::Life,ratio:bool,
        key:&Option<String>,only_in_hand:bool,empty:bool,max_stack:bool,stack_max:BbRef,runtime:&crate::native_card_misc::Plan)->Result<(),String>{
        if only_in_hand&&!self.native_card_is_in_hand(ti)?{return Ok(());}
        if max_stack{
            let stack_key=&self.buffs.spec_of(owner).override_key;
            if stack_key.is_empty(){return Ok(());}
            let count=self.native_card_buff_stack_count(ti,stack_key);
            let max=match stack_max{BbRef::Lit(v)=>v,BbRef::Rt(_)=>self.bb_get(owner,stack_max)}.map_or(1,crate::g3f::pc_blackboard_int);
            if count as i64>=i64::from(max){return Ok(());}
        }
        let board=if empty{Default::default()}else{self.read_native_card_buff_plan(cx,runtime)};
        self.add_native_card_buff_from_board(ti,&board,ratio,life,key.clone(),cx.source,Some(owner))?;
        Ok(())
    }
    pub(crate) fn run_casting_card_op(&mut self, cx: &Ctx, p: &Plan) -> bool {
        match self.casting_card_execute(cx, p) {
            Ok(v) => v,
            Err(why) => {
                self.refuse(
                    crate::backend::Mech::Component,
                    format!("[STUB casting card] {why}"),
                );
                false
            }
        }
    }
    /// [STUB plugin_rogue6_char_chimera] LIMITED card effects have their
    /// own end time. Preserve the ordinary redeploy timer underneath them.
    pub(crate) fn casting_card_tick(&mut self) {
        let slots=self.enemy_casting_cards.clocks.keys().copied().collect::<Vec<_>>();
        for ti in slots {
            let Some(card)=self.cards.get_mut(ti)else{self.enemy_casting_cards.clocks.remove(&ti);self.enemy_casting_cards.locks.remove(&ti);continue};
            let clock=self.enemy_casting_cards.clocks.get_mut(&ti).unwrap();
            if card.ready_frame!=clock.written{clock.ordinary=card.ready_frame;}
            let locks=self.enemy_casting_cards.locks.entry(ti).or_default();
            locks.retain(|l|self.frame<l.frame);
            if let Some(until)=locks.iter().map(|l|l.frame).max(){
                card.ready_frame=clock.ordinary.max(until);clock.written=card.ready_frame;
            }else{
                card.ready_frame=clock.ordinary;
                self.enemy_casting_cards.clocks.remove(&ti);self.enemy_casting_cards.locks.remove(&ti);
            }
        }
        self.enemy_casting_cards.token_locks.retain(|_,locks|{locks.retain(|l|self.frame<l.frame);!locks.is_empty()});
    }
    pub(crate) fn casting_card_token_locked(&self,key:&str)->bool {
        self.enemy_casting_cards.token_locks.get(key).is_some_and(|locks|locks.iter().any(|l|self.frame<l.frame))
    }
    pub(crate) fn casting_card_respawn_period(&self, ti:usize, seconds:crate::fp::Fp)->Result<crate::fp::Fp,String> {
        use crate::fp::Fp;
        let mut value=seconds;
        if let Some(effects)=self.enemy_casting_cards.effects.get(&ti) {
            // Card._UpdateCardBuff6f0c30 applies all FirstPass modifiers in
            // insertion order, then all SecondPass modifiers. Native fields
            // remain FP; no observed whole-second floor/ceil is present.
            for effect in effects.iter().filter(|e|!e.ratio) {
                let Some(modifier)=effect.value else{continue};
                if !modifier.is_finite(){return Err(format!("CreateCardBuff {} nonfinite respawn",effect.key));}
                let modifier=Fp::from_f32(modifier as f32);
                value=if effect.absolute{modifier}else{value+modifier};
            }
            for effect in effects.iter().filter(|e|e.ratio) {
                let Some(modifier)=effect.value else{continue};
                if !modifier.is_finite(){return Err(format!("CreateCardBuff {} nonfinite respawn",effect.key));}
                value=value.mul(crate::attributes::process_final_scaler(Fp::from_f32(modifier as f32)));
            }
        }
        Ok(value.max(Fp::ZERO))
    }
    pub(crate) fn casting_card_spawned(&mut self,ti:usize)->Result<(),String>{
        self.enemy_casting_cards.effects.remove(&ti);
        let mut removed=Vec::new();
        if let Some(entries)=self.enemy_casting_cards.cost_modifiers.get_mut(&ti){entries.retain(|entry|{if entry.until_spawn{removed.push(entry.handle);}!entry.until_spawn});}
        for id in removed{self.remove_native_card_cost_modifier(ti,id)?;}
        Ok(())
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        buff::{BuffSpec, SourceKind},
        data::Cell,
        event::{NullSink, Side},
        fp::Fp,
        snapshot::Direction,
    };
    fn field(legion: bool) -> Battle<NullSink> {
        let mut snap = crate::c13_tests::basic();
        if legion {
            snap.roguelike_input
                .meta
                .rest
                .insert("battleMode".into(), serde_json::json!("LEGION"));
            snap.roguelike_input
                .meta
                .rest
                .insert("legionGold".into(), serde_json::json!(7));
        }
        let mut b =
            Battle::new(crate::c10e_tests::data().unwrap(), &snap, NullSink, false).unwrap();
        b.deploy_queue.clear();
        b
    }
    fn original_kill_buff(b: &mut Battle<NullSink>, owner: u32, ratio: f64) {
        let pb = crate::prefab::get().enemy("enemy_7054_xbsmi").unwrap().comps.iter()
            .find(|c|c.class=="BuffDuringCastingFixed"&&c.path.ends_with("/SunshineFlames"))
            .unwrap().buffs["_buffs"][0].clone();
        let cb = crate::component::bind_buff(
            &pb,
            &|k| (k == "respawn_time").then_some(ratio),
            true,
            true,
        )
        .unwrap()
        .unwrap();
        let spec =
            crate::systems::components::spec_of(&cb, SourceKind::EnemyTalent, &mut b.programs);
        b.graph_ev_mask |= spec.graph.as_ref().unwrap().ev_mask();
        let sid = b.buffs.register(spec);
        b.add_buff(sid, owner, Some(owner)).unwrap();
    }
    #[test]
    // TEXT enemy_7054_xbsmi SunshineFlames.respawn_time "目标被击倒则再部署时间大幅延长": original target-killed graph changes the real card's current recycle, then next spawn consumes it.
    fn target_killed_card_buff_changes_only_the_victim_and_expires_on_next_spawn() {
        for ratio in [1.8, 1.9] {
            let mut b = field(false);
            b.ops[0].respawn_time = 70;
            b.ops[0].respawn_time_data = Some(70);
            let target = b.deploy_squad_unit(0, Cell { row: 0, col: 0 }, Direction::Right, 0);
            let mut raw = [Fp::ZERO; N_ATTR];
            raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
            let source = b.world.spawn(
                Side::Enemy,
                1,
                (Fp::from_int(2), Fp::ZERO),
                AttrSet::new(raw),
            );
            b.buffs.ensure_owner(source);
            original_kill_buff(&mut b, source, ratio);
            let other = b.cards[1].ready_frame;
            b.finish_unit(target, Some(source), "damage");
            assert_eq!(
                b.cards[0].ready_frame - b.frame,
                crate::card_respawn_timer::NativeRespawnTimer::reset(Fp::from_int(70).mul(Fp::from_f32(ratio as f32))).ready_frame(0,b.dt).unwrap()
            );
            assert_eq!(b.cards[1].ready_frame, other);
            assert_eq!(b.enemy_casting_cards.effects[&0].len(), 1);
            b.frame = b.cards[0].ready_frame;
            let next = b.deploy_squad_unit(0, Cell { row: 0, col: 0 }, Direction::Right, 0);
            assert!(!b.enemy_casting_cards.effects.contains_key(&0));
            b.finish_unit(next, None, "damage");
            assert_eq!(
                b.cards[0].ready_frame - b.frame,
                crate::card_respawn_timer::NativeRespawnTimer::reset(Fp::from_int(70)).ready_frame(0,b.dt).unwrap()
            );
        }
    }
    #[test]
    // TEXT enemy_7056_xbsmiz SunshineFlames.respawn_time "使他们下次撤退时再部署时间减少": ratio0.75 applies to the ordinary withdrawal's card timer, once.
    fn friendly_flower_ratio_reaches_the_normal_withdrawal_card_timer() {
        let mut b = field(false);
        b.ops[0].respawn_time = 81;
        b.ops[0].respawn_time_data = Some(81);
        let target = b.deploy_squad_unit(0, Cell { row: 0, col: 0 }, Direction::Right, 0);
        let p=crate::enemy_casting_card::compile("CreateCardBuff",&serde_json::json!({"_target":"TARGET","_donotInheritBlackboard":false,"_lifeType":"UNTIL_NEXT_SPAWN","_isRatio":true,"_enableMaxStackCount":false,"_filterIsInHand":false,"_useCardBuffKey":false}),&|k|(k=="respawn_time").then_some(0.75),&|_|None).unwrap();
        let sid = b.buffs.register(BuffSpec::simple(
            "flower_source",
            SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        let buff = b.add_buff(sid, target, Some(target)).unwrap();
        assert!(b.run_casting_card_op(
            &Ctx {
                buff: Some(buff),
                target: Some(target),
                ..Default::default()
            },
            &p
        ));
        b.finish_unit(target, None, "withdraw");
        assert_eq!(
            b.cards[0].ready_frame - b.frame,
            crate::card_respawn_timer::NativeRespawnTimer::reset(Fp::from_f32(60.75)).ready_frame(0,b.dt).unwrap()
        );
    }
    fn count_graph(b: &mut Battle<NullSink>, owner: u32) -> u32 {
        // Isolate the authored inventory/gold list while retaining its real
        // runtime-family scan and Buff initialization, as bind_buff does.
        let pb = crate::prefab::get().enemy("enemy_6022_m2cnt").unwrap().comps.iter()
            .find(|c|c.class=="BuffDuringCastingFixed").unwrap().buffs["_buffs"][0].clone();
        let original = crate::prefab::template_info(&pb.template).unwrap().body.as_ref().unwrap();
        let actions = original["eventToActions"]["ON_BUFF_TRIGGER"].as_array().unwrap()
            .iter().filter(|a| {
                let kind=a["$type"].as_str().unwrap();
                kind.contains("+LegionModeOnlyAssignCardCntToBB") || kind.contains("+LegionModeOnlyGainGold")
                    || (kind.contains("+CalculateBlackboardValueViaParams") && a["_outputKey"]=="double_cdsoul_cnt")
            }).cloned().collect::<Vec<_>>();
        let body=serde_json::json!({"eventToActions":{"ON_BUFF_TRIGGER":actions}});
        let graph = crate::nodes::with_rt_family(&pb, || {
            let bb=|k:&str|(k=="legion_gold_each_cdsoul").then_some(2.);
            let mut graph=crate::nodes::compile("legion_count_test",&body,&bb,&|_|None).unwrap();
            graph.rt=crate::nodes::rt_inits(&bb,&|_|false);
            graph.rt_keys=crate::nodes::rt_keys();
            graph
        });
        let mut spec = BuffSpec::simple("legion_count_test", SourceKind::EnemyTalent, None, vec![]);
        spec.graph = Some(std::sync::Arc::new(graph));
        let sid = b.buffs.register(spec);
        b.add_buff(sid, owner, Some(owner)).unwrap()
    }
    #[test]
    // TEXT LegionModeOnlyAssignCardCntToBB/LegionModeOnlyGainGold "仅军团模式": explicit Legion mode counts real cards and grants the computed gold; ordinary roguelike has neither effect.
    fn legion_condition_counts_inventory_and_updates_gold_without_touching_dp() {
        for legion in [false, true] {
            let mut b = field(legion);
            let u = b.deploy_squad_unit(0, Cell { row: 0, col: 0 }, Direction::Right, 0);
            b.token_cards.push(crate::relic::TokenCard {
                key: Some("trap_755_cdsoul".into()),
                cnt: 3,
                level: None,
                skill: None,
            });
            let id = count_graph(&mut b, u);
            let cost = b.cost;
            b.run_buff_graph(id, crate::nodes::Ev::BuffTrigger);
            assert_eq!(b.enemy_casting_cards.gold, if legion { 13 } else { 0 });
            assert_eq!(b.cost, cost);
            let slot = b.buffs.specs[b.buffs.insts[id as usize].spec as usize]
                .graph
                .as_ref()
                .unwrap()
                .rt_keys
                .iter()
                .position(|k| k == "cdsoul_cnt")
                .unwrap();
            assert_eq!(b.rt_bb[&id][slot], if legion { Some(3.) } else { None });
            let gold = crate::enemy_casting_card::compile(
                "LegionModeOnlyGainGold",
                &serde_json::json!({"_goldNum":10,"_loadFromBlackboard":false,"_goldNumKey":""}),
                &|_| None,
                &|_| None,
            )
            .unwrap();
            let cost = b.cost;
            assert_eq!(
                b.run_casting_card_op(
                    &Ctx {
                        buff: Some(id),
                        ..Default::default()
                    },
                    &gold
                ),
                legion
            );
            assert_eq!(b.enemy_casting_cards.gold, if legion { 23 } else { 0 });
            assert_eq!(b.cost, cost);
        }
    }
    #[test]
    // TEXT LegionModeOnlyGainTrap "仅军团模式获得召唤物": the same real token inventory is deployable; missing source and wrong mode do not mint placeholder cards.
    fn legion_trap_gain_uses_the_ordinary_deployable_card_inventory() {
        for legion in [false, true] {
            let mut b = field(legion);
            b.token_cards.clear();
            let p=crate::enemy_casting_card::compile("LegionModeOnlyGainTrap",&serde_json::json!({"_gainToCardType":"USING","_onlyUseOnce":false,"_tokenKey":"trap_755_cdsoul","_releaseDiscardBeforeFind":false,"_extraCheckOnlyUseOnceList":false}),&|_|None,&|_|None).unwrap();
            assert_eq!(b.run_casting_card_op(&Ctx::default(), &p), legion);
            if legion {
                b.level.tiles[0].buildable = 1;
                b.level.tiles[0].advanced_buildable_mask = 1;
                b.cost = 50;
                b.deploy_queue.push_back(crate::snapshot::DeployOrder {
                    tick: 0,
                    char_id: "trap_755_cdsoul".into(),
                    row: 0,
                    col: 0,
                    direction: Direction::Right,
                });
                b.phase_player_input();
                let uid = b.op_at_cell[0].expect("ordinary real card deployment");
                assert_eq!(b.world.unit_meta[uid as usize].native_kind, "Trap");
                assert_eq!(b.token_cards[0].cnt, 0);
            } else {
                assert!(b.token_cards.is_empty())
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod resonance_tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        data::Cell,
        event::{NullSink, Side},
        fp::Fp,
        snapshot::Direction,
        world::EnemyComp,
    };
    #[test]
    // TEXT trap_755_cdsoul/m2cnt_to_token "在场时使织郁伯爵攻击力上升，被击倒时使织郁伯爵受到20000点真实伤害": the real gained Trap receives the original GlobalAura on ordinary spawn and kills its exact derived ATK UID on death.
    fn original_resonance_trap_deploys_with_real_stats_and_boss_aura_lifecycle() {
        let mut snapshot = crate::c13_tests::basic();
        snapshot
            .roguelike_input
            .meta
            .rest
            .insert("battleMode".into(), serde_json::json!("LEGION"));
        snapshot
            .roguelike_input
            .meta
            .rest
            .insert("legionGold".into(), serde_json::json!(7));
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &snapshot,
            NullSink,
            false,
        )
        .unwrap();
        b.deploy_queue.clear();
        b.token_cards.clear();
        let cp = crate::enemy_casting_tokens::compile(
            &crate::c10e_tests::data().unwrap(),
            &b.level,
            "trap_755_cdsoul",
        )
        .unwrap();
        assert!(cp.food.is_none());
        assert_eq!(cp.template.max_hp, Fp::from_int(13500));
        assert_eq!(cp.template.def, Fp::from_int(300));
        assert_eq!(cp.template.res, Fp::from_int(40));
        assert_eq!(cp.template.cost, 5);
        assert_eq!(cp.profile.side, Side::Enemy);
        let mut t = b.level.enemies[0].clone();
        t.prefab = "enemy_6022_m2cnt".into();
        t.skills.clear();
        t.skills_raw.clear();
        t.talent_bb = vec![
            ("2.atk".into(), 0.25, None),
            ("2.pure_damage".into(), 20000., None),
            ("1.token_key".into(), 0., Some("trap_755_cdsoul".into())),
        ];
        t.comp = crate::component::compile(&t, &|_| false);
        assert!(
            !t.comp
                .refused
                .iter()
                .any(|r| r.contains("GlobalAuraAbility")),
            "{:?}",
            t.comp.refused
        );
        assert!(
            t.comp
                .abilities
                .iter()
                .any(|a| matches!(a.kind, crate::component::CKind::Aura { .. })),
            "real original GlobalAura must compile"
        );
        // This module fixture isolates the actual aura member; the parent
        // enemy skill's damage/channel members have their own casting TEXT.
        t.comp.abilities.retain(|a| a.class == "GlobalAuraAbility");
        t.comp.refused.clear();
        b.level.enemies[0] = t;
        b.register_comp_specs();
        b.graph_ev_mask = b
            .buffs
            .specs
            .iter()
            .filter_map(|s| s.graph.as_ref())
            .fold(0, |a, g| a | g.ev_mask());
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(100000);
        raw[Attr::Atk.idx()] = Fp::from_int(100);
        raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
        raw[Attr::BaseAttackTime.idx()] = Fp::from_int(2);
        let boss = b.world.spawn(
            Side::Enemy,
            0,
            (Fp::from_int(4), Fp::ZERO),
            AttrSet::new(raw),
        );
        b.buffs.ensure_owner(boss);
        b.world.enemy[boss as usize] = Some(EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 0,
            range_radius: Fp::ONE,
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.live_enemies.push(boss);
        b.comp_on_spawn(boss);
        let before = b.node_refusal_epoch;
        let gain=crate::enemy_casting_card::compile("LegionModeOnlyGainTrap",&serde_json::json!({"_gainToCardType":"USING","_onlyUseOnce":false,"_tokenKey":"","_releaseDiscardBeforeFind":false,"_extraCheckOnlyUseOnceList":false}),&|_|None,&|k|(k=="token_key").then(||"trap_755_cdsoul".into())).unwrap();
        assert!(b.run_casting_card_op(&Ctx::default(), &gain));
        b.level.tiles[0].buildable = 1;
        b.level.tiles[0].advanced_buildable_mask = 1;
        b.cost = 50;
        b.deploy_queue.push_back(crate::snapshot::DeployOrder {
            tick: 0,
            char_id: "trap_755_cdsoul".into(),
            row: 0,
            col: 0,
            direction: Direction::Right,
        });
        b.phase_player_input();
        let trap = b.op_at_cell[0].unwrap();
        assert_eq!(b.world.hp[trap as usize], Fp::from_int(13500));
        assert_eq!(b.world.side[trap as usize], Side::Enemy);
        assert_eq!(b.world.unit_meta[trap as usize].native_kind, "Trap");
        assert_ne!(
            b.world.abnormal[trap as usize] & crate::buff::ABN_TARGET_FREE,
            0
        );
        b.comp_update(boss);
        assert!(
            (b.world.stats[boss as usize].atk - Fp::from_int(125)).abs() < Fp::from_data(0.0001)
        );
        let hp = b.world.hp[boss as usize];
        b.finish_unit(trap, None, "damage");
        b.flush_finished_buffs_native(trap);
        b.flush_finished_buffs_native(boss);
        assert_eq!(hp - b.world.hp[boss as usize], Fp::from_int(20000));
        assert!(
            (b.world.stats[boss as usize].atk - Fp::from_int(100)).abs() < Fp::from_data(0.0001)
        );
        assert_eq!(b.node_refusal_epoch, before, "{:?}", b.refused);
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod limited_tests {
    use super::*;
    use crate::{buff::{BuffSpec,SourceKind},event::NullSink,fp::Fp,data::Cell,snapshot::Direction};
    fn field()->Battle<NullSink>{
        let mut b=Battle::new(crate::c10e_tests::data().unwrap(),&crate::c13_tests::basic(),NullSink,false).unwrap();
        b.deploy_queue.clear();b
    }
    fn original(kind:&str)->serde_json::Value{
        crate::prefab::template_info("enemy_shchmr_reborn").unwrap().body.as_ref().unwrap()["eventToActions"]["ON_BUFF_START"]
            .as_array().unwrap().iter().find(|a|a["$type"].as_str().unwrap().contains(&format!("+{kind},"))).unwrap().clone()
    }
    fn parent(b:&mut Battle<NullSink>,owner:u32)->u32{
        let spec=b.buffs.register(BuffSpec::simple("chimera_text_source",SourceKind::EnemyTalent,None,vec![]));
        b.add_buff(spec,owner,Some(owner)).unwrap()
    }
    fn card_node(kind:&str)->Plan{
        crate::enemy_casting_card::compile(kind,&original(kind),&|k|(k=="duration").then_some(90.),&|_|None).unwrap()
    }
    #[test]
    // TEXT enemy_2150_shchmr reborn.duration_card "长时间封锁待部署区单位": actual LIMITED plugin locks real off-field cards for90s, includes recycling cards and token inventory, and leaves deployed cards alone.
    fn limited_plugin_blocks_real_hand_until_its_own_deadline() {
        let mut b=field();let on_field=b.deploy_squad_unit(0,Cell{row:0,col:0},Direction::Right,0);
        let source=parent(&mut b,on_field);b.cards[1].ready_frame=100;
        b.token_cards.push(crate::relic::TokenCard{key:Some("trap_176_frutwn".into()),cnt:1,level:None,skill:None});
        let p=card_node("CreateCardBuffToAllCardWithEffect");
        assert!(b.run_casting_card_op(&Ctx{buff:Some(source),source:Some(on_field),target:Some(on_field),..Default::default()},&p));
        assert_eq!(b.cards[0].ready_frame,0);
        let deadline=b.frame+crate::systems::deploy::respawn_ticks(90);
        assert_eq!(crate::enemy_casting_card::limited_card_ticks(Fp::from_data(0.1)).unwrap(),4,"fractional source duration must not be rounded to whole seconds");
        assert_eq!(b.cards[1].ready_frame,deadline);assert!(b.casting_card_token_locked("trap_176_frutwn"));
        let cell=Cell{row:1,col:1};let idx=(cell.row*b.level.width+cell.col)as usize;
        b.level.tiles[idx].buildable=1;b.level.tiles[idx].advanced_buildable_mask=1;b.level.tiles[idx].height_type=0;b.cost=999;
        b.deploy_queue.push_back(crate::snapshot::DeployOrder{tick:0,char_id:b.ops[2].char_id.clone(),row:cell.row,col:cell.col,direction:Direction::Right});
        // Battle play time has already rounded to90 here; the native card
        // timer still has one decrement left, so ordinary input must wait.
        b.play_time=Fp::from_int(90);b.frame=deadline-1;b.phase_player_input();
        assert_eq!(b.cards[1].ready_frame,deadline);assert!(b.cards[2].on_field.is_none());assert!(b.op_at_cell[idx].is_none());
        b.frame=deadline;b.phase_player_input();assert!(b.cards[2].on_field.is_some());assert!(b.op_at_cell[idx].is_some());
        assert_eq!(b.cards[1].ready_frame,100);assert!(!b.casting_card_token_locked("trap_176_frutwn"));
        assert!(b.enemy_casting_cards.effects.is_empty(),"LIMITED lock must not become an UNTIL_NEXT_SPAWN respawn ratio");
    }
    #[test]
    // TEXT FinishCardBuffsByKey enemy_shchmr_card_ice "封锁": key cleanup restores the underlying ordinary respawn deadline and preserves every differently keyed card effect.
    fn finishing_the_original_key_restores_ordinary_countdown_only_for_that_key() {
        let mut b=field();let owner=b.deploy_squad_unit(0,Cell{row:0,col:0},Direction::Right,0);let source=parent(&mut b,owner);
        b.cards[1].ready_frame=200;
        let cx=Ctx{buff:Some(source),source:Some(owner),target:Some(owner),..Default::default()};
        assert!(b.run_casting_card_op(&cx,&card_node("CreateCardBuffToAllCardWithEffect")));
        // A normal card recycle between card-effect ticks supplies its own
        // independent deadline, which removing the lock must retain.
        b.cards[1].ready_frame=250;b.casting_card_tick();
        b.enemy_casting_cards.effects.insert(1,vec![CardEffect{absolute:false,key:"other_respawn_effect".into(),value:Some(1.8),ratio:true}]);
        assert!(b.run_casting_card_op(&cx,&card_node("FinishCardBuffsByKey")));
        assert_eq!(b.cards[1].ready_frame,250);assert_eq!(b.enemy_casting_cards.effects[&1][0].key,"other_respawn_effect");
        assert!(b.enemy_casting_cards.locks.is_empty());
    }
    #[test]
    // TEXT CreateBuffToCharacterInSpecifiedArea enemy_shchmr_reborn_card "被选中目标离场": original field marker reaches real Characters/Tokens excluding Traps; normal owner-finish locks only that unit's card for the retained90s.
    fn field_marker_uses_actual_unit_categories_and_owner_finish_card_callback() {
        let mut b=field();let target=b.deploy_squad_unit(0,Cell{row:0,col:0},Direction::Right,0);
        let trap=b.deploy_squad_unit(1,Cell{row:0,col:1},Direction::Right,0);
        let token=b.deploy_squad_unit(2,Cell{row:0,col:2},Direction::Right,0);
        b.world.unit_meta[trap as usize].native_kind="Trap".into();b.world.unit_meta[trap as usize].predefined=true;
        b.world.unit_meta[token as usize].native_kind="Token".into();b.world.unit_meta[token as usize].predefined=true;
        let source=parent(&mut b,target);
        let p=card_node("CreateBuffToCharacterInSpecifiedArea");
        assert!(b.run_casting_card_op(&Ctx{buff:Some(source),source:Some(target),target:Some(target),..Default::default()},&p));
        assert!(b.buffs.contains_enabled(target,"enemy_shchmr_reborn_card",None));
        assert!(b.buffs.contains_enabled(token,"enemy_shchmr_reborn_card",None));
        assert!(!b.buffs.contains_enabled(trap,"enemy_shchmr_reborn_card",None));
        for kind in ["MapDependentTrap","BossHudTrap"] {
            b.world.unit_meta[trap as usize].native_kind=kind;
            assert!(b.run_casting_card_op(&Ctx{buff:Some(source),source:Some(target),target:Some(target),..Default::default()},&p));
            assert!(!b.buffs.contains_enabled(trap,"enemy_shchmr_reborn_card",None),"{kind} must obey the Trap exclusion");
        }

        let marker=b.buffs.by_owner[target as usize].iter().copied().find(|&id|b.buffs.spec_of(id).key=="enemy_shchmr_reborn_card").unwrap();
        let graph=b.buffs.spec_of(marker).graph.as_ref().unwrap();
        assert!(graph.ops(crate::nodes::Ev::OwnerFinish).unwrap().iter().any(|op|matches!(op,crate::nodes::Op::CastingCard(p) if matches!(p.as_ref(),Plan::Lock{duration:BbRef::Lit(Some(v)),..} if *v==90.))),"{:?}",graph);
        let other=b.cards[1].ready_frame;
        b.finish_unit(target,None,"withdraw");b.phase_player_input();
        assert!(b.cards[0].ready_frame>=b.frame+crate::systems::deploy::respawn_ticks(90),"ready={} expected={} locks={:?} clocks={:?} refused={:?}",b.cards[0].ready_frame,b.frame+crate::systems::deploy::respawn_ticks(90),b.enemy_casting_cards.locks,b.enemy_casting_cards.clocks,b.refused);
        assert_eq!(b.cards[1].ready_frame,other);
        assert_eq!(b.enemy_casting_cards.locks[&0][0].key,"enemy_shchmr_card_ice");
    }
}
