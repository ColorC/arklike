//! [STUB AppearSkill / SummonEnemyToTileAbility] Authored birth summons.
//! The enemy text says “所在的格子不能部署我方单位，被摧毁后解除”; its prefab summons one
//! marked enemy on the real source-selector tile. No level/enemy ID dispatch.
use crate::{
    backend::Mech, battle::Battle, data::{GameData, PredefinedInst},
    event::Sink, nodes::{Op, Role}, systems::nodes::Ctx, world::{Uid, World},
};
use serde_json::Value;
use std::collections::BTreeSet;
use crate::fp::Fp;

#[derive(Clone, Debug)]
pub struct Plan {
    pub(crate) action: Option<Box<crate::enemy_casting_complex::Plan>>,
    pub(crate) passive: Option<crate::component::CAbility>,
    pub(crate) switch_state: bool,
    pub(crate) begin_key: String,
    pub(crate) begin_key_down: String,
    pub(crate) recover_sp: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AppearPhase { Begin, Pre, Post }
#[derive(Clone, Debug)]
pub(crate) struct AppearCast { pub id:u64, pub phase:AppearPhase, pub frames:u32, pub switch_state:bool }

fn passive_controller(raw:&Value,p:&crate::prefab::EnemyPrefab,controller:&crate::prefab::Comp,lv:&Value)->Result<Plan,String>{
    let fields=&raw["components"].as_array().ok_or("AppearSkill components absent")?.iter()
        .find(|c|c["class"]=="AppearSkill").ok_or("AppearSkill input absent")?["fields"];
    let flag=|key:&str|->Result<bool,String>{match fields[key].as_i64(){Some(0)=>Ok(false),Some(1)=>Ok(true),_=>Err(format!("AppearSkill {key} source missing/invalid"))}};
    if flag("_castOnLocate")? {return Err("AppearSkill OnLocate callback placement Host pending".into());}
    for key in ["_canCastWithNoSp","_canSilenced","_canUseInAbnormalState","_earlySkillFinishAtAttackFinished","_stopAffectOnInterrupt","_useEscapeTime","_useFaceVector","_writeDurationToAttackBlackboard"] {
        if flag(key)? {return Err(format!("AppearSkill {key} Host pending"));}
    }
    for key in ["_availableValidator","_beginAnimValidator"] {if !fields[key].is_null(){return Err(format!("AppearSkill {key} Host pending"));}}
    for key in ["_extraAbilities","_extraAttackBlackboardModeIndices","_extraRangeIdModeIndices"] {
        if fields[key].as_array().is_none_or(|a|!a.is_empty()){return Err(format!("AppearSkill {key} Host pending"));}
    }
    for key in ["_maxTriggerTime","_defaultModeIndex","_attackBlackboardModeIndex","_rangeIdModeIndex"] {
        if fields[key].as_i64()!=Some(-1){return Err(format!("AppearSkill {key} Host pending"));}
    }
    for c in &p.comps {if !matches!(c.class.as_str(),"AppearSkill"|"PassiveBuffAbility"|"AdvancedSelector"|"SelfSelector"|"AutoLoadBoxRange") {
        return Err(format!("AppearSkill passive component {} Host pending",c.class));
    }}
    let abilities:Vec<_>=p.comps.iter().filter(|c|c.kind=="ability").collect();
    if abilities.len()!=1 || abilities[0].path!=controller.path {return Err("AppearSkill primary ability reference Host pending".into());}
    let bb=crate::skill::blackboard(&lv["blackboard"]);
    let passive=crate::component::bind_predefined_skill_ability(p,abilities[0],&|k|bb.get(&k.to_ascii_lowercase()).copied())?;
    let play=flag("_playSkillBeginAnim")?;
    let key=|name:&str|fields[name].as_str().map(str::to_owned).ok_or_else(||format!("AppearSkill {name} source absent"));
    Ok(Plan{action:None,passive:Some(passive),switch_state:flag("_switchToState")?,
        begin_key:if play{key("_beginAnim")?}else{String::new()},
        begin_key_down:if play{key("_beginAnimDown")?}else{String::new()},recover_sp:flag("_allowSpRecoveryWhenAffecting")?})
}

pub(crate) fn begin_seconds(character:&str,key:&str)->Result<Fp,String>{
    if key.is_empty(){return Ok(Fp::ZERO);}
    static DATA:std::sync::OnceLock<Value>=std::sync::OnceLock::new();
    let d=DATA.get_or_init(||serde_json::from_str(crate::rule_data_str!("appear_skill_timing.json")).expect("original AppearSkill time inputs"));
    let seconds=d["units"][character][key]["seconds"].as_f64().filter(|s|s.is_finite()&&*s>=0.)
        .ok_or_else(||format!("AppearSkill original begin time absent: {character}:{key}"))?;
    Ok(Fp::from_f32(seconds as f32))
}

pub(crate) fn compile(raw: &Value, lv: &Value) -> Result<Plan, String> {
    let p = crate::predefined_assets::prefab(raw);
    let controller = p.comps.iter().find(|c| c.class == "AppearSkill")
        .ok_or("birth summon AppearSkill missing")?;
    if p.comps.iter().any(|c|c.kind=="ability"&&c.class=="PassiveBuffAbility") {
        return passive_controller(raw,&p,controller,lv);
    }
    // OnBorn / OnLocate select one of the two callbacks.
    // Both creation paths already locate before their post-born callback.
    for key in ["_playSkillBeginAnim", "_switchToState"] {
        if controller.opt_i64(key) != 0 { return Err(format!("AppearSkill {key} unsupported")); }
    }
    if controller.opt_i64("_maxTriggerTime") != -1 {
        return Err("AppearSkill finite trigger count unsupported".into());
    }
    let abilities: Vec<_> = p.comps.iter().filter(|c| c.kind == "ability").collect();
    if abilities.len() != 1 || abilities[0].class != "SummonEnemyToTileAbility" {
        return Err("AppearSkill requires one authored SummonEnemyToTileAbility".into());
    }
    let a = abilities[0];
    for key in ["_dynamicEnemyKey", "_randomEnemy", "_customRandomWeight",
        "_finishSummonedWhenOwnerFinish", "_rootTileAsCenter", "_loadValueFromBB"] {
        if a.opt_i64(key) != 0 { return Err(format!("SummonEnemyToTileAbility {key} unsupported")); }
    }
    if a.opt_i64("_onlySelectMe") != 1 || a.opt_f64("_preDelay") != 0.
        || a.opt_i64("_waitForAttackEvent") != 0 {
        return Err("AppearSkill non-immediate or non-self summon unsupported".into());
    }
    for c in &p.comps {
        if !matches!(c.class.as_str(), "AppearSkill" | "SummonEnemyToTileAbility" | "SelfSelector") {
            return Err(format!("AppearSkill unsupported component {}", c.class));
        }
    }
    let bb = crate::skill::blackboard(&lv["blackboard"]);
    let strings = |key: &str| lv["blackboard"].as_array().into_iter().flatten()
        .find(|b| b["key"].as_str().is_some_and(|k| k.eq_ignore_ascii_case(key)))
        .and_then(|b| b["valueStr"].as_str()).map(str::to_owned);
    let action = crate::enemy_casting_complex::compile_ability(&p, a,
        &|key| bb.get(&key.to_ascii_lowercase()).copied(), &strings)?;
    let Op::CastingComplex(action) = action else {
        return Err("tile summon compiler did not produce its scheduler action".into());
    };
    Ok(Plan { action:Some(action),passive:None,switch_state:false,begin_key:String::new(),begin_key_down:String::new(),recover_sp:false })
}

/// Resolve authored static target keys from the selected predefined skills.
/// The loader retains the level's enemyDbRefs overrides and rune multipliers.
pub(crate) fn dependencies(data: &GameData, insts: &[PredefinedInst]) -> Result<BTreeSet<String>, String> {
    let mut keys = BTreeSet::new();
    for inst in insts {
        if let Some(entity)=crate::predefined_assets::entity(&inst.key).filter(|raw|raw["components"].as_array().into_iter().flatten()
            .any(|c|c["go_path"].as_str().is_some_and(crate::predefined_animated::owns))) {
            fn collect(v:&Value,keys:&mut BTreeSet<String>){
                if v["key"].as_str().is_some_and(|k|k=="enemy_key"||k=="attack@enemy_key") {
                    if let Some(key)=v["valueStr"].as_str().filter(|s|!s.is_empty()){keys.insert(key.into());}
                }
                match v {Value::Object(m)=>for v in m.values(){collect(v,keys)},Value::Array(a)=>for v in a{collect(v,keys)},_=>{}}
            }
            collect(entity,&mut keys);
            if let Some(sid)=data.character_table[&inst.key]["skills"][inst.skill_index.max(0)as usize]["skillId"].as_str(){
                let lv=&data.skill_table[sid]["levels"][inst.main_skill_lvl.max(1)as usize-1];
                let lv=crate::trap_runtime::override_skill_blackboard(lv,&inst.raw["overrideSkillBlackboard"])?;
                collect(&lv["blackboard"],&mut keys);
            }
        }
        let Some(sid) = data.character_table[&inst.key]["skills"][inst.skill_index.max(0) as usize]["skillId"].as_str() else { continue };
        let Some(raw) = crate::predefined_assets::doc()["skills"].get(sid) else { continue };
        for c in raw["components"].as_array().into_iter().flatten().filter(|c| c["class"] == "SummonEnemyToTileAbility") {
            let key = c["fields"]["_enemyKey"].as_str().filter(|k| !k.is_empty())
                .ok_or("predefined summon dependency enemy key missing")?;
            keys.insert(key.into());
        }
    }
    Ok(keys)
}

impl<S: Sink> Battle<S> {
    pub(crate) fn appear_primary_init(&self,owner:Uid,path:&str,class:&str)->bool{
        self.appear_plan(owner).ok().and_then(|p|p.passive.clone()).is_some_and(|a|a.path==path&&a.class==class)
    }
    fn appear_plan(&self,owner:Uid)->Result<std::sync::Arc<Plan>,String>{
        self.world.op.get(owner as usize).and_then(Option::as_ref)
            .and_then(|o|self.ops[o.template as usize].skill.as_ref()).and_then(|s|s.prefab.as_ref())
            .and_then(|s|s.predefined_summon.clone()).ok_or("AppearSkill definition absent".into())
    }

