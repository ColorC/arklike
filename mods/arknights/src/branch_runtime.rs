//! Level branch phases use the scheduler's ordinary action executors.
//!
//! Scheduler.TryMoveNextBranch and _DealBranchPhase
//! select a phase and start an independent coroutine. Branch data and cursor
//! are separate from the main wave cursor; a missing/exhausted branch is a
//! normal false result, not a successful empty action.

use std::collections::{BTreeMap, BTreeSet};
use crate::backend::Mech;
use crate::battle::Battle;
use crate::data::Action;
use crate::event::Sink;
use crate::fp::Fp;
use crate::systems::sched_k2::{K2Item, K2Kind, wait_frames};
use serde_json::Value;

pub const NODE_KINDS: &[&str] = &["MoveNextLevelBranch", "PickRandomBranchPhase"];

#[derive(Clone, Debug, PartialEq)]
pub struct BranchOp {
    pub id: String,
    pub is_loop: bool,
    pub max_valid_enemy_count: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RandomBranchOp {
    pub id: String,
    pub not_repeat_in_one_loop: bool,
    pub block_game_finish: bool,
}

/// [STUB PickRandomBranchPhase] The node's branch_id is a required creator
/// blackboard string. Its two serialized flags govern sampling and finish
/// ownership; neither an absent key nor an empty branch is an empty success.
pub fn compile_random(node: &Value, bb: &dyn Fn(&str) -> Option<String>) -> Result<RandomBranchOp, String> {
    for key in node.as_object().ok_or("PickRandomBranchPhase node object")?.keys() {
        if !matches!(key.as_str(), "$type" | "_notRepeatInOneLoop" | "_blockGameFinish") {
            return Err(format!("PickRandomBranchPhase unknown option {key}"));
        }
    }
    let id = bb("branch_id").filter(|id| !id.is_empty())
        .ok_or("PickRandomBranchPhase missing branch_id blackboard")?;
    Ok(RandomBranchOp {
        id,
        not_repeat_in_one_loop: node["_notRepeatInOneLoop"].as_bool()
            .ok_or("PickRandomBranchPhase _notRepeatInOneLoop missing")?,
        block_game_finish: node["_blockGameFinish"].as_bool()
            .ok_or("PickRandomBranchPhase _blockGameFinish missing")?,
    })
}

pub fn compile(node: &Value, bb: &dyn Fn(&str) -> Option<String>) -> Result<BranchOp, String> {
    {}
    for key in node.as_object().ok_or("MoveNextLevelBranch node object")?.keys() {
        if !matches!(key.as_str(), "$type" | "_branchId" | "_isLoop" | "_maxValidEnemyCount") {
            return Err(format!("MoveNextLevelBranch unknown option {key}"));
        }
    }
    let id = node["_branchId"].as_str().ok_or("MoveNextLevelBranch _branchId")?;
    let max_valid_enemy_count = node["_maxValidEnemyCount"].as_i64().ok_or("MoveNextLevelBranch _maxValidEnemyCount")?;
    Ok(BranchOp {
        // Execute:47-48; ELF0xcbb0588 resolves "branch_id".
        id: bb("branch_id").unwrap_or_else(|| id.to_string()),
        is_loop: node["_isLoop"].as_bool().ok_or("MoveNextLevelBranch _isLoop")?,
        max_valid_enemy_count,
    })
}

#[derive(Clone, Debug)]
struct Entry { phases: Vec<Value>, next: usize }

#[derive(Clone, Debug)]
struct BranchAction {
    action: Action,
    managed: bool,
    dont_block_wave: bool,
    force_block_wave: bool,
}

#[derive(Clone, Debug)]
struct Job {
    branch: String,
    phase: usize,
    actions: Vec<BranchAction>,
    items: Vec<K2Item>,
    cursor: usize,
    last: f32,
    wait_until: Option<u32>,
    hold_until: u32,
    fragment_start: Fp,
    // None retains MoveNextLevelBranch's existing action-count policy.
    // Random phases explicitly own (or do not own) game-finish blockers.
    block_game_finish: Option<bool>,
}

pub(crate) fn decode_route(raw: &Value) -> Result<crate::data::Route, String> {
    use crate::data::{Cell, Checkpoint, Route};
    let cell = |v: &Value| -> Result<Cell, String> {
        Ok(Cell { row: v["row"].as_i64().ok_or("route row missing")? as i32, col: v["col"].as_i64().ok_or("route col missing")? as i32 })
    };
    let fp = |v: &Value| -> Result<Fp, String> { Ok(Fp::from_data(v.as_f64().ok_or("route numeric field missing")?)) };
    let mut checkpoints = Vec::new();
    for c in raw["checkpoints"].as_array().ok_or("route checkpoints missing")? {
        checkpoints.push(Checkpoint {
            ty: c["type"].as_i64().ok_or("checkpoint type missing")?, cell: cell(&c["position"])?,
            time: fp(&c["time"])?, reach_offset: (fp(&c["reachOffset"]["x"])?, fp(&c["reachOffset"]["y"])?),
            reach_distance: Fp::from_data(c["reachDistance"].as_f64().unwrap_or(0.0)),
        });
    }
    Ok(Route {
        motion_mode: raw["motionMode"].as_i64().ok_or("route motionMode missing")?,
        start: cell(&raw["startPosition"])?, end: cell(&raw["endPosition"])?, checkpoints,
        allow_diagonal: raw["allowDiagonalMove"].as_bool().ok_or("route allowDiagonalMove missing")?,
        spawn_offset: (fp(&raw["spawnOffset"]["x"])?, fp(&raw["spawnOffset"]["y"])?),
        spawn_random_range: (Fp::from_data(raw["spawnRandomRange"]["x"].as_f64().unwrap_or(0.0)), Fp::from_data(raw["spawnRandomRange"]["y"].as_f64().unwrap_or(0.0))),
        visit_every_tile_center: raw["visitEveryTileCenter"].as_bool().unwrap_or(false),
        visit_every_node_center: raw["visitEveryNodeCenter"].as_bool().unwrap_or(false),
        visit_every_check_point: raw["visitEveryCheckPoint"].as_bool().unwrap_or(false),
    })
}

#[derive(Clone, Debug)]
pub struct BranchRuntime {
    entries: BTreeMap<String, Entry>,
    extra_routes: Vec<Value>,
    extra_route_map: BTreeMap<usize, usize>,
    hidden_groups: BTreeSet<String>,
    allow_summon_spawn_enemy: bool,
    jobs: Vec<Job>,
    ignored_for_finish: BTreeSet<crate::world::Uid>,
    random_used: BTreeMap<String, BTreeSet<usize>>,
}

impl BranchRuntime {
    pub fn new(raw: &Value, extra_routes: &Value, hidden_groups: &[String]) -> Result<Self, String> {
        let mut entries = BTreeMap::new();
        if !raw.is_null() {
            for (key, branch) in raw.as_object().ok_or("level branches must be a map")? {
                let phases = branch["phases"].as_array().ok_or_else(|| format!("branch {key}: phases missing"))?.clone();
                entries.insert(key.clone(), Entry { phases, next: 0 });
            }
        }
        let extra_routes = if extra_routes.is_null() { Vec::new() } else { extra_routes.as_array().ok_or("level extraRoutes must be an array")?.clone() };
        Ok(Self { entries, extra_routes, extra_route_map: BTreeMap::new(), hidden_groups: hidden_groups.iter().cloned().collect(), allow_summon_spawn_enemy: true, jobs: Vec::new(), ignored_for_finish: BTreeSet::new(), random_used: BTreeMap::new() })
    }

