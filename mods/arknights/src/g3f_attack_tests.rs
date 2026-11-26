//! actual Battle attacks: first-spell SP, refusal, replacement binding.

use crate::buff::{BuffSpec, Effect, SourceKind, ABN_STUNNED};
use crate::c10o_tests::{data, field, top, B};
use crate::fp::Fp;
use crate::nodes::{BbRef, Cmp, Ev, Graph, Op, Role, RtInit};
use crate::systems::combat::OP_ATTACK;
use crate::world::Uid;
use std::sync::Arc;

fn setup(char_id: &str) -> (B, Uid, Uid) {
    let d = data().expect("canonical gamedata required");
    let (mut b, u) = field(d, top(d, char_id, 0), 1);
    let target = b.live_enemies[0];
    if let Some(mut c) = b.world.op_cast[u as usize].take() { b.finish_replacement_cast(u, &mut c, 1); }
    if let Some(old) = b.buffs.find_spec(u, |s| matches!(s.effect, Effect::NextAttack(_))) { b.remove_buff(old, "test_reset"); }
    b.world.op_state[u as usize] = OP_ATTACK;
    b.world.blocked_by[target as usize] = Some(u);
    b.world.block_seq[target as usize] = 0;
    b.world.pos[target as usize] = b.world.pos[u as usize];
    b.world.hp[target as usize] = Fp::from_int(1_000_000);
    b.world.stats[target as usize].max_hp = Fp::from_int(1_000_000);
    b.world.stats[target as usize].def = Fp::ZERO;
    b.world.stats[target as usize].res = Fp::ZERO;
    let attack = b.world.attack[u as usize].as_mut().unwrap();
    attack.timer.remaining = Fp::ZERO;
    attack.timer.period = Fp::from_int(2);
    b.sink.out.clear();
    (b, u, target)
}
fn step(b: &mut B, u: Uid) {
    b.frame += 1;
    b.play_time += b.dt;
    b.operator_update(u);
    b.phase_native_coroutines(); // P3 D14: strikes resume in the frame's coroutine phase
}
fn normal(char_id: &str) -> (B, Uid, Uid) {
    let (mut b, u, target) = setup(char_id);
    let ti = b.world.op[u as usize].as_ref().unwrap().template as usize;
    let def = b.ops[ti].skill.as_mut().unwrap();
    def.skill_type = crate::skill::SkillType::Manual;
    def.sp_type = 2;
    def.sp_cost = Fp::from_int(100);
    def.max_charge = 1;
    def.increment = Fp::ONE;
    let mut st = b.skill_state(u).unwrap();
    st.sp = Fp::ZERO; st.charges = 0; st.active = None;
    b.world.op[u as usize].as_mut().unwrap().skill = Some(st);
    (b, u, target)
}

#[test]
fn g3f_attack_sp_waits_for_successful_spell_and_after_damage_callbacks() {
    let (mut b, u, target) = normal("char_122_beagle");
    let mut s = BuffSpec::simple("g3f_sp_at_damage", SourceKind::Skill, None, vec![]);
    s.graph = Some(Arc::new(Graph { events: vec![(Ev::AfterOutputDamage, vec![
        Op::CheckHasSp { at: Role::BuffOwner, cmp: Cmp::Eq, value: Fp::ZERO },
        Op::BbAdd { key: BbRef::Rt(0), add: None, addition: 1, max: None, out: 0, float: false },
    ])], rt: vec![RtInit { init: Some(0.0), own: true }], ..Default::default() }));
    // The normal Battle builder registers graph event masks. This dynamic
    // observation fixture must register its event exactly like that path.
    b.graph_ev_mask |= s.graph.as_ref().unwrap().ev_mask();
    let spec = b.buffs.register(s);
    let observer = b.add_buff(spec, u, Some(u)).unwrap();
    let hp = b.world.hp[target as usize];
    b.operator_update(u);
    assert_eq!(b.skill_state(u).unwrap().sp, Fp::ZERO, "cast start is not output SP");
    assert!(b.world.op_cast[u as usize].as_ref().unwrap().hit_left > Fp::ZERO);
    for _ in 0..100 {
        step(&mut b, u);
        if b.world.hp[target as usize] < hp { break; }
    }
    assert!(b.world.hp[target as usize] < hp);
    assert_eq!(b.bb_get(observer, BbRef::Rt(0)), Some(1.0), "damage callback observes pre-output SP (slot97 follows DoSpell)");
    assert_eq!(b.skill_state(u).unwrap().sp, Fp::ONE);
}

