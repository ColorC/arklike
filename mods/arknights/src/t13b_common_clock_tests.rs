use crate::battle::{ Battle, BattleOpts};
use crate::common_clock::{Clock, half_fixed_frame};
use crate::{component::CKind, event::NullSink, fp::Fp, world::PeriodicTimer};

#[test]
fn timer_readiness_epsilon_is_distinct_from_both_update_overloads() {
    let e = crate::enemy_sm::IS_ZERO_RAW;
    for (raw,ready) in [(-e,false),(-e+1,true),(0,true),(e-1,true),(e,false)] {
        let mut t=PeriodicTimer{period:Fp::ONE,remaining:Fp::from_raw(raw)};
        assert_eq!(t.is_ready(),ready);
        assert_eq!(t.update(Fp::ZERO),raw<=0);
        assert_eq!(t.remaining,Fp::from_raw(raw.max(0)));
        let mut t=PeriodicTimer{period:Fp::ONE,remaining:Fp::from_raw(raw)};
        assert_eq!(t.update_with_epsilon(Fp::ZERO,true),raw<e);
        assert_eq!(t.remaining,if raw<e{Fp::ZERO}else{Fp::from_raw(raw)});
    }
    let mut t=PeriodicTimer{period:Fp::ONE,remaining:Fp::from_raw(1)};
    assert!(t.is_ready());assert!(!t.update_with_epsilon(Fp::ZERO,false));
}

#[test]
fn reset_overloads_keep_their_different_period_and_elapsed_time_rules() {
    let mut t=PeriodicTimer{period:Fp::from_int(-2),remaining:Fp::ONE};
    t.reset(true);assert_eq!(t.remaining,Fp::from_int(-2));
    t.reset(false);assert_eq!(t.period,Fp::from_int(-2));assert_eq!(t.remaining,Fp::ZERO);
    t.reset_period(Fp::from_int(-3),true);assert_eq!(t.period,Fp::ZERO);assert_eq!(t.remaining,Fp::ZERO);
    t.reset_period(Fp::from_int(10),true);t.update(Fp::from_int(4));
    t.reset_keep_past(Fp::from_int(8));assert_eq!(t.remaining,Fp::from_int(4));
    t.reset_keep_past(Fp::from_int(-2));assert_eq!(t.period,Fp::from_int(-2));assert_eq!(t.remaining,Fp::ZERO);
}

#[test]
fn first_frame_gate_does_not_add_a_casting_predicate_or_tick_twice() {
    let mut c=Clock::attached(Fp::from_int(2));c.begin_cast();
    c.tick(10,10,Fp::ONE).unwrap();assert_eq!(c.timer.remaining,Fp::from_int(2));
    c.tick(11,10,Fp::ONE).unwrap();c.tick(11,10,Fp::ONE).unwrap();assert_eq!(c.timer.remaining,Fp::ONE);
    c.tick(12,0,Fp::ONE).unwrap();assert!(c.timer.is_ready());
    c.unresolved=Some("test missing producer".into());
    assert!(c.tick(13,0,Fp::ONE).is_err());assert!(c.tick(13,0,Fp::ONE).is_err());
    c.tick(14,14,Fp::ONE).unwrap(); // Source first-frame guard does not read timer.
    c.begin_cast();assert!(c.known_timer().is_ok());assert_eq!(c.timer.remaining,Fp::from_int(2));
}

#[test]
fn easy_finish_uses_duration_snapshot_and_lazy_frame_dependencies() {
    let mut c=Clock::attached(Fp::ONE);c.duration_snapshot=Some(Fp::ONE);c.timer.remaining=Fp::from_f32(0.015);
    assert!(c.need_easy_reset(1,Fp::ONE,||half_fixed_frame(Some(0.04)),||panic!("unused one-frame")).unwrap());
    assert!(!c.need_easy_reset(1,Fp::ONE,||half_fixed_frame(Some(0.02)),||panic!("unused one-frame")).unwrap());
    assert!(c.need_easy_reset(1,Fp::ONE,||half_fixed_frame(None),||Ok(Fp::ONE)).is_err());
    assert!(!c.need_easy_reset(1,Fp::from_int(2),||panic!("duration differs"),||panic!("duration differs")).unwrap());
    assert!(c.need_easy_reset(2,Fp::ONE,||panic!("unused half-frame"),||Ok(Fp::from_f32(0.02))).unwrap());
    c.timer.remaining=Fp::from_raw(crate::enemy_sm::IS_ZERO_RAW);
    assert!(!c.need_easy_reset(3,Fp::ONE,||panic!(),||panic!()).unwrap());
    c.timer.remaining-=Fp::from_raw(1);
    assert!(c.need_easy_reset(3,Fp::ONE,||panic!(),||panic!()).unwrap());
    assert!(!c.need_easy_reset(0,Fp::ONE,||panic!(),||panic!()).unwrap());
    assert_eq!(half_fixed_frame(Some(0.03)).unwrap(),Fp::from_f32(0.03).mul(Fp::from_raw(1<<31)));
    assert!(half_fixed_frame(Some(f32::NAN)).is_err());
}