    /// Scheduler.ctor defaults m_allowSummonSpawnEnemy to true.
    /// Kept as a compatibility entry for the battle-construction adapter.
    pub fn start(&mut self) { self.allow_summon_spawn_enemy = true; }
    pub fn set_allow_summon_spawn_enemy(&mut self, allow: bool) { self.allow_summon_spawn_enemy = allow; }

    pub fn is_started(&self) -> bool { self.allow_summon_spawn_enemy }
    pub fn has_pending(&self) -> bool { !self.jobs.is_empty() }
    pub fn has_finish_pending(&self) -> bool { self.jobs.iter().any(|job| job.block_game_finish == Some(true)) }
    pub fn is_finish_blocker(&self, uid: crate::world::Uid) -> bool { !self.ignored_for_finish.contains(&uid) }
    /// [STUB Scheduler.m_managedFinalEnemies] Final membership is separate
    /// from the current-wave list: FinishCurrentWave(false) clears only the
    /// latter. Runtime tile summons pass managedByScheduler=false.
    pub(crate) fn set_finish_blocker(&mut self, uid: crate::world::Uid, managed: bool) {
        if managed {self.ignored_for_finish.remove(&uid);} else {self.ignored_for_finish.insert(uid);}
    }
    pub fn has_next(&self, id: &str) -> bool { self.entries.get(id).is_some_and(|e| e.next < e.phases.len()) }
    pub fn not_empty(&self, id: &str) -> bool { self.entries.get(id).is_some_and(|e| !e.phases.is_empty()) }

    fn take_next(&mut self, id: &str, is_loop: bool) -> Option<(usize, Value)> {
        if !self.allow_summon_spawn_enemy { return None; }
        let e = self.entries.get_mut(id)?;
        if e.phases.is_empty() { return None; }
        // BranchRuntime.TryPickNextPhase / get_hasNext.
        if e.next >= e.phases.len() {
            if !is_loop { return None; }
            e.next = 0;
        }
        let index = e.next;
        e.next += 1;
        Some((index, e.phases[index].clone()))
    }

    fn random_candidates(&mut self, id: &str, not_repeat: bool) -> Result<Vec<usize>, String> {
        let entry = self.entries.get(id).ok_or_else(|| format!("random branch {id} missing"))?;
        if entry.phases.is_empty() { return Err(format!("random branch {id} has no phases")); }
        let used = self.random_used.entry(id.to_string()).or_default();
        // The non-repeat cycle belongs to this branch, independently of its
        // sequential cursor. A completed cycle starts again over all phases.
        if not_repeat && used.len() == entry.phases.len() { used.clear(); }
        Ok((0..entry.phases.len()).filter(|index| !not_repeat || !used.contains(index)).collect())
    }