    /// AppearSkill.UseSkill990ae0 and SkillState.OnBeforeSkillStart995580.
    /// Keep only the original gameplay wait; there is no render/animator clock.
    pub(crate) fn appear_passive_use(&mut self,owner:Uid)->Result<bool,String>{
        let plan=self.appear_plan(owner)?;
        if plan.passive.is_none(){return Err("AppearSkill passive cast invoked on another primary class".into());}
        let u=owner as usize;
        if !self.world.alive[u]{return Ok(false);}
        let state=self.world.comp[u].as_ref().ok_or("AppearSkill lifecycle absent")?;
        if state.appear_summoned||state.appear_cast.is_some(){return Ok(false);}
        let cell=self.world.op[u].as_ref().ok_or("AppearSkill Character absent")?;
        let key=if cell.range_dir==crate::snapshot::Direction::Down&&!plan.begin_key_down.is_empty(){&plan.begin_key_down}else{&plan.begin_key};
        let time=if plan.switch_state{begin_seconds(&self.world.unit_meta[u].id,key)?}else{Fp::ZERO};
        self.native_next_coroutine=self.native_next_coroutine.wrapping_add(1);
        let id=self.native_next_coroutine;
        if plan.switch_state {
            self.world.op_state[u]=crate::systems::combat::OP_SKILL;
            if let Some(mut cast)=self.world.op_cast[u].take(){self.finish_replacement_cast(owner,&mut cast,1);}
        }
        self.world.comp[u].as_mut().ok_or("AppearSkill lifecycle absent")?.appear_cast=Some(AppearCast{
            id,phase:if time>Fp::ZERO{AppearPhase::Begin}else{AppearPhase::Pre},
            frames:if time>Fp::ZERO{u32::try_from(crate::bobject_lifecycle::wait_frames(time.as_f32()as f32,self.dt.as_f32()as f32)?).map_err(|_|"AppearSkill original float wait frame count invalid")?}else{1},switch_state:plan.switch_state});
        if time<=Fp::ZERO {if let Err(why)=self.appear_passive_cast_started(owner){self.world.comp[u].as_mut().ok_or("AppearSkill lifecycle absent")?.appear_cast=None;return Err(why);}}
        self.native_coroutines.push((id,crate::common_ability::NativeCoroutineTarget::AppearSkill(owner)));
        Ok(true)
    }