#[test]
fn finish_reset_cd_and_precast_refund_are_independent_of_easy_strategy() {
    let mut c=Clock::attached(Fp::from_int(5));c.begin_cast();c.timer.update(Fp::ONE);
    c.finish_cooldown(1,false);assert_eq!(c.timer.remaining,Fp::from_int(4));
    c.finish_cooldown(3,false);assert_eq!(c.timer.remaining,Fp::ZERO);
    c.begin_cast();c.spell_count=1;c.finish_cooldown(3,false);assert_eq!(c.timer.remaining,Fp::from_int(5));
    c.timer.update(Fp::ONE);c.finish_cooldown(0,true);assert_eq!(c.timer.remaining,Fp::from_int(5));
}

type B=Battle<NullSink>;

fn fixture(input:Option<f32>,_unused_config:u32)->(B,u32,usize,usize) {
    let data=crate::c10e_tests::data().unwrap();
    let snap=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-4","rogue_3");
    let mut b=Battle::new_with(data,&snap,NullSink,false,BattleOpts{
        ..Default::default()}).unwrap();
    let uid=(0..36000).find_map(|_|{b.tick();b.live_enemies.iter().copied().find(|&u|
        b.world.enemy[u as usize].is_some_and(|e|b.level.enemies[e.template as usize].prefab=="enemy_1315_wdyjd"))}).unwrap();
    let t=b.world.enemy[uid as usize].unwrap().template as usize;
    let ability=b.level.enemies[t].comp.abilities.iter().position(|a|a.alias=="SwitchMode" && matches!(a.kind,CKind::CommonAnimated{..})).unwrap();
    (b,uid,t,ability)
}

#[test]
fn actual_attach_cast_and_ability_tail_produce_a_per_instance_clock() {
    let (mut b,u,t,a)=fixture(Some(0.04), 0);
    // The original bound cooldown here is0. Exercise a nonzero serialized
    // cooldown through the same real Attach/Reset producer as controlled input.
    b.comp_detach(u,a);
    let CKind::CommonAnimated{plan}=&mut b.level.enemies[t].comp.abilities[a].kind else{unreachable!()};
    plan.cooldown=1.0;b.comp_attach(u,t,a);
    let period=b.common_clock(u,a).unwrap().timer.period;
    assert!(b.common_is_cooled_down(u,a).unwrap());
    assert!(b.comp_trigger_ability(u,"SwitchMode"));
    assert_eq!(b.common_clock(u,a).unwrap().timer.remaining,period);
    assert_eq!(b.common_clock(u,a).unwrap().duration_snapshot,Some(b.common_casts.last().unwrap().duration));
    b.native_hp_tail(u);assert_eq!(b.common_clock(u,a).unwrap().timer.remaining,period);
    b.tick();
    assert_eq!(b.common_clock(u,a).unwrap().timer.remaining,(period-b.dt).max(Fp::ZERO));
    b.native_hp_tail(u);assert_eq!(b.common_clock(u,a).unwrap().timer.remaining,(period-b.dt).max(Fp::ZERO));
}

