//! Ordinary enemy slot gameplay clocks. No renderer, animator, effect or
//! resource objects. Event progress is only the authored OnAttack time.
use crate::{battle::Battle, enemy_slot_clock::{self as native,Clock,Values},
    enemy_sm::{Slot,ATTACK,COMBAT}, event::Sink, fp::Fp, world::{PeriodicTimer,Uid}};
use std::collections::BTreeMap;

#[derive(Clone,Debug)]
struct Attached {clock:Clock,timer:PeriodicTimer}
#[derive(Clone,Debug,Default)]
struct Owner {slots:[Option<String>;2],abilities:BTreeMap<String,Attached>,error:Option<String>}
#[derive(Clone,Copy,Debug)]
enum Phase {Pre(u32),Post(u32)}
#[derive(Clone,Debug)]
struct Cast {
    reference:String,clock:Clock,phase:Phase,start:Fp,duration:Fp,
    event_position:f32,event_speed:f32,event_received:bool,
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{battle::BattleOpts,event::NullSink};

    #[test]
    fn r1_nonanimated_real_receivers_do_not_require_animation_records() {
        let data=crate::c10e_tests::data().expect("gamedata");
        let mut snap=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_3-4","rogue_3");
        snap.squad=vec![crate::c10o_tests::top(data,"char_219_meteo",1)];
        let setup=Battle::new_with(data,&snap,NullSink,false,BattleOpts::default()).unwrap();
        snap.deploy_script=crate::sweep::auto_deploy(&setup.level,&setup.ops);
        let mut b=Battle::new_with(data,&snap,NullSink,false,BattleOpts::default()).unwrap();
        b.run().unwrap();
        assert!(b.world.enemy.iter().flatten().any(|e| b.level.enemies[e.template as usize].prefab=="enemy_1164_bmbmot"));
        assert!(!b.refused.iter().any(|(m,_)|*m==crate::backend::Mech::EnemyHitTiming),"{:?}",b.refused);
    }

    #[test]
    fn native_slot_dead_target_finishes_before_clip_and_releases_attack_state() {
        let data=crate::c10e_tests::data().expect("gamedata");
        let mut snap=crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_4-3","rogue_1");
        snap.squad=vec![crate::c10o_tests::top(data,"char_219_meteo",1)];
        let setup=Battle::new_with(data,&snap,NullSink,false,BattleOpts::default()).unwrap();
        snap.deploy_script=crate::sweep::auto_deploy(&setup.level,&setup.ops);
        let mut b=Battle::new_with(data,&snap,NullSink,false,BattleOpts::default()).unwrap();
        let uid=loop {
            b.tick();
            if let Some(uid)=b.enemy_slot_clock_runtime.casts.keys().copied().find(|u|b.world.esm[*u as usize].pending.is_some()) {break uid;}
            assert!(b.frame<6000&&b.outcome.is_none(),"real native slot must start");
        };
        let pending=b.world.esm[uid as usize].pending.as_mut().unwrap();
        pending.reselect=false;
        let target=pending.target;
        b.world.alive[target as usize]=false;
        let start=b.frame;
        assert!(b.world.esm[uid as usize].cast_left>Fp::ZERO);
        while b.world.esm[uid as usize].casting!=0 {
            b.tick();
            assert!(b.frame-start<53,"invalid target must end at PRE, before the 53-frame clip");
        }
        assert_eq!(b.world.esm[uid as usize].cast_left,Fp::ZERO);
        assert!(b.world.esm[uid as usize].native_coroutine_id.is_none());
        b.tick();
        assert_eq!(b.world.esm[uid as usize].state,crate::enemy_sm::MOVE);
    }
}
#[derive(Clone,Debug,Default)]
pub(crate) struct Runtime {owners:BTreeMap<Uid,Owner>,casts:BTreeMap<Uid,Cast>}

fn frames(time:Fp,delta:Fp)->u32 {
    crate::g3f::round_fp_to_i32(time.div(delta)).max(1) as u32
}

impl<S:Sink> Battle<S> {
    fn enemy_slot_key(&self,slot:&Slot)->Result<String,String> {
        // UnitMode references also name non-animated Empty/Instant/Group
        // abilities. Their class comes from the actual prefab receiver;
        // absence from an animation input table is not a missing ability.
        Ok(format!("{}#{}",slot.path,slot.class))
    }
    fn slot_clock_values(&self,uid:Uid,clock:Clock)->Result<Values,String> {
        let attack=self.world.attack[uid as usize].as_ref().ok_or("owner attackTime source missing")?.timer.period;
        let (slow,anim)=if clock.affected() {(self.entity_slow_down(uid)?,self.entity_anim_slow_down(uid)?)}else{(Fp::ONE,Fp::ONE)};
        clock.values(attack,slow,anim)
    }

