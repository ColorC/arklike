//! [STUB //] Shared controller lifecycle.
use crate::{battle::Battle, buff::{SourceKind, BuffUid}, event::Sink, nodes::ChildBuff, projectile_stop_buffs::{Plan,State,Event}, world::Uid};
use super::projectile::Projectile;
use std::sync::Arc;

impl<S:Sink> Battle<S> {
    pub(crate) fn projectile_extra_init(&mut self,id:u32,plan:Result<Option<Arc<Plan>>,String>) {
        match plan {
            Ok(Some(plan))=>{self.projectile_extra.insert(id,State::new(plan));},
            Ok(None)=>{}, Err(why)=>self.refuse(crate::backend::Mech::Component,why),
        }
    }
    pub(crate) fn projectile_controller_buffs(&mut self,source:Option<Uid>,target:Uid,buffs:&[ChildBuff])->Vec<BuffUid> {
        if target as usize>=self.world.alive.len() || source.is_some_and(|s|s as usize>=self.world.alive.len()) {
            self.refuse(crate::backend::Mech::Component,"[STUB 0x06011723] projectile Buff entity identity unregistered".into());
            return vec![];
        }
        if !self.world.alive[target as usize] || self.world.disappeared[target as usize] {return vec![];}
        let kind=if source.is_some_and(|s|self.world.enemy[s as usize].is_some()){SourceKind::EnemyTalent}else{SourceKind::Talent};
        let mut ids=Vec::new();
        for buff in buffs {
            let key=Arc::as_ptr(&buff.0) as usize;
            let spec=if let Some(&spec)=self.node_child_specs.get(&key) {spec}else{
                let spec=super::components::spec_of(&buff.0,kind,&mut self.programs);
                if let Some(graph)=&spec.graph{self.graph_ev_mask|=graph.ev_mask();}
                let spec=self.buffs.register(spec);
                self.has_programs=!self.programs.is_empty();
                if !buff.0.peek.is_empty(){self.spec_peek.insert(spec,buff.0.peek.clone());}
                self.node_child_specs.insert(key,spec);spec
            };
            if let Some(id)=self.add_buff(spec,target,source){ids.push(id);}
        }
        ids
    }
    pub(crate) fn projectile_extra_active(&mut self,p:&Projectile,target:Uid) {
        let Some(state)=self.projectile_extra.get_mut(&p.id) else{return;};
        if state.plan.trace_only && target!=p.trace || state.plan.active_once && state.active_targets.contains(&target){return;}
        state.active_targets.push(target);
        let plan=state.plan.clone();
        if let Some(source)=p.source.filter(|&s|self.world.alive[s as usize]&&!self.world.disappeared[s as usize]) {
            for parent in &plan.parents {
                if !self.buffs.contains_enabled(source,&parent.0.key,Some(source)) {self.projectile_controller_buffs(p.source,source,std::slice::from_ref(parent));}
            }
        }
        self.projectile_controller_buffs(p.source,target,&plan.active);
    }
    pub(crate) fn projectile_extra_reached(&mut self,p:&Projectile) {
        let Some(mut state)=self.projectile_extra.remove(&p.id) else{return;};
        self.projectile_controller_event(&mut state,p.source,Some(p.trace),Event::Reached);
        self.projectile_extra.insert(p.id,state);
    }
    pub(crate) fn projectile_extra_stop_hit(&mut self,p:&Projectile,target:Uid) {
        let Some(mut state)=self.projectile_extra.remove(&p.id) else{return;};
        self.projectile_controller_event(&mut state,p.source,Some(p.trace),Event::StopHit(target));
        self.projectile_extra.insert(p.id,state);
    }
    pub(crate) fn projectile_extra_finish(&mut self,p:&Projectile,eliminated:bool) {
        // Taking the state consumes the stop notification exactly once. A
        // destroyed/intercepted projectile cleans up without inventing a hit.
        let Some(mut state)=self.projectile_extra.remove(&p.id) else{return;};
        self.projectile_controller_event(&mut state,p.source,Some(p.trace),Event::Stopped{eliminated});
    }
    pub(crate) fn projectile_controller_event(&mut self,state:&mut State,source:Option<Uid>,trace:Option<Uid>,event:Event) {
        if state.finished{return;}
        let target=match event {
            Event::Reached=>{if state.reached{return;}state.reached=true;if !state.plan.reached{return;}trace},
            Event::StopHit(target)=>{if !state.plan.stop_hit{return;}Some(target)},
            Event::Stopped{eliminated}=>{
                state.finished=true;
                if state.plan.detach {for id in state.held.drain(..){self.remove_buff(id,"projectile_stopped");}}
                if eliminated || state.plan.reached || state.plan.stop_hit{return;}
                trace
            },
        };
        let Some(target)=target else{
            self.refuse(crate::backend::Mech::Component,"[STUB 0x06011723] extra Buff trace entity producer unavailable for tile target".into());return;
        };
        state.held.extend(self.projectile_controller_buffs(source,target,&state.plan.buffs));
    }
}

#[cfg(all(test, feature = "repo-tests"))]
#[path = "../../../ak_game/tests/support/projectile_stop_buffs_runtime.rs"]
mod tests;