#[test]
fn g3f_attack_native_multi_spell_recovers_sp_only_once() {
    let (mut b, u, target) = normal("char_301_cutter");
    b.operator_update(u);
    assert_eq!(b.world.op_cast[u as usize].as_ref().unwrap().more.len(), 1, "real Default MultiMeleeAttack has two spells");
    let mut hp = b.world.hp[target as usize];
    let mut spells = 0;
    for _ in 0..100 {
        step(&mut b, u);
        let now = b.world.hp[target as usize];
        if now < hp {
            spells += 1;
            assert_eq!(b.skill_state(u).unwrap().sp, Fp::ONE);
            hp = now;
            if spells == 2 { break; }
        }
    }
    assert_eq!(spells, 2);
}

#[test]
fn g3f_attack_refused_timing_never_falls_back_to_instant_damage_or_sp() {
    // This shipped Default slot has a C17 ThreePart multi-event refusal.
    let (mut b, u, target) = normal("char_010_chen");
    let hp = b.world.hp[target as usize];
    b.operator_update(u);
    assert!(b.refused.iter().any(|(m,_)| *m == crate::backend::Mech::OperatorHitTiming));
    assert_eq!(b.world.hp[target as usize], hp);
    assert_eq!(b.skill_state(u).unwrap().sp, Fp::ZERO);
    assert!(b.world.op_cast[u as usize].is_none());
    assert_eq!(b.world.attack[u as usize].as_ref().unwrap().timer.remaining, Fp::ZERO);
    assert!(b.projectiles.is_empty());
    assert!(!crate::c10o_tests::events(&b).iter().any(|v| v["kind"] == "attack_start"));

    b.operator_update(u);

    assert_eq!(b.skill_state(u).unwrap().sp, Fp::ONE);
}

fn replacement() -> (B, Uid, Uid, Fp) {
    let (mut b, u, target) = setup("char_210_stward");
    let ti = b.world.op[u as usize].as_ref().unwrap().template as usize;
    let def = b.ops[ti].skill.as_ref().unwrap();
    assert!(matches!(def.family, crate::skill::Family::NextAttack(_)));
    let cost = def.sp_cost;
    let mut st = b.skill_state(u).unwrap(); st.sp = cost; st.charges = 0; st.active = None;
    b.world.op[u as usize].as_mut().unwrap().skill = Some(st);
    // Tick-driven AUTO without a trigger must leave a ready replacement alone.
    b.skill_auto(u);
    assert_eq!(b.skill_state(u).unwrap().sp, cost);
    assert!(b.skill_state(u).unwrap().active.is_none());
    b.operator_update(u); // actual OnBeforeAttack starts/registers the ability
    assert_eq!(b.skill_state(u).unwrap().sp, Fp::ZERO);
    assert!(b.world.op_cast[u as usize].as_ref().unwrap().replacement.is_some());
    (b, u, target, cost)
}

#[test]
fn g3f_attack_replacement_uses_authored_projectile_and_unbinds_at_cast_finish() {
    let (mut b, u, _, _) = replacement();
    let binding = b.skill_state(u).unwrap().active.unwrap();
    assert!(!b.buffs.insts[binding as usize].finished, "registered ability survives cast start");
    for _ in 0..100 {
        step(&mut b, u);
        if !b.projectiles.is_empty() { break; }
    }
    assert!(b.projectiles.iter().any(|p| p.spec.key == "projectile_stward_s1"), "replacement uses its own RangedAttack projectile");
    assert!(!b.buffs.insts[binding as usize].finished, "successful spell is not the cast finish callback");
    assert_eq!(b.skill_state(u).unwrap().sp, Fp::ZERO, "authored replacement locks SP while affecting");
    for _ in 0..100 {
        step(&mut b, u);
        if b.buffs.insts[binding as usize].finished { break; }
    }
    assert!(b.buffs.insts[binding as usize].finished);
    assert!(b.skill_state(u).unwrap().active.is_none());
}

