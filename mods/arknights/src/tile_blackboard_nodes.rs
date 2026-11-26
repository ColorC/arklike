//! Shared tile Blackboard predicates and branch-route summon nodes.
use crate::{nodes::{Role,ChildBuff},battle::Battle,event::Sink,systems::nodes::Ctx,world::World};
use serde_json::Value;
pub(crate) const KINDS:&[&str]=&["CheckTileBlackboardHasKey","SummonEnemiesFollowBranchRouteWithTileBlackboard"];
#[derive(Clone,Debug,PartialEq)]
pub(crate) enum Plan {
    Has{at:Role,key:String,numeric:bool,root:bool},
    Summon{source:Role,index:usize,count:usize,buff:Option<ChildBuff>,enemy:Option<String>,unharmful:bool,managed:bool,killed:bool},
}
pub(crate) fn compile(kind:&str,v:&Value,bb:&dyn Fn(&str)->Option<f64>)->Result<Plan,String>{
    if kind=="CheckTileBlackboardHasKey" {
        return Ok(Plan::Has{at:crate::nodes::role(&v["_targetType"],kind)?,key:v["_blackboardKey"].as_str().ok_or("tile Blackboard key missing")?.into(),numeric:v["_isNumeric"]==true,root:v["_useTargetRoottile"]==true});
    }
    let index_key=v["_actionIndexKey"].as_str().ok_or("tile branch action key missing")?;
    let number=|n:f64|->Result<usize,String>{if n.is_finite()&&n>=0.&&n.fract()==0.{Ok(n as usize)}else{Err("tile branch index/count invalid".into())}};
    let index=number(bb(index_key).or_else(||v["_actionIndex"].as_f64()).ok_or("tile branch action missing")?)?;
    let count_key=v["_summonNumsKeys"].as_str().unwrap_or("");
    let count=number(bb(count_key).or_else(||v["_summonNums"].as_f64()).ok_or("tile branch count missing")?)?;
    let enemy=v["_overrideEnemyKey"].as_str().filter(|s|!s.is_empty()).map(str::to_owned);
    if let Some(key)=&enemy {crate::nodes::record_summon_key(key.clone());}
    let raw=&v["_buffToEnemy"];
    let buff=if raw["buffKey"].as_str().is_some_and(|s|!s.is_empty()){
        crate::enemy_casting_buff::bind_literal(&crate::nodes::prefab_buff_of_template_json(raw)?,bb,true,true)?.map(|b|ChildBuff(std::sync::Arc::new(b)))
    }else{None};
    Ok(Plan::Summon{source:crate::nodes::role(&v["_source"],kind)?,index,count,buff,enemy,unharmful:v["_unharmful"]==true,managed:v["_managedByScheduler"]==true,killed:v["_alwaysCountAsKilled"]==true})
}
impl<S:Sink> Battle<S>{
    pub(crate) fn run_tile_blackboard(&mut self,cx:&Ctx,p:&Plan)->bool{
        let result=(||->Result<bool,String>{match p{
            Plan::Has{at,key,numeric,root}=>{
                let Some(owner)=self.node_role(cx,*at)else{return Ok(false);};
                let cell=if *root {self.world.op[owner as usize].as_ref().map(|o|o.tile).unwrap_or_else(||World::cell_of(self.world.pos[owner as usize]))}else{World::cell_of(self.world.pos[owner as usize])};
                Ok(self.level.tile(cell).is_some_and(|t|t.blackboard.iter().any(|(k,_,s)|k==key&&(*numeric||s.is_some()))))
            },
            Plan::Summon{source,index,count,buff,enemy,unharmful,managed,killed}=>{
                let Some(owner)=self.node_role(cx,*source)else{return Ok(false);};
                let cell=World::cell_of(self.world.pos[owner as usize]);
                let Some(branch)=self.level.tile(cell).and_then(|t|t.blackboard.iter().find(|(k,_,_)|k=="branch_id")).and_then(|(_,_,s)|s.clone())else{return Ok(false);};
                let plan=crate::enemy_empty_animated::BranchSummon{buff:buff.clone(),branch,index:crate::nodes::BbRef::Lit(Some(*index as f32)),all:false,unharmful:*unharmful,managed:*managed,count_as_killed:*killed,set_host:false,enemy:enemy.clone()};
                self.empty_animated_summon_branch_count(owner,*index,&plan,cx.buff,Some(*count))
            }
        }})();
        match result{Ok(v)=>v,Err(e)=>{self.refuse(crate::backend::Mech::Component,e);false}}
    }
}
