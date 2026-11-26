//! UnitMode._generalAbilities: named empty animated casts and owner Buffs.
//! Shared class host; source references and animation data select callers.
//! A ThreePartOneshotAnimation beside the ability is admitted by
//! `three_part_oneshot::admit` (animator-only; cast timing stays the
//! ability's own `_animKey`/cooldown, AbstractAnimatedAbility f91530).
use crate::{common_ability::{Plan, Behaviour, EventSlot}, prefab::EnemyPrefab};
use serde_json::Value;

/// Character skill board is available to mode general abilities; talent@
/// overrides go only to Talent containers which explicitly request them.
pub(crate) fn board(data:&crate::data::GameData,inst:&crate::data::PredefinedInst,p:&EnemyPrefab,bb:&mut Vec<(String,f64,Option<String>)>)->Result<(),String>{
    if !p.comps.iter().any(|c|owns(&c.path)){return Ok(());}
    let Some(sid)=data.character_table[&inst.key]["skills"][inst.skill_index.max(0)as usize]["skillId"].as_str()else{return Ok(());};
    let lv=&data.skill_table[sid]["levels"][inst.main_skill_lvl.max(1)as usize-1];
    let lv=crate::trap_runtime::override_skill_blackboard(lv,&inst.raw["overrideSkillBlackboard"])?;
    for b in lv["blackboard"].as_array().into_iter().flatten(){
        let key=b["key"].as_str().ok_or("mode skill board key missing")?;
        let value=b["value"].as_f64().ok_or("mode skill board value missing")?;
        let text=b["valueStr"].as_str().filter(|s|!s.is_empty()).map(str::to_owned);
        bb.push((format!("$general.{key}"),value,text.clone()));
        if let Some(key)=key.strip_prefix("talent@") {
            for c in p.comps.iter().filter(|c|c.kind=="talent"&&c.opt_i64("_applyBlackboardBySkill")!=0){
                let family=c.path.rsplit('/').next().unwrap();let full=format!("{family}.{key}");
                if let Some(pair)=bb.iter_mut().find(|(k,_,_)|k.eq_ignore_ascii_case(&full)){*pair=(full,value,text.clone());}
                else {bb.push((full,value,text.clone()));}
            }
        }
    }
    Ok(())
}

/// CastSkillWithCost + fixed-duration empty channel: only the authored
/// During Buffs affect combat. The ordinary skill lifetime owns their UIDs.
pub(crate) fn skill(sid:&str,lv:&Value,t:&mut crate::data::OperatorTemplate,raw:&Value)->Result<bool,String>{
    let p=crate::predefined_assets::prefab(raw);
    if !p.comps.iter().any(|c|c.class=="CastSkillWithCost")
        || !p.comps.iter().any(|c|c.class=="EmptyAnimatedAbility")
        || !p.comps.iter().any(|c|c.class=="BuffDuringCastingFixed"){return Ok(false);}
    let a=p.comps.iter().find(|c|c.class=="EmptyAnimatedAbility").unwrap();
    if a.opt_i64("_timeMode")!=3 || a.opt_str("_cooldownKey")!="duration"
        || a.opt_i64("_waitForAttackEvent")!=0 || a.opt_i64("_allowNoTarget")!=1
        || a.opts.get("_selector").is_some_and(|v|!v.is_null()) || a.buffs.values().any(|b|!b.is_empty()) {
        return Err("fixed-duration empty skill target/timing branch unsupported".into());
    }
    for c in &p.comps {
        if !matches!(c.class.as_str(),"CastSkillWithCost"|"EmptyAnimatedAbility"|"BuffDuringCastingFixed"|"ThreePartChannelingAnimation") {return Err(format!("empty channel component {} unsupported",c.class));}
        if c.class=="ThreePartChannelingAnimation" && ["_delaySecond","_delayToAnimateEndAnimationTime"].iter().any(|k|c.opt_f64(k)!=0.) {return Err("delayed channel behaviour unsupported".into());}
    }
    let cast=p.comps.iter().find(|c|c.class=="CastSkillWithCost").unwrap();
    if cast.opt_i64("_maxTriggerTime")!=-1 || cast.opt_i64("_defaultModeIndex")!=0 || cast.opt_i64("_playSkillBeginAnim")!=0 {return Err("empty channel controller branch unsupported".into());}
    let bb=crate::skill::blackboard(&lv["blackboard"]);
    let get=|key:&str|bb.get(&key.to_ascii_lowercase()).copied();
    let cost=get("cost").ok_or("empty channel cost missing")?;
    if !cost.is_finite()||cost<0.||cost.fract()!=0.{return Err("empty channel cost invalid".into());}
    let buffs=p.comps.iter().filter(|c|c.class=="BuffDuringCastingFixed")
        .flat_map(|c|c.buffs.get("_buffs").into_iter().flatten())
        .map(|b|crate::enemy_casting_buff::bind_literal(b,&get,false,true))
        .filter_map(Result::transpose).collect::<Result<Vec<_>,_>>()?;
    let duration=crate::fp::Fp::from_data(lv["duration"].as_f64().ok_or("empty channel duration missing")?);
    if duration<=crate::fp::Fp::ZERO {return Err("empty channel requires finite positive duration".into());}
    t.skill=Some(crate::trap_runtime::skill_def(sid,lv,crate::opskill::SkillPlan{required_cost:Some(cost as i64),buffs,..Default::default()},duration)?);
    t.skill_switch=None;
    t.refusals.retain(|(m,_)|*m!=crate::backend::Mech::SkillCastOther);
    Ok(true)
}

