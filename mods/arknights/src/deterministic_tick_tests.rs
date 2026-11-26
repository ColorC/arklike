//! PC rule-spec lifecycle/timer contracts; paths and line references are in
//! rule spec]PLAYABLE/samples/deterministic-ticks.md.
use crate::{attributes::{Attr, FormulaItem}, buff::{BuffSpec, SourceKind}, event::Side, fp::Fp};
use crate::c10o_tests::{data, events, field, top};

#[test]
fn deterministic_tick_preinit_buff_starts_on_first_update_for_both_sides() {
    let Some(d) = data() else { return };
    let (mut b, op) = field(d, top(d, "char_123_fang", 0), 0);
    for side in [Side::Ally, Side::Enemy] {
        let attrs = b.world.attrs[op as usize];
        let u = b.world.spawn_unborn(side, 0, (Fp::ZERO, Fp::ZERO), attrs);
        b.buffs.ensure_owner(u);
        let s = b.buffs.register(BuffSpec::simple("preinit", SourceKind::Talent, None,
            vec![(Attr::Atk, FormulaItem::Addition, Fp::ONE)]));
        b.sink.out.clear();
        let id = b.add_buff(s, u, Some(u)).unwrap();
        assert!(b.buffs.pending_starts.contains(&id));
        assert!(!events(&b).iter().any(|e| e["kind"] == "buff_add"));
        // Native enable/attribute registration is independent of OnStart.
        assert_eq!(b.world.stats[u as usize].atk, attrs.get(Attr::Atk) + Fp::ONE);
        b.owner_born_event(u);
        assert!(b.buffs.pending_starts.contains(&id), "OnOwnerBorn does not start Buffs");
        let common = b.buffs.register(BuffSpec::simple("common", SourceKind::Talent, None, vec![]));
        let c = b.add_buff(common, u, Some(u)).unwrap();
        assert!(!b.buffs.pending_starts.contains(&c), "inited common starts immediately");
        b.frame += 1;
        b.tick_buffs(u);
        assert!(!b.buffs.pending_starts.contains(&id));
        assert_eq!(events(&b).iter().filter(|e| e["kind"] == "buff_add").count(), 2);
    }
}

#[test]
fn deterministic_tick_talent_starts_after_deploy_and_sp_uses_native_delta() {
    let Some(d) = data() else { return };
    let (mut b, op) = field(d, top(d, "char_208_melan", 0), 0);
    let deploy = b.frame;
    assert_eq!(b.dt, Fp::from_f32(0.0333333));
    assert!(!events(&b).iter().any(|e| e["kind"] == "buff_add" && e["logic"]["buff_key"] == "melan_t_1"));
    b.tick();
    assert!(events(&b).iter().any(|e| e["kind"] == "buff_add" && e["logic"]["buff_key"] == "melan_t_1" && e["frame"] == deploy + 1));
    assert!(b.world.alive[op as usize]);
    let mut t = crate::world::SpRecoveryTimer::new(Fp::ONE);
    let mut sp = 0;
    for _ in 0..720 { sp += t.update_multiple(b.dt); }
    assert_eq!(sp, 23, "720 native deltas are short of 24 seconds beyond MathUtil.LE epsilon");
    assert_eq!(t.update_multiple(b.dt), 1);
}

#[test]
fn deterministic_tick_cost_timer_keeps_epsilon_and_freezes_at_maximum() {
    let Some(d) = data() else { return };
    let (mut b, _) = field(d, top(d, "char_123_fang", 0), 0);
    b.cost = 0;
    b.cost_timer = Fp::ZERO;
    b.level.options.cost_increase_time = Fp::ONE;
    for _ in 0..29 { b.phase_cost(); }
    assert_eq!(b.cost, 0);
    b.phase_cost();
    assert_eq!(b.cost, 1, "PrecisePeriodicTimer, PC BattleCostManager.UpdateCost 684d20");
    b.cost = b.level.options.max_cost;
    let timer = b.cost_timer;
    for _ in 0..31 { b.phase_cost(); }
    assert_eq!(b.cost_timer, timer);
}

