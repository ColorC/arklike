//! [STUB CastSkill/ThreePartChannelingAnimation] Literal skill effects use
//! ordinary Buff, SP, damage and attack timers; channel artwork is cosmetic.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,event::Sink,fp::Fp,prefab_other_ak::{Kind,Plan},world::{Uid,OpHit}};
use std::{collections::BTreeMap,sync::Arc};
#[derive(Default)]pub(crate) struct Runtime {states:BTreeMap<Uid,State>,uses:BTreeMap<Uid,u32>,mass_seen:BTreeMap<Uid,(i64,Vec<(Option<Uid>,String)>)>}
struct State {holder:u32,next:Fp,held:Vec<u32>}
impl<S:Sink> Battle<S> {
    fn mass_sources(&self,t:Uid)->Vec<(Option<Uid>,String)> {
        let mut sources=Vec::new();
        for (&o,s) in &self.other_ak_runtime.states {
            if self.world.alive[o as usize]&&!self.buffs.insts[s.holder as usize].finished&&self.target_side_matches(o,t,2)&&self.other_ak_plan(o).is_some_and(|p|p.weight) {
                sources.push((Some(o),self.buffs.spec_of(s.holder).key.clone()));
            }
        }
        sources.extend(self.aura_mass_sources(t).into_iter().map(|o|(Some(o),"aura_mass_loss".into())));
        sources.extend(self.small_a_weightless_sources(t).into_iter().map(|o|(Some(o),"talent_weightless".into())));
        for &id in self.buffs.by_owner.get(t as usize).into_iter().flatten() {
            let b=self.buffs.insts[id as usize];let s=self.buffs.spec_of(id);
            if b.enabled&&!b.finished&&(s.key=="mass_loss"||s.key.contains("lighter")) {sources.push((b.source,s.key.clone()));}
        }
        sources.sort();sources.dedup();sources
    }
    /// [STUB GlobalAuraAbility/mass_loss] Observe effective mass through the
    /// same accessor used by displacement/targeting. No LEVITATE is added.
    pub(crate) fn track_mass_changes(&mut self) {
        if !S::ENABLED{return;}
        for t in self.live_hostiles() {
            if !self.world.alive[t as usize]{continue;}
            let mass=self.effective_enemy_mass(t);let sources=self.mass_sources(t);
            let base=self.world.enemy[t as usize].map(|e|self.level.enemies[e.template as usize].mass_level).unwrap_or(mass);
            let (before,old)=self.other_ak_runtime.mass_seen.insert(t,(mass,sources.clone())).unwrap_or((base,Vec::new()));
            if mass==before&&sources==old{continue;}
            let source=sources.iter().chain(old.iter()).find_map(|(o,_)|*o).map(|o|self.world.uref(o));
            let dst=self.world.uref(t);
            let reason=if old.is_empty(){"apply"}else if sources.is_empty(){"end"}else{"change"};
            self.emit(crate::event::Kind::MassChange,source,Some(dst),||crate::event::Payload::Raw{
                logic:serde_json::json!({"reason":reason,"effect":"mass_loss","sources":sources.iter().map(|(o,k)|serde_json::json!({"uid":o,"effect":k})).collect::<Vec<_>>(),"previous_sources":old.iter().map(|(o,k)|serde_json::json!({"uid":o,"effect":k})).collect::<Vec<_>>(),"levitate":false}).as_object().unwrap().clone(),
                pre:serde_json::json!({"mass":before}).as_object().unwrap().clone(),post:serde_json::json!({"mass":mass}).as_object().unwrap().clone()
            });
        }
    }
    /// [STUB GlobalAuraAbility/mass_loss] Read the status producers directly:
    /// "失重" still exists at weight zero, and ordinary MASS_LEVEL modifiers
    /// do not grant the status. Relic entry/exit listeners use this same query.
    pub(crate) fn enemy_mass_loss(&self,t:Uid)->bool {
        self.other_ak_runtime.states.iter().any(|(&o,s)|self.world.alive[o as usize]&&!self.buffs.insts[s.holder as usize].finished&&self.target_side_matches(o,t,2)&&self.other_ak_plan(o).is_some_and(|p|p.weight))
            ||self.aura_mass_loss(t)||self.small_a_weightless(t)||self.buffs.contains_enabled(t,"mass_loss",None)
    }
    /// [STUB GlobalAuraAbility/mass_loss] The table's mass_loss Buff subtracts
    /// one mass level globally, including enemies entering after skill start.
    /// Concurrent copies use the strongest identical aura (ordinary Buff key).
    pub fn effective_enemy_mass(&self,t:Uid)->i64 {
        // [STUB AttributeType.MASS_LEVEL] Every weight query reads the same
        // ordinary raw/table + Buff modifier chain, including removal and mode exit.
        let base=self.world.attrs[t as usize].get(Attr::MassLevel).to_f64().round() as i64;
        let loss=self.enemy_mass_loss(t);
        (base-if loss{1}else{0}+self.relic_mass_delta(t,loss)+self.remaining_mass_delta(t)+self.mode54_mass_delta(t)).max(0)
    }
    fn other_ak_plan(&self,o:Uid)->Option<Arc<Plan>>{let op=self.world.op.get(o as usize)?.as_ref()?;self.ops[op.template as usize].skill.as_ref()?.prefab.as_ref()?.other_ak.clone()}
    pub(crate) fn cast_other_ak(&mut self,o:Uid,spec:u32)->bool {
        let Some(p)=self.other_ak_plan(o)else{return false;};
        let Some(b)=self.add_buff(spec,o,Some(o))else{return true;};
        let mut st=self.skill_state(o).unwrap();st.active=Some(b);self.set_skill_state(o,st);
        self.skill_active_since.insert(o,self.frame);
        let n=self.other_ak_runtime.uses.entry(o).or_default();*n+=1;let n=*n;
        let mut mods=p.mods.clone();
        if p.kind==Kind::RepeatedUse {
            let prefix=if n==1{"amgoat_s_1[a]"}else{"amgoat_s_1[b]"};
            mods.push((Attr::AttackSpeed,FormulaItem::Addition,p.v(&format!("{prefix}.attack_speed"))));
            if n>1 {mods.push((Attr::Atk,FormulaItem::Multiplier,p.v("amgoat_s_1[b].atk")));}
        }
        let mut held=vec![];
        if !mods.is_empty(){if let Some(b)=self.literal_cc_modifier(o,o,"literal_other_ak_self",None,mods){held.push(b);}}
        self.other_ak_runtime.states.insert(o,State{holder:b,next:self.play_time+Fp::ONE,held});
        if let Some(mode)=self.world.op[o as usize].as_ref().and_then(|c|self.ops[c.template as usize].skill_switch.as_ref()).map(|p|p.0){self.comp_switch_mode(o,mode,"literal_skill_start");}
        self.rebuild_range(o);
        if let Some(s)=p.support.as_ref(){self.other_support_cast(o,s);}
        if let Some(s)=p.special.as_ref(){
            if s.early_finish.is_some() { self.attach_skill_buffs(o); }
            self.other_special_cast(o,s);
        }
        if let Some(s)=p.moves.as_ref(){self.ak_move_cast(o,s);}
        if let Some(s)=p.modes.as_ref(){self.other_modes_cast(o,s,n);}
        if let Some(s)=p.social.as_ref(){self.social_cast(o,s);}
        if let Some(s)=p.tokens.as_ref(){self.ak_tokens_cast(o,s);}
        true
    }
    pub(crate) fn finish_other_ak(&mut self,o:Uid,why:&str) {
        let Some(s)=self.other_ak_runtime.states.remove(&o)else{return;};
        self.other_support_finish(o);
        self.other_modes_finish(o,why);self.social_finish(o);
        if let Some(p)=self.other_ak_plan(o).and_then(|p|p.tokens.clone()){self.ak_tokens_finish(o,&p,why);}
        if let Some(p)=self.other_ak_plan(o).and_then(|p|p.moves.clone()){self.ak_move_finish(o,&p,why);}
        if let Some(p)=self.other_ak_plan(o).and_then(|p|p.special.clone()){self.other_special_finish(o,&p,why);}
        for b in s.held {if !self.buffs.insts[b as usize].finished {self.remove_buff(b,"literal_other_ak_end");}}
        // [STUB UnitMode] Delegated aura modes restore once from the ordinary
        // skill-state callback, retaining their typed attack host's clock.
        if self.world.alive[o as usize] && !self.mode_aura_owns_mode(o) {
            if let Some(mode)=self.world.comp[o as usize].as_ref().and_then(|s|s.default_mode){self.comp_switch_mode(o,mode,"literal_skill_end");}
        }
        if why=="time_up"&&self.other_ak_plan(o).is_some_and(|p|p.kind==Kind::Retreat)&&self.world.alive[o as usize]{self.withdraw_node(o,true,true,true);}
    }
    pub(crate) fn tick_other_ak(&mut self) {
        let owners:Vec<_>=self.other_ak_runtime.states.keys().copied().collect();
        for o in owners {
            let Some(p)=self.other_ak_plan(o)else{continue;};
            let b=self.other_ak_runtime.states[&o].holder;
            if !self.world.alive[o as usize]||self.buffs.insts[b as usize].finished{self.finish_other_ak(o,"owner_dead");continue;}
            if let Some(s)=p.support.as_ref(){self.other_support_tick(o,s);}
            if let Some(s)=p.special.as_ref(){self.other_special_tick(o,s);}
            if let Some(s)=p.moves.as_ref(){self.ak_move_tick(o,s);}
            if p.kind==Kind::RandomDrain && self.play_time>=self.other_ak_runtime.states[&o].next {
                self.other_ak_runtime.states.get_mut(&o).unwrap().next+=Fp::ONE;
                self.active_attack_hp_loss(o,self.world.stats[o as usize].max_hp.mul(p.v("hp_ratio")));
            }
        }
    }
    pub(crate) fn other_ak_attack(&mut self,o:Uid)->bool {
        let Some(p)=self.other_ak_plan(o)else{return false;};
        if self.other_modes_idle_attack(o){return true;}
        if !self.other_ak_runtime.states.contains_key(&o){return p.kind==Kind::IdleCaster;}
        if !self.entity_after_fsm(o){return true;}
        if let Some(s)=p.support.as_ref(){if self.other_support_attack(o,s){return true;}}
        if let Some(s)=p.special.as_ref(){return self.other_special_attack(o,s);}
        if let Some(s)=p.moves.as_ref(){return self.ak_move_attack(o,s);}
        if let Some(s)=p.modes.as_ref(){return self.other_modes_attack(o,s);}
        if let Some(s)=p.social.as_ref(){return self.social_attack(o,s);}
        if !self.normal_attack_ready(o,false,false){return true;}
        let mut ts=self.select_operator_targets(o,usize::MAX);
        if ts.is_empty(){return true;}
        let mut targets=vec![];
        if p.kind==Kind::RandomDrain {
            // Each burst packet samples its recipient below, once per shot.
        }else if p.random {
            for _ in 0..p.attack.max_target {if ts.is_empty(){break;}self.rng_rolls+=1;let i=((self.rng.next_f64()*ts.len() as f64).floor() as usize) as usize;targets.push(ts.remove(i));}
        }else{ts.truncate(p.attack.max_target as usize);targets=ts;}
        let u=o as usize;let dtype=p.attack.dtype.unwrap_or(self.world.attack[u].unwrap().damage_type);
        self.world.op_cast[u]=None;self.world.op_state[u]=crate::systems::combat::OP_IDLE;
        self.world.attack[u].as_mut().unwrap().timer.next();
        if p.kind==Kind::RandomDrain {
            let ts=self.select_operator_targets(o,usize::MAX);
            for _ in 0..p.attack.times {if ts.is_empty(){break;}self.rng_rolls+=1;let t=ts[(self.rng.next_f64()*ts.len() as f64).floor() as usize as usize];self.active_attack_deliver(o,t,1,p.attack.scale,dtype,true);}
        }else{
            for t in targets {
                let hit=if p.splash {self.live_hostiles().iter().copied().filter(|&e|self.world.alive[e as usize]&&self.target_side_matches(o,e,2)&&crate::route::distance(self.world.pos[t as usize],self.world.pos[e as usize])<=Fp::ONE).collect()}else{vec![t]};
                self.op_deliver(o,OpHit {recover_sp:true,selector:None,replacement_targets:None,input_target:t,targets:hit,times:p.attack.times,scale:p.attack.scale,dtype,healer:false,cc:vec![],proj:None,reselect:None,area:None});
            }
        }
        if p.kind==Kind::Next {let b=self.other_ak_runtime.states[&o].holder;self.remove_buff(b,"consumed");}
        true
    }
}