fn source(path: &str) -> Option<&'static Value> {
    owns(path).then(||crate::predefined_assets::entity(path.split('/').next().unwrap())).flatten()
}
fn paths()->&'static std::collections::BTreeSet<String> {
    static PATHS:std::sync::OnceLock<std::collections::BTreeSet<String>>=std::sync::OnceLock::new();
    PATHS.get_or_init(||crate::predefined_assets::doc()["entities"].as_object().unwrap().values()
        .flat_map(|raw|raw["components"].as_array().into_iter().flatten())
        .flat_map(|c|c["fields"]["_generalAbilities"].as_array().into_iter().flatten())
        .filter_map(|r|r["$ref"].as_str()?.strip_suffix("#EmptyAnimatedAbility").map(str::to_owned)).collect())
}
pub(crate) fn owns(path:&str)->bool {paths().contains(path)}
pub(crate) fn slots(path:&str)->Result<Vec<EventSlot>,String>{
    // The source component array is immutable. Keep its ordered projection
    // once, rather than rebuilding the entire prefab on every ability tick.
    static SLOTS:std::sync::OnceLock<std::collections::BTreeMap<String,Result<Vec<EventSlot>,String>>>=std::sync::OnceLock::new();
    SLOTS.get_or_init(||paths().iter().map(|path|(path.clone(),source_slots(path))).collect())
        .get(path).cloned().unwrap_or_else(||Err("mode ability source missing".into()))
}
fn source_slots(path:&str)->Result<Vec<EventSlot>,String>{
    let p=crate::predefined_assets::prefab(source(path).ok_or("mode ability source missing")?);
    let waits=p.at(path).find(|c|c.class=="EmptyAnimatedAbility").is_some_and(|a|a.opt_i64("_waitForAttackEvent")!=0);
    let mut slots=vec![];
    for c in p.at(path) {
        match c.class.as_str(){
            "EmptyAnimatedAbility"=>{},
            // Standard.OnEvent walks it too, but its OnEvent 1013340 only
            // stops its own animation coroutine (ev 1): no battle-effect slot.
            "ThreePartOneshotAnimation"=>crate::three_part_oneshot::admit(c,waits)?,
            "BuffToOwner"|"BuffDuringCastingFixed"=>slots.push(EventSlot::Compiled(slots.len())),
            other=>return Err(format!("mode animated behaviour {other} unsupported")),
        }
    }
    Ok(slots)
}
pub(crate) fn compile(p:&EnemyPrefab,path:&str,bb:&dyn Fn(&str)->Option<f64>)->Result<Plan,String>{
    slots(path)?;
    let a=p.at(path).find(|c|c.class=="EmptyAnimatedAbility").ok_or("mode animated body missing")?;
    if a.opt_i64("_selectTargetSource")!=2 || a.opt_i64("_selectTargetTiming")!=0
        || a.opts.get("_selector").is_some_and(|v|!v.is_null())
        || a.buffs.values().any(|v|!v.is_empty()) || !a.nodes.is_empty() {
        return Err("mode animated target/payload branch unsupported".into());
    }
    for key in ["_forceFaceToDirection","_faceToDefault","_faceToFront","_faceToFirstCastTarget","_interuptIfTargetDead"] {
        if a.opt_i64(key)!=0 {return Err(format!("mode animated {key} unsupported"));}
    }
    let timing:Value=serde_json::from_str(crate::rule_data_str!("predefined_animated_timing.json")).unwrap();
    let timing=&timing["abilities"][path];
    if timing.is_null(){return Err("mode animation source missing".into());}
    let clip=timing["clip"].as_f64();
    let hit=timing["hit"].as_f64();
    let key=a.opt_str("_cooldownKey");
    let cooldown=bb(key).unwrap_or(a.opt_f64("_cooldown"));
    let mut plan=Plan{buffs:vec![],behaviours:vec![],cooldown:cooldown as f32,
        max_scale:a.opt_f64("_maxAnimScale")as f32,
        pre_delay:if a.opt_i64("_waitForAttackEvent")!=0 {hit.unwrap_or(cooldown)as f32}else{a.opt_f64("_preDelay")as f32},
        clip:clip.map(|v|v as f32),time_mode:a.opt_i64("_timeMode")as u8,
        affected_by_slow_down:a.opt_i64("_affectedBySlowDown")!=0,
        interrupt_on_detach:a.opt_i64("_interruptAbilityOnDetach")!=0,
        ignore_palsy_interrupt:true,reset_cd_strategy:Some(a.opt_i64("_resetCdStrategy")as i32),
        force_as_damage_or_heal:a.opt_i64("_forceAsDmgOrHealAbility")!=0};
    for c in p.at(path).filter(|c|matches!(c.class.as_str(),"BuffToOwner"|"BuffDuringCastingFixed")) {
        let first=plan.buffs.len();
        for b in c.buffs.get("_buffs").ok_or("mode animated Buff list missing")? {
            if let Some(b)=crate::enemy_casting_buff::bind_literal(b,bb,false,true)?{plan.buffs.push(b);}
        }
        let len=plan.buffs.len()-first;
        plan.behaviours.push(if c.class=="BuffDuringCastingFixed" {Behaviour::During{first,len}}else{
            if c.opt_i64("_extraCondition")!=0 || !(2..=5).contains(&c.opt_i64("_runActionOnEvent")){return Err("mode animated owner callback unsupported".into());}
            Behaviour::ToOwner{first,len,event:c.opt_i64("_runActionOnEvent")as u8,once:c.opt_i64("_onlyRunOnce")!=0}
        });
    }
    Ok(plan)
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{battle::{Battle,BattleOpts},event::NullSink};
    fn field()->Battle<NullSink>{
        let d=crate::c10e_tests::data().expect("gamedata required");
        let s=crate::c13_tests::level_snap("Obt/Roguelike/RO5/level_rogue5_b-5","rogue_5");
        let b=Battle::new_with(d,&s,NullSink,false,BattleOpts::default()).unwrap();
        assert!(!b.refused.iter().any(|(_,s)|s.contains("trap_222_rgdysm")),"{:?}",b.refused);
        b
    }
    #[test]
    fn hidden_device_attaches_its_periodic_summon_only_on_activation(){
        let d=crate::c10e_tests::data().expect("gamedata required");
        let s=crate::c13_tests::level_snap("Obt/Roguelike/RO5/level_rogue5_1-1","rogue_5");
        let mut b=Battle::new_with(d,&s,NullSink,false,BattleOpts::default()).unwrap();
        let inst=b.level.predefined.iter().find(|p|p.key=="trap_222_rgdysm"&&p.hidden).unwrap().clone();
        assert!(inst.creation_refusal.is_none(),"{:?}",inst.creation_refusal);
        b.level.waves[0].pre_delay=crate::fp::Fp::from_int(10000);
        b.sched=crate::systems::scheduler::Scheduler::new(&b.level,&[],&mut crate::rng::LegacyRandom::new(1));
        for _ in 0..500 {b.outcome=None;b.tick();}
        // A hidden declaration has no attached ability before activation.
        assert!(!b.world.unit_meta.iter().any(|m|m.id==inst.key)&&b.live_enemies.is_empty());
        b.try_activate_predefined(&inst.alias).unwrap();
        let owner=b.world.unit_meta.iter().position(|m|m.id==inst.key).unwrap()as u32;
        let before=b.world.len();
        for _ in 0..500 {b.outcome=None;b.tick();}
        // TEXT 雕伥「似兽」出场后周期性吐出敌人；隐藏预置走相同的具名能力与 Buff。
        assert!(b.common_casts.iter().any(|c|c.owner==owner)&&b.world.enemy[before..].iter().any(Option::is_some),"casts={}, units={before}->{}, {:?}",b.common_casts.len(),b.world.len(),b.refused);
        // TEXT 吐出的敌人仍有危害，不继承路线参考动作的无害/已击杀选项。
        assert!(b.world.enemy[before..].iter().flatten().all(|e|!e.unharmful&&!e.always_count_as_killed));
    }
    // TEXT 雕伥「似兽」: the periodic talent actually casts its named summon
    // and the original BuffToOwner creates enemies, rather than refusing it.
    #[test]
    fn periodic_named_summon_runs_the_real_owner_buff(){
        let mut b=field();
        let owner=b.world.unit_meta.iter().position(|m|m.id=="trap_222_rgdysm").expect("predefined device")as u32;
        assert!(!b.refused.iter().any(|(_,s)|s.contains("trap_222_rgdysm")),"{:?}",b.refused);
        b.level.waves[0].pre_delay=crate::fp::Fp::from_int(10000);
        b.sched=crate::systems::scheduler::Scheduler::new(&b.level,&[],&mut crate::rng::LegacyRandom::new(1));
        for _ in 0..500 {b.outcome=None;b.tick();}
        assert!(b.common_casts.iter().any(|c|c.owner==owner),"periodic trigger must cast: {:?}",b.refused);
        assert!(!b.live_enemies.is_empty(),"owner Buff must summon a real enemy: {:?}",b.refused);
        assert!(!b.refused.iter().any(|(_,s)|s.contains("trap_222_rgdysm")||s.contains("Common")),"{:?}",b.refused);
        let marked=b.level.tiles.iter().position(|t|t.blackboard.iter().any(|(k,_,s)|k=="branch_id"&&s.is_some())).unwrap();
        let pos=b.world.pos[owner as usize];
        b.world.pos[owner as usize]=crate::route::centre(crate::data::Cell{row:marked as i32/b.level.width,col:marked as i32%b.level.width});
        let cx=crate::systems::nodes::Ctx{buff:Some(b.buffs.by_owner[owner as usize][0]),source:Some(owner),target:Some(owner),..Default::default()};
        assert!(b.run_tile_blackboard(&cx,&crate::tile_blackboard_nodes::Plan::Has{at:crate::nodes::Role::BuffOwner,key:"branch_id".into(),numeric:false,root:false}));
        let before=b.world.len();
        assert!(b.run_tile_blackboard(&cx,&crate::tile_blackboard_nodes::Plan::Summon{source:crate::nodes::Role::BuffOwner,index:0,count:2,buff:None,enemy:None,unharmful:false,managed:false,killed:false}),"{:?}",b.refused);
        assert_eq!(b.world.len(),before+2);
        b.world.pos[owner as usize]=pos;
        // TEXT 消耗20点部署费用，闭嘴期间停止吐出敌人。
        b.cost=100;
        assert!(b.cast_skill_without_check(owner,"test"),"{:?}",b.refused);
        assert_eq!(b.cost,80);
        assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode,1);
        let casts=b.common_casts.len();
        for _ in 0..500 {b.outcome=None;b.tick();}
        assert_eq!(b.common_casts.len(),casts,"closed-mouth mode must detach the periodic summon");
    }
    // TEXT 雕伥「似兽」: destruction detaches the periodic ability; it must
    // neither summon again nor accept an unknown target/payload as success.
    #[test]
    fn destroyed_owner_cannot_summon_and_unsupported_payload_still_refuses(){
        let mut b=field();
        let owner=b.world.unit_meta.iter().position(|m|m.id=="trap_222_rgdysm").unwrap()as u32;
        b.cost=19;
        assert!(!b.cast_skill_without_check(owner,"test"));
        assert_eq!(b.cost,19);
        assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode,0);
        let cx=crate::systems::nodes::Ctx{buff:Some(b.buffs.by_owner[owner as usize][0]),source:Some(owner),target:Some(owner),..Default::default()};
        let before=b.world.len();
        assert!(!b.run_tile_blackboard(&cx,&crate::tile_blackboard_nodes::Plan::Has{at:crate::nodes::Role::BuffOwner,key:"missing_branch_marker".into(),numeric:false,root:false}));
        assert_eq!(b.world.len(),before);
        b.finish_unit(owner,None,"test_destroyed");
        let casts=b.common_casts.len();
        for _ in 0..500 {b.outcome=None;b.tick();}
        assert_eq!(b.common_casts.len(),casts);
        assert!(!b.comp_trigger_ability(owner,"Summon"));
        let path="trap_222_rgdysm/Modes/Default/Body/GeneralAbilities/Summon";
        let mut p=crate::predefined_assets::prefab(source(path).unwrap());
        p.comps.iter_mut().find(|c|c.class=="EmptyAnimatedAbility").unwrap().opts.insert("_selectTargetSource".into(),0.into());
        assert!(compile(&p,path,&|_|None).is_err());
    }
}