#[test]
fn deterministic_tick_cooldowns_and_coroutine_waits_have_distinct_clocks() {
    use crate::systems::scheduler::{attack_remaining_after_tick, fixed_wait_after_tick};
    let dt = crate::battle::FIXED_DELTA_TIME;
    let mut timer = Fp::ONE;
    let mut wait = Fp::ONE;
    for _ in 0..30 {
        timer = attack_remaining_after_tick(timer, dt);
        wait = fixed_wait_after_tick(wait, dt);
    }
    assert_eq!(timer.raw(), 4096, "PeriodicTimer retains actual FP seconds");
    assert_eq!(wait, Fp::ZERO, "AsyncUtil frameCnt reaches exact zero");
    assert_eq!(attack_remaining_after_tick(timer, dt), Fp::ZERO);
    assert_eq!(fixed_wait_after_tick(wait, dt), Fp::ZERO);
}

#[test]
fn deterministic_tick_abnormal_discard_is_a_failed_input() {
    let Some(d) = data() else { return };
    let (mut b, u) = field(d, top(d, "char_123_fang", 0), 0);
    let before = b.refused.clone();
    for flag in [crate::buff::ABN_STUNNED, crate::buff::ABN_FROZEN,
        crate::buff::ABN_LEVITATE, crate::buff::ABN_SLEEP] {
        b.world.abnormal[u as usize] = flag;
        assert!(!b.discard_skill(u), "PC IsDiscardable9ac850: false");
        assert_eq!(b.refused, before, "ordinary invalid input is not a Host refusal");
    }
}

/// Device five-cycle sequence, with the same native phase boundaries and
/// no enemies/routes. PC CastSkill.OnTick9ae2d0 / Character.OnTickaa4570.
#[test]
fn deterministic_tick_fang_repeats_every_812_frames() {
    let Some(d)=data()else{return;};
    let mut sc=top(d,"char_123_fang",0);sc.main_skill_lvl=4;
    let (mut b,u)=field(d,sc,0);
    let born=b.frame;
    let def=b.ops[b.skill_state(u).unwrap().def as usize].skill.as_ref().unwrap();
    assert_eq!(def.sp_cost,Fp::from_int(27));
    assert_eq!(def.init_sp,Fp::from_int(3));
    for _ in 0..4000 {
        b.frame+=1;b.play_time+=b.dt;
        b.tick_buffs(u);
        let phase=b.world.sp_recovery_timer[u as usize].map(|t|t.remaining);
        b.tick_sp_recovery(u);
        let since=b.frame.saturating_sub(born+721);
        if since==1||since==2 {
            assert_eq!(b.world.sp_recovery_timer[u as usize].map(|t|t.remaining),phase,"both post-cast SP updates remain blocked");
            assert_ne!(b.world.abnormal[u as usize]&crate::buff::ABN_SP_RECOVER_STOPPED,0);
        }
        b.basic_skill_tick(u);
        if since==2 {assert_eq!(b.world.abnormal[u as usize]&crate::buff::ABN_SP_RECOVER_STOPPED,0,"Character tail unregisters on the second frame");}
        b.phase_native_coroutines();
    }
    let starts:Vec<_>=events(&b).iter().filter(|e|e["kind"]=="skill_start")
        .map(|e|e["frame"].as_u64().unwrap() as u32).collect();
    assert_eq!(starts,(0..5).map(|n|born+721+n*812).collect::<Vec<_>>());
    assert!(b.refused.is_empty(),"{:?}",b.refused);
}