    fn appear_passive_cast_started(&mut self,owner:Uid)->Result<(),String>{
        let u=owner as usize;
        let epoch=self.node_refusal_epoch;
        // AppearSkill.DoCast calls its attached ability.Cast(cb,true), then
        // consumes availability. PassiveBuffAbility has no active payload;
        // GetPassiveBuffsfc54e0 was already consumed at OnInit attachment.
        let state=self.world.comp[u].as_mut().ok_or("AppearSkill lifecycle absent")?;
        state.appear_summoned=true;
        let pending=state.appear_cast.as_mut().ok_or("AppearSkill cast producer absent")?;
        pending.phase=AppearPhase::Pre;pending.frames=1;
        self.skill_ability_event(owner,2);
        self.basic_skill_cast_succeeded(owner);
        self.character_skill_start_callbacks(owner);
        if self.node_refusal_epoch!=epoch{return Err("AppearSkill actual start callback refused".into());}
        let s=self.skill_state(owner).ok_or("AppearSkill skill state absent")?;
        let def=self.ops[s.def as usize].skill.as_ref().ok_or("AppearSkill data absent")?;
        let (skill_id,family,sp,charges)=(def.skill_id.clone(),def.family.label(),s.sp,s.charges);
        let me=self.world.uref(owner);
        self.emit(crate::event::Kind::SkillStart,Some(me),None,||crate::event::Payload::Skill{
            skill_id,family,trigger:"appear",sp_pre:sp,sp_post:sp,charges,duration:Fp::ZERO,anim:None,cast_ticks:0});
        Ok(())
    }