    /// Run at actual UnitMode activation, including first spawn and reattach.
    /// One dictionary entry per actual Ability, even for two slot references.
    pub(crate) fn enemy_slot_attach(&mut self,uid:Uid)->Result<(),String> {
        if self.world.enemy[uid as usize].is_none(){return Ok(());}
        self.enemy_slot_clock_runtime.casts.remove(&uid);
        self.enemy_slot_clock_runtime.owners.remove(&uid);
        let slots=[self.sm_cast_slot(uid,false).cloned(),self.sm_cast_slot(uid,true).cloned()];
        let mut owner=Owner::default();
        for (i,slot) in slots.into_iter().enumerate() {
            let Some(slot)=slot else{continue;};
            // The concrete component/group driver owns its attachment clock.
            if self.sm_component_owns_slot(uid,&slot.path){continue;}
            let Some(clock)=self.enemy_slot_resolve_clock(uid,&slot)? else{continue;};
            let key=self.enemy_slot_key(&slot)?;
            owner.slots[i]=Some(key.clone());
            if owner.abilities.contains_key(&key){continue;}
            let v=match self.slot_clock_values(uid,clock){Ok(v)=>v,Err(e)=>{owner.error=Some(e);break;}};
            let mut timer=PeriodicTimer::new_ready(v.cooldown);
            // Ability.DoAttach -> virtual Reset(waitFirstPeriod=false), then
            // Abstract.DoAttach.ResetButKeepPastTime with the same cooldown.
            timer.reset_period(v.cooldown,false);timer.reset_keep_past(v.cooldown);
            owner.abilities.insert(key,Attached{clock,timer});
        }
        let error=owner.error.clone();
        self.enemy_slot_clock_runtime.owners.insert(uid,owner);
        self.enemy_slot_project(uid);
        error.map_or(Ok(()),Err)
    }
    fn enemy_slot_project(&mut self,uid:Uid) {
        let Some(owner)=self.enemy_slot_clock_runtime.owners.get(&uid)else{return;};
        for i in 0..2 {
            let Some(t)=owner.slots[i].as_ref().and_then(|r|owner.abilities.get(r)).map(|a|a.timer)else{continue;};
            if i==1 {self.world.esm[uid as usize].combat_cd=t.remaining;}
            else if let Some(a)=self.world.attack[uid as usize].as_mut(){a.timer.remaining=t.remaining;}
        }
    }
    pub(crate) fn enemy_slot_ready(&self,uid:Uid,combat:bool)->Option<bool> {
        let o=self.enemy_slot_clock_runtime.owners.get(&uid)?;
        if o.error.is_some(){return Some(false);}
        let a=o.abilities.get(o.slots[usize::from(combat)].as_ref()?)?;
        Some(a.timer.is_ready())
    }
    pub(crate) fn enemy_slot_period(&self,uid:Uid,combat:bool)->Result<Fp,String> {
        if let Some(o)=self.enemy_slot_clock_runtime.owners.get(&uid) {
            if let Some(e)=&o.error{return Err(e.clone());}
            if let Some(a)=o.slots[usize::from(combat)].as_ref().and_then(|r|o.abilities.get(r)) {
                // A6 g9d: `_timeMode` 1 and 2 own their timer period.
                if a.clock.own_period(){return Ok(a.timer.period);}
            }
        }
        self.world.attack[uid as usize].as_ref().map(|a|a.timer.period).ok_or("owner attackTime source missing".into())
    }
    pub(crate) fn enemy_slot_resolve_clock(&self,uid:Uid,slot:&Slot)->Result<Option<Clock>,String> {
        let mode=self.world.comp[uid as usize].as_ref().filter(|s|s.mode_known&&s.mode_present)
            .map(|s|s.mode as usize).ok_or("actual enemy mode source absent")?;
        native::for_slot(&slot.path,slot.class,mode)
    }
    pub(crate) fn enemy_slot_times(&self,uid:Uid,slot:&Slot,first:bool)->Result<(Fp,Fp),String> {
        if let Some(clock)=self.enemy_slot_resolve_clock(uid,slot)? {
            // The attached input is captured at activation, never looked up
            // again from a later current mode or a path-name convention.
            let key=self.enemy_slot_key(slot)?;
            let c=self.enemy_slot_clock_runtime.owners.get(&uid)
                .and_then(|o|o.abilities.get(&key)).ok_or("actual attached gameplay clock absent")?.clock;
            if c!=clock{return Err("actual attached clock differs from selected receiver".into());}
            let v=self.slot_clock_values(uid,c)?;return Ok((v.duration,v.pre_delay));
        }
        let period=self.world.attack[uid as usize].as_ref().ok_or("owner attackTime source missing")?.timer.period;
        slot.timing.map(|t|t.times_first(period,first)).ok_or("slot timing program absent".into())
    }
    pub(crate) fn enemy_slot_reselect(&self,slot:&Slot)->bool {
        crate::attack_timing::lookup_path(&slot.path).is_some_and(|r| r.select_timing != 0)
    }
    pub(crate) fn enemy_slot_reset(&mut self,uid:Uid,combat:bool)->Result<(),String> {
        let period=self.enemy_slot_period(uid,combat)?;
        let managed=if let Some(o)=self.enemy_slot_clock_runtime.owners.get_mut(&uid) {
            if let Some(a)=o.slots[usize::from(combat)].as_ref().and_then(|r|o.abilities.get_mut(r)) {
                a.timer.reset_period(period,true);true
            }else{false}
        }else{false};
        if managed {self.enemy_slot_project(uid);}
        else if combat {self.world.esm[uid as usize].combat_cd=period;}
        else {self.world.attack[uid as usize].as_mut().ok_or("attack timer absent")?.timer.next();}
        Ok(())
    }
    /// Existing reset-CD strategy writes the slot view. Publish that same
    /// mutation to the canonical receiver timer and its alias view afterward.
    pub(crate) fn enemy_slot_sync_remaining(&mut self,uid:Uid,combat:bool) {
        let remaining=if combat {self.world.esm[uid as usize].combat_cd}
            else{self.world.attack[uid as usize].map(|a|a.timer.remaining).unwrap_or(Fp::ZERO)};
        if let Some(o)=self.enemy_slot_clock_runtime.owners.get_mut(&uid) {
            if let Some(a)=o.slots[usize::from(combat)].as_ref().and_then(|r|o.abilities.get_mut(r)){a.timer.remaining=remaining;}
        }
        self.enemy_slot_project(uid);
    }
    pub(crate) fn enemy_slot_timer_tick(&mut self,uid:Uid,skip:u8)->[bool;2] {
        let Some(o)=self.enemy_slot_clock_runtime.owners.get_mut(&uid)else{return [false;2];};
        let managed=[o.slots[0].is_some(),o.slots[1].is_some()];
        let skip_ref=match skip{ATTACK=>o.slots[0].clone(),COMBAT=>o.slots[1].clone(),_=>None};
        for (r,a) in &mut o.abilities {
            if Some(r)!=skip_ref.as_ref(){a.timer.update(self.dt);}
        }
        self.enemy_slot_project(uid);managed
    }