#[test]
fn g3f_attack_replacement_target_dead_before_spell_refunds_authored_cost() {
    let (mut b, u, target, cost) = replacement();
    let binding = b.skill_state(u).unwrap().active.unwrap();
    b.world.alive[target as usize] = false;
    for _ in 0..100 {
        step(&mut b, u);
        if b.world.op_cast[u as usize].is_none() { break; }
    }
    assert!(b.buffs.insts[binding as usize].finished);
    assert_eq!(b.skill_state(u).unwrap().sp, cost, "_recoverSpIfTargetDead && CheckAtPreCastPhase");
    assert!(b.skill_state(u).unwrap().active.is_none());
}

#[test]
fn g3f_attack_replacement_interrupt_unbinds_without_target_dead_refund() {
    let (mut b, u, _, _) = replacement();
    let binding = b.skill_state(u).unwrap().active.unwrap();
    b.world.abnormal[u as usize] |= ABN_STUNNED;
    step(&mut b, u);
    assert!(b.world.op_cast[u as usize].is_none());
    assert!(b.buffs.insts[binding as usize].finished);
    assert_eq!(b.skill_state(u).unwrap().sp, Fp::ZERO);
}

// Deferred unchanged: delayed-spell Entity buff-boundary test belongs to Entity3.

#[test]
fn g3f_attack_replacement_from_owner_uses_real_selector_at_spell() {
    let (mut b,u,target)=setup("char_4051_akkord");
    let ti=b.world.op[u as usize].as_ref().unwrap().template as usize;
    let def=b.ops[ti].skill.as_ref().unwrap();
    assert!(matches!(def.family,crate::skill::Family::NextAttack(_)));
    let cost=def.sp_cost;
    let original=def.original_blackboard.clone();
    let mut st=b.skill_state(u).unwrap(); st.sp=cost; st.charges=0; st.active=None;
    b.world.op[u as usize].as_mut().unwrap().skill=Some(st);
    b.operator_update(u);
    let cast=b.world.op_cast[u as usize].as_ref().expect("native source1 cast");
    let hit=cast.hit.as_ref().unwrap();
    let selector=hit.selector.as_ref().expect("serialized $ref uses shared selector host");
    assert_eq!(selector.class,"AdvancedSelector");
    assert!(hit.reselect.is_some(),"authored _selectTargetTiming=1 searches at spell");
    assert_eq!(b.ops[ti].skill.as_ref().unwrap().original_blackboard,original);
    let hp=b.world.hp[target as usize];
    for _ in 0..120 { step(&mut b,u); if b.world.hp[target as usize]<hp {break;} }
    assert!(b.world.hp[target as usize]<hp,"real replacement spell damages a selected target");
}

