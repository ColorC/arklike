//! [STUB Heal/ActiveBuffAbility] Timed buffs, protection, HP recovery and
//! debt settlement use the normal healing and HP-zero hosts.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{BuffSpec,SourceKind},data::DamageType,event::Sink,fp::Fp,
    prefab_active_recovery::{Kind,Plan},world::{Uid,World}};
use std::collections::{BTreeMap,BTreeSet};
#[derive(Default)]pub(crate) struct Runtime{reacting:bool,reactions:BTreeMap<(Uid,Uid),Reaction>,debts:Vec<Debt>,seeds:BTreeMap<Uid,BTreeSet<(i32,i32)>>,held:BTreeMap<(Uid,Uid),u32>,teleports:BTreeMap<(Uid,Uid),(Fp,Fp)>,boosts:BTreeMap<(Uid,Uid),u32>}
struct Reaction{buff:u32,amount:Fp}
struct Debt{owner:Uid,next:Fp,end:Fp,last:Fp,left:Fp,interval:Fp}
impl<S:Sink> Battle<S>{
    fn recovery_plan(&self,owner:Uid)->Option<Plan>{self.active_buff_text_plan(owner)?.recovery.clone()}
    fn recovery_running(&self,owner:Uid)->bool{self.world.alive[owner as usize]&&self.skill_state(owner).is_some_and(|s|s.active.is_some())}
    pub(super) fn recovery_cast(&mut self,owner:Uid,p:&Plan){if p.kind==Kind::Drone{self.summon_reset_stock(owner,1,1);}if p.surrounding{
        // Surrounding has no numeric radius: assume the adjacent eight
        // tiles plus the caster, using the ordinary temporary range Host.
        let grid=(-1..=1).flat_map(|r|(-1..=1).map(move|c|(r,c))).collect::<Vec<_>>();self.set_range_grid(owner,&grid);
    }}
    fn recovery_targets(&self,owner:Uid)->Vec<Uid>{let mut ts:Vec<_>=self.live_ops.iter().copied().filter(|&t|self.world.alive[t as usize]&&self.world.side[t as usize]==self.world.side[owner as usize]&&self.active_extra_scope(owner,t)&&self.world.abnormal[t as usize]&crate::buff::ABN_HEAL_FREE==0&&self.world.hp[t as usize]<self.world.stats[t as usize].max_hp).collect();ts.sort_by_key(|&t|(self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),t));ts}
    fn plant_recovery_ground(&mut self,owner:Uid,target:Uid){let cell=World::cell_of(self.world.pos[target as usize]);let cells=self.active_recovery_runtime.seeds.entry(owner).or_default();for(dr,dc)in[(0,0),(1,0),(-1,0),(0,1),(0,-1)]{cells.insert((cell.row+dr,cell.col+dc));}}
    pub(super) fn recovery_attack(&mut self,owner:Uid,p:&Plan)->bool{
        if p.kind==Kind::Debt||p.kind==Kind::Switch&&!p.converts{return false;}
        let u=owner as usize;let mut allies=self.recovery_targets(owner);let cap=if p.kind==Kind::SeedHeal{p.v("attack@max_target").floor_int() as usize}else{1};allies.truncate(cap);
        let enemy=if p.kind==Kind::SeedAttack{self.select_operator_targets(owner,1).first().copied()}else{None};
        if allies.is_empty()&&enemy.is_none(){return true;}
        if let Some(t)=enemy{self.active_attack_deliver(owner,t,1,Fp::ONE,self.world.attack[u].unwrap().damage_type,true);}
        for target in allies{self.heal(owner,target,self.world.stats[u].atk.mul(p.heal_scale));
            if p.kind==Kind::SpHeal{self.modify_entity_sp(target,p.v("sp"),false,"literal_healing_sp");}
            if matches!(p.kind,Kind::SeedHeal|Kind::SeedAttack)&&self.world.unit_meta[target as usize].actual_character&&self.world.unit_meta[target as usize].token_host.is_none(){self.plant_recovery_ground(owner,target);}
        }
        self.world.op_cast[u]=None;self.world.op_state[u]=super::combat::OP_IDLE;self.world.attack[u].as_mut().unwrap().timer.next();true
    }
    pub(crate) fn recovery_after_heal(&mut self,source:Option<Uid>,target:Uid){
        if self.active_recovery_runtime.reacting{return;}
        let Some(owner)=source.filter(|&o|self.recovery_running(o))else{return;};let Some(p)=self.recovery_plan(owner).filter(|p|p.kind==Kind::HitHeal)else{return;};
        if !self.world.unit_meta[target as usize].actual_character||self.world.unit_meta[target as usize].token_host.is_some(){return;}
        if let Some(old)=self.active_recovery_runtime.reactions.remove(&(owner,target)){self.remove_buff(old.buff,"literal_hit_heal_refresh");}
        let spec=self.buffs.register(BuffSpec::simple("literal_heal_on_damage",SourceKind::Skill,Some(p.v("attack@buff_duration")),vec![]));if let Some(buff)=self.add_buff(spec,target,Some(owner)){self.active_recovery_runtime.reactions.insert((owner,target),Reaction{buff,amount:p.v("attack@fixed_heal_value")});}
    }
    pub(crate) fn recovery_after_damage(&mut self,target:Uid,amount:Fp){if amount<=Fp::ZERO||self.world.hp[target as usize]<=Fp::ZERO{return;}
        let reactions:Vec<_>=self.active_recovery_runtime.reactions.iter().filter(|((_,t),r)|*t==target&&!self.buffs.insts[r.buff as usize].finished).map(|(&(o,_),r)|(o,r.amount)).collect();self.active_recovery_runtime.reacting=true;for(o,v)in reactions{self.heal_from(Some(o),target,v);}self.active_recovery_runtime.reacting=false;
    }
    fn recovery_token_scope(&self,token:Uid,target:Uid,p:&Plan)->bool{let a=World::cell_of(self.world.pos[token as usize]);let b=World::cell_of(self.world.pos[target as usize]);p.token_grids.iter().any(|&(r,c)|b.row==a.row+r&&b.col==a.col+c)}
    fn recovery_seeded(&self,owner:Uid,target:Uid)->bool{let c=World::cell_of(self.world.pos[target as usize]);self.active_recovery_runtime.seeds.get(&owner).is_some_and(|s|s.contains(&(c.row,c.col)))}
    pub(crate) fn recovery_damage(&mut self,target:Uid,dtype:DamageType,amount:Fp)->Fp{
        if !matches!(dtype,DamageType::Physical|DamageType::Magical){return amount;}
        let mut protect=Fp::ZERO;let mut debt=None;
        for owner in self.live_ops.clone(){if !self.world.alive[owner as usize]||self.world.side[owner as usize]!=self.world.side[target as usize]{continue;}let Some(p)=self.recovery_plan(owner)else{continue;};let active=self.recovery_running(owner);
            if matches!(p.kind,Kind::SeedHeal|Kind::SeedAttack)&&self.recovery_seeded(owner,target){protect=protect.max(p.t("damage_resistance").mul(if active&&p.kind==Kind::SeedHeal{p.v("extra_extend_scale")}else{Fp::ONE}));}
            if p.kind==Kind::Drone{
                // The prose leaves the protection curve unspecified: assume linear growth to the stated cap.
                let hp=self.world.hp[target as usize].div(self.world.stats[target as usize].max_hp);let frac=(Fp::ONE-hp).div(Fp::ONE-p.t("min_hp_ratio")).max(Fp::ZERO).min(Fp::ONE);
                let base=p.t("damage_resistance_base")+(p.maximum_protect-p.t("damage_resistance_base")).mul(frac);
                if self.active_extra_scope(owner,target){protect=protect.max(base);}
                if active&&self.live_ops.iter().any(|&t|self.world.alive[t as usize]&&self.world.unit_meta[t as usize].token_host==Some(owner)&&self.recovery_token_scope(t,target,&p)){protect=protect.max(base.mul(p.v("damage_resistance_scale")));}
            }
            if active&&p.kind==Kind::Debt&&self.active_extra_scope(owner,target)&&self.world.unit_meta[target as usize].actual_character{debt=Some(p);}
        }
        let amount=amount.mul(Fp::ONE-protect.min(Fp::ONE));if let Some(p)=debt{let left=amount.mul(p.v("damage_reduce_scale_display"));self.active_recovery_runtime.debts.push(Debt{owner:target,next:self.play_time+p.v("attack@interval"),end:self.play_time+p.v("attack@final_duration"),last:self.play_time,left,interval:p.v("attack@interval")});amount-left}else{amount}
    }
    pub(crate) fn tick_active_recovery(&mut self){
        self.active_recovery_runtime.reactions.retain(|_,r|!self.buffs.insts[r.buff as usize].finished);
        let debts=std::mem::take(&mut self.active_recovery_runtime.debts);for mut d in debts{while d.left>Fp::ZERO&&self.world.alive[d.owner as usize]&&self.play_time>=d.next.min(d.end){let end=d.next.min(d.end);let amount=if end>=d.end{d.left}else{d.left.mul((end-d.last).div(d.end-d.last))};d.left-=amount;d.last=end;d.next+=d.interval;self.active_attack_hp_loss(d.owner,amount);}if d.left>Fp::ZERO&&self.world.alive[d.owner as usize]{self.active_recovery_runtime.debts.push(d);}}
        for owner in self.live_ops.clone(){let Some(p)=self.recovery_plan(owner)else{continue;};if p.kind==Kind::Drone{for t in self.live_ops.clone(){if self.world.alive[t as usize]&&self.world.unit_meta[t as usize].token_host==Some(owner){self.world.state_abn[t as usize]|=crate::buff::ABN_TARGET_FREE;self.world.abnormal[t as usize]|=crate::buff::ABN_TARGET_FREE;}}}
            if !matches!(p.kind,Kind::SeedHeal|Kind::SeedAttack){continue;}
            let multiplier=if self.recovery_running(owner)&&p.kind==Kind::SeedHeal{p.v("extra_extend_scale")}else{Fp::ONE};
            for t in self.live_ops.clone(){let wanted=self.world.alive[owner as usize]&&self.world.alive[t as usize]&&self.world.side[t as usize]==self.world.side[owner as usize]&&self.recovery_seeded(owner,t);let key=(owner,t);let value=p.t("hp_recovery_per_sec").mul(multiplier);
                if self.active_recovery_runtime.held.get(&key).is_some_and(|&b|wanted&&!self.buffs.insts[b as usize].finished&&self.buffs.spec_of(b).mods==vec![(Attr::HpRecoveryPerSec,FormulaItem::Addition,value)]){continue;}
                if let Some(b)=self.active_recovery_runtime.held.remove(&key){self.remove_buff(b,"literal_seed_changed");}
                if wanted{let spec=self.buffs.register(BuffSpec::simple("literal_seed_recovery",SourceKind::Talent,None,vec![(Attr::HpRecoveryPerSec,FormulaItem::Addition,value)]));if let Some(b)=self.add_buff(spec,t,Some(owner)){self.active_recovery_runtime.held.insert(key,b);}}
            }
            if p.kind==Kind::SeedAttack&&self.recovery_running(owner){self.tick_recovery_teleports(owner,&p);}
        }
    }
    fn tick_recovery_teleports(&mut self,owner:Uid,p:&Plan){
        let ground=self.live_hostiles().iter().copied().filter(|&t|self.world.alive[t as usize]&&self.world.enemy[t as usize].is_some_and(|e|!e.flying)&&self.world.abnormal[t as usize]&crate::buff::ABN_LEVITATE==0).collect::<Vec<_>>();let occupied=ground.iter().any(|&t|self.recovery_seeded(owner,t));
        for t in self.live_ops.clone(){let key=(owner,t);let wanted=occupied&&self.world.alive[t as usize]&&self.world.side[t as usize]==self.world.side[owner as usize]&&self.active_extra_scope(owner,t);if !wanted{if let Some(b)=self.active_recovery_runtime.boosts.remove(&key){self.remove_buff(b,"literal_seed_boost_leave");}}else if !self.active_recovery_runtime.boosts.contains_key(&key){let spec=self.buffs.register(BuffSpec::simple("literal_seed_boost",SourceKind::Skill,None,vec![(Attr::Atk,FormulaItem::Multiplier,p.v("e_atk")),(Attr::AttackSpeed,FormulaItem::Addition,p.v("e_attack_speed"))]));if let Some(b)=self.add_buff(spec,t,Some(owner)){self.active_recovery_runtime.boosts.insert(key,b);}}}
        // Assume Euclidean tile distance and return to the recorded entry point.
        for t in ground{let key=(owner,t);if self.recovery_seeded(owner,t){self.active_recovery_runtime.teleports.entry(key).or_insert(self.world.pos[t as usize]);}
            if let Some(&origin)=self.active_recovery_runtime.teleports.get(&key){if crate::route::distance(origin,self.world.pos[t as usize])>p.v("max_distance"){self.world.pos[t as usize]=origin;self.release_block(t);self.tile_sync_unit(t);}}
        }
    }
    pub(super) fn recovery_finish(&mut self,owner:Uid,why:&str){
        if self.recovery_plan(owner).is_some_and(|p|p.kind==Kind::Drone){let tokens=self.live_ops.iter().copied().filter(|&t|self.world.unit_meta[t as usize].token_host==Some(owner)).collect::<Vec<_>>();for t in tokens{self.recycle_crowd_token(t);}self.summon_reset_stock(owner,0,1);}
        let keys=self.active_recovery_runtime.boosts.keys().copied().filter(|(o,_)|*o==owner).collect::<Vec<_>>();for k in keys{let b=self.active_recovery_runtime.boosts.remove(&k).unwrap();self.remove_buff(b,"literal_seed_boost_end");}self.active_recovery_runtime.teleports.retain(|(o,_),_|*o!=owner);
        if matches!(why,"owner_dead"|"retreat"|"withdraw"|"fake_death"){self.active_recovery_runtime.seeds.remove(&owner);let keys=self.active_recovery_runtime.held.keys().copied().filter(|(o,_)|*o==owner).collect::<Vec<_>>();for k in keys{let b=self.active_recovery_runtime.held.remove(&k).unwrap();self.remove_buff(b,"literal_seed_owner_left");}}
    }
}
