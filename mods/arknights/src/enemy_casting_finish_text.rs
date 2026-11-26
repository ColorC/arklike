//! Focused ordinary-host assertions for the final component adapters.
use crate::{attributes::{Attr,AttrSet,N_ATTR},battle::Battle,event::{NullSink,Side},fp::Fp,nodes::{Graph,Op,Role,RtInit},systems::nodes::Ctx};
fn field()->(Battle<NullSink>,u32){
    let mut b=Battle::new(crate::c10e_tests::data().unwrap(),&crate::c13_tests::basic(),NullSink,false).unwrap();
    let mut raw=[Fp::ZERO;N_ATTR];raw[Attr::MaxHp.idx()]=Fp::from_int(1000);
    let uid=b.world.spawn(Side::Enemy,1,(Fp::ZERO,Fp::ZERO),AttrSet::new(raw));b.buffs.ensure_owner(uid);(b,uid)
}
#[test]
// TEXT AdvancedSelectorWithTagAndBuffWithinHpRatio "治疗受伤的目标" preserves the source buff condition and excludes a full-HP target before target-count ordering.
fn tag_buff_hp_bounds_use_real_selector_candidates(){
    let key="enemy_1250_lyengs";let p=crate::enemy_casting_buff::with_fields(crate::prefab::get().enemy(key).unwrap(),key).unwrap();
    let mut a=crate::prefab::Comp::default();a.opts.insert("_selector".into(),serde_json::json!({"$ref":format!("{key}/Skills/Charge/Trigger#AdvancedSelectorWithTagAndBuffWithinHpRatio")}));
    let selector=crate::selector_runtime::compile_selector(&p,&a,&|_|None).unwrap();
    let (mut b,owner)=field();let attrs=b.world.attrs[owner as usize];
    let full=b.world.spawn(Side::Enemy,1,(Fp::ONE,Fp::ZERO),attrs);let hurt=b.world.spawn(Side::Enemy,1,(Fp::ONE,Fp::ZERO),attrs);let unmarked=b.world.spawn(Side::Enemy,1,(Fp::ONE,Fp::ZERO),attrs);
    for u in [full,hurt,unmarked]{b.buffs.ensure_owner(u);}b.world.hp[hurt as usize]=Fp::from_int(500);b.world.hp[unmarked as usize]=Fp::from_int(200);
    let spec=b.buffs.register(crate::buff::BuffSpec::simple("lypa[car_mark]",crate::buff::SourceKind::EnemyTalent,None,vec![]));b.add_buff(spec,full,Some(owner));b.add_buff(spec,hurt,Some(owner));
    assert_eq!(b.find_selector_targets_rng(owner,owner,&selector,&[]).unwrap(),vec![hurt]);
    b.world.hp[hurt as usize]=Fp::from_int(1000);assert!(b.find_selector_targets_rng(owner,owner,&selector,&[]).unwrap().is_empty());
}
#[test]
// TEXT enemy_cnvsax fire "优先攻击被标记的目标" runs the authored parallel selectors in order, then falls back to a real hostile target.
fn parallel_selector_prioritizes_the_marked_ally_before_hostile_fallback(){
    let key="enemy_10034_cnvsax";let p=crate::enemy_casting_buff::with_fields(crate::prefab::get().enemy(key).unwrap(),key).unwrap();let mut ability=crate::prefab::Comp::default();ability.opts.insert("_selector".into(),serde_json::json!({"$ref":"enemy_10034_cnvsax/Modes/Attack/Body/Skills/fire/Selector#ParallelGroupSelector"}));let selector=crate::selector_runtime::compile_selector(&p,&ability,&|_|None).unwrap();
    let (mut b,owner)=field();let attrs=b.world.attrs[owner as usize];let marked=b.world.spawn(Side::Enemy,1,(Fp::ONE,Fp::ZERO),attrs);let hostile=b.world.spawn(Side::Ally,1,(Fp::ONE,Fp::ZERO),attrs);b.buffs.ensure_owner(marked);b.buffs.ensure_owner(hostile);
    let spec=b.buffs.register(crate::buff::BuffSpec::simple("enemy_cnvlap[mark]",crate::buff::SourceKind::EnemyTalent,None,vec![]));let live=b.add_buff(spec,marked,Some(owner)).unwrap();
    assert_eq!(b.find_selector_targets_rng(owner,owner,&selector,&[]).unwrap(),vec![marked]);b.remove_buff(live,"text_clear_mark");b.flush_finished_buffs_native(marked);assert_eq!(b.find_selector_targets_rng(owner,owner,&selector,&[]).unwrap(),vec![hostile]);
}
#[test]
// TEXT enemy_mmjump_switch_mode existing_time "消失前记录已飞行时间" uses the actual Buff creation time and ordinary route-disappear callback once.
fn disappear_records_live_elapsed_time_before_visibility_changes(){
    let (mut b,owner)=field();b.play_time=Fp::from_int(7);
    let mut spec=crate::buff::BuffSpec::simple("flight_time",crate::buff::SourceKind::EnemyTalent,None,vec![]);
    spec.graph=Some(std::sync::Arc::new(Graph{before_disappear:vec![Op::BuffExistingTime{slot:0}],rt:vec![RtInit{init:None,own:false}],rt_keys:vec!["existing_time".into()],..Default::default()}));
    let spec=b.buffs.register(spec);let live=b.add_buff(spec,owner,Some(owner)).unwrap();b.play_time=Fp::from_data(9.5);b.enemy_disappear(owner);
    assert_eq!(b.rt_bb[&live][0],Some(2.5));assert!(b.world.disappeared[owner as usize]);b.play_time=Fp::from_int(10);b.casting_before_disappear(owner);assert_eq!(b.rt_bb[&live][0],Some(2.5));
}
#[test]
// TEXT InstantKill _noReason "移除自身" clears the real unit with NONE rather than fabricating a damage death reason.
fn explicit_no_reason_finishes_through_the_normal_unit_lifecycle(){
    let (mut b,owner)=field();assert!(!b.run_list(&Ctx{target:Some(owner),..Default::default()},&[Op::InstantKillNoReason{at:Role::Target,skip_reborn:true}]));
    assert!(!b.world.alive[owner as usize]);assert_eq!(b.world.finish_reason[owner as usize],crate::world::finish::NONE);
}
#[test]
// TEXT enemy_2119_dyshhj_2 Fly "停留一段时间后退场，不扣除目标生命" uses the original zero lifePointReduce and ordinary escape accounting once.
fn marked_exit_preserves_original_zero_life_cost_and_does_not_count_a_kill(){
    let (mut b,owner)=field();let t=original_enemy(&b,"enemy_2119_dyshhj_2");assert_eq!(t.life_point_reduce,0);let life_cost=t.life_point_reduce;b.level.enemies[0]=t;enemy_host(&mut b,owner);b.world.enemy[owner as usize].as_mut().unwrap().life_point_reduce=life_cost;b.live_enemies.push(owner);b.sched.wave_live+=1;
    let life=b.life;let kills=b.killed;let escapes=b.escaped;assert!(!b.run_list(&Ctx{target:Some(owner),..Default::default()},&[Op::InstantExit{at:Role::Target}]));assert_eq!(b.life,life);assert_eq!(b.killed,kills);assert_eq!(b.escaped,escapes+1);assert_eq!(b.world.finish_reason[owner as usize],crate::world::finish::REACH_EXIT);
    b.run_list(&Ctx{target:Some(owner),..Default::default()},&[Op::InstantExit{at:Role::Target}]);assert_eq!(b.life,life);assert_eq!(b.escaped,escapes+1);
}
#[test]
// TEXT damage_via_hp_ratio[pure][undead] hp_ratio "扣除生命值但不会致死" uses the normal damage packet's nonlethal flag, including a repeated hit at 1 HP.
fn authored_nonlethal_hp_ratio_keeps_the_actual_unit_at_one_hp(){
    let (mut b,owner)=field();let raw=serde_json::json!({"eventToActions":{"ON_BUFF_TRIGGER":[{"$type":"Torappu.Battle.Action.Nodes+DamageViaMaxHpRatio","_targetType":"BUFF_OWNER","_getMaxHpFromTarget":false,"_damageType":"PURE","_attackType":"BUFF","_applyWay":"NONE","_ignoreForSp":true,"_skipModifierEvent":true,"_multiplyByKey":false,"_noSourceDamage":true,"_isUndeadable":true}]}});
    let graph=crate::nodes::compile("nonlethal_hp_ratio",&raw,&|k|(k=="hp_ratio").then_some(2.),&|_|None).unwrap();let mut spec=crate::buff::BuffSpec::simple("nonlethal_hp_ratio",crate::buff::SourceKind::EnemyTalent,None,vec![]);spec.graph=Some(std::sync::Arc::new(graph));let spec=b.buffs.register(spec);let buff=b.add_buff(spec,owner,Some(owner)).unwrap();
    b.run_buff_graph(buff,crate::nodes::Ev::BuffTrigger);assert_eq!(b.world.hp[owner as usize],Fp::ONE);assert!(b.world.alive[owner as usize]);b.run_buff_graph(buff,crate::nodes::Ev::BuffTrigger);assert_eq!(b.world.hp[owner as usize],Fp::ONE);
}
fn original_enemy(b:&Battle<NullSink>,key:&str)->crate::data::EnemyTemplate{
    let data=crate::c10e_tests::data().unwrap();let db:serde_json::Value=serde_json::from_str(&std::fs::read_to_string(data.root.join("levels/enemydata/enemy_database.json")).unwrap()).unwrap();
    let raw=&db["enemies"].as_array().unwrap().iter().find(|e|e["key"]==key).unwrap()["value"][0]["enemyData"];
    let mut t=b.level.enemies[0].clone();t.key=key.into();t.prefab=key.into();t.life_point_reduce=raw["lifePointReduce"]["m_value"].as_i64().unwrap();t.skills_raw=raw["skills"].as_array().unwrap().clone();t.talent_bb=raw["talentBlackboard"].as_array().unwrap().iter().map(|v|(v["key"].as_str().unwrap().into(),v["value"].as_f64().unwrap(),v["valueStr"].as_str().map(str::to_string))).collect();t.skills.clear();t.skill_objects.clear();t.comp=Default::default();t
}
fn enemy_host(b:&mut Battle<NullSink>,owner:u32){
    b.world.enemy[owner as usize]=Some(crate::world::EnemyComp{template:0,block_cost:1,apply_way:1,range_radius:Fp::from_int(10),life_point_reduce:1,flying:false,unblockable:false,unharmful:false,always_count_as_killed:false});
}
#[test]
// TEXT enemy_cnvsax[cd] _waitFirstPeriod "重置技能冷却" updates the actual named skill timer and preserves its count instead of changing cast lifetime.
fn authored_new_period_changes_the_actual_skill_timer(){
    let (mut b,owner)=field();let mut t=original_enemy(&b,"enemy_10034_cnvsax");let plan=std::sync::Arc::new(crate::enemy_casting_buff::compile_component(&t,"enemy_10034_cnvsax/Modes/Attack/Body/Skills/fire").unwrap());
    t.skills=vec![crate::enemy_skill::EnemySkillImpl::CastingBuff{plan}];b.level.enemies[0]=t;enemy_host(&mut b,owner);b.world.enemy_skill_cd[owner as usize]=vec![(Fp::from_int(9),2)];
    let raw=serde_json::json!({"_ownerType":"BUFF_OWNER","_abilityName":"fire","_loadFromBlackboard":false,"_coolDownKey":"","_useNewPeriod":true,"_newPeriod":4.,"_loadAbilityFromBlackboard":false,"_waitFirstPeriod":true,"_useAbilityBlackboard":false,"_keepPassedTime":false,"_useOriginalCooldown":false});
    let p=crate::enemy_casting_end::compile("UpdateAbilityCoolDown",&raw,&|_|None).unwrap();let spec=b.buffs.register(crate::buff::BuffSpec::simple("period_owner",crate::buff::SourceKind::EnemyTalent,None,vec![]));let buff=b.add_buff(spec,owner,Some(owner)).unwrap();assert!(b.run_casting_end_op(&Ctx{buff:Some(buff),target:Some(owner),..Default::default()},&p));
    assert_eq!(b.world.enemy_skill_cd[owner as usize][0],(Fp::from_int(4),2));assert_eq!(b.enemy_casting_bridge.periods[&(owner,"fire".into())],Fp::from_int(4));assert!(b.bridge_cast_duration(owner,"fire").is_none());
}
#[test]
// TEXT enemy_1184_cadkgt ChargeAttack "蓄力期间获得强化，结束后移除" maps its animation-finish flags to ordinary natural completion and interruption with exact During UID cleanup.
fn charge_animation_completion_releases_the_real_held_buffs(){
    for interrupted in [false,true]{let (mut b,owner)=field();let t=original_enemy(&b,"enemy_1184_cadkgt");let plan=std::sync::Arc::new(crate::enemy_casting_buff::compile_component(&t,"enemy_1184_cadkgt/Skill/ChargeAttack").unwrap());b.level.enemies[0]=t;enemy_host(&mut b,owner);
        let target=b.world.spawn(Side::Ally,1,(Fp::ONE,Fp::ZERO),b.world.attrs[owner as usize]);b.buffs.ensure_owner(target);
        assert!(b.casting_start_plan(owner,77,Some(target),plan.clone()),"{:?}",b.refused);let held=b.enemy_casting_held.instances.iter().filter(|((u,_,_),_)|*u==owner).flat_map(|(_,ids)|ids.clone()).collect::<Vec<_>>();assert!(!held.is_empty());
        if interrupted{b.enemy_casting_interrupt(owner,None);}else{b.play_time=plan.duration;b.enemy_casting_tick(owner);}assert!(!b.enemy_casting_held.casts.contains_key(&(owner,77)));assert!(held.iter().all(|&id|b.buffs.insts[id as usize].finished));
    }
}
#[test]
// TEXT cadkgt_signal_buff ON_ABILITY_SPELL_ON "施法时发出结束信号" finishes the caster's actual original marker at the real seven-second spell, without clearing another unit's marker.
fn real_spell_callback_finishes_the_original_signal_marker_once(){
    let (mut b,owner)=field();let t=original_enemy(&b,"enemy_1184_cadkgt");let mut plan=crate::enemy_casting_buff::compile_component(&t,"enemy_1184_cadkgt/Skill/ChargeAttack").unwrap();
    let signal=plan.during.iter().flat_map(|p|&p.buffs).find(|p|p.key=="cadkgt_signal_buff").unwrap().clone();
    // Keep this marker outside the cast-owned lists so ordinary end cleanup
    // cannot impersonate its separate authored spell-event callback.
    plan.during.clear();b.level.enemies[0]=t;enemy_host(&mut b,owner);let target=b.world.spawn(Side::Ally,1,(Fp::ONE,Fp::ZERO),b.world.attrs[owner as usize]);b.buffs.ensure_owner(target);
    let spec=crate::systems::components::spec_of(&signal,crate::buff::SourceKind::EnemyTalent,&mut b.programs);let spec=b.buffs.register(spec);let own=b.add_buff(spec,owner,Some(owner)).unwrap();let other=b.add_buff(spec,target,Some(target)).unwrap();
    let at=plan.extra.as_ref().unwrap().first;assert_eq!(at,Fp::from_int(7));assert!(b.casting_start_plan(owner,78,Some(target),std::sync::Arc::new(plan)));b.play_time=at-Fp::from_data(0.001);b.enemy_casting_tick(owner);assert!(!b.buffs.insts[own as usize].finished);
    b.play_time=at;b.enemy_casting_tick(owner);assert!(b.buffs.insts[own as usize].finished);assert!(!b.buffs.insts[other as usize].finished);
}
#[test]
// TEXT EnemySkill named ability "阶段结束时触发能力" keeps real catalog ownership on Abilities/CommonAbilities paths instead of requiring a Skill directory name.
fn named_original_skill_owners_keep_their_actual_catalog_and_buff_lists(){
    let (b,_)=field();for (key,path) in [("enemy_1530_white","enemy_1530_white/Abilities/P1_Crazy_End"),("enemy_1530_white","enemy_1530_white/Abilities/P2_Crazy_End"),("enemy_2119_dyshhj_2","enemy_2119_dyshhj_2/CommonAbilities/Fly")]{
        let t=original_enemy(&b,key);let object=crate::enemy_skill_objects::catalog().enemies[key].iter().find(|o|o.path==path).unwrap();let plan=crate::enemy_casting_buff::compile_component(&t,path).unwrap();assert_eq!(plan.prefab_key,object.skill_key);assert!(!plan.during.is_empty());
        let comp=crate::component::compile(&t,&|_|false);assert!(comp.refused.iter().all(|r|!r.starts_with(&format!("{path}:BuffDuringCastingFixed"))),"{:?}",comp.refused);
    }
    assert!(crate::component::is_presentation("UberEffectEmitterInCertainMode"));
}

