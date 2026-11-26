//! [STUB ActiveBuffAbility/ChainProjectile/ReturnProjectile] Shared normal
//! attacks, typed damage, Buff control, HP loss and play-time projectile paths.
use crate::{battle::Battle,data::DamageType,event::Sink,fp::Fp,prefab_active_lp_attack::{Kind,Plan},world::{Uid,World}};
use std::collections::{BTreeMap,BTreeSet};
#[derive(Default)]pub(crate) struct Runtime {flights:Vec<Flight>,dots:BTreeMap<(Uid,Uid),Dot>}
struct Flight {owner:Uid,target:Uid,pos:(Fp,Fp),direction:(Fp,Fp),phase:u8,ahead:Fp,plan:Plan,seen:BTreeSet<Uid>}
struct Dot {next:Fp,stacks:Vec<(Fp,Fp)>}
impl<S:Sink> Battle<S>{
    pub(super) fn active_lp_attack_cast(&mut self,_owner:Uid,_p:&Plan){}
    pub(super) fn finish_active_lp_attack(&mut self,_owner:Uid){
        // Fired projectiles and the explicitly sixteen-second poison retain
        // their own lifetimes when the casting skill has already ended.
    }
    fn lp_enemy_valid(&self,owner:Uid,t:Uid)->bool{self.world.alive[t as usize]&&self.target_side_matches(owner,t,2)&&self.world.abnormal[t as usize]&crate::buff::ABN_TARGET_FREE_SET==0}
    fn lp_attack_restart(&mut self,owner:Uid){let u=owner as usize;self.world.op_cast[u]=None;self.world.op_state[u]=super::combat::OP_IDLE;self.world.attack[u].as_mut().unwrap().timer.next();}
    fn lp_chain(&mut self,owner:Uid,first:Uid,p:&Plan){
        let cap=if p.kind==Kind::ChainFull{p.tr("attack@max_target")}else{p.v("attack@max_target")}.floor_int().max(1) as usize;
        let mut visited=BTreeSet::new();let mut current=first;let mut scale=Fp::ONE;
        for i in 0..cap{
            if !self.world.alive[current as usize]{break;}
            self.active_attack_deliver(owner,current,1,scale,DamageType::Magical,i==0);
            self.literal_cc_status(owner,current,"sluggish",p.tr("attack@sluggish"));
            visited.insert(current);
            if p.kind!=Kind::ChainFull{scale=scale.mul(Fp::from_data(0.85));}
            // The prose leaves target order unspecified: nearest different
            // living enemy, stable UID tie; repetition only for the repeat clause.
            let next=self.live_hostiles().iter().copied().filter(|&t|t!=current&&self.lp_enemy_valid(owner,t)
                &&(p.kind==Kind::ChainRepeat||!visited.contains(&t))&&crate::route::distance(self.world.pos[current as usize],self.world.pos[t as usize])<=p.radius)
                .min_by_key(|&t|(crate::route::distance(self.world.pos[current as usize],self.world.pos[t as usize]),t));
            let Some(t)=next else{break;};current=t;
        }
    }
    fn lp_fixed_point(&self,owner:Uid)->(Fp,Fp){
        let o=self.world.op[owner as usize].as_ref().unwrap();let ti=o.template as usize;
        let c=self.ops[ti].range.iter().filter(|&&(r,_)|r==0).map(|&(_,c)|c).max().expect("forward firing cell");
        let(r,c)=super::deploy::rotate(0,c,o.range_dir);(Fp::from_int((o.tile.col+c) as i64),Fp::from_int((o.tile.row+r) as i64))
    }
    pub(super) fn active_lp_attack_run(&mut self,owner:Uid,p:&Plan)->bool{
        let u=owner as usize;
        if matches!(p.kind,Kind::ReturnLine|Kind::ReturnBurst)&&self.active_lp_attack_runtime.flights.iter().any(|f|f.owner==owner){return true;}
        let targets=self.select_operator_targets(owner,usize::MAX);
        if p.kind==Kind::FixedBomb{
            let center=self.lp_fixed_point(owner);self.lp_attack_restart(owner);
            for t in self.live_hostiles(){if !self.lp_enemy_valid(owner,t){continue;}
                let d=crate::route::distance(center,self.world.pos[t as usize]);if d>p.radius{continue;}
                let scale=if d<=p.v("attack@dist"){p.v("attack@atk_scale")}else{p.v("attack@atk_scale_2")};
                self.active_attack_deliver(owner,t,1,scale,DamageType::Physical,false);
            }
            self.gain_sp(owner,2);self.phoenix54_active_lp_replay(owner,p);return true;
        }
        let Some(&first)=targets.first()else{return true;};self.lp_attack_restart(owner);
        if matches!(p.kind,Kind::ChainFull|Kind::ChainMore|Kind::ChainRepeat){self.lp_chain(owner,first,p);return true;}
        if matches!(p.kind,Kind::ReturnLine|Kind::ReturnBurst){
            let cnt=if p.kind==Kind::ReturnBurst{p.v("cnt").floor_int().max(1)}else{1};
            for _ in 0..cnt{self.active_lp_attack_runtime.flights.push(Flight{owner,target:first,pos:self.world.pos[u],direction:(Fp::ZERO,Fp::ZERO),phase:0,ahead:Fp::ZERO,plan:p.clone(),seen:BTreeSet::new()});}
            // The shot consumes the normal spell once; every projectile hit
            // still passes through ordinary damage settlement at arrival.
            self.gain_sp(owner,2);return true;
        }
        if matches!(p.kind,Kind::TalentRoot|Kind::TalentStun){
            let mut talent_targets=targets.clone();talent_targets.sort_by_key(|&t|(self.world.hp[t as usize],t));
            let n=self.mode54_lowest_count(owner,(p.ta("attack@max_target")+p.v("attack@max_target")).floor_int().max(0) as usize);
            for(i,&t) in targets.iter().enumerate(){self.active_attack_deliver(owner,t,1,Fp::ONE,DamageType::Physical,i==0);}
            for t in talent_targets.into_iter().filter(|&t|self.world.alive[t as usize]).take(n).collect::<Vec<_>>(){
                self.active_attack_deliver(owner,t,1,p.ta("attack@mizuki_t_1.atk_scale"),DamageType::Magical,false);
                self.mode54_lowest_hit(owner,t);
                self.literal_cc_status(owner,t,if p.kind==Kind::TalentRoot{"root"}else{"stun"},p.v(if p.kind==Kind::TalentRoot{"attack@unmovable"}else{"attack@stun"}));
            }
            if p.kind==Kind::TalentStun&&targets.len()<3{self.active_attack_hp_loss(owner,self.world.stats[u].max_hp.mul(p.v("attack@hp_ratio")));}
            return true;
        }
        if p.kind==Kind::SplashLevitate{
            self.active_attack_deliver(owner,first,1,Fp::ONE,DamageType::Physical,true);
            for t in self.live_hostiles(){
                if t==first||!self.lp_enemy_valid(owner,t)||crate::route::distance(self.world.pos[first as usize],self.world.pos[t as usize])>p.tr("attack@ability_range_radius"){continue;}
                self.active_attack_deliver(owner,t,1,p.tr("attack@atk_scale_2"),DamageType::Physical,false);
                if self.world.enemy[t as usize].is_some()&&self.effective_enemy_mass(t)<=p.v("attack@value").floor_int(){
                    self.literal_cc_status(owner,t,"levitate",p.v("attack@levitate_duration"));
                }
            }
            return true;
        }
        let cap=if p.kind==Kind::LowExtra{2}else{1};
        for(i,t) in targets.into_iter().take(cap).enumerate(){
            // Assumption: the low-HP condition is read before this normal hit.
            let low=self.world.hp[t as usize]<self.world.stats[t as usize].max_hp.mul(p.v("attack@hp_ratio"));
            let scale=if p.kind==Kind::CurrentLoss{p.v("attack@atk_scale")}else{Fp::ONE};
            self.active_attack_deliver(owner,t,1,scale,DamageType::Physical,i==0);
            if p.kind==Kind::LowExtra&&low&&self.world.alive[t as usize]{
                self.deal_damage(owner,t,self.world.stats[u].atk,DamageType::Physical,self.attacker_pen_ratio(owner,DamageType::Physical),p.v("attack@def_penetrate_fixed"));
            }
            if p.kind==Kind::CurrentLoss&&self.world.alive[u]{self.active_attack_hp_loss(owner,self.world.hp[u].mul(p.v("attack@hp_ratio")));}
            if p.kind==Kind::CostDot{
                let dot=self.active_lp_attack_runtime.dots.entry((owner,t)).or_insert_with(||Dot{next:self.play_time+Fp::ONE,stacks:vec![]});
                dot.stacks.retain(|&(end,_)|end>self.play_time);
                // Assumption: each poison application snapshots the current
                // attack and owns the stated sixteen-second lifetime.
                let stack=(self.play_time+p.v("attack@duration_2"),self.world.stats[u].atk.mul(p.v("attack@atk_scale_2")));
                if dot.stacks.len()<p.v("attack@max_cnt").floor_int() as usize{dot.stacks.push(stack);}else{
                    // Assumption: at cap, refresh the earliest expiring application
                    // preserves ten stacks without creating an eleventh.
                    dot.stacks.sort_by_key(|&(end,_)|end);dot.stacks[0]=stack;
                }
                let pre=self.cost;self.cost=(pre+p.v("cost").floor_int()).min(self.level.options.max_cost);self.emit_cost_change(Some(owner),"literal_attack_cost_dot",pre,self.cost);
            }
        }
        true
    }
    fn lp_segment_distance(a:(Fp,Fp),b:(Fp,Fp),p:(Fp,Fp))->Fp{
        let (dx,dy)=(b.0-a.0,b.1-a.1);let d=dx.mul(dx)+dy.mul(dy);let t=if d>Fp::ZERO{((p.0-a.0).mul(dx)+(p.1-a.1).mul(dy)).div(d).max(Fp::ZERO).min(Fp::ONE)}else{Fp::ZERO};
        crate::route::distance((a.0+dx.mul(t),a.1+dy.mul(t)),p)
    }
    pub(crate) fn tick_active_lp_attack(&mut self){
        let mut flights=std::mem::take(&mut self.active_lp_attack_runtime.flights);let mut returned=vec![];
        for f in &mut flights{
            let o=f.owner as usize;if !self.world.alive[o]{f.phase=3;continue;}
            let prev=f.pos;let step=f.plan.speed.mul(self.dt);let returning=f.phase==2;
            if f.phase==1{
                f.ahead-=self.dt;f.pos=(f.pos.0+f.direction.0.mul(step),f.pos.1+f.direction.1.mul(step));if f.ahead<=Fp::ZERO{f.phase=2;}
            }else{
                let dst=if f.phase==0&&self.world.alive[f.target as usize]{self.world.pos[f.target as usize]}else{f.phase=2;self.world.pos[o]};
                let d=crate::route::distance(f.pos,dst);
                if d<=step{
                    f.pos=dst;
                    if f.phase==0{
                        let d=crate::route::distance(prev,dst);f.direction=if d>Fp::ZERO{((dst.0-prev.0).div(d),(dst.1-prev.1).div(d))}else{(Fp::ONE,Fp::ZERO)};
                        self.active_attack_deliver(f.owner,f.target,1,f.plan.v("attack@atk_scale"),DamageType::Physical,false);
                        if f.plan.kind==Kind::ReturnLine{self.literal_cc_status(f.owner,f.target,"sluggish",f.plan.v("attack@sluggish"));f.phase=1;f.ahead=f.plan.v("attack@move_ahead_time");}
                        else{f.phase=2;}
                    }else{f.phase=3;returned.push((f.owner,f.plan.clone()));}
                }else{f.pos=(f.pos.0+(dst.0-f.pos.0).div(d).mul(step),f.pos.1+(dst.1-f.pos.1).div(d).mul(step));}
            }
            // A dash that expires on this tick still travels outward. Only
            // a segment that began in the returning phase can deal return damage.
            if returning&&f.plan.kind==Kind::ReturnLine{
                for t in self.live_hostiles(){if self.lp_enemy_valid(f.owner,t)&&!f.seen.contains(&t)&&Self::lp_segment_distance(prev,f.pos,self.world.pos[t as usize])<=f.plan.v("attack@projectile_range"){
                    f.seen.insert(t);self.active_attack_deliver(f.owner,t,1,f.plan.v("attack@atk_scale_comeback"),DamageType::Physical,false);
                }}
            }
        }
        flights.retain(|f|f.phase<3);
        let mut pulsed=BTreeSet::new();
        for(owner,p) in returned{if p.kind!=Kind::ReturnBurst||flights.iter().any(|f|f.owner==owner)||!pulsed.insert(owner){continue;}
            // A simultaneous last return causes exactly one surrounding pulse.
            let origin=World::cell_of(self.world.pos[owner as usize]);let mut targets:Vec<_>=self.live_hostiles().iter().copied().filter(|&t|self.lp_enemy_valid(owner,t)&&{
                let c=World::cell_of(self.world.pos[t as usize]);(c.row-origin.row).abs()<=1&&(c.col-origin.col).abs()<=1}).collect();
            targets.sort_by_key(|&t|(crate::route::distance(self.world.pos[owner as usize],self.world.pos[t as usize]),t));
            for t in targets.into_iter().take(p.v("attack@aoe.max_target").floor_int() as usize){self.active_attack_deliver(owner,t,1,p.v("atk_scale_aoe"),DamageType::Physical,false);self.literal_cc_status(owner,t,"sluggish",p.v("sluggish"));}
        }
        self.active_lp_attack_runtime.flights=flights;
        let mut dots=std::mem::take(&mut self.active_lp_attack_runtime.dots);
        dots.retain(|&(_,t),_|self.world.alive[t as usize]);
        for(&(o,t),d) in &mut dots{
            while self.play_time>=d.next{
                let at=d.next;d.next+=Fp::ONE;
                let damage=d.stacks.iter().filter(|&&(end,_)|end>=at).fold(Fp::ZERO,|sum,&(_,a)|sum+a);
                if damage>Fp::ZERO{self.deal_damage(o,t,damage,DamageType::Magical,Fp::ZERO,Fp::ZERO);}
            }
            d.stacks.retain(|&(end,_)|end>self.play_time);
        }
        dots.retain(|_,d|!d.stacks.is_empty());self.active_lp_attack_runtime.dots=dots;
    }
}