    pub(crate) fn appear_passive_coroutine_tick(&mut self,owner:Uid,id:u64)->Result<(),String>{
        let u=owner as usize;
        let epoch=self.node_refusal_epoch;
        if !self.world.comp[u].as_ref().and_then(|s|s.appear_cast.as_ref()).is_some_and(|p|p.id==id){return Ok(());}
        let mut pending=self.world.comp[u].as_mut().and_then(|s|s.appear_cast.take()).ok_or("AppearSkill pending cast absent")?;
        if !self.world.alive[u] || pending.phase==AppearPhase::Begin&&pending.switch_state&&self.world.op_state[u]!=crate::systems::combat::OP_SKILL{return Ok(());}
        pending.frames=pending.frames.saturating_sub(1);
        if pending.frames>0 {self.world.comp[u].as_mut().ok_or("AppearSkill lifecycle absent")?.appear_cast=Some(pending);return Ok(());}
        match pending.phase {
            AppearPhase::Begin=>{
                self.world.comp[u].as_mut().ok_or("AppearSkill lifecycle absent")?.appear_cast=Some(pending);
                if let Err(why)=self.appear_passive_cast_started(owner){self.world.comp[u].as_mut().ok_or("AppearSkill lifecycle absent")?.appear_cast=None;return Err(why);}
            }
            AppearPhase::Pre=>{
                // PassiveBuffAbility pre fcef10 / post fced50 each yield
                // WaitForFixedUpdate exactly once. No active Buff is created.
                pending.phase=AppearPhase::Post;pending.frames=1;
                self.world.comp[u].as_mut().ok_or("AppearSkill lifecycle absent")?.appear_cast=Some(pending);
                self.skill_ability_event(owner,4);
            }
            AppearPhase::Post=>{
                self.skill_ability_event(owner,5);self.skill_ability_event(owner,3);
                self.skill_subtalents_changed(owner,false);
                if pending.switch_state&&self.world.op_state[u]==crate::systems::combat::OP_SKILL{self.world.op_state[u]=crate::systems::combat::OP_IDLE;}
                let ti=self.world.op[u].as_ref().ok_or("AppearSkill Character absent")?.template as usize;
                let skill_id=self.ops[ti].skill.as_ref().ok_or("AppearSkill data absent")?.skill_id.clone();
                let me=self.world.uref(owner);
                self.emit(crate::event::Kind::SkillEnd,Some(me),None,||crate::event::Payload::SkillEnd{skill_id,reason:"cast_complete"});
                self.character_skill_end_callbacks(owner,"cast_complete");
            }
        }
        if self.node_refusal_epoch!=epoch {
            self.world.comp[u].as_mut().ok_or("AppearSkill lifecycle absent")?.appear_cast=None;
            return Err("AppearSkill actual ability/finish callback refused".into());
        }
        Ok(())
    }

    pub(crate) fn predefined_summon_on_born(&mut self, owner: Uid) -> bool {
        let u = owner as usize;
        let Some(plan) = self.world.op[u].as_ref()
            .and_then(|o| self.ops[o.template as usize].skill.as_ref())
            .and_then(|s| s.prefab.as_ref()).and_then(|s| s.predefined_summon.clone()) else { return true };
        if plan.passive.is_some(){
            if self.world.comp[u].as_ref().is_some_and(|s|s.appear_summoned||s.appear_cast.is_some()){return true;}
            return match self.appear_passive_use(owner){Ok(v)=>v,Err(why)=>{self.refuse(Mech::SkillCastOther,why);false}};
        }
        // [STUB AppearSkill] A disposed controller cannot run a delayed or
        // duplicate birth notification, including after a failed attempt.
        if !self.world.alive[u] { return false; }
        let Some(state) = self.world.comp[u].as_mut() else {
            self.refuse(Mech::PredefinedToken, "AppearSkill component lifecycle missing".into()); return false;
        };
        if state.appear_summoned { return true }
        state.appear_summoned = true;
        let cx = Ctx { source: Some(owner), target: Some(owner), ..Default::default() };
        let Some(action)=plan.action.as_ref() else {self.refuse(Mech::PredefinedToken,"AppearSkill primary action absent".into());return false;};
        if !self.run_casting_complex_op(&cx, action) {
            // Keep the in-progress guard during callbacks, but latch only a
            // completed summon. Missing configuration must remain a failure
            // on the next notification rather than become default success.
            if let Some(state) = self.world.comp[u].as_mut() { state.appear_summoned = false; }
            self.refuse(Mech::PredefinedToken, "AppearSkill summon failed".into());
            return false;
        }
        true
    }