fn target_spec() -> crate::replacement::TargetSpec {
    crate::replacement::TargetSpec {source:1,always_include:false,allow_no_target:false,selector:Some(Arc::new(crate::selector_runtime::SelectorSpec {
        fixed_grid:None, class:"AdvancedSelector".into(),range:crate::component::CRange::Global,range_path:String::new(),self_only:false,host_only:false,tile_only:false,
        side:2,motion:3,category:i64::MAX,ignore_target_free:true,force_ignore_camouflage:false,target_free_exempt:0,ignore_ally_target_free:true,ignore_heal_free:true,ignore_motion:false,exclude_owner:false,
        filter:Default::default(),post:0,max:128,secondary:None,height:None,block_cnt_limit:None,post_class:None,
    }))}
}
fn extra_target(b:&mut B, target:Uid, x:i64) -> Uid {
    let e=b.world.spawn(b.world.side[target as usize],0,(Fp::from_int(x),Fp::ZERO),b.world.attrs[target as usize].clone());
    b.world.unit_meta[e as usize]=b.world.unit_meta[target as usize].clone();
    e
}
#[test]
fn g3f_attack_target_source2_searches_at_input_not_owner() {
    let (mut b,u,t)=setup("char_122_beagle");
    b.world.pos[u as usize]=(Fp::ZERO,Fp::ZERO);
    b.world.pos[t as usize]=(Fp::from_int(10),Fp::ZERO);
    let near=extra_target(&mut b,t,10);
    let far=extra_target(&mut b,t,0);
    let mut spec=target_spec();
    Arc::make_mut(spec.selector.as_mut().unwrap()).range=crate::component::CRange::Circle(Fp::ONE);
    spec.source=2;
    let targets=b.replacement_target_list(u,t,&spec).unwrap();
    assert!(targets.contains(&t)&&targets.contains(&near)); assert!(!targets.contains(&far));
    spec.source=1;
    let targets=b.replacement_target_list(u,t,&spec).unwrap();
    assert!(targets.contains(&far)); assert!(!targets.contains(&t));
}
#[test]
fn g3f_attack_include_replaces_last_and_preserves_existing_position() {
    let (mut b,u,t)=setup("char_122_beagle");
    let a=extra_target(&mut b,t,1); let z=extra_target(&mut b,t,2);
    b.world.registered_units=vec![a,z];
    let mut spec=target_spec();spec.always_include=true;
    assert_eq!(b.replacement_target_list(u,t,&spec).unwrap(),vec![a,t]);
    b.world.registered_units=vec![t,a,z];
    assert_eq!(b.replacement_target_list(u,t,&spec).unwrap(),vec![t,a,z]);
    spec.selector=None;
    assert_eq!(b.replacement_target_list(u,t,&spec).unwrap(),vec![t]);
    b.world.alive[t as usize]=false;
    assert!(b.replacement_target_list(u,t,&spec).unwrap().is_empty());
}
#[test]
fn g3f_attack_null_selector_include_hits_real_replacement_input() {
    let (mut b,u,t,_)=replacement();
    let hit=b.world.op_cast[u as usize].as_ref().unwrap().hit.as_ref().unwrap();
    assert!(hit.replacement_targets.as_ref().unwrap().selector.is_none());
    assert_eq!(hit.targets,vec![t]);
    let hp=b.world.hp[t as usize];
    for _ in 0..100 {step(&mut b,u);if !b.projectiles.is_empty(){break;}}
    // Ranged spell really emits to the input; projectile settlement is separate.
    assert!(b.projectiles.iter().any(|p|p.trace==t));
    assert_eq!(b.world.hp[t as usize],hp);
}
#[test]
fn g3f_attack_target_timing_snapshot_and_research_share_native_tail() {
    let (mut b,u,t,_)=replacement();
    let fresh=extra_target(&mut b,t,3);
    let mut h=b.world.op_cast[u as usize].as_ref().unwrap().hit.as_ref().unwrap().clone();
    h.proj=None;h.replacement_targets=Some(target_spec());h.targets=vec![t];h.reselect=None;
    b.world.registered_units=vec![fresh];
    let old_hp=b.world.hp[t as usize];let new_hp=b.world.hp[fresh as usize];
    assert!(b.op_deliver(u,h.clone()));
    assert!(b.world.hp[t as usize]<old_hp);assert_eq!(b.world.hp[fresh as usize],new_hp);
    h.reselect=Some(0);
    let old_hp=b.world.hp[t as usize];
    assert!(b.op_deliver(u,h));
    assert_eq!(b.world.hp[t as usize],old_hp);assert!(b.world.hp[fresh as usize]<new_hp);
}