#[test]
fn deterministic_tick_skill_data_init_assigns_source_duration_before_ability_lifetime(){
    use serde_json::json;
    let raw=json!({"duration":30.0,"blackboard":[{"key":"Duration","value":99.0,"valueStr":"old"},
        {"key":"duration","value":77.0},{"key":"atk","value":1.4}]});
    let initialized=crate::active_buff_lifetime::initialized_skill_board(&raw).unwrap();
    assert_eq!(initialized[0]["key"],"duration");
    assert_eq!(initialized[0]["value"],30.0);
    assert!(initialized[0]["valueStr"].is_null());
    assert_eq!(initialized[1]["value"],77.0,"Assign replaces only the first matching pair");
    let input=crate::opskill::active_buff_cast_asset("skchr_logos_3").unwrap().unwrap();
    assert_eq!(crate::active_buff_lifetime::set_lifetime(input,Some(&initialized)).unwrap(),Fp::from_int(30));
    let zero=crate::active_buff_lifetime::initialized_skill_board(&json!({"duration":0,"blackboard":[{"key":"duration","value":5}]})).unwrap();
    assert_eq!(zero[0]["value"],0.0,"SkillData.InitIfNot257a5a0 assigns zero too");
    assert!(crate::active_buff_lifetime::initialized_skill_board(&json!({"blackboard":[]})).is_err());
}

/// Real authored _waitForCasting branch, no attack FSM or route dependency.
#[test]
fn deterministic_tick_wait_for_casting_uses_native_fp_pre_and_post(){
    let Some(d)=data()else{return;};
    let (mut b,u)=field(d,top(d,"char_150_snakek",1),0);
    let mut state=b.skill_state(u).unwrap();
    state.sp=b.ops[state.def as usize].skill.as_ref().unwrap().sp_cost;
    b.set_skill_state(u,state);
    b.sink.out.clear();
    assert!(b.cast_skill(u,"manual"));
    assert!(b.basic_skill_casts.contains_key(&u));
    assert!(b.skill_state(u).unwrap().active.is_none(),"pre=0 still yields once");
    b.phase_native_coroutines();
    assert!(b.skill_state(u).unwrap().active.is_some());
    assert!(b.basic_skill_casts.contains_key(&u),"post waits duration, not one fixed yield");
    for _ in 0..2 {b.frame+=1;b.play_time+=b.dt;b.phase_native_coroutines();}
    assert!(b.basic_skill_casts.contains_key(&u));
    assert!(b.refused.is_empty(),"{:?}",b.refused);
}

/// Local acceptance probe: retain the original input outside Git. Explicitly
/// ignored in normal runs; a requested run fails if its input is not supplied.
#[test]
#[ignore = "requires AK_NATIVE_FRAME_REPLAY_INPUT pointing to an original local snapshot"]
fn deterministic_tick_native_recorded_replay_gate(){
    let path=std::env::var_os("AK_NATIVE_FRAME_REPLAY_INPUT").expect("original replay input path required");
    let raw=std::fs::read_to_string(path).expect("read original replay input");
    let snapshot=crate::snapshot::Snapshot::from_json(&raw).expect("original snapshot");
    let d=data().expect("local gamedata required");
    let mut b=crate::battle::Battle::new(d,&snapshot,crate::event::NullSink,false).expect("replay battle");
    let result=b.run().expect("replay execution");
    eprintln!("native replay gate: outcome={result:?} frame={} killed={} escaped={} refused={:?}",b.frame,b.killed,b.escaped,b.refused);
    assert!(b.refused.is_empty(),"new runtime refusals in the supplied zero-refusal replay");
    assert!(!matches!(result,crate::battle::Outcome::Timeout),"new logical timeout at the original input limit");
}