    /// PC OnSlowDownChangedf913c0: update live playback and own mode1
    /// PeriodicTimer, retaining cached duration/pre/post timeout snapshots.
    pub(crate) fn enemy_slot_slow_dirty(&mut self,uid:Uid)->Result<(),String> {
        let clocks:Vec<_>=self.enemy_slot_clock_runtime.owners.get(&uid).into_iter()
            .flat_map(|o|o.abilities.iter()).filter(|(_,a)|a.clock.affected())
            .map(|(r,a)|(r.clone(),a.clock)).collect();
        for (r,c) in clocks {
            let v=match self.slot_clock_values(uid,c){Ok(v)=>v,Err(e)=>{
                self.enemy_slot_clock_runtime.owners.get_mut(&uid).unwrap().error=Some(e.clone());return Err(e);
            }};
            if c.fixed() {native::reset_progress(&mut self.enemy_slot_clock_runtime.owners.get_mut(&uid).unwrap().abilities.get_mut(&r).unwrap().timer,v.cooldown);}
            if let Some(cast)=self.enemy_slot_clock_runtime.casts.get_mut(&uid).filter(|p|p.reference==r) {
                // Remaining authored event time is independent of the fixed
                // timeout. Changing speed never rewrites event_position.
                cast.event_speed=v.event_speed;
            }
        }
        self.enemy_slot_project(uid);Ok(())
    }

