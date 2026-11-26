//! [STUB MultiFunnelRemoteAttack/Whitw2Skill3FunnelRangedAttack] Independent
//! floating units retain targets, trait ramps and travel positions. Area damage
//! and slows take the union of their circles, never a packet per overlap.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{BuffSpec,SourceKind},data::DamageType,event::Sink,fp::Fp,prefab_active_wz::{Kind,Plan},world::Uid};
use std::collections::{BTreeMap,BTreeSet};
#[derive(Default)]pub(super) struct Runtime{states:BTreeMap<Uid,State>}
struct State{born:Fp,drones:Vec<Drone>,next_area:Fp,held:BTreeMap<Uid,u32>}
#[derive(Clone,Debug)]struct Drone{target:Option<Uid>,hits:u32,pos:(Fp,Fp),caught:bool}
fn stage(p:&Plan,elapsed:Fp)->i64{p.talent.get("interval").filter(|&&n|n>Fp::ZERO).map_or(0,|&n|elapsed.div(n).floor_int().clamp(0,3))}
fn count(p:&Plan,elapsed:Fp,active:bool)->usize{(p.v("drone_base").floor_int()+i64::from(stage(p,elapsed)>=3)+if active{p.v("attack@cnt").floor_int()}else{0}) as usize}
impl<S:Sink> Battle<S>{
    fn active_wz_funnel_plan(&self,o:Uid)->Option<Plan>{self.active_wz_plan(o).filter(|p|matches!(p.kind,Kind::RandomDrones|Kind::ChaseDrones))}
    pub fn active_floating_units(&self,o:Uid)->Vec<(Option<Uid>,(Fp,Fp),u32)>{self.active_wz_runtime.funnel.states.get(&o).map(|s|s.drones.iter().map(|d|(d.target,d.pos,d.hits)).collect()).unwrap_or_default()}
    pub(super) fn active_wz_funnel_deploy(&mut self,o:Uid){
        let Some(p)=self.active_wz_funnel_plan(o)else{return;};
        self.active_wz_runtime.funnel.states.entry(o).or_insert_with(||State{born:self.play_time,drones:vec![Drone{target:None,hits:0,pos:self.world.pos[o as usize],caught:false};p.v("drone_base").floor_int() as usize],next_area:self.play_time+Fp::ONE,held:BTreeMap::new()});
    }
    pub(super) fn active_wz_funnel_cast(&mut self,o:Uid,p:&Plan){
        if !matches!(p.kind,Kind::RandomDrones|Kind::ChaseDrones){return;}
        self.active_wz_funnel_deploy(o);let s=self.active_wz_runtime.funnel.states.get_mut(&o).unwrap();
        let n=count(p,self.play_time-s.born,true);let origin=self.world.pos[o as usize];
        s.drones=(0..n).map(|i|{
            // Text gives no scatter distance: assume half a tile radially, then use authored pursuit speed.
            let angle=i as f64*std::f64::consts::TAU/n as f64;
            let pos=if p.kind==Kind::ChaseDrones{(origin.0+Fp::from_data(angle.cos()*0.5),origin.1+Fp::from_data(angle.sin()*0.5))}else{origin};
            Drone{target:None,hits:0,pos,caught:false}
        }).collect();s.next_area=self.play_time+Fp::ONE;
    }
    pub(crate) fn active_wz_idle_funnel_attack(&mut self,o:Uid)->bool{
        let Some(p)=self.active_wz_funnel_plan(o)else{return false;};
        if self.active_wz_running(o){return false;}
        if !self.entity_after_fsm(o){return true;}
        if self.normal_attack_ready(o,false,false){self.active_wz_funnel_attack(o,&p);}
        true
    }
    fn active_wz_funnel_candidates(&self,o:Uid,global:bool)->Vec<Uid>{
        self.live_hostiles().iter().copied().filter(|&t|self.world.alive[t as usize]&&self.target_side_matches(o,t,2)&&self.world.abnormal[t as usize]&crate::buff::ABN_TARGET_FREE_SET==0&&(global||self.active_extra_scope(o,t))).collect()
    }
    fn active_wz_select_drone(&mut self,o:Uid,d:&mut Drone,p:&Plan,active:bool){
        if d.target.is_some_and(|t|self.world.alive[t as usize]&&self.world.abnormal[t as usize]&crate::buff::ABN_TARGET_FREE_SET==0){return;}
        d.hits=0;d.caught=false;
        let mut ts=self.active_wz_funnel_candidates(o,active&&p.kind==Kind::ChaseDrones);
        d.target=if ts.is_empty(){None}else if active&&p.kind==Kind::RandomDrones{
            let pick=(self.rng.next_f64()*ts.len() as f64) as usize;self.rng_rolls+=1;Some(ts[pick])
        }else{
            ts.sort_by_key(|&t|(crate::route::distance(d.pos,self.world.pos[t as usize]),t));ts.first().copied()
        };
    }
    pub(super) fn active_wz_funnel_attack(&mut self,o:Uid,p:&Plan)->bool{
        if !matches!(p.kind,Kind::RandomDrones|Kind::ChaseDrones){return false;}
        self.active_wz_funnel_deploy(o);let mut s=self.active_wz_runtime.funnel.states.remove(&o).unwrap();
        let active=self.active_wz_running(o);let progress=stage(p,self.play_time-s.born);let mut attacked=false;
        for d in &mut s.drones{
            self.active_wz_select_drone(o,d,p,active);let Some(t)=d.target else{continue;};
            if active&&p.kind==Kind::ChaseDrones&&!d.caught{continue;}
            let cap=p.traits["max_atk_scale"].mul(if progress>=1{p.talent["scale"]}else{Fp::ONE});
            let scale=(p.traits["init_atk_scale"]+p.traits["delta_atk_scale"].mul(Fp::from_int(d.hits as i64))).min(cap);
            self.active_attack_deliver(o,t,1,scale,DamageType::Magical,!attacked);self.wave53_floating_hit(o,t);attacked=true;d.hits=d.hits.saturating_add(1);
            if progress>=2{self.literal_cc_status(o,t,"silence",p.talent["attack@silence_duration"]);}
            if active&&p.kind==Kind::RandomDrones&&self.active_extra_roll(p.v("attack@prob")){self.literal_cc_status(o,t,"fear",p.v("attack@fear"));}
        }
        if attacked{let u=o as usize;self.world.op_cast[u]=None;self.world.op_state[u]=super::combat::OP_IDLE;self.world.attack[u].as_mut().unwrap().timer.next();}
        self.active_wz_runtime.funnel.states.insert(o,s);true
    }
    pub(super) fn tick_active_wz_funnel(&mut self){
        for o in self.live_ops.clone(){self.active_wz_funnel_deploy(o);}
        let states=std::mem::take(&mut self.active_wz_runtime.funnel.states);
        for(o,mut s)in states{
            let Some(p)=self.active_wz_funnel_plan(o)else{continue;};
            if !self.world.alive[o as usize]{for(_,b)in s.held{self.remove_buff(b,"literal_funnel_owner_removed");}continue;}
            let active=self.active_wz_running(o);let n=count(&p,self.play_time-s.born,active);
            s.drones.resize(n,Drone{target:None,hits:0,pos:self.world.pos[o as usize],caught:false});
            if active&&p.kind==Kind::ChaseDrones{
                for d in &mut s.drones{
                    self.active_wz_select_drone(o,d,&p,true);let Some(t)=d.target else{continue;};
                    let goal=self.world.pos[t as usize];let dist=crate::route::distance(d.pos,goal);let step=p.v("attack@projectile_move_speed").mul(self.dt).min(dist);
                    if dist>Fp::ZERO{d.pos=(d.pos.0+(goal.0-d.pos.0).mul(step).div(dist),d.pos.1+(goal.1-d.pos.1).mul(step).div(dist));}
                    if crate::route::distance(d.pos,goal)<=p.v("attack@range_radius"){
                        if !d.caught{self.literal_cc_status(o,t,"fear",p.v("attack@fear"));}d.caught=true;
                    }
                }
                let targets=self.active_wz_funnel_candidates(o,true).into_iter().filter(|&t|s.drones.iter().any(|d|crate::route::distance(d.pos,self.world.pos[t as usize])<=p.v("attack@range_radius"))).collect::<BTreeSet<_>>();
                let stale=s.held.keys().copied().filter(|t|!targets.contains(t)).collect::<Vec<_>>();for t in stale{self.remove_buff(s.held.remove(&t).unwrap(),"literal_funnel_area_leave");}
                for &t in &targets{if !s.held.contains_key(&t){let spec=self.buffs.register(BuffSpec::simple("literal_funnel_area_slow",SourceKind::Skill,None,vec![(Attr::MoveSpeed,FormulaItem::Multiplier,p.v("attack@move_speed"))]));if let Some(b)=self.add_buff(spec,t,Some(o)){s.held.insert(t,b);}}}
                if self.play_time>=s.next_area{s.next_area+=Fp::ONE;for t in targets{self.deal_damage(o,t,self.world.stats[o as usize].atk.mul(p.v("attack@magic_atk_scale")),DamageType::Magical,Fp::ZERO,Fp::ZERO);}}
            }
            self.active_wz_runtime.funnel.states.insert(o,s);
        }
    }
    pub(super) fn finish_active_wz_funnel(&mut self,o:Uid,why:&str){
        let Some(mut s)=self.active_wz_runtime.funnel.states.remove(&o)else{return;};
        for(_,b)in std::mem::take(&mut s.held){self.remove_buff(b,"literal_funnel_return");}
        if matches!(why,"owner_dead"|"retreat"|"fake_death"){return;}
        let Some(p)=self.active_wz_funnel_plan(o)else{return;};
        s.drones=vec![Drone{target:None,hits:0,pos:self.world.pos[o as usize],caught:false};count(&p,self.play_time-s.born,false)];
        self.active_wz_runtime.funnel.states.insert(o,s);
    }
}
#[cfg(all(test, feature = "repo-tests"))]mod tests{
    #[test]fn floating_count_uses_authored_base_skill_and_talent_stage(){
        let p=crate::prefab_active_wz::Plan{kind:crate::prefab_active_wz::Kind::ChaseDrones,values:[("drone_base".into(),crate::fp::Fp::from_int(3)),("attack@cnt".into(),crate::fp::Fp::from_int(2))].into(),talent:[("interval".into(),crate::fp::Fp::from_int(20))].into(),traits:Default::default()};
        assert_eq!(super::count(&p,crate::fp::Fp::from_int(59),true),5);assert_eq!(super::count(&p,crate::fp::Fp::from_int(60),true),6);assert_eq!(super::count(&p,crate::fp::Fp::from_int(60),false),4);
    }
}