/// Device trace 20261112-220416, original obstacle deployments retained.
#[test]
#[ignore = "requires AK_NATIVE_FRAME_REPLAY_INPUT pointing to the original S2-3 snapshot"]
fn deterministic_tick_first_hit_original_s2_3(){
    let path=std::env::var_os("AK_NATIVE_FRAME_REPLAY_INPUT").expect("original S2-3 snapshot path required");
    let raw=std::fs::read_to_string(path).unwrap();
    let snapshot=crate::snapshot::Snapshot::from_json(&raw).unwrap();
    let d=data().unwrap();
    let mut b=crate::battle::Battle::new(d,&snapshot,crate::event::JsonlSink::new(Vec::new()),false).unwrap();
    let result=b.run().unwrap();
    let ev=events(&b);
    let first=ev.iter().find(|e|e["kind"]=="damage_settle"&&e["src"]["class"]=="char_503_rang");
    eprintln!("S2-3 outcome={result:?} frame={} first Rang damage={first:?} refused={:?}",b.frame,b.refused);
    assert!(b.refused.is_empty(),"original S2-3 must remain executable");
    assert_eq!(first.and_then(|e|e["frame"].as_u64()),Some(636),"deterministic PC trace first hit");
}

#[test]
fn deterministic_tick_main_skill_override_selects_real_resource_for_all_shared_cost_skills(){
    let d=data().expect("local gamedata");
    let mut checked=0;
    for (id,row) in d.character_table.as_object().unwrap(){
        for (index,main) in row["skills"].as_array().into_iter().flatten().enumerate(){
            let Some(sid)=main["skillId"].as_str()else{continue;};
            let Some(override_key)=main["overridePrefabKey"].as_str().filter(|s|!s.is_empty())else{continue;};
            if !sid.starts_with("skcom_assist_cost"){continue;}
            let mut sc=top(d,id,index);sc.main_skill_lvl=1;
            let t=d.operator(&sc).expect("operator");
            let def=t.skill.as_ref().expect("selected skill");
            assert_eq!(def.prefab_id.as_deref(),Some(override_key),"{id}: semantic {sid}");
            assert_eq!(def.recover_sp_when_affecting(),Some(false),"{id}: actual BasicSkill field");
            assert!(def.family.supported(),"{id}: {:?}; {:?}",def.family,def.refusal);
            assert!(def.prefab.as_ref().unwrap().no_level.is_none(),"native resource must not use the old no-level text route");
            checked+=1;
        }
    }
    assert_eq!(checked,5,"all MainSkill callers sharing the assist-cost contracts");
}

#[test]
fn deterministic_tick_original_root_buffs_and_subtalents_are_live_instances(){
    let d=data().expect("local gamedata");
    for id in ["char_151_myrtle","char_401_elysm","char_4119_wanqin","char_4237_jcinta","char_479_sleach","char_1041_angel2"]{
        let (mut b,u)=field(d,top(d,id,0),0);
        let initial=b.refused.clone();
        let mut s=b.skill_state(u).unwrap();
        s.sp=b.ops[s.def as usize].skill.as_ref().unwrap().sp_cost;
        b.set_skill_state(u,s);
        let prefab=b.ops[s.def as usize].skill.as_ref().unwrap().prefab_id.clone().unwrap();
        let input=crate::opskill::active_buff_cast_asset(&prefab).unwrap().unwrap();
        let keys:Vec<_>=input.buffs.as_array().unwrap().iter().map(|r|r["buffKey"].as_str().unwrap().to_string()).collect();
        assert!(b.cast_skill(u,"manual"),"{id}: {:?}",b.refused);
        for _ in 0..20 {b.frame+=1;b.play_time+=b.dt;b.tick_buffs(u);b.basic_skill_tick(u);b.phase_native_coroutines();}
        for key in keys {assert!(b.world.op[u as usize].as_ref().unwrap().skill_buffs.iter().any(|&x|b.buffs.spec_of(x).key==key),"{id}: actual returned root Buff {key}");}
        assert_eq!(b.refused,initial,"{id}: new source graph refusal");
        if id=="char_401_elysm"{
            let op=b.world.op[u as usize].as_ref().unwrap();
            let plan=b.ops[op.template as usize].skill.as_ref().unwrap().prefab.as_ref().unwrap();
            assert!(!plan.sub_talent_indices.is_empty(),"selected native talent must be assigned");
            assert!(b.world.comp[u as usize].as_ref().unwrap().skill_subtalents_attached);
            b.skill_subtalents_changed(u,false);
            assert!(!b.world.comp[u as usize].as_ref().unwrap().skill_subtalents_attached);
        }
    }
}