    pub(crate) fn enemy_slot_begin_wait(&mut self,uid:Uid,combat:bool)->Result<bool,String> {
        let Some(slot)=self.sm_cast_slot(uid,combat).cloned()else{return Ok(false);};
        let Some(clock)=self.enemy_slot_resolve_clock(uid,&slot)? else{return Ok(false);};
        let v=self.slot_clock_values(uid,clock)?;
        let timeout=if clock.waits_event(){v.duration}else{v.pre_delay};
        self.enemy_slot_clock_runtime.casts.insert(uid,Cast{reference:self.enemy_slot_key(&slot)?,clock,
            phase:Phase::Pre(frames(timeout,self.dt)),start:self.play_time,duration:v.duration,
            event_position:0.0,event_speed:v.event_speed,event_received:false});
        self.world.esm[uid as usize].zero_clip_wait=crate::enemy_sm::ZeroClipWait::Pre;
        self.queue_native_coroutine(uid);Ok(true)
    }
    pub(crate) fn enemy_slot_cancel_wait(&mut self,uid:Uid) {self.enemy_slot_clock_runtime.casts.remove(&uid);}

    /// WaitForNextEventf9ea00 registers before yielding; its predicate is
    /// checked before the fixed-frame timeout increments (6906a0/690810).
    /// This callback runs in the existing global coroutine snapshot phase.
    pub(crate) fn enemy_slot_resume(&mut self,uid:Uid)->bool {
        let Some(mut cast)=self.enemy_slot_clock_runtime.casts.remove(&uid)else{return false;};
        if !self.world.alive[uid as usize] || self.world.esm[uid as usize].casting==0{return true;}
        match cast.phase {
            Phase::Pre(left)=>{
                let ready=(cast.clock.waits_event()&&cast.event_received)||left<=1;
                if !ready{cast.phase=Phase::Pre(left-1);self.enemy_slot_clock_runtime.casts.insert(uid,cast);return true;}
                let Some(hit)=self.world.esm[uid as usize].pending.take()else{
                    self.refuse(crate::backend::Mech::EnemyHitTiming,"native clock PRE has no pending gameplay spell".into());
                    self.interrupt_cast(uid);return true;
                };
                let success=match self.enemy_deliver(uid,hit){Ok(v)=>v,Err(())=>return true};
                if !self.world.alive[uid as usize] || self.world.esm[uid as usize].casting==0{return true;}
                if !success{self.world.esm[uid as usize].zero_clip_wait=crate::enemy_sm::ZeroClipWait::None;self.sm_finish_cast(uid);return true;}
                // EasyToStart.get_postDelay: max(0,cachedDuration - elapsed).
                // WaitForFixedSeconds(0) still yields once. The global cached
                // snapshot cannot consume this new POST wait in the same pass.
                let post=(cast.duration-(self.play_time-cast.start)).max(Fp::ZERO);
                cast.phase=Phase::Post(frames(post,self.dt));
                self.world.esm[uid as usize].zero_clip_wait=crate::enemy_sm::ZeroClipWait::Post;
                self.enemy_slot_clock_runtime.casts.insert(uid,cast);
            }
            Phase::Post(left)=>{
                if left<=1{self.world.esm[uid as usize].zero_clip_wait=crate::enemy_sm::ZeroClipWait::None;self.sm_finish_cast(uid);}
                else{cast.phase=Phase::Post(left-1);self.enemy_slot_clock_runtime.casts.insert(uid,cast);}
            }
        }
        true
    }

    /// Unit.OnLateTickb19580 -> SpineAnimator.OnTick63c420 ->
    /// _TickSpineManually640a30. Only OnAttack's authored time is advanced;
    /// the event becomes visible to the next coroutine predicate check.
    pub(crate) fn enemy_slot_late_events(&mut self) {
        self.native_sequence_late_events();
        let owners:Vec<_>=self.enemy_slot_clock_runtime.casts.keys().copied().collect();
        for uid in owners {
            if !self.world.alive[uid as usize] || self.world.esm[uid as usize].native_coroutine_id.is_none(){self.enemy_slot_cancel_wait(uid);continue;}
            let c=self.enemy_slot_clock_runtime.casts.get_mut(&uid).unwrap();
            if !c.clock.waits_event() || c.event_received {continue;}
            if let Some(event)=c.clock.event() {
                c.event_position+=self.dt.as_f32()*c.event_speed;
                if c.event_position>=event {c.event_received=true;}
            }
        }
    }
}