#[test]
fn g3f_attack_source2_dead_input_still_centres_selector_search() {
    let (mut b,u,t)=setup("char_122_beagle");
    b.world.pos[u as usize]=(Fp::ZERO,Fp::ZERO);
    b.world.pos[t as usize]=(Fp::from_int(10),Fp::ZERO);
    let near=extra_target(&mut b,t,10);
    b.world.alive[t as usize]=false;
    let mut spec=target_spec();spec.source=2;spec.always_include=true;
    Arc::make_mut(spec.selector.as_mut().unwrap()).range=crate::component::CRange::Circle(Fp::ONE);
    let targets=b.replacement_target_list(u,t,&spec).unwrap();
    assert!(targets.contains(&near),"dead input object remains the search centre");
    assert!(!targets.contains(&t),"alive gate belongs to include tail and candidates");
}
#[test]
fn g3f_attack_allowed_empty_multi_spell_outputs_sp_only_on_first_spell() {
    let (mut b,u,t)=normal("char_301_cutter");
    b.operator_update(u);
    let mut spec=target_spec();spec.selector=None;spec.allow_no_target=true;
    let cast=b.world.op_cast[u as usize].as_mut().unwrap();
    assert_eq!(cast.more.len(),1);
    for hit in [cast.hit.as_mut(),cast.again.as_mut()].into_iter().flatten() {
        hit.targets.clear();hit.replacement_targets=Some(spec.clone());hit.reselect=Some(0);
    }
    let hp=b.world.hp[t as usize];
    let mut first=false;let mut second=false;
    for _ in 0..100 {
        step(&mut b,u);
        if let Some(c)=b.world.op_cast[u as usize].as_ref() {
            if c.spells_done>=1 {first=true;assert_eq!(b.skill_state(u).unwrap().sp,Fp::ONE);}
            if c.spells_done>=2 {second=true;break;}
        }
    }
    assert!(first&&second,"both empty spells complete through actual cast scheduling");
    assert_eq!(b.skill_state(u).unwrap().sp,Fp::ONE);
    assert_eq!(b.world.hp[t as usize],hp);
    assert!(b.projectiles.is_empty());
}

#[test]
fn g3f_attack_multi_ranged_fixed_delta_spells_and_replacement_lifetime() {
    for interval in [Fp::ONE, Fp::from_int(2)] {
    let (mut b,u,_) = setup("char_124_kroos");
    b.world.attack[u as usize].as_mut().unwrap().timer.period=interval;
    let ti=b.world.op[u as usize].as_ref().unwrap().template as usize;
    let def=b.ops[ti].skill.as_ref().unwrap();
    let cost=def.sp_cost;
    let crate::skill::Family::NextAttack(am)=def.family else {panic!("real replacement family")};
    let profile=crate::replacement::profile(def.prefab_id.as_deref().unwrap(),"char_124_kroos",am.times,am.max_target,&|k|def.blackboard_value(k)).unwrap();
    let timing=crate::attack_timing::compile_dir(Some(profile.rec),false,Some(false)).unwrap();
    let anim_scale=timing.simple_anim_scale(interval).unwrap();
    if interval==Fp::ONE {assert_ne!(anim_scale,interval,"this branch distinguishes animation scale from cooldown");}
    let expected_wait=profile.ranged_repeat.unwrap().1.mul(anim_scale);
    let mut st=b.skill_state(u).unwrap(); st.sp=cost; st.charges=0; st.active=None;
    b.world.op[u as usize].as_mut().unwrap().skill=Some(st);
    let refusal_start=b.refused.clone();
    b.operator_update(u);
    assert!(!b.refused.difference(&refusal_start).any(|(m,_)|matches!(m,crate::backend::Mech::AttackCastTiming|crate::backend::Mech::OperatorHitTiming)), "simple MultiRanged timing must be hosted: {:?}", b.refused);
    let binding=b.skill_state(u).unwrap().active.expect("actual replacement binding");
    let cast=b.world.op_cast[u as usize].as_ref().expect("actual multi ranged cast");
    assert_eq!(cast.more.len(),1);
    assert_eq!(cast.hit.as_ref().unwrap().times,1,"one projectile per native spell");
    assert_eq!(cast.more[0],expected_wait);
    assert_eq!(b.skill_state(u).unwrap().sp,Fp::ZERO);
    let mut spell_frames=Vec::new();
    let mut previous=0;
    for _ in 0..100 {
        step(&mut b,u);
        let emitted=b.projectiles.iter().filter(|p|p.spec.key=="projectile_crossbow").count();
        if emitted>previous {assert_eq!(emitted,previous+1);spell_frames.push(b.frame);previous=emitted;}
        if b.buffs.insts[binding as usize].finished {break;}
        assert_eq!(b.skill_state(u).unwrap().sp,Fp::ZERO,"replacement prevents recovery during both spells");
    }
    assert_eq!(spell_frames.len(),2,"both native spells create a projectile");
    assert!(spell_frames[1]>spell_frames[0],"fixed delta is a later coroutine wait");
    assert!(b.buffs.insts[binding as usize].finished);
    assert!(b.skill_state(u).unwrap().active.is_none());
    }
}