/// BurstCastSkill9a7790 / BurstAttackGroupfdf220 select the actual mode's
/// authored child; its projectile and animation are independent of Default.
#[test]
fn deterministic_tick_native_burst_uses_authored_child_and_progress(){
    let d=data().expect("local gamedata");
    let (mut b,u)=field(d,top(d,"char_1041_angel2",0),0);
    let mut state=b.skill_state(u).unwrap();
    let def=b.ops[state.def as usize].skill.as_ref().unwrap();
    let plan=def.prefab.as_ref().unwrap().native_burst.as_ref().unwrap().clone();
    let profile=plan.profile().unwrap();
    assert_eq!(plan.mode_name,"S1");
    assert_eq!(profile.rec.anim_key,"Skill_1_Loop");
    assert_eq!(profile.projectile.as_ref().unwrap().key,"projectile_chr_angel2_s1");
    assert_eq!(profile.projectile.as_ref().unwrap().speed,Fp::from_int(30));
    assert!(b.native_burst_plan(u).unwrap().is_none(),"Default has no Burst child");
    state.sp=def.sp_cost;b.set_skill_state(u,state);
    assert!(b.cast_skill(u,"manual"));
    for _ in 0..20 {b.frame+=1;b.play_time+=b.dt;b.tick_buffs(u);b.basic_skill_tick(u);b.phase_native_coroutines();}
    assert_eq!(b.native_burst_plan(u).unwrap().unwrap().mode,plan.mode);
    assert_eq!(b.ammo_remaining(u),Some(8));
    let count=b.ammo_remaining(u);
    b.native_burst_spell_before_count(u).unwrap();
    assert_eq!(b.ammo_remaining(u),count,"BuffToOwner snapshots before linked countEvent4");
    assert!(b.native_burst_close(u).is_err(),"closing coroutine remains an explicit, separate Host boundary");
    for remaining in (0..8).rev(){
        b.ammo_on_spell(u,u,false);
        assert_eq!(b.ammo_remaining(u),Some(remaining),"one countEvent4 consumes exactly one authored charge");
        b.ammo_after_attack(u);
    }
    b.tick_buffs(u);
    assert!(b.skill_state(u).unwrap().active.is_some(),"OnCastFinish still awaits the primary coroutine");
    b.frame+=1;b.play_time+=b.dt;b.phase_native_coroutines();
    assert!(b.skill_state(u).unwrap().active.is_none(),"counter completion ends the skill");
    // Entity.RemoveBuffs72d090 -> BuffContainer.RemoveBuff6c8ad0 marks
    // returned Buffs; their OnFinish runs at the next container cleanup.
    b.frame+=1;b.play_time+=b.dt;b.tick_buffs(u);
    assert!(b.native_burst_plan(u).unwrap().is_none(),"actual switch Buff restores Default on finish");
    assert!(b.refused.is_empty(),"{:?}",b.refused);
}

#[test]
fn deterministic_tick_direct_yield_does_not_require_while_buffs_ownership(){
    let d=data().expect("local gamedata");
    let t=d.operator(&top(d,"char_003_kalts",1)).unwrap();
    let def=t.skill.as_ref().unwrap();
    let input=crate::opskill::active_buff_cast_asset(def.prefab_id.as_deref().unwrap()).unwrap().unwrap();
    assert!(!crate::active_buff_wait::original_bool(input,"_waitForCasting").unwrap());
    assert!(crate::active_buff_wait::original_bool(input,"_checkBuffEarlyFinish").unwrap());
    assert!(def.family.supported(),"{:?}",def.refusal);
    assert!(t.refusals.iter().all(|(m,_)|!matches!(m,crate::backend::Mech::ModeAttack|crate::backend::Mech::SkillCastOther)),"{:?}",t.refusals);
}