    fn take_random(&mut self, id: &str, not_repeat: bool, pick: usize) -> Result<(usize, Value), String> {
        let candidates = self.random_candidates(id, not_repeat)?;
        let phase = *candidates.get(pick).ok_or("random branch draw outside candidate pool")?;
        if not_repeat { self.random_used.entry(id.to_string()).or_default().insert(phase); }
        Ok((phase, self.entries[id].phases[phase].clone()))
    }
}

impl Default for BranchRuntime {
    fn default() -> Self { Self::new(&Value::Null, &Value::Null, &[]).expect("empty branch data") }
}

impl<S: Sink> Battle<S> {
    pub(crate) fn enemy_active_buff_branch_blink(&mut self,owner:crate::world::Uid,branch:&str)->Result<bool,String>{
        let phase=self.branch_runtime.entries.get(branch).and_then(|b|b.phases.first()).cloned().ok_or("blink branch phase missing")?;
        let job=self.build_branch_job(branch,0,&phase,true)?;
        let action=job.actions.first().ok_or("blink branch action missing")?;
        let route=action.action.route;
        let native=self.level.routes.get(route).and_then(Option::as_ref).ok_or("blink branch route missing")?;
        let pos=crate::route::centre(native.start);
        if self.plans[route].is_none(){self.plans[route]=Some(crate::route::compile(&self.level,native)?);}
        self.release_block(owner);self.cancel_literal_shift(owner);
        if let Some(m)=self.world.mover[owner as usize].as_mut(){m.plan=route as u16;m.step=0;m.wait_until=None;}else{return Err("blink mover missing".into());}
        self.cleanup_place(owner,pos);Ok(true)
    }
    /// RowExpansion.Execute selects action indices, never moves
    /// RouteData coordinates. Its scheduler call advances/wraps the branch
    /// phase once per spawn (TryPickNextPhase, isLoop=true).
    pub(crate) fn enemy_active_buff_summon_rows(&mut self,_owner:crate::world::Uid,spec:&crate::enemy_empty_animated::BranchSummon,row:i32,variation:i32,cap:i32,parent:Option<crate::buff::BuffUid>,additional:Option<&crate::enemy_casting_lazy::Plan>)->Result<bool,String>{
        let spawn=|this:&mut Self,index:i32|->Result<bool,String>{
            let Some((_,phase))=this.branch_runtime.take_next(&spec.branch,true)else{return Ok(false);};
            let Some(action)=phase["actions"].as_array().and_then(|a|usize::try_from(index).ok().and_then(|i|a.get(i)))else{return Ok(false);};
            if !matches!(action["actionType"].as_i64(),Some(0|13)){return Ok(false);}
            let key=spec.enemy.as_deref().or_else(||action["key"].as_str()).ok_or("row summon action enemy key missing")?;
            let template=crate::scheduler_enemy_data::lookup(&this.level.summon_index,key).ok_or_else(||format!("row summon {key} absent from original Scheduler sources"))?;
            let native=action["routeIndex"].as_u64().ok_or("row summon routeIndex missing")? as usize;
            let route=this.resolve_branch_route(native)?;
            let Some(start)=this.ensure_route_plan(route).map(|p|p.start)else{return Ok(false);};
            let before=this.world.len();
            this.spawn_at_with_options(template,route,start,0,this.play_time,this.play_time,(usize::MAX,0,index as usize),None,Some((spec.unharmful,spec.count_as_killed)),true);
            if this.world.len()==before{return Ok(false);}
            let uid=before as crate::world::Uid;
            // SpawnEnemyWithRoute: dontBlockWave is always true;
            // managedByScheduler controls only the final-enemy collection.
            this.set_summoned_enemy_managed(uid,spec.managed,true);
            if let (Some(buff),Some(parent))=(additional,parent){
                this.row_summon_add_buff(uid,parent,buff)?;
            }
            Ok(true)
        };
        if variation>=0 {
            let mut index=row;
            loop {
                if index>=cap{break;}
                if !spawn(self,index)?{return Ok(false);}
                index=index.wrapping_add(1);
                if index.wrapping_sub(row)>variation{break;}
            }
        }
        let mut index=row;
        for _ in 0..variation {
            index=index.wrapping_sub(1);
            if index<1{return Ok(true);}
            if !spawn(self,index)?{return Ok(false);}
        }
        // Native returns true even when the expansion selects no actions.
        Ok(true)
    }
    /// Bind from the just-cloned creator board before AddBuff callbacks run.
    /// Data-only buffs retain the complete string board too, through the same
    /// Graph storage component::bind_buff uses for their own DataPairs.
    fn row_summon_add_buff(&mut self,uid:crate::world::Uid,parent:crate::buff::BuffUid,plan:&crate::enemy_casting_lazy::Plan)->Result<(),String>{
        let parent_spec=self.buffs.insts[parent as usize].spec;
        let mut numeric=plan.numeric.iter().cloned().collect::<BTreeMap<_,_>>();
        if let Some(values)=self.rt_numbers.get(&parent){for (k,v) in values{numeric.insert(k.clone(),Some(*v as f64));}}
        if let Some(graph)=&self.buffs.specs[parent_spec as usize].graph {
            for (i,key) in graph.rt_keys.iter().enumerate(){
                numeric.insert(key.clone(),self.rt_bb.get(&parent).and_then(|v|v.get(i).copied().flatten()).map(f64::from));
            }
        }
        let mut strings=plan.strings.iter().cloned().collect::<BTreeMap<_,_>>();
        if let Some(current)=self.rt_strings.get(&parent){strings.extend(current.iter().map(|(k,v)|(k.clone(),v.clone())));}
        let strings_scope=crate::component::AbilityBbStr::set(strings.iter().map(|(k,v)|(k.clone(),v.clone())).collect());
        let bb=|key:&str|numeric.iter().find(|(k,_)|k.eq_ignore_ascii_case(key)).and_then(|(_,v)|*v);
        let bound=crate::nodes::with_bound_owner_side(true,||crate::nodes::rt_allow(||crate::component::bind_buff(&plan.buff,&bb,true,true)))?;
        drop(strings_scope);
        let Some(mut bound)=bound else{return Ok(());};
        // Buff.Reset strips the creator prefix when configured; native own
        // DataPairs already won during bind_buff, so merge those last.
        let prefix=format!("{}.",plan.buff.key).to_ascii_lowercase();
        let mut inherited=BTreeMap::new();
        for (key,value) in strings {
            let key=key.to_ascii_lowercase();
            if plan.buff.strip_bb {if let Some(key)=key.strip_prefix(&prefix){inherited.insert(key.to_string(),value);}}
            else {inherited.insert(key,value);}
        }
        if !inherited.is_empty(){
            let graph=bound.graph.get_or_insert_with(||std::sync::Arc::new(crate::nodes::Graph::default()));
            let graph=std::sync::Arc::make_mut(graph);
            inherited.extend(graph.bound_strings.iter().cloned());graph.bound_strings=inherited.into_iter().collect();
        }
        let source=self.buffs.insts[parent as usize].source;
        let kind=self.buffs.specs[parent_spec as usize].source_kind;
        let spec=crate::systems::components::spec_of(&bound,kind,&mut self.programs);
        let spec=self.buffs.register(spec);self.has_programs=!self.programs.is_empty();
        if !bound.peek.is_empty(){self.spec_peek.insert(spec,bound.peek);}
        let previous=self.rt_parent.take();
        let epoch=self.node_refusal_epoch;self.add_buff(spec,uid,source);self.rt_parent=previous;
        if self.node_refusal_epoch!=epoch{return Err("row summon additional Buff refused".into());}
        Ok(())
    }
    /// [STUB SummonEnemiesFollowBranchRoute] Text: summon the body on the
    /// selected authored branch route. Assumption: action_index indexes the
    /// first phase's spawn actions, matching this node's branch data layout.
    pub(crate) fn empty_animated_summon_branch(&mut self,owner:crate::world::Uid,index:Option<usize>,plan:&crate::enemy_empty_animated::BranchSummon,parent:Option<crate::buff::BuffUid>)->Result<bool,String>{
        self.empty_animated_summon_branch_selected_count(owner,index,plan,parent,None)
    }
    pub(crate) fn empty_animated_summon_branch_count(&mut self,owner:crate::world::Uid,index:usize,plan:&crate::enemy_empty_animated::BranchSummon,parent:Option<crate::buff::BuffUid>,count:Option<usize>)->Result<bool,String>{
        self.empty_animated_summon_branch_selected_count(owner,Some(index),plan,parent,count)
    }
    fn empty_animated_summon_branch_selected_count(&mut self,owner:crate::world::Uid,index:Option<usize>,plan:&crate::enemy_empty_animated::BranchSummon,parent:Option<crate::buff::BuffUid>,count:Option<usize>)->Result<bool,String>{
        let mut phase=self.branch_runtime.entries.get(&plan.branch).and_then(|b|b.phases.first()).cloned()
            .ok_or_else(||format!("branch summon {} phase missing",plan.branch))?;
        // SpawnSummonedEnemyWithBranchRoute: an overriding enemy replaces the
        // authored SPAWN key (a route carrier) before the action is read.
        if let Some(key)=&plan.enemy {
            for a in phase["actions"].as_array_mut().into_iter().flatten() {
                if a["actionType"].as_i64()==Some(0) {a["key"]=serde_json::Value::String(key.clone());}
            }
        }
        let job=self.build_branch_job(&plan.branch,0,&phase,true)?;
        let actions:Vec<_>=if plan.all {job.actions.into_iter().enumerate().collect()}else if let Some(index)=index {
            vec![(index,job.actions.get(index).ok_or("branch summon action_index out of range")?.clone())]
        }else{
            // A single authored action is a complete spawn reference even
            // without an optional selector operand. Never select an arbitrary
            // action when the branch offers multiple choices.
            if job.actions.len()!=1{return Err("branch summon action_index missing for ambiguous branch".into());}
            job.actions.into_iter().enumerate().collect()
        };
        for (index,action) in actions {
            if action.action.ty!=0 {return Err("branch summon action is not an enemy spawn".into());}
            let template=if let Some(key)=&plan.enemy {crate::scheduler_enemy_data::lookup(&self.level.summon_index,key).ok_or("branch summon override original Scheduler enemy source missing")?}
                else {action.action.enemy.ok_or("branch summon enemy missing")?};
            for _ in 0..count.unwrap_or(action.action.count.max(0)as usize) {
                let before=self.world.len();self.spawn_enemy(template,action.action.route,self.play_time,self.play_time,(usize::MAX,0,index));
                if self.world.len()==before{return Err("branch summon birth failed".into());}
                let uid=before as crate::world::Uid;
                if let Some(enemy)=self.world.enemy[before].as_mut(){enemy.unharmful=plan.unharmful;enemy.always_count_as_killed=plan.count_as_killed;}
                // SpawnSummonedEnemyWithBranchRoute tracks final-wave
                // membership separately from the current wave list.
                self.set_summoned_enemy_managed(uid, plan.managed, false);
                if plan.set_host {self.world.host[before]=Some(owner);}
                if let Some(buff)=&plan.buff {
                    let spec=if let Some(parent)=parent {self.node_child_spec(buff,parent)}else{
                        let spec=crate::systems::components::spec_of(&buff.0,crate::buff::SourceKind::EnemyTalent,&mut self.programs);self.buffs.register(spec)
                    };
                    self.rt_parent=parent.and_then(|id|self.rt_bb.get(&id).cloned());
                    let epoch=self.node_refusal_epoch;self.add_buff(spec,uid,Some(owner));self.rt_parent=None;
                    if self.node_refusal_epoch!=epoch{return Err("branch summon birth Buff refused".into());}
                }
            }
        }
        Ok(true)
    }
    /// [STUB PickRandomBranchPhase] One seeded battle draw selects a phase
    /// from the named branch. All timing, routes, SPAWN and activation work
    /// still goes through the ordinary branch job/action executors below.
    pub(crate) fn pick_random_branch_phase(&mut self, op: &RandomBranchOp) -> bool {
        if !self.branch_runtime.is_started() { return false; }
        let candidates = match self.branch_runtime.random_candidates(&op.id, op.not_repeat_in_one_loop) {
            Ok(pool) => pool,
            Err(error) => { self.refuse(Mech::Component, error); return false; }
        };
        let pick = self.roll_index(candidates.len());
        let (phase, raw) = match self.branch_runtime.take_random(&op.id, op.not_repeat_in_one_loop, pick) {
            Ok(selected) => selected,
            Err(error) => { self.refuse(Mech::Component, error); return false; }
        };
        match self.build_branch_job(&op.id, phase, &raw, false) {
            Ok(mut job) => {
                job.block_game_finish = Some(op.block_game_finish);
                self.branch_runtime.jobs.push(job);
                true
            }
            Err(error) => {
                self.refuse(Mech::Component, format!("random branch {} phase {phase}: {error}", op.id));
                false
            }
        }
    }

