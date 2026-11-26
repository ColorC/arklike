//! [STUB ActiveBuffAbility/RotateAroundMovement] Text areas and persistent
//! units use play time, ordinary damage, Buffs and real token/enemy entities.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{BuffSpec,SourceKind},
    data::DamageType,event::{Sink,Side},fp::Fp,prefab_active_field::{Kind,Plan},world::{Uid,World,EnemyComp}};
use std::collections::BTreeMap;
#[derive(Default)]pub(crate) struct Runtime {
    states:BTreeMap<Uid,State>,slows:BTreeMap<(Uid,Uid),Slow>,candles:BTreeMap<Uid,Candle>,
    candle_attack:Option<Uid>,
}
#[derive(Default)]struct State {
    tiles:Vec<crate::data::Cell>,next:Fp,last_time:Fp,drone:Option<Uid>,hits:u32,shots:u32,given:i64,
    held:BTreeMap<Uid,u32>,orbs:Vec<Orb>,
}
struct Orb {angle:f64,ready:Fp}
struct Slow {count:u32,value:Fp,end:Fp,buff:Option<u32>}
#[derive(Clone,Copy)]struct Candle {owner:Uid,original:Uid}
impl<S:Sink> Battle<S>{
    fn active_field_plan(&self,owner:Uid)->Option<Plan>{self.active_buff_text_plan(owner)?.field.clone()}
    fn active_field_running(&self,owner:Uid)->bool{self.world.alive[owner as usize]&&self.skill_state(owner).is_some_and(|s|s.active.is_some())}
    pub(super) fn active_field_cast(&mut self,owner:Uid,p:&Plan){
        let mut state=State{next:self.play_time+Fp::ONE,last_time:self.play_time,..Default::default()};
        if p.kind==Kind::Drone{state.next=self.play_time+self.world.attack[owner as usize].unwrap().timer.period;}
        if p.kind==Kind::Union {state.next=self.play_time+p.v("closur_s_3[add_cost_period].interval");}
        if p.kind==Kind::Orbit {
            let cap=p.t("cnt").floor_int() as usize+3;
            // The skill grants six immediately, capped at the raised limit.
            state.orbs=(0..(p.v("extra_cnt").floor_int() as usize).min(cap)).map(|i|Orb{angle:i as f64*360.0/cap as f64,ready:self.play_time}).collect();
        }
        self.active_field_runtime.states.insert(owner,state);
        if p.kind==Kind::Candle {self.active_field_make_candles(owner,p);}
        self.tick_active_field();
    }
    fn active_field_union_range(&mut self,owner:Uid,p:&Plan){
        let points:Vec<_>=self.live_ops.iter().copied().filter(|&t|self.world.alive[t as usize]&&self.world.unit_meta[t as usize].token_host==Some(owner)).collect();
        let mut sources=vec![owner];
        for t in self.live_ops.clone(){
            if t==owner||!self.world.alive[t as usize]||!self.target_side_matches(owner,t,1)||self.world.unit_meta[t as usize].token_host==Some(owner){continue;}
            let cell=World::cell_of(self.world.pos[t as usize]);
            if points.iter().any(|&point|{let op=self.world.op[point as usize].as_ref().unwrap();p.token_range.iter().any(|&(r,c)|{let(r,c)=super::deploy::rotate(r,c,op.range_dir);cell.row==op.tile.row+r&&cell.col==op.tile.col+c})}){sources.push(t);}
        }
        let mut bits=crate::grid_range::GridRange::new(self.level.width,self.level.height);
        for s in sources{let op=self.world.op[s as usize].as_ref().unwrap();for &(r,c) in &self.ops[op.template as usize].range{
            let(r,c)=super::deploy::rotate(r,c,op.range_dir);let(r,c)=(r+op.tile.row,c+op.tile.col);
            bits.insert(crate::data::Cell{row:r,col:c});
        }}
        self.world.op[owner as usize].as_mut().unwrap().range_bits=bits;
    }
    pub(super) fn active_field_attack(&mut self,owner:Uid,p:&Plan)->bool{
        if p.kind==Kind::Orbit{return true;}
        if p.kind==Kind::Union{self.active_field_union_range(owner,p);}
        let u=owner as usize;let base=self.active_buff_text_plan(owner).unwrap();
        let mut targets=if p.kind==Kind::Candle {
            // The normal attack remains an area attack; its group selector
            // includes the caster's linked candles as additional targets.
            let mut t=self.select_operator_targets(owner,usize::MAX);
            t.extend(self.active_field_runtime.candles.iter().filter(|(_,c)|c.owner==owner).map(|(&t,_)|t).filter(|&t|self.world.alive[t as usize]&&self.active_extra_scope(owner,t)));t
        }else{self.select_operator_targets(owner,usize::MAX)};
        if p.kind==Kind::Freeling{targets.sort_by_key(|&t|self.world.blocked_by[t as usize].is_some());}
        let cap=if p.kind==Kind::Union {let s=&self.active_field_runtime.states[&owner];1+(s.shots/p.v("attack_trigger_cnt").floor_int() as u32).min(p.v("max_trigger_cnt").floor_int() as u32)}else{base.attack.max_target};
        if p.kind!=Kind::Candle{targets.truncate(cap as usize);}let Some(&first)=targets.first()else{return true;};
        self.world.op_cast[u]=None;self.world.op_state[u]=super::combat::OP_IDLE;
        self.world.attack[u].as_mut().unwrap().timer.next();
        if p.kind==Kind::Freeling{
            let cell=World::cell_of(self.world.pos[first as usize]);
            if self.level.tile(cell).is_some_and(|t|t.buildable&1!=0&&t.walkable()){
                self.refresh_or_spawn_ephemeral(owner,cell,self.play_time+Fp::from_int(25));
            }
            // Text gives no numeric splash radius: enlarged splash is 1.5
            // tiles, compared with the ordinary one-tile caster splash.
            targets=self.live_hostiles().iter().copied().filter(|&t|self.world.alive[t as usize]&&self.target_side_matches(owner,t,2)&&self.world.abnormal[t as usize]&crate::buff::ABN_TARGET_FREE_SET==0&&crate::route::distance(self.world.pos[first as usize],self.world.pos[t as usize])<=Fp::from_data(1.5)).collect();
        }
        for (index,t) in targets.iter().copied().enumerate(){
            let dtype=if p.kind==Kind::Union{DamageType::Physical}else{self.world.attack[u].unwrap().damage_type};
            let previous=self.active_field_runtime.candle_attack;
            if p.kind==Kind::Candle{self.active_field_runtime.candle_attack=Some(owner);}
            self.active_attack_deliver(owner,t,1,base.attack.scale,dtype,index==0);
            self.active_field_runtime.candle_attack=previous;
            if p.kind==Kind::Erosion&&self.world.alive[t as usize]{
                self.active_attack_deliver(owner,t,1,p.v("attack@extra_atk_scale"),DamageType::Physical,false);
                self.element_damage(owner,t,2,p.v("attack@ep_damage_ratio"));
            }
            if p.kind==Kind::Burn{
                let tile=World::cell_of(self.world.pos[t as usize]);let s=self.active_field_runtime.states.get_mut(&owner).unwrap();if !s.tiles.contains(&tile){s.tiles.push(tile);}
            }
            if p.kind==Kind::Drone{self.active_field_drone_stun(owner,t,p);}
            if p.kind==Kind::Union&&self.world.alive[t as usize]{
                let key=(owner,t);let count=(self.active_field_runtime.slows.get(&key).map_or(0,|s|s.count)+1).min(p.v("attack@max_stack_cnt").floor_int() as u32);
                if let Some(old)=self.active_field_runtime.slows.remove(&key){if let Some(b)=old.buff{self.remove_buff(b,"literal_slow_stack");}}
                self.active_field_runtime.slows.insert(key,Slow{count,value:p.v("attack@slow_down").mul(Fp::from_int(count as i64)).min(p.v("attack@slow_down_max")),end:self.play_time+p.v("attack@slow_down_time"),buff:None});
            }
        }
        if p.kind==Kind::Burn&&self.world.alive[u]{
            // One loss per attack, irrespective of the number of targets.
            self.active_attack_hp_loss(owner,self.world.stats[u].max_hp.mul(p.v("attack@hp_ratio")));
        }
        if p.kind==Kind::Union{self.active_field_runtime.states.get_mut(&owner).unwrap().shots+=1;self.active_field_sync_slow();}
        true
    }
    fn active_field_drone_stun(&mut self,owner:Uid,target:Uid,p:&Plan){
        if self.world.alive[target as usize]&&self.active_extra_roll(p.v("attack@prob")){self.literal_cc_status(owner,target,"stun",p.v("attack@stun"));}
    }
    pub(crate) fn literal_field_slow_factor(&self,target:Uid)->Fp{
        Fp::ONE-self.active_field_runtime.slows.iter().filter(|((_,t),s)|*t==target&&s.end>self.play_time).map(|(_,s)|s.value).max().unwrap_or(Fp::ZERO)
    }
    fn active_field_sync_slow(&mut self){
        let mut slows=std::mem::take(&mut self.active_field_runtime.slows);
        // Same named slowdown uses its strongest source, not addition.
        let targets:Vec<_>=slows.keys().map(|&(_,t)|t).collect();
        for t in targets{
            let max=slows.iter().filter(|((_,dst),s)|*dst==t&&s.end>self.play_time&&self.world.alive[t as usize]).map(|(_,s)|s.value).max().unwrap_or(Fp::ZERO);
            let mut winner=false;
            for (&(owner,dst),s) in slows.iter_mut().filter(|((_,dst),_)|*dst==t){
                let desired=if s.end>self.play_time&&s.value==max&&!winner&&max>Fp::ZERO{winner=true;true}else{false};
                let mods=vec![(Attr::MoveSpeed,FormulaItem::Multiplier,-max),(Attr::AttackSpeed,FormulaItem::Multiplier,-max)];
                let current=s.buff.is_some_and(|b|!self.buffs.insts[b as usize].finished&&self.buffs.spec_of(b).mods==mods);
                if (!desired||!current)&&s.buff.is_some(){self.remove_buff(s.buff.take().unwrap(),"literal_slow_refresh");}
                if desired&&!current{let spec=self.buffs.register(BuffSpec::simple("literal_slowdown",SourceKind::Skill,None,mods));s.buff=self.add_buff(spec,dst,Some(owner));}
            }
        }
        slows.retain(|(_,t),s|s.end>self.play_time&&self.world.alive[*t as usize]);self.active_field_runtime.slows=slows;
    }
    pub(crate) fn tick_active_field(&mut self){
        // Normal microdust also exists before/after this skill. The trait
        // respawns consumed orbs after the selected talent cooldown.
        for owner in self.live_ops.clone(){
            if self.active_field_plan(owner).is_some_and(|p|p.kind==Kind::Orbit)&&!self.active_field_runtime.states.contains_key(&owner){
                let p=self.active_field_plan(owner).unwrap();let count=p.t("cnt").floor_int() as usize;
                self.active_field_runtime.states.insert(owner,State{last_time:self.play_time,orbs:(0..count).map(|i|Orb{angle:i as f64*360.0/count as f64,ready:self.play_time}).collect(),..Default::default()});
            }
        }
        let owners:Vec<_>=self.active_field_runtime.states.keys().copied().collect();
        for owner in owners{
            if !self.world.alive[owner as usize]{continue;}
            let Some(p)=self.active_field_plan(owner)else{continue;};let running=self.active_field_running(owner);
            if !running&&p.kind!=Kind::Orbit{continue;}
            let mut s=self.active_field_runtime.states.remove(&owner).unwrap();
            let elapsed=self.play_time-s.last_time;s.last_time=self.play_time;
            if p.kind==Kind::Union{
                self.active_field_union_range(owner,&p);
                while s.next<=self.play_time&&s.given<p.v("cost_period").floor_int(){
                    let gain=p.v("closur_s_3[add_cost_period].cost").floor_int().min(p.v("cost_period").floor_int()-s.given);s.given+=gain;s.next+=p.v("closur_s_3[add_cost_period].interval");
                    let pre=self.cost;self.cost=(self.cost+gain).min(self.level.options.max_cost.max(pre));if self.cost!=pre{self.emit_cost_change(Some(owner),"literal_union_periodic",pre,self.cost);}
                }
            }
            if p.kind==Kind::Burn{
                let targets:Vec<_>=self.live_hostiles().iter().copied().filter(|&t|self.world.alive[t as usize]&&self.target_side_matches(owner,t,2)&&s.tiles.contains(&World::cell_of(self.world.pos[t as usize]))).collect();
                self.active_field_aura(owner,&mut s,&targets,"literal_burning_ground",vec![(Attr::MoveSpeed,FormulaItem::Multiplier,p.v("move_speed"))]);
                if s.next<=self.play_time{s.next+=Fp::ONE;for t in targets{
                    let hp=self.world.hp[t as usize];self.deal_damage(owner,t,self.world.stats[owner as usize].atk.mul(p.v("atk_scale")),DamageType::Magical,Fp::ZERO,Fp::ZERO);
                    let damage=(hp-self.world.hp[t as usize]).max(Fp::ZERO);self.element_add(owner,t,3,damage.mul(p.v("element_damage_scale")),p.v("element_damage_scale"));
                }}
            }
            if p.kind==Kind::Erosion{
                for t in self.live_hostiles(){if self.world.alive[t as usize]&&self.target_side_matches(owner,t,2)&&self.active_extra_scope(owner,t)&&self.world.element[t as usize].until[2]>self.play_time{self.world.element[t as usize].until[2]=(self.world.element[t as usize].until[2]-elapsed.mul(p.v("attack@ep_break_recover_speed"))).max(self.play_time);}}
            }
            if p.kind==Kind::Drone&&s.next<=self.play_time{
                // One released floating unit; its independent period follows
                // the owner's attack-speed-adjusted interval (trait prose).
                s.next+=self.world.attack[owner as usize].unwrap().timer.period;
                if s.drone.is_none_or(|t|!self.world.alive[t as usize]){s.drone=self.select_operator_targets(owner,1).first().copied();s.hits=0;}
                if let Some(t)=s.drone{
                    let scale=(p.t("init_atk_scale")+p.t("delta_atk_scale").mul(Fp::from_int(s.hits as i64))).min(p.t("max_atk_scale"));
                    self.active_attack_deliver(owner,t,1,scale,DamageType::Magical,false);s.hits=(s.hits+1).min(p.t("max_stack_cnt").floor_int() as u32);self.active_field_drone_stun(owner,t,&p);
                }
            }
            if p.kind==Kind::Orbit{
                if running{
                    let targets:Vec<_>=self.live_ops.iter().copied().filter(|&t|t!=owner&&self.world.alive[t as usize]&&self.target_side_matches(owner,t,1)&&self.active_extra_scope(owner,t)&&self.world.op[t as usize].as_ref().is_some_and(|o|self.ops[o.template as usize].sub_profession!="bard")).collect();
                    let value=self.world.stats[owner as usize].atk.mul(p.v("attack@atk"));
                    self.active_field_aura(owner,&mut s,&targets,"inspire_atk",vec![(Attr::Atk,FormulaItem::FinalAddition,value)]);
                }
                let radius=if running{p.v("outside_radius")}else{p.t("range_radius")};let origin=self.world.pos[owner as usize];
                for orb in &mut s.orbs{
                    // RotateAroundMovement's own asset speed is 150 deg/s;
                    // collision radius is assumed 0.25 tile where prose is silent.
                    orb.angle=(orb.angle+150.0*elapsed.to_f64())%360.0;
                    if orb.ready>self.play_time{continue;}
                    let a=orb.angle.to_radians();let pos=(origin.0+Fp::from_data(a.cos()).mul(radius),origin.1+Fp::from_data(a.sin()).mul(radius));
                    if running{
                        if let Some(t)=self.live_hostiles().iter().copied().find(|&t|self.world.alive[t as usize]&&self.target_side_matches(owner,t,2)&&self.world.abnormal[t as usize]&crate::buff::ABN_TARGET_FREE_SET==0&&crate::route::distance(pos,self.world.pos[t as usize])<=Fp::from_data(0.25)){
                            self.deal_damage(owner,t,self.world.stats[owner as usize].atk.mul(p.v("atk_scale")),DamageType::True,Fp::ZERO,Fp::ZERO);self.literal_cc_status(owner,t,"root",p.v("unmoveable_duration"));orb.ready=self.play_time+Fp::from_int(2);
                        }
                    }else if let Some(t)=self.live_ops.iter().copied().find(|&t|t!=owner&&self.world.alive[t as usize]&&self.target_side_matches(owner,t,1)&&crate::route::distance(pos,self.world.pos[t as usize])<=Fp::from_data(0.25)){
                        let spec=self.buffs.register(BuffSpec::simple("literal_orb_trait_heal",SourceKind::Talent,Some(p.t("talent_duration")),vec![]));
                        // Marker is consumed by the ordinary bard healing hook.
                        self.add_buff(spec,t,Some(owner));orb.ready=self.play_time+p.t("cooldown");
                    }
                }
            }
            self.active_field_runtime.states.insert(owner,s);
        }
        self.active_field_sync_slow();
    }
    fn active_field_aura(&mut self,owner:Uid,s:&mut State,targets:&[Uid],key:&str,mods:Vec<(Attr,FormulaItem,Fp)>){
        let stale:Vec<_>=s.held.keys().copied().filter(|t|!targets.contains(t)).collect();for t in stale{self.remove_buff(s.held.remove(&t).unwrap(),"literal_field_leave");}
        for &t in targets{
            if s.held.get(&t).is_some_and(|&b|!self.buffs.insts[b as usize].finished&&self.buffs.spec_of(b).mods==mods){continue;}
            if let Some(b)=s.held.remove(&t){self.remove_buff(b,"literal_field_refresh");}
            let mut spec=BuffSpec::simple(key,SourceKind::Skill,None,mods.clone());if key=="inspire_atk"{spec.priority=mods[0].2.mul(Fp::from_int(1000)).floor_int();}
            let spec=self.buffs.register(spec);if let Some(b)=self.add_buff(spec,t,Some(owner)){s.held.insert(t,b);}
        }
    }
    pub(crate) fn active_field_can_affect(&self,source:Option<Uid>,target:Uid)->bool{self.active_field_runtime.candles.get(&target).is_none_or(|c|source==Some(c.owner))}
    pub(crate) fn active_field_heal_scale(&self,source:Option<Uid>,target:Uid)->Fp{
        let Some(owner)=source else{return Fp::ONE;};
        if self.buffs.contains_enabled(target,"literal_orb_trait_heal",Some(owner)){
            if let Some(p)=self.active_field_plan(owner).filter(|p|p.kind==Kind::Orbit){return p.t("attack@trait_mul");}
        }Fp::ONE
    }
    pub(crate) fn active_field_damage_floor(&self,source:Option<Uid>,target:Uid,amount:Fp,attack:Option<crate::damage_context::SourceAttackType>)->Fp{
        let own_attack=attack==Some(crate::damage_context::SourceAttackType::NORMAL)||source.is_some()&&source==self.active_field_runtime.candle_attack;
        if self.active_field_runtime.candles.get(&target).is_some_and(|c|source==Some(c.owner))&&own_attack{amount.max(self.world.stats[source.unwrap() as usize].atk.mul(Fp::from_data(0.35)))}else{amount}
    }
    pub(crate) fn active_field_after_damage(&mut self,source:Option<Uid>,target:Uid,amount:Fp){
        let Some(c)=self.active_field_runtime.candles.get(&target).copied().filter(|c|source==Some(c.owner))else{return;};
        if self.world.hp[target as usize]<=Fp::ZERO{self.active_field_runtime.candles.remove(&target);}
        if self.world.alive[c.original as usize]&&amount>Fp::ZERO{self.active_attack_hp_loss(c.original,amount);}
    }
    fn active_field_make_candles(&mut self,owner:Uid,p:&Plan){
        let template=self.level.enemies.iter().position(|e|e.key==p.extra_enemy).expect("preloaded linked enemy");
        let mut targets=self.select_operator_targets(owner,usize::MAX);targets.retain(|&t|self.world.enemy[t as usize].is_some_and(|e|!e.flying));targets.sort_by_key(|&t|std::cmp::Reverse(self.world.hp[t as usize]));targets.truncate(p.v("attack@max_target").floor_int() as usize);
        for original in targets{
            let t=original as usize;let st=self.world.stats[t];let mut a=self.world.attrs[t];
            a.raw[Attr::MaxHp.idx()]=self.world.hp[t].mul(p.v("attack@max_hp_scale"));a.raw[Attr::Def.idx()]=st.def.mul(p.v("attack@def_scale"));a.raw[Attr::MagicResistance.idx()]=st.res.mul(p.v("attack@magic_resistance_scale"));a.recompute(std::iter::empty());
            let uid=self.world.spawn(Side::Enemy,template as u16,self.world.pos[t],a);let u=uid as usize;
            self.world.unit_meta[u]=crate::world::UnitMeta{native_kind:"Enemy",player_side:2,category:1,id:p.extra_enemy.clone(),created_time:self.play_time,token_host:Some(owner),actual_character:false,predefined:true,filter_tags:vec![]};
            self.world.enemy[u]=Some(EnemyComp{template:template as u16,block_cost:0,apply_way:0,range_radius:Fp::ZERO,life_point_reduce:0,flying:false,unblockable:true,unharmful:true,always_count_as_killed:false});
            let pos=self.world.pos[u];let hp=self.world.hp[u];let r=self.world.uref(uid);self.emit(crate::event::Kind::Spawn,Some(r),None,||crate::event::Payload::Spawn{route:usize::MAX,x:pos.0,y:pos.1,hp,action:(usize::MAX,usize::MAX,usize::MAX),attrs:a,summoner:Some(owner)});
            self.buffs.ensure_owner(uid);self.active_field_runtime.candles.insert(uid,Candle{owner,original});
            let mut spec=BuffSpec::simple("literal_linked_candle",SourceKind::Skill,None,vec![]);spec.abnormal=crate::buff::ABN_TARGET_FREE|crate::buff::ABN_HEAL_FREE;spec.native_abnormal_flags=Ok((1i64<<2)|(1i64<<7));
            let spec=self.buffs.register(spec);self.add_buff(spec,uid,Some(owner));
        }
    }
    pub(crate) fn active_field_unit_finish(&mut self,uid:Uid){
        let linked:Vec<_>=self.active_field_runtime.candles.iter().filter(|(&t,c)|t==uid||c.original==uid||c.owner==uid).map(|(&t,_)|t).collect();
        for t in linked{self.active_field_runtime.candles.remove(&t);if t!=uid&&self.world.alive[t as usize]{self.finish_unit_code(t,None,"withdraw",crate::world::finish::WITHDRAW);}}
    }
    pub(super) fn finish_active_field(&mut self,owner:Uid,why:&str){
        if matches!(why,"owner_dead"|"retreat"|"fake_death"){self.finish_literal_field_tokens(owner);}
        if let Some(s)=self.active_field_runtime.states.remove(&owner){for(_,b)in s.held{self.remove_buff(b,"literal_field_end");}}
        let candles:Vec<_>=self.active_field_runtime.candles.iter().filter(|(_,c)|c.owner==owner).map(|(&t,_)|t).collect();for t in candles{self.active_field_runtime.candles.remove(&t);if self.world.alive[t as usize]{self.finish_unit_code(t,None,"withdraw",crate::world::finish::WITHDRAW);}}
        if !matches!(why,"owner_dead"|"retreat"|"fake_death"){self.rebuild_range(owner);}
    }
}