#[test]
fn detach_preserves_timer_while_reattach_runs_reset_and_instances_stay_separate() {
    let (mut b,u,t,a)=fixture(Some(0.04), 0);
    assert!(b.comp_trigger_ability(u,"SwitchMode"));
    let before=b.common_clock(u,a).unwrap().timer.remaining;
    b.comp_detach(u,a);b.tick();assert_eq!(b.common_clock(u,a).unwrap().timer.remaining,before);
    b.comp_attach(u,t,a);assert!(b.common_clock(u,a).unwrap().timer.is_ready());
    let mut second=b.level.enemies[t].comp.abilities[a].clone();second.alias="ClockSecond".into();
    let CKind::CommonAnimated{plan}=&mut second.kind else{unreachable!()};
    plan.cooldown=1.0; // Controlled native field for a distinct nonzero timer.
    let next=b.level.enemies[t].comp.abilities.len();b.level.enemies[t].comp.abilities.push(second);
    let specs=b.comp_specs[t][a].clone();b.comp_specs[t].push(specs);b.comp_attach(u,t,next);
    b.common_cast_direct(u,next).unwrap();
    assert!(b.common_clock(u,a).unwrap().timer.is_ready());
    assert!(!b.common_clock(u,next).unwrap().timer.is_ready());
}

#[test]
fn cast_uses_the_attached_timing_cache_until_an_actual_reattach_producer() {
    let (mut b,u,t,a)=fixture(Some(0.04), 0);
    let before=b.common_clock(u,a).unwrap().cast_timing.unwrap();
    let CKind::CommonAnimated{plan}=&mut b.level.enemies[t].comp.abilities[a].kind else{unreachable!()};
    plan.cooldown=1.0;
    assert!(b.common_cast_direct(u,a).unwrap());
    assert_eq!(b.common_casts.last().unwrap().duration,before.0,"timing1 does not recompute duration");
    b.comp_detach(u,a);b.comp_attach(u,t,a);
    let after=b.common_clock(u,a).unwrap().cast_timing.unwrap();assert_ne!(after.0,before.0);
    assert!(b.common_cast_direct(u,a).unwrap());assert_eq!(b.common_casts.last().unwrap().duration,after.0);
}

#[test]
fn easy_finish_clears_a_small_remainder_after_the_owner_finish_callback() {
    fn observe(b:&mut B,u:u32,a:usize,_:u8)->Result<(),String>{
        assert_eq!(b.common_clock(u,a)?.timer.remaining,Fp::from_f32(0.015));
        Ok(())
    }
    let (mut b,u,_,a)=fixture(Some(0.04), 0);
    assert!(b.common_cast_direct(u,a).unwrap());
    let period=b.common_clock(u,a).unwrap().timer.period;
    let clock=b.world.comp[u as usize].as_mut().unwrap().standard_lifecycle.get_mut(&a).unwrap().clock.as_mut().unwrap();
    clock.duration_snapshot=Some(period);clock.timer.remaining=Fp::from_f32(0.015);
    b.common_finish_observer=Some(observe);
    assert!(b.common_finish_cast(u,a,1));
    assert_eq!(b.common_clock(u,a).unwrap().timer.remaining,Fp::ZERO);
    assert!(b.common_clock(u,a).unwrap().timer.is_ready());
}

#[test]
fn actual_finish_missing_unity_input_refuses_after_the_known_event_prefix() {
    let (mut b,u,_,a)=fixture(None, 0);
    assert!(b.comp_trigger_ability(u,"SwitchMode"));
    // Force the documented equal-duration branch with a controlled snapshot;
    // no frame value is fabricated to resolve the missing engine dependency.
    let period=b.common_clock(u,a).unwrap().timer.period;
    b.world.comp[u as usize].as_mut().unwrap().standard_lifecycle.get_mut(&a).unwrap().clock.as_mut().unwrap().duration_snapshot=Some(period);
    assert!(!b.common_finish_cast(u,a,1));
    assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode,1,"native event3 prefix ran before Easy finish");
    assert!(b.common_clock(u,a).unwrap_err().contains("Unity fixedDeltaTime input missing"));
    assert!(b.common_is_cooled_down(u,a).is_err());
    assert!(b.refused.iter().any(|(_,s)|s.contains("HALF_FIXED_DELTA_TIME_FP")));
    assert!(b.common_cast_direct(u,a).unwrap(),"Reset(true) overwrites the uncertain remaining value");
    assert!(b.common_clock(u,a).is_ok());
}

#[test]
fn explicit_clock_and_lifecycle_rollbacks_do_not_create_a_known_timer() {
    let (mut b,u,_,a)=fixture(None, 0);
    assert!(b.common_clock(u,a).is_err());assert!(b.common_cast_direct(u,a).unwrap());
    assert!(b.common_finish_cast(u,a,1));
    let (mut b,u,_,a)=fixture(Some(0.04), 0);

    assert!(b.common_clock(u,a).is_err());assert!(b.common_cast_direct(u,a).unwrap());
}