    /// [STUB AdjustEnemyHeightToRootTile] This is presentation height,
    /// separate from path motion, flight and the map-plane combat position.
    /// Keep the requested tile height and instant flag; render interpolation
    /// is outside this combat core. A missing real tile is a failed action.
    pub(crate) fn adjust_enemy_root_height(&mut self, cx: &Ctx, at: Role, instant: bool) -> bool {
        let Some(uid) = self.node_role(cx, at) else { return false };
        let u = uid as usize;
        if self.world.enemy[u].is_none() { return false }
        let Some(tile) = self.level.tile(World::cell_of(self.world.pos[u])) else { return false };
        let height = tile.height_type;
        let Some(state) = self.world.comp[u].as_mut() else { return false };
        state.root_graphic_height = Some((height, instant));
        true
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{battle::BattleOpts, event::NullSink, snapshot::Snapshot};
    fn data() -> &'static GameData {
        static DATA: std::sync::OnceLock<GameData> = std::sync::OnceLock::new();
        DATA.get_or_init(|| GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap())
    }
    fn passive_field()->(Battle<NullSink>,usize,Uid){
        let mut b=Battle::new(data(),&crate::c13_tests::level_snap("Obt/Roguelike/RO6/level_rogue6_c-5","rogue_6"),NullSink,false).unwrap();
        b.deploy_queue.clear();
        let ti=b.ops.iter().position(|t|t.char_id=="trap_123_stmbot").unwrap();
        let cell=(0..b.level.tiles.len()).map(|i|crate::data::Cell{row:i as i32/b.level.width,col:i as i32%b.level.width})
            .find(|&c|b.token_card_buildable(ti,c)==Ok(true)&&b.op_at_cell[(c.row*b.level.width+c.col)as usize].is_none()).unwrap();
        let u=b.try_deploy_squad_unit(ti,cell,crate::snapshot::Direction::Right,0).unwrap();
        (b,ti,u)
    }
    #[test]
    fn passive_appear_uses_source_begin_wait_and_real_buff_graph_without_sp_payment(){
        let (mut b,ti,u)=passive_field();
        let o=u as usize;
        let epoch=b.node_refusal_epoch;
        let pending=b.world.comp[o].as_ref().unwrap().appear_cast.clone().expect("original begin callback pending");
        assert_eq!(pending.phase,AppearPhase::Begin);
        assert_eq!(pending.frames,crate::bobject_lifecycle::wait_frames(1.,b.dt.as_f32()).unwrap()as u32);
        assert_eq!(b.world.op_state[o],crate::systems::combat::OP_SKILL);
        assert!(b.world.comp[o].as_ref().unwrap().born_passive_attached.iter().any(|&on|on),"OnInit attached the actual primary ability before OwnerBorn");
        let buff=*b.buffs.by_owner[o].iter().find(|&&id|b.buffs.spec_of(id).key=="stmbot_s[killed]").expect("original passive Buff attached during init");
        assert!(b.buffs.spec_of(buff).graph.as_ref().unwrap().ops(crate::nodes::Ev::OwnerKilled).is_some_and(|ops|!ops.is_empty()));
        let mut s=b.skill_state(u).unwrap();s.sp=Fp::from_int(7);s.charges=2;b.set_skill_state(u,s);
        for _ in 1..pending.frames {b.phase_native_coroutines();assert!(!b.world.comp[o].as_ref().unwrap().appear_summoned);}
        b.phase_native_coroutines();
        assert!(b.world.comp[o].as_ref().unwrap().appear_summoned);
        assert_eq!(b.world.comp[o].as_ref().unwrap().appear_cast.as_ref().unwrap().phase,AppearPhase::Pre);
        assert_eq!((b.skill_state(u).unwrap().sp,b.skill_state(u).unwrap().charges),(Fp::from_int(7),2));
        assert!(b.owner_post_born_event(u),"duplicate notification does not cast a second time");
        b.phase_native_coroutines();
        assert_eq!(b.world.comp[o].as_ref().unwrap().appear_cast.as_ref().unwrap().phase,AppearPhase::Post);
        b.phase_native_coroutines();
        assert!(b.world.comp[o].as_ref().unwrap().appear_cast.is_none());
        assert_eq!(b.world.op_state[o],crate::systems::combat::OP_IDLE);
        assert!(!b.appear_passive_use(u).unwrap(),"m_available false after successful DoCast");
        assert!(b.skill_state(u).unwrap().active.is_none(),"PassiveBuffAbility creates no synthetic skill lifetime Buff");
        assert!(!b.buffs.by_owner[o].iter().any(|&id|b.buffs.spec_of(id).key==format!("skill:{}",b.ops[ti].skill.as_ref().unwrap().skill_id)));
        assert!(!b.buffs.insts[buff as usize].finished,"cast finish does not detach the passive primary ability");
        assert_eq!(b.node_refusal_epoch,epoch);
    }
    #[test]
    fn passive_appear_native_sibling_census_and_unknown_controller_branch(){
        for sid in ["sktok_stmbot","sktok_arcsoda"] {
            let raw=&crate::predefined_assets::doc()["skills"][sid];
            let lv=&data().skill_table[sid]["levels"][0];
            // Match trap_runtime's creator-Blackboard scope: the original
            // range selector key is a SkillData valueStr, not a numeric BB.
            let _strings=crate::component::AbilityBbStr::set(lv["blackboard"].as_array().unwrap().iter().filter_map(|b|{
                Some((b["key"].as_str()?.to_ascii_lowercase(),b["valueStr"].as_str()?.to_owned()))
            }).collect());
            let plan=compile(raw,lv).unwrap_or_else(|e|panic!("{sid}: {e}"));
            assert!(plan.passive.is_some()&&plan.action.is_none()&&plan.switch_state);
            assert_eq!(plan.begin_key,"Born");
            let mut unsupported=raw.clone();
            let controller=unsupported["components"].as_array_mut().unwrap().iter_mut().find(|c|c["class"]=="AppearSkill").unwrap();
            controller["fields"]["_extraAbilities"]=serde_json::json!([{"$ref":"missing#EmptyAbility"}]);
            assert!(compile(&unsupported,lv).unwrap_err().contains("_extraAbilities"));
        }
        assert_eq!(begin_seconds("trap_123_stmbot","Born").unwrap(),Fp::ONE);
        assert_eq!(begin_seconds("trap_194_arcsoda","Born").unwrap(),Fp::ONE);
        assert!(begin_seconds("unavailable_source","Born").is_err());
    }
    #[test]
    fn passive_appear_disposal_cancels_source_begin_without_casting(){
        let (mut b,_,u)=passive_field();let o=u as usize;
        assert!(b.withdraw_node(u,false,true,false));
        for _ in 0..40 {b.phase_native_coroutines();}
        assert!(!b.world.alive[o]);
        assert!(!b.world.comp[o].as_ref().unwrap().appear_summoned);
        assert!(b.world.comp[o].as_ref().unwrap().appear_cast.is_none());
        assert!(!b.native_coroutines.iter().any(|(_,t)|matches!(t,crate::common_ability::NativeCoroutineTarget::AppearSkill(owner)if *owner==u)));
    }
    #[test]
    fn passive_appear_without_state_switch_casts_immediately_and_old_coroutine_cannot_consume_it(){
        let (mut b,ti,u)=passive_field();let o=u as usize;
        b.world.comp[o].as_mut().unwrap().appear_cast=None;
        b.world.op_state[o]=crate::systems::combat::OP_IDLE;
        let skill=b.ops[ti].skill.as_mut().unwrap();
        let p=std::sync::Arc::make_mut(skill.prefab.as_mut().unwrap());
        let native=std::sync::Arc::make_mut(p.predefined_summon.as_mut().unwrap());
        native.switch_state=false;native.begin_key="unavailable_but_not_consumed_in_direct_cast".into();
        assert!(b.appear_passive_use(u).unwrap());
        assert!(b.world.comp[o].as_ref().unwrap().appear_summoned);
        assert_eq!(b.world.comp[o].as_ref().unwrap().appear_cast.as_ref().unwrap().phase,AppearPhase::Pre);
        assert_eq!(b.world.op_state[o],crate::systems::combat::OP_IDLE);
        b.phase_native_coroutines();
        assert_eq!(b.world.comp[o].as_ref().unwrap().appear_cast.as_ref().unwrap().phase,AppearPhase::Post);
        b.phase_native_coroutines();assert!(b.world.comp[o].as_ref().unwrap().appear_cast.is_none());
    }
    fn field() -> Battle<NullSink> {
        let mut s = Snapshot::from_json(include_str!("../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json")).unwrap();
        s.level_id = "Obt/Roguelike/RO3/level_rogue3_b-4".into();
        s.squad.clear(); s.deploy_script.clear();
        Battle::new_with(data(), &s, NullSink, false, BattleOpts::default()).unwrap()
    }
    fn device(b: &Battle<NullSink>) -> Uid {
        b.world.unit_meta.iter().position(|m|m.id=="trap_106_smtree").unwrap() as Uid
    }
    fn child(b: &Battle<NullSink>, owner: Uid) -> Uid {
        b.world.host.iter().position(|h|*h==Some(owner)).unwrap() as Uid
    }
    // TEXT AppearSkill birth "阻止部署": one birth, independent route and
    // complete ordinary OnBorn/PostBorn lifecycle, without per-frame repeats.
    #[test]
    fn birth_is_once_and_uses_the_existing_enemy_birth_chain() {
        let mut b=field(); let owner=device(&b); let c=child(&b,owner); let n=b.world.len();
        assert_eq!(b.world.born_phase[c as usize],crate::world::BornPhase::PostBorn);
        assert!(b.world.registered_units.contains(&c));
        assert!(b.sched.unmanaged.contains(&c));
        assert!(!b.enemy_blocks_finish(c));
        assert_eq!(b.sched.wave_live,0,"tile summons do not hold the ordinary wave open");
        assert_eq!(b.world.unit_meta[c as usize].created_time,b.play_time);
        let mover=b.world.mover[c as usize].unwrap();
        let route=b.level.routes[mover.plan as usize].as_ref().unwrap();
        assert_eq!(route.start,World::cell_of(b.world.pos[owner as usize]));
        assert_eq!(route.end,crate::data::Cell{row:0,col:0});
        b.owner_post_born_event(owner);b.predefined_summon_on_born(owner);
        assert_eq!(b.world.len(),n);
    }
    // TEXT trap_smtree_ctrl cleanup "所在的格子不能部署我方单位，被摧毁后解除": killing the marked enemy
    // finishes its control Buff, whose authored _killSource removes the
    // placeholder device and frees its tile. Other devices remain alive.
    #[test]
    fn device_cleanup_finishes_its_controlled_enemy_only() {
        let mut b=field();let owner=device(&b);let c=child(&b,owner);
        for _ in 0..4{b.tick();}
        assert!(b.buffs.by_owner[c as usize].iter().any(|&id|b.buffs.spec_of(id).key=="trap_smtree_ctrl"));
        let tile=b.level.tile(World::cell_of(b.world.pos[c as usize])).unwrap();
        assert_eq!(b.world.comp[c as usize].as_ref().unwrap().root_graphic_height,Some((tile.height_type,true)));
        assert!(b.buffs.by_owner[c as usize].iter().filter(|&&id|b.buffs.spec_of(id).key=="trap_smtree_ctrl").all(|&id|b.buffs.spec_of(id).life.is_none()));
        let other=b.world.host.iter().enumerate().find(|(u,h)|**h!=Some(owner)&&b.world.enemy[*u].is_some()).unwrap().0;
        b.finish_unit(c,None,"test_cleanup");
        for _ in 0..4{b.tick();}
        assert!(!b.world.alive[c as usize]);assert!(!b.world.alive[owner as usize]);
        assert!(b.world.alive[other]);
        let index=(World::cell_of(b.world.pos[owner as usize]).row*b.level.width+World::cell_of(b.world.pos[owner as usize]).col)as usize;
        assert_eq!(b.op_at_cell[index],None);
    }
    // TEXT ActionActivatePredefined activation "阻止部署": a hidden
    // declaration uses its actual tile and activates the same birth effect.
    #[test]
    fn hidden_activation_and_replacement_use_the_same_plan() {
        let mut b=field();let mut spawn=b.predefined_spawns.iter().find(|s|s.inst.key=="trap_106_smtree").unwrap().clone();
        spawn.inst.alias="test-hidden".into();spawn.inst.hidden=true;
        b.level.predefined.push(spawn.inst.clone());b.predefined_spawns.push(spawn);
        let before=b.world.len();
        assert!(b.try_activate_predefined("test-hidden").is_ok());
        assert_eq!(b.world.len(),before+2);
        assert_eq!(b.world.host[before+1],Some(before as Uid));
        for _ in 0..4{b.tick();}
        assert!(b.try_activate_predefined("test-hidden").is_ok());
        for _ in 0..4{b.tick();}
        // _finishSummonedWhenOwnerFinish=false: replacing the placeholder
        // alone must not fabricate a kill of the previously summoned enemy.
        assert!(!b.world.alive[before]);assert!(b.world.alive[before+1]);
        assert!(b.world.alive[before+2]);assert!(b.world.alive[before+3]);
    }
    // TEXT SummonEnemyToTileAbility dependency "阻止部署": missing real
    // target data must refuse without fabricating a substitute enemy.
    #[test]
    fn missing_summon_target_refuses_without_a_child() {
        let mut b=field();let owner=device(&b);
        b.level.summon_index.clear();b.world.comp[owner as usize].as_mut().unwrap().appear_summoned=false;
        let before=b.world.len();assert!(!b.predefined_summon_on_born(owner));
        assert_eq!(b.world.len(),before);
        assert!(b.refused.iter().any(|(_,e)|e.contains("not loaded")));
    }
    #[test]
    fn unsupported_birth_controller_does_not_compile_as_success() {
        let raw=crate::predefined_assets::doc()["skills"]["sktok_smtree"].clone();
        let mut bad=raw.clone();
        let controller=bad["components"].as_array_mut().unwrap().iter_mut().find(|c|c["class"]=="AppearSkill").unwrap();
        controller["fields"]["_maxTriggerTime"]=1.into();
        assert!(compile(&bad,&serde_json::json!({"blackboard":[]})).is_err());
    }
    // TEXT AppearSkill "所在的格子不能部署我方单位，被摧毁后解除": missing
    // summon data remains a failure; restoring it creates exactly one child.
    // Disposal cancels a pending/repeated notification without creating one.
    #[test]
    fn failed_birth_does_not_latch_success_and_disposal_cancels_retry() {
        for cancel in [false, true] {
            let mut b=field();
            let mut spawn=b.predefined_spawns.iter().find(|s|s.inst.key=="trap_106_smtree").unwrap().clone();
            spawn.inst.alias="test-failed-birth".into();spawn.inst.hidden=true;
            b.level.predefined.push(spawn.inst.clone());b.predefined_spawns.push(spawn);
            let targets=std::mem::take(&mut b.level.summon_index);
            let before=b.world.len();
            assert!(b.try_activate_predefined("test-failed-birth").is_err());
            let owner=before as Uid;
            assert_eq!(b.world.len(),before+1);
            assert!(b.world.alive[owner as usize]);
            assert!(!b.world.comp[owner as usize].as_ref().unwrap().appear_summoned);
            assert!(!b.predefined_summon_on_born(owner));
            assert_eq!(b.world.len(),before+1);
            if cancel {b.finish_unit(owner,None,"withdraw");}
            b.level.summon_index=targets;
            if cancel {
                assert!(!b.predefined_summon_on_born(owner));
                assert_eq!(b.world.len(),before+1);
            } else {
                assert!(b.predefined_summon_on_born(owner));
                assert_eq!(b.world.len(),before+2);
                assert_eq!(b.world.host[before+1],Some(owner));
                assert!(b.predefined_summon_on_born(owner));
                assert_eq!(b.world.len(),before+2);
                b.finish_unit(owner,None,"withdraw");
                assert!(!b.predefined_summon_on_born(owner));
                assert_eq!(b.world.len(),before+2);
                assert!(b.world.alive[before+1],"finishSummonedWhenOwnerFinish=false");
            }
            assert!(b.refused.iter().any(|(_,e)|e.contains("not loaded")),"the original failure is retained");
        }
    }
    // TEXT enemy_2047_smtree deploy "所在的格子不能部署我方单位，被摧毁后解除":
    // a queued ordinary deployment remains blocked until the enemy is killed,
    // then uses the freed tile without changing the script or replacing it.
    #[test]
    fn queued_deployment_waits_for_real_destruction_instead_of_failing_at_load() {
        let mut s=Snapshot::from_json(include_str!("../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json")).unwrap();
        s.level_id="Obt/Roguelike/RO3/level_rogue3_b-4".into();
        s.squad.truncate(1);s.deploy_script.clear();
        let level=crate::data::Level::load(data(),&s).unwrap();
        let p=level.predefined.iter().find(|p|p.key=="trap_106_smtree"&&!p.hidden&&level.tile(p.cell).unwrap().permits_position(true)).unwrap();
        let cell=p.cell;
        s.deploy_script.push(crate::snapshot::DeployOrder{tick:1,char_id:s.squad[0].char_id.clone(),row:cell.row,col:cell.col,direction:crate::snapshot::Direction::Right});
        let mut b=Battle::new_with(data(),&s,NullSink,false,BattleOpts::default()).unwrap();
        b.cost=999;
        for _ in 0..4{b.tick();}
        assert!(b.cards[0].on_field.is_none());assert_eq!(b.deploy_queue.len(),1);
        let owner=b.op_at_cell[(cell.row*b.level.width+cell.col)as usize].unwrap();
        let c=child(&b,owner);b.finish_unit(c,None,"test_destruction");
        for _ in 0..4{b.tick();}
        assert!(!b.world.alive[owner as usize]);
        let deployed=b.cards[0].on_field.expect("original order deploys after destruction");
        assert_eq!(World::cell_of(b.world.pos[deployed as usize]),cell);
        assert!(b.deploy_queue.is_empty());
    }
    // TEXT SummonEnemyToTileAbility managedByScheduler "所在的格子不能部署我方单位，被摧毁后解除":
    // unbroken tile occupants do not require destruction to finish the battle;
    // an ordinary scheduler enemy still blocks it independently of wave state.
    #[test]
    fn final_membership_distinguishes_tile_summons_from_ordinary_wave_enemies() {
        let mut b=field();b.level.waves.clear();
        b.sched=crate::systems::scheduler::Scheduler::new(&b.level,&[],&mut crate::rng::LegacyRandom::new(1));
        let template=b.level.summon_index.iter().find(|(key,_)|key=="enemy_2047_smtree").unwrap().1;
        let route=b.plans.iter().position(Option::is_some).expect("authored compiled route");
        b.spawn_enemy(template,route,crate::fp::Fp::ZERO,crate::fp::Fp::ZERO,(0,0,0));
        let normal=(b.world.len()-1)as Uid;
        b.finish_current_wave();
        assert!(b.enemy_blocks_finish(normal));b.tick();assert!(b.outcome.is_none());
        b.finish_unit(normal,None,"test_wave_finished");b.tick();
        assert_eq!(b.outcome,Some(crate::battle::Outcome::Win));
        assert!(b.live_enemies.iter().any(|&u|b.world.alive[u as usize]));
    }
    // TEXT Character.Withdraw condition "撤退": only a living field
    // character can withdraw. An absent known card fails without side effects;
    // an unknown identity retains the explicit input refusal.
    #[test]
    fn retreat_rejects_an_absent_character_without_faking_an_unsupported_host() {
        let mut s=Snapshot::from_json(include_str!("../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json")).unwrap();
        s.squad.truncate(1);s.deploy_script.truncate(1);
        let mut b=Battle::new_with(data(),&s,NullSink,false,BattleOpts::default()).unwrap();
        let order=crate::snapshot::RetreatOrder{tick:0,char_id:s.squad[0].char_id.clone()};
        let before=(b.cost,b.cards[0].ready_frame,b.world.len(),b.refused.len());
        assert!(!b.withdraw_order(&order));
        assert_eq!((b.cost,b.cards[0].ready_frame,b.world.len(),b.refused.len()),before);
        b.cost=999;while b.cards[0].on_field.is_none()&&b.frame<300{b.tick();}
        assert!(b.cards[0].on_field.is_some());assert!(b.withdraw_order(&order));
        let before=(b.cost,b.cards[0].ready_frame,b.world.len(),b.refused.len());
        assert!(!b.withdraw_order(&order));
        assert_eq!((b.cost,b.cards[0].ready_frame,b.world.len(),b.refused.len()),before);
        assert!(!b.withdraw_order(&crate::snapshot::RetreatOrder{tick:0,char_id:"missing_card".into()}));
        assert!(b.refused.iter().any(|(m,e)|*m==Mech::PlayerRetreat&&e.contains("not in the squad")));
    }
}
