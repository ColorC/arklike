//! [STUB HoldOutWorldMeshAnimAbility] Ordinary attach/cast/mode/finish hooks.
use crate::{battle::Battle, event::Sink, world::Uid};
impl<S: Sink> Battle<S> {
    /// [STUB HoldOutWorldMeshAnimAbility] A held external body can be attacked
    /// while present. The serialized infinite/durable self-stun with the
    /// out-of-field protection flags belongs to its stationary original body.
    /// Keep that Buff and its stationary/control flags; project only its
    /// invincible/undeadable protection while absent. Other Buffs/state
    /// contributing the same protection bit still win.
    pub(crate) fn hold_body_project_abnormal(&self,owner:Uid,value:u32)->u32 {
        let Some(e)=self.world.enemy.get(owner as usize).copied().flatten() else{return value;};
        let Some(template)=self.level.enemies.get(e.template as usize) else{return value;};
        let plans=&template.comp.hold_bodies;
        if !plans.values().any(|p|!p.hidden_modes.is_empty()){return value;}
        let Some(mode)=self.world.comp[owner as usize].as_ref().filter(|s|s.mode_known&&s.mode_present).map(|s|s.mode) else{return value;};
        if plans.values().any(|p|p.hidden_modes.contains(&mode)){return value;}
        let body_flags=crate::buff::ABN_STUNNED|crate::buff::ABN_INVINCIBLE|crate::buff::ABN_BLOCK_FREE|crate::buff::ABN_UNDEADABLE|crate::buff::ABN_UNBALANCE_IMMUNE;
        let mut original=0;let mut other=self.world.state_abn[owner as usize];
        for &id in self.buffs.by_owner.get(owner as usize).into_iter().flatten(){
            let inst=self.buffs.insts[id as usize];if inst.finished||!inst.enabled{continue;}
            let spec=self.buffs.spec_of(id);
            let innate_body=inst.source==Some(owner)&&spec.life.is_none()&&spec.graph.as_ref().is_some_and(|g|g.literal_durable)&&spec.abnormal&body_flags==body_flags;
            if innate_body {original|=spec.abnormal&(crate::buff::ABN_INVINCIBLE|crate::buff::ABN_UNDEADABLE);} else {other|=spec.abnormal;}
        }
        value&(!original|other)
    }
    /// [STUB HoldOutWorldMeshAnimAbility] The permanent self-control flags
    /// keep the ordinary body stationary outside the field while its held
    /// external body executes skills. They are not an incoming interruption.
    /// Temporary/self or externally sourced control retains the ordinary gate.
    pub(crate) fn hold_body_cast_control_mask(&self, owner: Uid) -> u32 {
        let mask=crate::buff::ABN_STUNNED|crate::buff::ABN_FROZEN|crate::buff::ABN_SLEEP|crate::buff::ABN_LEVITATE;
        let Some(e)=self.world.enemy.get(owner as usize).copied().flatten() else{return self.world.abnormal[owner as usize]&mask;};
        if self.level.enemies.get(e.template as usize).is_none_or(|t|!t.comp.hold_bodies.values().any(|p|!p.hidden_modes.is_empty())){return self.world.abnormal[owner as usize]&mask;}
        let mut control=self.world.state_abn[owner as usize]&mask;
        for &id in self.buffs.by_owner.get(owner as usize).into_iter().flatten(){
            let inst=self.buffs.insts[id as usize];
            if inst.finished||!inst.enabled {continue;}
            let spec=self.buffs.spec_of(id);
            let intrinsic=inst.source==Some(owner)&&spec.life.is_none()&&spec.graph.as_ref().is_some_and(|g|g.literal_durable);
            if !intrinsic {control|=spec.abnormal&mask;}
        }
        control&self.world.abnormal[owner as usize]
    }
    pub(crate) fn hold_body_attach(&mut self, owner: Uid, t: usize, i: usize) {
        let path=&self.comp_ability(t,i).path;
        let Some(plan)=self.level.enemies.get(t).and_then(|template|template.comp.hold_bodies.get(path)).cloned() else{return;};
        self.enemy_hold_bodies.held.entry((owner,plan.path.clone())).or_insert(crate::enemy_hold_body_hosts::Held {mesh:plan.mesh.clone(),casts:0});
    }
    pub(crate) fn hold_body_trigger_named(&mut self, owner: Uid, name: &str) -> Option<bool> {
        let e=self.world.enemy.get(owner as usize).copied().flatten()?;
        let plan=self.level.enemies[e.template as usize].comp.hold_bodies.values().find(|p|p.alias==name).cloned()?;
        if !self.world.alive[owner as usize] {return Some(false);}
        let Some(held)=self.enemy_hold_bodies.held.get_mut(&(owner,plan.path.clone())) else {return Some(false);};
        // /92: CastDirectly starts the held mesh's material fade.
        // Gameplay position/presence still belongs to the real mode actions.
        held.casts=held.casts.wrapping_add(1);
        Some(true)
    }
    pub(crate) fn hold_body_mode_changed(&mut self, owner: Uid) {
        let Some(e)=self.world.enemy.get(owner as usize).copied().flatten() else{return;};
        if !self.world.alive[owner as usize] {return;}
        let plans=&self.level.enemies[e.template as usize].comp.hold_bodies;
        if plans.is_empty(){return;}
        let Some(mode)=self.world.comp[owner as usize].as_ref().filter(|s|s.mode_known&&s.mode_present).map(|s|s.mode) else{return;};
        let hidden=plans.values().any(|p|p.hidden_modes.contains(&mode));
        if hidden==self.enemy_hold_bodies.hidden.contains_key(&owner)
            || !self.enemy_hold_bodies.transitioning.insert(owner){return;}
        // Use the same SetDisappear host as ordinary graph actions: its
        // before-disappear/appear notifications and invalid-target cleanup
        // remain visible to all attached effects. The guard permits callbacks
        // to trigger abilities without recursively entering this transition.
        let ok=self.run_buff_lifecycle_host(&crate::systems::nodes::Ctx {source:Some(owner),target:Some(owner),..Default::default()},
            &crate::enemy_buff_lifecycle_hosts::Plan::Disappear {at:crate::nodes::Role::Target,hidden});
        if ok {
            if hidden {
                let mut spec=crate::buff::BuffSpec::simple("host:external_body_absent",crate::buff::SourceKind::Abnormal,None,vec![]);
                spec.abnormal=crate::buff::ABN_TARGET_FREE|crate::buff::ABN_INVINCIBLE|crate::buff::ABN_BLOCK_FREE;
                spec.native_abnormal_flags=Ok((1i64<<2)|(1i64<<3)|(1i64<<5));
                spec.graph=Some(std::sync::Arc::new(crate::nodes::Graph {literal_durable:true,..Default::default()}));
                spec.native_ability_events_empty=true;spec.trigger_actions_known_empty=true;
                let id=self.buffs.register(spec);
                if let Some(id)=self.add_buff(id,owner,Some(owner)){self.enemy_hold_bodies.hidden.insert(owner,id);}
                self.release_block(owner);
            } else if let Some(id)=self.enemy_hold_bodies.hidden.remove(&owner) {
                self.remove_buff(id,"external_body_present");
                self.flush_finished_buffs_native(owner);
            }
            let pre=self.world.attrs[owner as usize];
            self.recompute_attrs(owner,&pre);
        }
        self.enemy_hold_bodies.transitioning.remove(&owner);
    }
    pub(crate) fn hold_body_finish(&mut self, owner: Uid) {
        self.enemy_hold_bodies.held.retain(|(u,_),_|*u!=owner);
        if let Some(id)=self.enemy_hold_bodies.hidden.remove(&owner){self.remove_buff(id,"external_body_owner_finished");}
        self.enemy_hold_bodies.transitioning.remove(&owner);
    }
}

#[cfg(all(test, feature = "repo-tests"))]
#[path = "../../../ak_game/tests/support/text_enemy_global_unique_hold_body.rs"]
mod tests;
