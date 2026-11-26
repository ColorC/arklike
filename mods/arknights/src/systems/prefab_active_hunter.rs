//! [STUB HunterBulletBarPluginTalent] Ordinary attack cooldown, magazine,
//! stock, token lifespan, retreat and skill-end SP Hosts.
use crate::{battle::Battle,buff::{BuffSpec,SourceKind},data::DamageType,event::Sink,fp::Fp,hunter_reload::Magazine,prefab_active_hunter::{Kind,Plan},world::{Uid,World}};
use std::collections::BTreeMap;
#[derive(Default)]pub(crate) struct Runtime{states:BTreeMap<Uid,State>,scouts:BTreeMap<Uid,(Uid,u32)>}
struct State{mag:Magazine,killed:bool,ready:Option<Fp>,}
impl<S:Sink> Battle<S>{
    fn hunter_plan(&self,owner:Uid)->Option<Plan>{self.active_buff_text_plan(owner)?.hunter.clone()}
    fn hunter_running(&self,owner:Uid)->bool{self.world.alive[owner as usize]&&self.skill_state(owner).is_some_and(|s|s.active.is_some())}
    fn ensure_hunter(&mut self,owner:Uid,p:&Plan){self.active_hunter_runtime.states.entry(owner).or_insert(State{mag:Magazine::with_empty_bonus(p.ammo,self.play_time,p.reload_extra),killed:false,ready:None,});}
    pub fn hunter_rounds(&self,owner:Uid)->Option<u32>{self.crowd_special_hunter_rounds(owner).or_else(||self.lz_attack_rounds(owner)).or_else(||self.hunter_plan(owner).map(|p|self.active_hunter_runtime.states.get(&owner).map_or(p.ammo,|s|s.mag.count))).or_else(||self.active_support_reload_rounds(owner))}
    pub fn hunter_redeploy_remaining(&self,owner:Uid)->Option<Fp>{self.active_hunter_runtime.states.get(&owner)?.ready.map(|t|(t-self.play_time).max(Fp::ZERO))}
    pub(super) fn hunter_cast(&mut self,owner:Uid,p:&Plan){self.ensure_hunter(owner,p);let s=self.active_hunter_runtime.states.get_mut(&owner).unwrap();s.killed=false;if p.kind==Kind::Fill{s.mag.fill_before_firing(self.play_time);}}
    fn hunter_scope(&self,token:Uid,target:Uid,p:&Plan)->bool{let a=World::cell_of(self.world.pos[token as usize]);let b=World::cell_of(self.world.pos[target as usize]);p.token_range.iter().any(|&(r,c)|b.row==a.row+r&&b.col==a.col+c)}
    pub(crate) fn hunter_attack(&mut self,owner:Uid)->bool{let Some(p)=self.hunter_plan(owner)else{return false;};self.ensure_hunter(owner,&p);if !self.entity_after_fsm(owner){return true;}self.hunter_attack_inner(owner,&p);self.op_cooldown_tick(owner);true}
    fn hunter_attack_inner(&mut self,owner:Uid,p:&Plan){let active=self.hunter_running(owner);let interval=p.reload+if active&&p.kind==Kind::Fill{p.v("reload_interval")}else{Fp::ZERO};let scouts=self.active_hunter_runtime.scouts.iter().filter_map(|(&t,&(o,_))|(o==owner&&self.world.alive[t as usize]).then_some(t)).collect::<Vec<_>>();
        let mut targets=self.select_operator_targets(owner,usize::MAX);targets.sort_by_key(|&t|!scouts.iter().any(|&s|self.hunter_scope(s,t,p)));let target=targets.first().copied();
        let s=self.active_hunter_runtime.states.get_mut(&owner).unwrap();s.mag.tick(self.play_time,interval,s.mag.filling||s.mag.count==0||target.is_none());
        if !self.normal_attack_ready(owner,false,false){return;}let Some(target)=target else{return;};let s=self.active_hunter_runtime.states.get_mut(&owner).unwrap();if !s.mag.spend(self.play_time){return;}
        let scale=if active&&p.kind==Kind::Fill{p.v("attack@atk_scale")}else{p.trait_scale};
        self.active_attack_deliver(owner,target,1,scale,DamageType::Physical,true);if active&&p.kind==Kind::Fill{self.literal_cc_status(owner,target,"root",p.v("attack@unmove_duration"));}
        if p.kind==Kind::Scout{for scout in scouts{if self.hunter_scope(scout,target,p){self.active_hunter_runtime.scouts.get_mut(&scout).unwrap().1+=1;}}}
        // [STUB AttackStacks/PassiveAttachmentAbility] The normal spell
        // and damage hosts own same-target ATK and scout-zone amplification;
        // the ammunition controller must not apply either talent twice.
        let u=owner as usize;self.world.op_cast[u]=None;self.world.op_state[u]=super::combat::OP_IDLE;self.world.attack[u].as_mut().unwrap().timer.next();
    }
    pub(crate) fn tick_active_hunter(&mut self){for owner in self.live_ops.clone(){let Some(p)=self.hunter_plan(owner)else{continue;};if !self.world.alive[owner as usize]{continue;}self.ensure_hunter(owner,&p);
            let ready=self.active_hunter_runtime.states[&owner].ready;if ready.is_some_and(|t|self.play_time>=t){self.summon_gain(owner,1);self.active_hunter_runtime.states.get_mut(&owner).unwrap().ready=None;}
            let tokens=self.active_hunter_runtime.scouts.iter().filter_map(|(&t,&(o,_))|(o==owner&&self.world.alive[t as usize]).then_some(t)).collect::<Vec<_>>();
            self.rebuild_range(owner);for token in tokens{let a=World::cell_of(self.world.pos[token as usize]);for &(r,c)in &p.token_range{let(r,c)=(a.row+r,a.col+c);self.world.op[owner as usize].as_mut().unwrap().range_bits.insert(crate::data::Cell{row:r,col:c});}}
        }}
    pub(crate) fn hunter_token_spawned(&mut self,owner:Uid,token:Uid){let Some(p)=self.hunter_plan(owner)else{return;};self.ensure_hunter(owner,&p);self.active_hunter_runtime.scouts.insert(token,(owner,0));if !self.set_crowd_token_end(token,Some(self.play_time+p.lifetime)){self.refuse(crate::backend::Mech::SkillCastOther,"scout token lifecycle Host missing".into());return;}let mut spec=BuffSpec::simple("literal_scout_untargetable",SourceKind::Talent,None,vec![]);spec.abnormal=crate::buff::ABN_TARGET_FREE;spec.native_abnormal_flags=Ok(1i64<<2);let spec=self.buffs.register(spec);self.add_buff(spec,token,Some(owner));}
    pub(crate) fn hunter_unit_finish(&mut self,unit:Uid){if let Some((owner,rounds))=self.active_hunter_runtime.scouts.remove(&unit){if let Some(p)=self.hunter_plan(owner){self.ensure_hunter(owner,&p);let active=self.hunter_running(owner);let s=self.active_hunter_runtime.states.get_mut(&owner).unwrap();if p.kind==Kind::Scout{s.mag.recover(rounds);}s.ready=Some(self.play_time+p.respawn.mul(Fp::ONE+if active&&p.kind==Kind::Scout{p.v("respawn_time")}else{Fp::ZERO}));self.rebuild_range(owner);}}}
    pub(crate) fn hunter_kill(&mut self,owner:Option<Uid>){if let Some(owner)=owner.filter(|&o|self.hunter_running(o)&&self.hunter_plan(o).is_some_and(|p|p.kind==Kind::Fill)){if let Some(s)=self.active_hunter_runtime.states.get_mut(&owner){s.killed=true;}}}
    pub(super) fn hunter_finish(&mut self,owner:Uid,why:&str){let Some(p)=self.hunter_plan(owner)else{return;};if p.kind==Kind::Fill&&self.world.alive[owner as usize]&&!matches!(why,"owner_dead"|"retreat"|"withdraw"|"fake_death")&&self.active_hunter_runtime.states.get(&owner).is_some_and(|s|s.killed){self.modify_entity_sp(owner,p.v("sp"),true,"literal_hunter_end_sp");}if let Some(s)=self.active_hunter_runtime.states.get_mut(&owner){s.mag.filling=false;s.killed=false;}}
}