#[test]
// TEXT enemy_1532_minima Reborn/Fall "生命值归零后重生并落地": the real parent sequence owns Eject then Fall, landing keeps the actual map position, ends the held Buff and restores the authored half HP once.
fn reborn_sequence_owns_its_landing_and_half_hp_recharge(){
    let (mut b,owner)=field();let mut t=original_enemy(&b,"enemy_1532_minima");
    let path="enemy_1532_minima/Talents/Reborn";
    let comp=crate::component::compile(&t,&|_|false);
    assert!(comp.refused.iter().all(|r|!r.contains("BuffDuringCastingFixed")),"{:?}",comp.refused);
    let cast=comp.abilities.iter().find(|a|a.path==path&&matches!(a.kind,crate::component::CKind::CastingComponent{..})).unwrap().clone();
    let reborn=comp.abilities.iter().find(|a|a.path==path&&matches!(a.kind,crate::component::CKind::Reborn{..})).unwrap().clone();
    let crate::component::CKind::CastingComponent{plan}= &cast.kind else {unreachable!()};
    assert_eq!(plan.children.iter().map(|c|c.path.as_str()).collect::<Vec<_>>(),vec!["enemy_1532_minima/Talents/Reborn/Eject","enemy_1532_minima/Talents/Reborn/Fall"]);
    assert!(!comp.abilities.iter().any(|a|a.path==format!("{path}/Fall")),"child must stay attached to its parent");
    let crate::component::CKind::Reborn{hp_ratio,..}=&reborn.kind else {unreachable!()};assert_eq!(*hp_ratio,Fp::from_data(0.5));
    let first=plan.children[0].duration;let total=plan.duration;
    // Control this original sequence independently of the boss's unrelated
    // aura/projectile abilities, using the ordinary installed component host.
    t.comp=crate::component::CompPlan{abilities:vec![cast,reborn],..Default::default()};
    b.level.enemies[0]=t;b.register_comp_specs();enemy_host(&mut b,owner);b.live_enemies.push(owner);b.sched.wave_live+=1;
    b.world.unit_meta[owner as usize].native_kind="Enemy";b.comp_on_spawn(owner);b.change_motion_mode(owner,1,false);
    let pos=(Fp::from_data(2.5),Fp::from_data(1.5));b.world.pos[owner as usize]=pos;
    let before=b.node_refusal_epoch;assert!(b.comp_try_fake_death(owner,None),"{:?}",b.refused);
    assert!(b.reborning(owner));b.play_time=first;b.comp_reborn_tick(owner);
    assert_eq!(b.changeable_motion_mode(owner),0);assert_eq!(b.world.pos[owner as usize],pos);
    // Map cells are centered on integer coordinates; the half-cell boundary
    // at (2.5,1.5) belongs to row2/col3 under the ordinary tile conversion.
    assert_eq!(b.world.motion[owner as usize].current_tile,Some(crate::data::Cell{row:2,col:3}));
    // TEXT FinishCurrentWave _trackSourceAtNextWave "重生期间释放当前波次，下一波重新计数": the same owner UID stops holding this wave and is tracked exactly once in the next wave.
    assert_eq!(b.sched.wave_live,0);assert!(b.sched.unmanaged.contains(&owner));
    assert_eq!(b.enemy_casting_cleanup.tracked,vec![(owner,b.sched.wave+1)]);
    assert!(b.enemy_casting_held.instances.values().flatten().any(|&id|!b.buffs.insts[id as usize].finished));
    b.play_time=total;b.world.comp[owner as usize].as_mut().unwrap().reborn_left=Some(Fp::ZERO);b.comp_reborn_tick(owner);
    b.flush_finished_buffs_native(owner);
    assert!(!b.reborning(owner));assert_eq!(b.world.hp[owner as usize],Fp::from_int(500));
    assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode,2,"landing callback advances beyond the reborn mode");
    assert!(b.enemy_casting_held.casts.is_empty());assert!(b.enemy_casting_held.instances.is_empty());
    assert_eq!(b.node_refusal_epoch,before,"{:?}",b.refused);
    assert!(!b.comp_try_fake_death(owner,None),"original maximum is one respawn");
    b.sched.wave+=1;b.casting_cleanup_tick();assert_eq!(b.sched.wave_live,1);assert!(!b.sched.unmanaged.contains(&owner));
    b.casting_cleanup_tick();assert_eq!(b.sched.wave_live,1);
}
