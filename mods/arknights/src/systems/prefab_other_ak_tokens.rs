//! [STUB TokenOrHostTargetValidator/GlobalAuraAbility] Ordinary token stock,
//! deployScript, HP/Buff and skill lifecycle with explicit host relationships.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{self,BuffSpec,SourceKind},data::{Cell,DamageType},event::Sink,fp::Fp,prefab_other_ak_tokens::{Kind,Plan},world::{Uid,World}};
use std::{collections::{BTreeMap,BTreeSet},sync::Arc};
#[derive(Default)]pub(crate) struct Runtime {
    initialized:BTreeSet<Uid>, active:BTreeMap<Uid,Active>, tokens:BTreeMap<Uid,Token>, held:BTreeMap<(Uid,Uid,&'static str),u32>, cooldowns:BTreeMap<usize,Fp>, destroyed:BTreeSet<Uid>,
}
struct Active {start:Fp,killed:bool}
struct Token {host:Uid,next:Fp,loss:Fp,active:bool,target:Option<Uid>,hits:u32}
impl<S:Sink> Battle<S> {
    fn ak_tokens_plan(&self,o:Uid)->Option<Arc<Plan>> {let op=self.world.op.get(o as usize)?.as_ref()?;self.ops.get(op.template as usize)?.skill.as_ref()?.prefab.as_ref()?.other_ak.as_ref()?.tokens.clone()}
    fn ak_token_host(&self,t:Uid)->Option<(Uid,Arc<Plan>)> {let host=self.world.unit_meta.get(t as usize)?.token_host?;let p=self.ak_tokens_plan(host)?;(self.world.unit_meta[t as usize].id==p.token).then_some((host,p))}
    fn ak_owned_tokens(&self,o:Uid)->Vec<Uid> {self.live_ops.iter().copied().filter(|&t|self.world.alive[t as usize]&&self.world.unit_meta[t as usize].token_host==Some(o)&&self.ak_tokens_plan(o).is_some_and(|p|self.world.unit_meta[t as usize].id==p.token)).collect()}
    pub(crate) fn ak_tokens_ready(&self,o:Uid)->bool {self.ak_tokens_plan(o).is_none_or(|p|!p.bound()||!self.ak_owned_tokens(o).is_empty())}
    pub(crate) fn ak_tokens_sp_blocked(&self,o:Uid)->bool {self.ak_tokens_plan(o).is_some_and(|p|p.bound()&&self.ak_owned_tokens(o).is_empty())}
    fn ak_token_mod(&mut self,source:Uid,target:Uid,key:&'static str,mods:Vec<(Attr,FormulaItem,Fp)>) {
        let k=(source,target,key);
        if self.other_ak_tokens_runtime.held.get(&k).is_some_and(|&b|!self.buffs.insts[b as usize].finished&&self.buffs.spec_of(b).mods==mods){return;}
        if let Some(b)=self.other_ak_tokens_runtime.held.remove(&k){self.remove_buff(b,"ak_token_modifier_refresh");}
        if mods.is_empty(){return;}
        if let Some(b)=self.literal_cc_modifier(source,target,&format!("literal_ak_token_{key}:{source}"),None,mods){self.other_ak_tokens_runtime.held.insert(k,b);}
    }
    fn ak_token_clear(&mut self,source:Uid,target:Uid,key:&'static str) {if let Some(b)=self.other_ak_tokens_runtime.held.remove(&(source,target,key)){self.remove_buff(b,"ak_token_modifier_end");}}
    fn ak_token_scope(&self,o:Uid,t:Uid)->bool {self.world.alive[t as usize]&&self.target_side_matches(o,t,1)&&self.multi_target_in_range(o,t)}
    pub(crate) fn ak_tokens_cast(&mut self,o:Uid,p:&Plan) {
        self.other_ak_tokens_runtime.active.insert(o,Active{start:self.play_time,killed:false});
        if matches!(p.kind,Kind::DeviceAttack|Kind::DeviceTurret){self.summon_gain(o,1);}
        if p.kind==Kind::Shadow {
            self.active_attack_hp_loss(o,self.world.hp[o as usize].mul(p.v("hp_ratio")));
            let origin=self.world.op[o as usize].as_ref().unwrap().tile;
            let mut cells=vec![];for dr in -1..=1 {for dc in -1..=1 {let c=Cell{row:origin.row+dr,col:origin.col+dc};if dr==0&&dc==0{continue;}if let Some(tile)=self.level.tile(c){let index=(c.row*self.level.width+c.col) as usize;if tile.buildable&1!=0&&self.op_at_cell[index].is_none(){cells.push(c);}}}}
            // Prose does not rank vacant melee tiles: stable map order.
            cells.sort_by_key(|c|(c.row,c.col));
            if let Some(c)=cells.first().copied(){let dir=self.world.op[o as usize].as_ref().unwrap().range_dir;if let Some(t)=self.spawn_crowd_token(o,c,dir,&p.common_plan(),Some(self.play_time+p.duration)){self.ak_tokens_spawned(o,t);}}
        }
        self.ak_tokens_sync_owner(o,p);
    }
    pub(crate) fn ak_tokens_spawned(&mut self,o:Uid,t:Uid) {
        let Some(p)=self.ak_tokens_plan(o)else{return;};if self.other_ak_tokens_runtime.tokens.contains_key(&t){return;}
        self.world.unit_meta[t as usize].actual_character=false;self.world.unit_meta[t as usize].player_side=1;
        self.other_ak_tokens_runtime.tokens.insert(t,Token{host:o,next:self.play_time+if p.kind==Kind::DeviceSp{p.t("default.interval")}else{Fp::ONE},loss:self.play_time+Fp::ONE,active:false,target:None,hits:0});
        let mut flags=0;let mut native=0;
        if matches!(p.kind,Kind::DeviceAttack|Kind::DeviceSp){flags=buff::ABN_INVINCIBLE|buff::ABN_HEAL_FREE;native=(1<<5)|(1<<7);}
        if p.bound(){flags=buff::ABN_HEAL_FREE;native=1<<7;}
        if p.kind==Kind::DeviceTurret{flags=buff::ABN_HEAL_FREE|buff::ABN_BLOCK_FREE|buff::ABN_UNBALANCE_IMMUNE;native=(1<<7)|(1<<3)|(1<<8);}
        if flags!=0 {let mut s=BuffSpec::simple("literal_ak_token_flags",SourceKind::Talent,None,vec![]);s.abnormal=flags;s.native_abnormal_flags=Ok(native);let id=self.buffs.register(s);self.add_buff(id,t,Some(o));}
        if p.kind==Kind::Shadow {
            let centre=World::cell_of(self.world.pos[t as usize]);let amount=self.world.stats[t as usize].atk.mul(p.t("damage_scale"));
            for e in self.live_hostiles(){let c=World::cell_of(self.world.pos[e as usize]);if self.world.alive[e as usize]&&self.target_side_matches(t,e,2)&&(c.row-centre.row).abs()<=1&&(c.col-centre.col).abs()<=1{self.deal_damage(t,e,amount,DamageType::Magical,Fp::ZERO,Fp::ZERO);}}
        }
    }
    fn ak_tokens_sync_owner(&mut self,o:Uid,p:&Plan) {
        let active=self.other_ak_tokens_runtime.active.get(&o).map(|a|a.start);
        for t in self.ak_owned_tokens(o) {
            let mods=if let Some(start)=active {match p.kind {
                Kind::Tentacles=>vec![(Attr::Atk,FormulaItem::Multiplier,p.v("atk")),(Attr::Def,FormulaItem::Multiplier,p.v("def")),(Attr::HpRecoveryPerSec,FormulaItem::Addition,p.v("hp_recovery_per_sec"))],
                Kind::BoundAttack=>vec![(Attr::Atk,FormulaItem::Multiplier,p.v("attack@atk"))],
                Kind::BoundTrue=>{let remaining=(Fp::ONE-(self.play_time-start).div(p.duration)).clamp(Fp::ZERO,Fp::ONE);vec![(Attr::Atk,FormulaItem::Multiplier,p.v("attack@atk").mul(remaining)),(Attr::Def,FormulaItem::Multiplier,p.v("attack@def"))]},_=>vec![]
            }}else{vec![]};self.ak_token_mod(o,t,"boost",mods);
            if p.bound(){if !self.multi_target_in_range(o,t){self.ak_token_mod(o,t,"outside",vec![(Attr::Def,FormulaItem::FinalScaler,Fp::ZERO)]);}else{self.ak_token_clear(o,t,"outside");}}
        }
    }
    pub(crate) fn ak_tokens_owner_deployed(&mut self,o:Uid){
        let Some(p)=self.ak_tokens_plan(o)else{return;};if !self.other_ak_tokens_runtime.initialized.insert(o){return;}
        let ti=self.world.op[o as usize].as_ref().unwrap().template as usize;
        let stock=if p.bound()&&self.other_ak_tokens_runtime.cooldowns.contains_key(&ti){0}else{p.initial.saturating_sub(self.ak_owned_tokens(o).len() as u32)};
        self.summon_reset_stock(o,stock,p.cap);
    }
    pub(crate) fn ak_tokens_tick(&mut self) {
        let owners:Vec<_>=self.live_ops.iter().copied().filter(|&o|self.world.alive[o as usize]&&self.ak_tokens_plan(o).is_some()).collect();
        for o in owners {let p=self.ak_tokens_plan(o).unwrap();let ti=self.world.op[o as usize].as_ref().unwrap().template as usize;
            self.ak_tokens_owner_deployed(o);
            if self.other_ak_tokens_runtime.cooldowns.get(&ti).is_some_and(|&end|self.play_time>=end){self.other_ak_tokens_runtime.cooldowns.remove(&ti);self.summon_reset_stock(o,p.initial,p.cap);}
            for t in self.ak_owned_tokens(o){self.ak_tokens_spawned(o,t);}
            self.ak_tokens_sync_owner(o,&p);
        }
        let ids:Vec<_>=self.other_ak_tokens_runtime.tokens.keys().copied().collect();
        for t in ids {
            let o=self.other_ak_tokens_runtime.tokens[&t].host;let Some(p)=self.ak_tokens_plan(o)else{continue;};
            if !self.world.alive[o as usize]&&self.world.alive[t as usize]{self.recycle_crowd_token(t);}
            if !self.world.alive[t as usize] {
                let was_death=crate::world::finish::is_death(self.world.finish_reason[t as usize]);let destroyed=self.other_ak_tokens_runtime.destroyed.remove(&t);
                if p.bound(){let ti=self.world.op[o as usize].as_ref().unwrap().template as usize;self.other_ak_tokens_runtime.cooldowns.insert(ti,self.play_time+p.respawn);if let Some(b)=self.skill_state(o).and_then(|s|s.active){self.remove_buff(b,"bound_token_departed");}
                    if was_death&&p.token_values.contains_key("value") {let centre=World::cell_of(self.world.pos[t as usize]);for e in self.live_hostiles(){let c=World::cell_of(self.world.pos[e as usize]);if self.world.alive[e as usize]&&self.target_side_matches(o,e,2)&&(c.row-centre.row).abs()<=1&&(c.col-centre.col).abs()<=1{self.deal_damage(t,e,p.t("value"),DamageType::True,Fp::ZERO,Fp::ZERO);self.literal_cc_status(t,e,"stun",p.t("stun"));}}}
                }
                if (was_death||destroyed)&&matches!(p.kind,Kind::DeviceAttack|Kind::DeviceSp|Kind::DeviceTurret)&&self.world.alive[o as usize] {let a=World::cell_of(self.world.pos[o as usize]);let b=World::cell_of(self.world.pos[t as usize]);if (a.row-b.row).abs()<=1&&(a.col-b.col).abs()<=1{if let Some(prob)=p.host_values.get("prob"){self.rng_rolls+=1;if self.rng.next_f64()<prob.to_f64(){self.summon_gain(o,1);}}}}
                let keys:Vec<_>=self.other_ak_tokens_runtime.held.keys().copied().filter(|&(s,d,_)|s==t||d==t).collect();for(s,d,k)in keys{self.ak_token_clear(s,d,k);}self.other_ak_tokens_runtime.tokens.remove(&t);continue;
            }
            let active=self.other_ak_tokens_runtime.active.contains_key(&o);
            if p.kind==Kind::DeviceAttack {
                let old=self.other_ak_tokens_runtime.tokens[&t].target;
                let valid=|b:&Self,a:Uid|b.world.alive[a as usize]&&b.world.unit_meta[a as usize].actual_character&&b.world.unit_meta[a as usize].token_host.is_none()&&b.ak_token_scope(t,a);
                let target=old.filter(|&a|valid(self,a)).or_else(||self.live_ops.iter().copied().find(|&a|valid(self,a)));
                if old!=target {if let Some(a)=old{self.ak_token_clear(t,a,"device_atk");}self.other_ak_tokens_runtime.tokens.get_mut(&t).unwrap().target=target;}
                if let Some(a)=target{self.ak_token_mod(t,a,"device_atk",vec![(Attr::Atk,FormulaItem::Multiplier,p.t("atk").mul(if active{p.v("fake_scale")}else{Fp::ONE}))]);}
            }
            if p.kind==Kind::DeviceSp {
                let interval=if active{p.v("fake_interval")}else{p.t("default.interval")};
                let state=self.other_ak_tokens_runtime.tokens.get_mut(&t).unwrap();if state.active!=active{state.active=active;state.next=self.play_time+interval;}
                let pulse=self.play_time>=state.next;if pulse{state.next+=interval;}
                let loss=self.play_time>=state.loss;if loss{state.loss+=Fp::ONE;}
                if loss{self.active_attack_hp_loss(t,self.world.stats[t as usize].max_hp.mul(if active{p.ts("s2.hp_ratio")}else{p.t("hp_ratio")}));}
                if !self.world.alive[t as usize]{continue;}
                if pulse{if let Some(a)=self.live_ops.iter().copied().find(|&a|self.world.unit_meta[a as usize].actual_character&&self.world.unit_meta[a as usize].token_host.is_none()&&self.ak_token_scope(t,a)){self.modify_entity_sp(a,Fp::ONE,false,"literal_device_sp");}}
            }
            if p.kind==Kind::DeviceTurret&&self.other_ak_tokens_runtime.tokens[&t].hits>=p.prepare_hits {self.ak_turret_fire(t,o,&p);}
        }
    }
    fn ak_turret_fire(&mut self,t:Uid,o:Uid,p:&Plan)->bool {
        let Some(target)=self.literal_cc_enemies(t,false).into_iter().find(|&e|self.target_side_matches(t,e,2))else{return false;};
        self.other_ak_tokens_runtime.tokens.get_mut(&t).unwrap().hits-=p.prepare_hits;
        self.active_attack_hp_loss(t,self.world.stats[t as usize].max_hp.mul(p.ts("hp_ratio")));
        let centre=self.world.pos[target as usize];let atk=self.world.stats[o as usize].atk;
        self.deal_damage(o,target,atk.mul(p.ts("atk_scale")),DamageType::Physical,Fp::ZERO,Fp::ZERO);
        // The token says 'small surrounding area' but gives no radius or
        // primary-target overlap rule: one tile, excluding the primary hit.
        for e in self.live_hostiles(){if e!=target&&self.world.alive[e as usize]&&self.target_side_matches(t,e,2)&&crate::route::distance(centre,self.world.pos[e as usize])<=Fp::ONE{self.deal_damage(o,e,atk.mul(p.ts("atk_scale_2")),DamageType::Physical,Fp::ZERO,Fp::ZERO);}}
        true
    }
    pub(crate) fn ak_tokens_friendly_hit(&mut self,src:Option<Uid>,t:Uid,normal:bool)->bool {
        let Some((o,p))=self.ak_token_host(t).filter(|(_,p)|p.kind==Kind::DeviceTurret)else{return false;};
        if let Some(src)=src.filter(|&s|self.target_side_matches(t,s,1)&&normal){self.ak_tokens_spawned(o,t);self.other_ak_tokens_runtime.tokens.get_mut(&t).unwrap().hits+=1;
            if self.world.op[src as usize].as_ref().is_some_and(|op|self.ops[op.template as usize].sub_profession=="craftsman"){
                // Repair quantity is not stated by the token's prose. Use
                // one fifth of device HP for a craftsman's normal repair hit.
                self.heal_ex(Some(src),t,self.world.stats[t as usize].max_hp.mul(Fp::from_data(0.2)),false);
            }
        }
        true // The token text explicitly forbids taking attack damage.
    }
    pub(crate) fn ak_tokens_damage_scale(&self,t:Uid,dtype:DamageType)->Fp {
        if dtype!=DamageType::Physical{return Fp::ONE;}let mut scale=Fp::ONE;
        for (&u,state) in &self.other_ak_tokens_runtime.tokens{if !self.world.alive[u as usize]{continue;}let Some(p)=self.ak_tokens_plan(state.host).filter(|p|p.kind==Kind::DeviceTurret)else{continue;};let op=self.world.op[u as usize].as_ref().unwrap();let(dr,dc)=crate::systems::deploy::rotate(0,-1,op.range_dir);let c=World::cell_of(self.world.pos[t as usize]);if c.row==op.tile.row+dr&&c.col==op.tile.col+dc&&self.target_side_matches(u,t,1){scale=scale.min(Fp::ONE-p.t("damage_resistance"));}}
        scale
    }
    pub(crate) fn ak_tokens_attack(&mut self,u:Uid)->bool {
        if self.ak_token_host(u).is_none()&&self.ak_tokens_plan(u).is_none(){return false;}
        if !self.entity_after_fsm(u){return true;}
        if let Some((o,p))=self.ak_token_host(u) {
            self.ak_tokens_spawned(o,u);self.op_cooldown_tick(u);
            if self.world.abnormal[u as usize]&(buff::ABN_STUNNED|buff::ABN_FROZEN|buff::ABN_LEVITATE|buff::ABN_PALSY|buff::ABN_SLEEP|buff::ABN_DISARMED)!=0{return true;}
            if matches!(p.kind,Kind::DeviceAttack|Kind::DeviceSp|Kind::DeviceTurret){return true;}
            if !self.normal_attack_ready(u,false,false){return true;}
            let active=self.other_ak_tokens_runtime.active.contains_key(&o);
            let mut ts=self.literal_cc_enemies(u,true);ts.retain(|&e|self.world.abnormal[e as usize]&buff::ABN_LEVITATE==0);
            if active&&p.kind==Kind::BoundAttack{ts=self.live_hostiles().iter().copied().filter(|&e|self.world.alive[e as usize]&&self.target_side_matches(u,e,2)&&self.world.blocked_by[e as usize]==Some(u)&&!self.world.enemy[e as usize].is_some_and(|e|e.flying)&&self.world.abnormal[e as usize]&buff::ABN_LEVITATE==0).collect();}
            else{ts.truncate(1);}
            if ts.is_empty(){return true;}
            let dtype=if active&&p.kind==Kind::BoundTrue{DamageType::True}else{self.world.attack[u as usize].unwrap().damage_type};
            for t in ts{self.active_attack_deliver(u,t,1,Fp::ONE,dtype,true);}self.world.attack[u as usize].as_mut().unwrap().timer.next();return true;
        }
        if let Some(p)=self.ak_tokens_plan(u) {
            if p.bound(){if !self.normal_attack_ready(u,false,false){return true;}let mut ts:Vec<_>=self.live_ops.iter().copied().filter(|&a|self.ak_token_scope(u,a)&&self.world.hp[a as usize]<self.world.stats[a as usize].max_hp&&(a==u||self.world.unit_meta[a as usize].token_host==Some(u)||self.world.abnormal[a as usize]&(buff::ABN_HEAL_FREE|buff::ABN_ALLY_TARGET_FREE)==0)).collect();ts.sort_by_key(|&a|(!(a==u||self.world.unit_meta[a as usize].token_host==Some(u)),self.world.hp[a as usize].div(self.world.stats[a as usize].max_hp),a));if let Some(t)=ts.first().copied(){self.heal_ex(Some(u),t,self.world.stats[u as usize].atk,false);self.world.attack[u as usize].as_mut().unwrap().timer.next();}return true;}
            if self.other_ak_tokens_runtime.active.contains_key(&u){if !self.normal_attack_ready(u,false,false){return true;}let mut ts=self.select_operator_targets(u,1);if p.kind==Kind::DeviceSp{let blocked:Vec<_>=self.live_hostiles().iter().copied().filter(|&e|self.world.alive[e as usize]&&self.world.blocked_by[e as usize]==Some(u)).collect();if !blocked.is_empty(){ts=blocked;}}if ts.is_empty(){return true;}let scale=if p.kind==Kind::DeviceAttack{p.v("attack@atk_scale")}else{Fp::ONE};for t in ts{self.active_attack_deliver(u,t,1,scale,self.world.attack[u as usize].unwrap().damage_type,true);}self.world.attack[u as usize].as_mut().unwrap().timer.next();return true;}
        }
        false
    }
    /// Used by the ordinary attack-side candidate producer. It grants the
    /// explicit friendly-target exception only when no hostile is in range;
    /// the caller still runs its ordinary FSM, cooldown and hit delivery.
    pub(crate) fn ak_turret_targetable(&self,source:Uid,target:Uid)->bool {
        self.world.unit_meta[source as usize].actual_character
            &&self.world.unit_meta[source as usize].token_host.is_none()
            &&self.target_side_matches(source,target,1)
            &&self.ak_token_host(target).is_some_and(|(_,p)|p.kind==Kind::DeviceTurret)
            &&self.literal_cc_enemies(source,false).is_empty()
    }
    pub(crate) fn ak_tokens_on_kill(&mut self,killer:Option<Uid>,victim:Uid) {let Some(t)=killer else{return;};let Some((o,p))=self.ak_token_host(t).filter(|(_,p)|p.kind==Kind::BoundTrue)else{return;};if self.target_side_matches(t,victim,2){if let Some(a)=self.other_ak_tokens_runtime.active.get_mut(&o){a.killed=true;}}let _=p;}
    pub(crate) fn ak_tokens_finish(&mut self,o:Uid,p:&Plan,why:&str) {
        let Some(active)=self.other_ak_tokens_runtime.active.remove(&o)else{return;};let tokens=self.ak_owned_tokens(o);
        if p.kind==Kind::BoundTrue&&!active.killed&&!matches!(why,"owner_dead"|"withdraw"|"retreat"|"fake_death"){for &t in &tokens{self.active_attack_hp_loss(t,self.world.stats[t as usize].max_hp.mul(p.v("attack@hp_ratio")));}}
        for &t in &tokens{self.ak_token_clear(o,t,"boost");}
        if p.kind==Kind::DeviceSp&&self.world.alive[o as usize]{self.summon_gain(o,1);}
        if matches!(p.kind,Kind::DeviceAttack|Kind::Shadow){for t in tokens{if self.world.alive[t as usize]{if p.kind==Kind::DeviceAttack{self.other_ak_tokens_runtime.destroyed.insert(t);}self.recycle_crowd_token(t);}}}
        self.ak_tokens_sync_owner(o,p);
    }
}