    /// Node.Execute uses this for every branch identity, including absent
    /// branches. No level/token identifier is special-cased.
    pub(crate) fn move_next_level_branch(&mut self, op: &BranchOp) -> bool {
        {}
        if op.id.is_empty() { return false; }
        // Node.Execute: the cap reads UnitManager's Side-based
        // enemy collection, including enemy-side Character/Trap entities.
        // Reaching it is success without a phase advance.
        if op.max_valid_enemy_count >= 0 {
            let count = self.world.registered_units.iter().filter(|&&u| self.world.side[u as usize] == crate::event::Side::Enemy).count();
            if count as i64 >= op.max_valid_enemy_count { return true; }
        }
        let Some((phase, raw)) = self.branch_runtime.take_next(&op.id, op.is_loop) else { return false; };
        match self.build_branch_job(&op.id, phase, &raw, false) {
            Ok(job) => { self.branch_runtime.jobs.push(job); true }
            Err(e) => { self.refuse(Mech::Component, format!("branch {} phase {phase}: {e}", op.id)); false }
        }
    }

    fn build_branch_job(&mut self, branch: &str, phase: usize, raw: &Value, action_reference: bool) -> Result<Job, String> {
        let pre = raw["preDelay"].as_f64().ok_or("phase preDelay missing")? as f32;
        let mut actions = Vec::new();
        let mut items = Vec::new();
        for value in raw["actions"].as_array().ok_or("phase actions missing")? {
            let hidden = value["hiddenGroup"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
            if hidden.as_ref().is_some_and(|h| !self.branch_runtime.hidden_groups.contains(h)) { continue; }
            if value["randomSpawnGroupKey"].as_str().is_some_and(|s| !s.is_empty()) || value["randomSpawnGroupPackKey"].as_str().is_some_and(|s| !s.is_empty()) {
                return Err("random branch phase preprocessing is not installed".into());
            }
            // These flags are gameplay state. They are applied to the
            // resulting enemy after the shared spawn constructor runs.
            let key = value["key"].as_str().ok_or("branch action key missing")?.to_string();
            let ty = value["actionType"].as_i64().ok_or("branch actionType missing")?;
            if !matches!(ty, 0 | 1 | 5 | 6 | 7) { return Err(format!("branch actionType {ty} has no executor")); }
            let enemy = if ty == 0 && !key.is_empty() {
                Some(crate::scheduler_enemy_data::lookup(&self.level.summon_index,&key).ok_or_else(|| format!("SPAWN {key} absent from original Scheduler enemy sources"))?)
            } else { None };
            let native_route = value["routeIndex"].as_u64().ok_or("branch action routeIndex missing")? as usize;
            let route = if enemy.is_some() { self.resolve_branch_route(native_route)? } else { native_route };
            let action = Action {
                ty, key, enemy, not_count_in_total: value["notCountInTotal"].as_bool().unwrap_or(false),
                count: value["count"].as_i64().ok_or("branch action count missing")?,
                pre_delay: Fp::from_data(value["preDelay"].as_f64().ok_or("branch action preDelay missing")?),
                interval: Fp::from_data(value["interval"].as_f64().ok_or("branch action interval missing")?),
                route,
                group: None, pack: None, weight: value["weight"].as_i64().unwrap_or(0), hidden,
                block_fragment: value["blockFragment"].as_bool().unwrap_or(false),
                auto_preview: value["autoPreviewRoute"].as_bool().unwrap_or(false),
                auto_display: value["autoDisplayEnemyInfo"].as_bool().unwrap_or(false),
                managed_by_scheduler: value["managedByScheduler"].as_bool().unwrap_or(true),
                dont_block_wave: value["dontBlockWave"].as_bool().unwrap_or(false),
                unharmful_and_always_count_as_killed: value["isUnharmfulAndAlwaysCountAsKilled"].as_bool().unwrap_or(false),
                force_block_wave_in_branch: value["forceBlockWaveInBranch"].as_bool().unwrap_or(false),
            };
            if let Some(_) = enemy {
                if action.route >= self.plans.len() { return Err(format!("route {} outside routes", action.route)); }
                if self.plans[action.route].is_none() {
                    let route = self.level.routes[action.route].as_ref().ok_or("branch route is null")?;
                    let opts = crate::route::CompileOpts {
                        teleport: true,
                        hole_route: true,
                        native_route: true,
                    native_flying: true,
                    native_no_grid: true,
                    native_checkpoint: true,
                    native_appear_turns: true,
                    native_final_distance: true,
                    native_tile_cost: true,
                    native_tile_obstacle: true,
                    };
                    self.plans[action.route] = Some(crate::route::compile_with(&self.level, route, opts)?);
                }
            }
            let ai = actions.len();
            let mut time = action.pre_delay.to_f64() as f32 + pre;
            if ty == 0 {
                time = (time - self.born_delay_of(&action)).max(0.0);
                for k in 0..action.count.max(0) {
                    items.push(K2Item { t: time + action.interval.to_f64() as f32 * k as f32, action: ai, k, kind: K2Kind::Action, valid: true });
                }
                if action.auto_preview {
                    for k in 0..2 { items.push(K2Item { t: time - 3.0 + 0.3_f32 * k as f32, action: ai, k, kind: K2Kind::Preview, valid: true }); }
                }
                if action.auto_display { items.push(K2Item { t: time, action: ai, k: 0, kind: K2Kind::DisplayInfo, valid: true }); }
            } else if ty == 1 {
                for k in 0..2 { items.push(K2Item { t: time + 0.3_f32 * k as f32, action: ai, k, kind: K2Kind::Action, valid: true }); }
            } else {
                items.push(K2Item { t: time, action: ai, k: 0, kind: K2Kind::Action, valid: true });
            }
            actions.push(BranchAction {
                action,
                managed: value["managedByScheduler"].as_bool().unwrap_or(true),
                dont_block_wave: value["dontBlockWave"].as_bool().unwrap_or(false),
                force_block_wave: value["forceBlockWaveInBranch"].as_bool().unwrap_or(false),
            });
        }
        let cmp = |a: &K2Item, b: &K2Item| if a.t < b.t { -1 } else if a.t > b.t { 1 } else { 0 };
        { crate::systems::sched_k2::legacy_qsort(&mut items, &cmp); }
        Ok(Job { branch: branch.to_string(), phase, actions, items, cursor: 0, last: 0.0, wait_until: None,
                 hold_until: self.frame, fragment_start: self.play_time + Fp::from_f32(pre), block_game_finish: None })
    }

    fn resolve_branch_route(&mut self, native_index: usize) -> Result<usize, String> {
        if let Some(&index) = self.branch_runtime.extra_route_map.get(&native_index) { return Ok(index); }
        let raw = self.branch_runtime.extra_routes.get(native_index).ok_or_else(|| format!("extraRoute {native_index} absent"))?;
        let route = decode_route(raw)?;
        let index = self.level.routes.len();
        self.level.routes.push(Some(route));
        self.plans.push(None);
        self.plan_refusals_done.push(false);
        self.branch_runtime.extra_route_map.insert(native_index, index);
        Ok(index)
    }

    pub(crate) fn phase_branches(&mut self) {
        {}
        let jobs = std::mem::take(&mut self.branch_runtime.jobs);
        let mut keep = Vec::with_capacity(jobs.len());
        for mut job in jobs {
            if self.advance_branch_job(&mut job) { keep.push(job); }
        }
        // New jobs created by an action retain insertion order after the
        // already-running jobs; they execute on the next coroutine tick.
        keep.append(&mut self.branch_runtime.jobs);
        self.branch_runtime.jobs = keep;
    }

    fn advance_branch_job(&mut self, job: &mut Job) -> bool {
        // 假设： _DealBranchPhase.MoveNext shared tail
        // confirms relative waits/action executors; its missing state-0
        // C flow is supplied by the same shared K2 queue contract.
        if self.frame < job.hold_until { return true; }
        while let Some(item) = job.items.get(job.cursor).copied() {
            match job.wait_until {
                None if job.last < item.t => {
                    job.wait_until = Some(self.frame + wait_frames(item.t - job.last, self.dt.to_f64() as f32));
                    return true;
                }
                Some(until) if self.frame < until => return true,
                _ => {}
            }
            job.wait_until = None;
            job.last = item.t;
            job.cursor += 1;
            let a = &job.actions[item.action];
            if item.kind == K2Kind::Action {
                match a.action.ty {
                    0 => {
                        if let Some(t) = a.action.enemy {
                            let before = self.world.len();
                            self.spawn_enemy(t, a.action.route, job.fragment_start, job.fragment_start, (usize::MAX, job.phase, item.action));
                            if self.world.len() > before {
                                let uid = before as crate::world::Uid;
                                if a.action.unharmful_and_always_count_as_killed {
                                    if let Some(enemy) = self.world.enemy[uid as usize].as_mut() {
                                        enemy.unharmful = true;
                                        enemy.always_count_as_killed = true;
                                    }
                                }
                                // Branch phases do not block the main wave
                                // unless forceBlockWaveInBranch requests it.
                                let counted = a.managed && !a.action.not_count_in_total && !self.level.enemies[t].not_count_in_total;
                                if !counted || job.block_game_finish == Some(false) { self.branch_runtime.ignored_for_finish.insert(uid); }
                                if !counted || a.dont_block_wave || !a.force_block_wave || job.block_game_finish == Some(false) {
                                    self.sched.wave_live -= 1;
                                    self.sched.unmanaged.push(uid);
                                }
                                {
                                    let delay = self.born_delay_of(&a.action);
                                    self.enemy_born.push((uid, Fp::from_f32(delay))); // BornState for every spawn (ad6030), see sched_k2
                                }
                            }
                        }
                    }
                    6 => {
                        if let Err(e)=self.try_activate_predefined(&a.action.key) {
                            self.refuse(Mech::ActionActivatePredefined, format!("branch {}: alias {:?}: {e}", job.branch, a.action.key));
                        }
                    }
                    7 => self.execute_opera_gameplay(&a.action.key),
                    1 | 5 => {}, // presentation executors still yield once
                    _ => unreachable!("validated branch executor"),
                }
            }
            job.hold_until = self.frame + 1;
            return true;
        }
        false
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    fn r1_row_spec(branch:&str)->crate::enemy_empty_animated::BranchSummon{
        crate::enemy_empty_animated::BranchSummon{buff:None,branch:branch.into(),index:crate::nodes::BbRef::Lit(None),all:false,
            unharmful:true,managed:false,count_as_killed:false,set_host:false,enemy:None}
    }
    #[test]
    fn r1_row_expansion_selects_authored_fly_actions_without_translating_routes(){
        for suffix in ["b-4","b-4-b"] {
            let s=crate::c13_tests::level_snap(&format!("Obt/Roguelike/RO5/level_rogue5_{suffix}"),"rogue_5");
            let mut b=Battle::new_with(crate::c10e_tests::data().unwrap(),&s,crate::event::NullSink,false,crate::battle::BattleOpts::default()).unwrap();
            let original=b.level.routes.len();let before=b.world.len();
            let expected=[3,4,2].map(|i|decode_route(&b.branch_runtime.extra_routes[i]).unwrap());
            assert!(b.enemy_active_buff_summon_rows(0,&r1_row_spec("yin"),3,1,8,None,None).unwrap());
            assert_eq!(b.world.len()-before,3,"{suffix}: {:?}",b.refused);
            assert_eq!(b.level.routes.len()-original,3,"no translated routes may be allocated");
            for (uid,expected) in (before..b.world.len()).zip(expected){
                let index=b.world.mover[uid].unwrap().plan as usize;
                let actual=b.level.routes[index].as_ref().unwrap();
                assert_eq!((actual.start,actual.end,actual.motion_mode),(expected.start,expected.end,1));
                assert_eq!(actual.checkpoints.len(),expected.checkpoints.len());
                let plan=b.plans[index].as_ref().unwrap();
                assert!(plan.native.is_some(),"must use the FLY SPFA/DirectionCursor Host");
                assert!(plan.refusals.is_empty(),"{:?}",plan.refusals);
                assert!(b.world.host[uid].is_none(),"native branch overload does not set hostUid");
                assert!(b.sched.unmanaged.contains(&(uid as u32)));
                assert!(b.branch_runtime.ignored_for_finish.contains(&(uid as u32)));
            }
        }
    }
    #[test]
    fn r1_row_expansion_cap_bounds_and_empty_success_follow_native_index_loops(){
        let s=crate::c13_tests::level_snap("Obt/Roguelike/RO5/level_rogue5_b-4-b","rogue_5");
        let mut b=Battle::new_with(crate::c10e_tests::data().unwrap(),&s,crate::event::NullSink,false,crate::battle::BattleOpts::default()).unwrap();
        let spec=r1_row_spec("yang");let before=b.world.len();
        assert!(b.enemy_active_buff_summon_rows(0,&spec,1,1,0,None,None).unwrap());
        assert_eq!(b.world.len(),before,"forward cap=0 and backward index0 select nothing");
        assert!(b.enemy_active_buff_summon_rows(0,&spec,7,1,8,None,None).unwrap());
        assert_eq!(b.world.len()-before,2,"native selects [7,6], not all branch actions");
        let routes=b.level.routes.len();
        assert!(b.enemy_active_buff_summon_rows(0,&spec,3,-1,8,None,None).unwrap());
        assert_eq!(b.level.routes.len(),routes,"negative variation is an empty successful source loop");
        let before=b.world.len();
        assert!(!b.enemy_active_buff_summon_rows(0,&spec,8,0,9,None,None).unwrap());
        assert_eq!(b.world.len(),before,"invalid authored action returns false without a fake enemy");
    }
    #[test]
    fn r1_row_type13_and_data_only_buff_copy_dynamic_strings_before_callbacks(){
        let s=crate::c13_tests::level_snap("Obt/Roguelike/RO5/level_rogue5_b-4-b","rogue_5");
        let mut b=Battle::new_with(crate::c10e_tests::data().unwrap(),&s,crate::event::NullSink,false,crate::battle::BattleOpts::default()).unwrap();
        let spec=r1_row_spec("yin");
        assert!(b.enemy_active_buff_summon_rows(0,&spec,3,0,8,None,None).unwrap());
        let owner=(b.world.len()-1)as u32;
        let parent_spec=b.buffs.register(crate::buff::BuffSpec::simple("r1_row_parent",crate::buff::SourceKind::EnemyTalent,None,vec![]));
        let parent=b.add_buff(parent_spec,owner,Some(owner)).unwrap();
        b.rt_strings.entry(parent).or_default().insert("r1_text".into(),"live changed value".into());
        b.rt_strings.entry(parent).or_default().insert("own_text".into(),"parent value".into());
        let raw:Value=serde_json::from_str(crate::rule_data_str!("enemy_active_buff_fields.json")).unwrap();
        let mut raw=raw["templates"]["enemy_dylbhm_summon_enemy"]["body"]["eventToActions"]["ON_BUFF_TRIGGER"][0]["_failNodes"][0]["_buffToEnemy"].clone();
        raw["buffKey"]="r1_row_child".into();raw["lifeTimeType"]="LIMITED".into();raw["lifeTime"]=1.0.into();
        raw["blackboard"]=serde_json::json!([{"key":"own_text","value":0.0,"valueStr":"child value"}]);
        let data=crate::nodes::prefab_buff_of_template_json(&raw).unwrap();
        let plan=crate::enemy_casting_lazy::capture(data,&|_|None,&|_|None,true,crate::nodes::Role::Target,None,false,false,1);
        b.branch_runtime.entries.get_mut("yin").unwrap().phases[0]["actions"][3]["actionType"]=13.into();
        let before=b.world.len();
        assert!(b.enemy_active_buff_summon_rows(owner,&spec,3,0,8,Some(parent),Some(&plan)).unwrap());
        assert_eq!(b.world.len(),before+1);
        let child=b.buffs.by_owner[before].iter().copied().find(|&id|b.buffs.specs[b.buffs.insts[id as usize].spec as usize].key=="r1_row_child").unwrap();
        assert_eq!(b.rt_strings[&child]["r1_text"],"live changed value");
        assert_eq!(b.rt_strings[&child]["own_text"],"child value");
        assert_eq!(b.buffs.insts[child as usize].source,Some(owner));
    }
    fn larva_branch_field()->(Battle<crate::event::NullSink>,u32){
        let s=crate::c13_tests::level_snap("Obt/Roguelike/RO4/level_rogue4_b-1-b","rogue_4");
        let b=Battle::new_with(crate::c10e_tests::data().unwrap(),&s,crate::event::NullSink,false,crate::battle::BattleOpts::default()).unwrap();
        let owner=b.live_ops.iter().copied().find(|&u|b.world.unit_meta[u as usize].id=="trap_086_larva").unwrap();(b,owner)
    }
    // TEXT 汲营枯枝 "被摧毁时生成食腐使徒": a declared branch with one
    // spawn action identifies that enemy/route without an invented board row.
    #[test]
    fn missing_optional_index_resolves_the_unique_authored_spawn(){
        let (mut b,owner)=larva_branch_field();let before=b.spawned;b.kill(owner,None);
        assert_eq!(b.spawned,before+1,"{:?}",b.refused);
        assert!(b.refused.is_empty(),"{:?}",b.refused);
    }
    // TEXT 汲营枯枝 "生成食腐使徒": a missing index must not guess among
    // different authored spawn actions or report a successful empty summon.
    #[test]
    fn missing_index_with_multiple_actions_still_refuses(){
        let (mut b,owner)=larva_branch_field();
        for branch in b.branch_runtime.entries.values_mut(){let a=branch.phases[0]["actions"].as_array_mut().unwrap();a.push(a[0].clone());}
        let before=b.spawned;b.kill(owner,None);assert_eq!(b.spawned,before);
        assert!(b.refused.iter().any(|(_,e)|e.contains("action_index missing for ambiguous branch")),"{:?}",b.refused);
    }

    use super::*;
    fn random_node() -> Value {
        serde_json::json!({"$type":"Torappu.Battle.Action.Nodes+PickRandomBranchPhase, Assembly-CSharp",
            "_notRepeatInOneLoop":true,"_blockGameFinish":true})
    }

    #[test]
    // TEXT enemy_1569_ldevil reborn.branch_id "莫菲丝召唤"
    fn random_branch_node_requires_its_named_blackboard_pool_and_preserves_flags() {
        let node=random_node();
        assert!(compile_random(&node,&|_|None).unwrap_err().contains("branch_id"));
        assert!(compile_random(&node,&|_|Some(String::new())).is_err());
        let plan=compile_random(&node,&|key|(key=="branch_id").then(||"ldevil_born".to_string())).unwrap();
        assert_eq!(plan.id,"ldevil_born");
        assert!(plan.not_repeat_in_one_loop&&plan.block_game_finish);
        assert!(crate::nodes::covers(&["PickRandomBranchPhase".to_string()]));
        let graph=crate::nodes::compile("text_random_branch",&serde_json::json!({"eventToActions":{"ON_BUFF_TRIGGER":[node]}}),
            &|_|None,&|key|(key=="branch_id").then(||"ldevil_born".to_string())).unwrap();
        assert!(matches!(&graph.ops(crate::nodes::Ev::BuffTrigger).unwrap()[0],crate::nodes::Op::RandomBranch(p) if p==&plan));
    }

    #[test]
    // TEXT PickRandomBranchPhase _notRepeatInOneLoop "同一轮不重复抽取"
    fn random_branch_nonrepeat_round_is_separate_from_the_sequential_cursor() {
        let raw=serde_json::json!({"wanted":{"phases":[{"key":0},{"key":1},{"key":2}]},"other":{"phases":[{"key":9}]}});
        let mut runtime=BranchRuntime::new(&raw,&Value::Null,&[]).unwrap();
        assert_eq!(runtime.take_random("wanted",true,0).unwrap().0,0);
        assert_eq!(runtime.take_random("wanted",true,0).unwrap().0,1);
        assert_eq!(runtime.take_random("wanted",true,0).unwrap().0,2);
        assert_eq!(runtime.random_candidates("wanted",true).unwrap(),vec![0,1,2]);
        assert_eq!(runtime.take_random("wanted",true,0).unwrap().0,0);
        assert_eq!(runtime.entries["wanted"].next,0,"random draws do not spend sequential phases");
        assert_eq!(runtime.take_random("other",true,0).unwrap().1["key"],9);
        assert_eq!(runtime.take_random("wanted",false,0).unwrap().0,0,"repetition is allowed when the flag is false");
        assert!(runtime.random_candidates("missing",true).is_err());
        runtime.entries.insert("empty".into(),Entry{phases:vec![],next:0});
        assert!(runtime.random_candidates("empty",false).is_err());
    }

    #[test]
    // TEXT enemy_1569_ldevil reborn.branch_id "莫菲丝召唤"
    fn random_branch_uses_the_original_stage_phase_actions_and_extra_route_indices() {
        let path=crate::default_gamedata(&crate::repo_root()).join("levels/activities/act45side/level_act45side_08.json");
        let raw:Value=serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let mut runtime=BranchRuntime::new(&raw["branches"],&raw["extraRoutes"],&[]).unwrap();
        let (index,phase)=runtime.take_random("ldevil_born",false,0).unwrap();
        assert_eq!(index,0);
        let actions=phase["actions"].as_array().unwrap();
        assert_eq!(actions.len(),6);
        assert_eq!(actions[0]["key"],"enemy_10108_mjclun");
        assert_eq!(actions[0]["preDelay"],8.0);
        assert_eq!(actions[0]["routeIndex"],4);
        assert!(runtime.extra_routes.get(4).is_some());
        assert_eq!(runtime.take_random("ldevil_enemy",false,0).unwrap().1["actions"][0]["key"],"enemy_10103_mjcppp_b");
    }

    fn random_fixture() -> Battle<crate::event::NullSink> {
        Battle::new(crate::c10e_tests::data().expect("installed game tables"),&crate::c13_tests::basic(),crate::event::NullSink,false).unwrap()
    }

    fn random_runtime() -> BranchRuntime {
        let action=serde_json::json!({"actionType":5,"key":"text_phase_action","count":1,"preDelay":0.5,"interval":0.0,"routeIndex":0,
            "managedByScheduler":true,"dontBlockWave":false,"forceBlockWaveInBranch":false});
        BranchRuntime::new(&serde_json::json!({"wanted":{"phases":[{"preDelay":0.0,"actions":[action.clone()]},{"preDelay":0.0,"actions":[action]}]},
            "unrelated":{"phases":[{"preDelay":0.0,"actions":[]}]}}),&Value::Null,&[]).unwrap()
    }

    #[test]
    // TEXT PickRandomBranchPhase _blockGameFinish "召唤阶段等待期间阻塞战斗结束"
    fn random_branch_graph_uses_seeded_rng_and_the_ordinary_timed_job_path() {
        let mut a=random_fixture();let mut b=random_fixture();
        a.branch_runtime=random_runtime();b.branch_runtime=random_runtime();
        let op=RandomBranchOp{id:"wanted".into(),not_repeat_in_one_loop:true,block_game_finish:true};
        let before=a.rng_rolls;
        assert!(a.run_list(&crate::systems::nodes::Ctx::default(),&[crate::nodes::Op::RandomBranch(op.clone())]));
        assert!(b.pick_random_branch_phase(&op));
        assert_eq!(a.rng_rolls,before+1);
        assert_eq!(a.branch_runtime.jobs[0].phase,b.branch_runtime.jobs[0].phase);
        assert_eq!(a.branch_runtime.jobs[0].branch,"wanted");
        assert_eq!(a.branch_runtime.jobs[0].actions.len(),1);
        assert_eq!(a.branch_runtime.jobs[0].items.len(),1);
        assert!(a.branch_runtime.has_finish_pending());
        a.phase_branches();
        assert!(a.branch_runtime.jobs[0].wait_until.is_some(),"ordinary queue waits for the authored action delay");
        a.frame+=30;a.phase_branches();
        assert_eq!(a.branch_runtime.jobs[0].cursor,1);
        assert!(a.branch_runtime.has_finish_pending());
        a.frame+=1;a.phase_branches();
        assert!(!a.branch_runtime.has_finish_pending());
        let no_block=RandomBranchOp{block_game_finish:false,..op};
        assert!(a.pick_random_branch_phase(&no_block));
        assert!(a.branch_runtime.has_pending());
        assert!(!a.branch_runtime.has_finish_pending());
        assert!(!a.pick_random_branch_phase(&RandomBranchOp{id:"missing".into(),..no_block}));
        assert!(a.refused.iter().any(|(_,why)|why.contains("random branch missing missing")));
    }

    #[test]
    fn branch_cursor_is_independent_and_looping_is_explicit() {
        let raw = serde_json::json!({"a":{"phases":[{"preDelay":0,"actions":[]},{"preDelay":1,"actions":[]}]},"empty":{"phases":[]}});
        let mut b=BranchRuntime::new(&raw,&serde_json::json!([]),&[]).unwrap();
        b.set_allow_summon_spawn_enemy(false);
        assert!(b.take_next("a",false).is_none());
        b.start();
        assert_eq!(b.take_next("a",false).unwrap().0,0);
        assert!(b.take_next("missing",true).is_none());
        assert_eq!(b.take_next("a",false).unwrap().0,1);
        assert!(!b.has_next("a"));
        assert!(b.take_next("a",false).is_none());
        assert_eq!(b.take_next("a",true).unwrap().0,0);
        assert!(b.take_next("empty",true).is_none());
    }
    #[test]
    fn branch_cached_enemy_without_scheduler_source_refuses() {
        let (mut b,_)=larva_branch_field();
        let (branch,phase,key)=b.branch_runtime.entries.iter().find_map(|(id,entry)|{
            let phase=entry.phases.first()?;
            let action=phase["actions"].as_array()?.iter().find(|a|a["actionType"]==0)?;
            Some((id.clone(),phase.clone(),action["key"].as_str()?.to_owned()))
        }).unwrap();
        assert!(b.build_branch_job(&branch,0,&phase,true).is_ok());
        b.level.summon_index.retain(|(candidate,_)|candidate!=&key);
        assert!(b.level.enemies.iter().any(|enemy|enemy.key==key));
        let before=b.spawned;
        let error=b.build_branch_job(&branch,0,&phase,true).err().expect("missing native source must refuse");
        assert!(error.contains("absent from original Scheduler enemy sources"),"{error}");
        assert_eq!(b.spawned,before);
    }

}
