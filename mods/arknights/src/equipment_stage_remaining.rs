//! [STUB AuraAbility/ConstBoxRange/MeleeAttack] Literal stage module clauses
//! feed the existing card cooldown and one-use revival lifecycles.
use crate::{data::GameData,equipment_talent_hosts::{Kind as Host,Plan as HostPlan},fp::Fp,opcomp::TalentObjs,skill::{blackboard,render},battle::Battle,event::Sink,world::Uid};
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Clone,Debug)]
pub enum Plan {
    NearbyRespawn{delta:f64,range:String,grids:Vec<(i32,i32)>},
    ReviveBurst{scale:Fp,stun:Fp,range:String,grids:Vec<(i32,i32)>},
}
fn n(v:f64)->String{format!("{v:.4}").trim_end_matches('0').trim_end_matches('.').to_string()}
pub fn compile(c:&Value,o:&TalentObjs)->Option<HostPlan>{
    let bb=blackboard(&c["blackboard"]);if bb.values().any(|v|!v.is_finite()){return None;}
    let text=render(c["description"].as_str().or_else(||c["upgradeDescription"].as_str()).unwrap_or(""),&bb).0;
    let phase=render(c["$equipmentPhaseText"].as_str().unwrap_or(&text),&Default::default()).0;
    let plan=if bb.len()==1&&bb.contains_key("respawn_time")&&o.comps.iter().any(|p|p.class=="AuraAbility") {
        let range=o.comps.iter().find(|p|p.class=="ConstBoxRange")?.opt_str("_rangeId").to_string();
        let delta=bb["respawn_time"];
        if delta>=0.0||delta< -1.0||!phase.contains(&format!("及周围8格的其他友军再部署时间额外-{}%",n(-delta*100.0))){return None;}
        Plan::NearbyRespawn{delta,range,grids:vec![]}
    }else if bb.len()==2&&bb.contains_key("atk_scale")&&bb.contains_key("stun")
        &&o.comps.iter().any(|p|p.class=="MeleeAttack"&&p.alias.as_deref()==Some("rebornAttack")) {
        if !phase.contains(&format!("部署时及首次被击倒时对周围四格敌人造成{}%攻击力的真实伤害并晕眩{}秒",n(bb["atk_scale"]*100.0),n(bb["stun"])))
            ||!phase.contains("上一名部署干员势力为【卡西米尔】时额外造成一次伤害"){return None;}
        Plan::ReviveBurst{scale:Fp::from_data(bb["atk_scale"]),stun:Fp::from_data(bb["stun"]),range:c["rangeId"].as_str()?.into(),grids:vec![]}
    }else{return None;};
    Some(HostPlan{kind:Host::StageRemaining(plan),profession:String::new(),tag:String::new(),members:BTreeSet::new(),skill_index:0,heal_received:Fp::ONE,range_override:None})
}
pub fn bind(p:&mut Plan,d:&GameData)->Result<(),String>{
    let(range,grids)=match p{Plan::NearbyRespawn{range,grids,..}|Plan::ReviveBurst{range,grids,..}=>(range,grids)};
    *grids=d.range_grids(range).ok_or_else(||format!("module stage range {range} missing"))?;Ok(())
}
fn contains<S:Sink>(b:&Battle<S>,o:Uid,t:Uid,grids:&[(i32,i32)])->bool{
    let a=crate::world::World::cell_of(b.world.pos[o as usize]);let z=crate::world::World::cell_of(b.world.pos[t as usize]);
    grids.iter().any(|&(r,c)|z.row==a.row+r&&z.col==a.col+c)
}
impl<S:Sink> Battle<S>{
    pub(crate) fn tick_module_stage_hosts(&mut self){
        for o in self.live_ops.clone(){
            if !self.world.alive[o as usize]||self.world.disappeared[o as usize]{continue;}
            let Some(op)=self.world.op[o as usize].as_ref()else{continue;};
            let plans=self.ops[op.template as usize].equipment_talent_hosts.clone();
            for p in plans{let Host::StageRemaining(Plan::NearbyRespawn{delta,grids,..})=p.kind.clone() else{continue;};
                for t in self.live_ops.clone(){
                    if !self.world.alive[t as usize]||self.world.side[t as usize]!=self.world.side[o as usize]||!(o==t||contains(self,o,t,&grids)){continue;}
                    let Some(ti)=self.world.op[t as usize].as_ref().map(|c|c.template as usize).filter(|&i|i<self.n_squad)else{continue;};
                    let effects=self.enemy_casting_cards.effects.entry(ti).or_default();
                    // The authored template creates one UNTIL_NEXT_SPAWN card
                    // modifier. Leaving range/source death does not erase it.
                    if !effects.iter().any(|e|e.key=="module_nearby_respawn"){
                        effects.push(crate::enemy_casting_card::CardEffect{absolute:false,key:"module_nearby_respawn".into(),value:Some(1.0+delta),ratio:true});
                    }
                }
            }
        }
    }
    pub(crate) fn equipment_stage_revived(&mut self,o:Uid){
        let Some(op)=self.world.op[o as usize].as_ref()else{return;};
        let plans=self.ops[op.template as usize].equipment_talent_hosts.clone();
        for p in plans{let Host::StageRemaining(Plan::ReviveBurst{scale,stun,grids,..})=p.kind.clone() else{continue;};
            let times=if self.small_a_previous_kazimierz(o){2}else{1};
            for t in self.live_enemies.clone(){
                if !self.world.alive[t as usize]||self.world.side[t as usize]==self.world.side[o as usize]||!contains(self,o,t,&grids){continue;}
                for _ in 0..times{self.deal_damage(o,t,self.world.stats[o as usize].atk.mul(scale),crate::data::DamageType::True,Fp::ZERO,Fp::ZERO);}
                self.literal_cc_status(o,t,"stun",stun);
            }
        }
    }
}
