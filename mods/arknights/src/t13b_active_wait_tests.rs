use crate::{active_buff_wait::{Host,Kind,Stage,Wait,Yield},fp::Fp};

#[derive(Default)]
struct H { casting:bool, early:bool, fail:Option<&'static str>, log:Vec<&'static str>, duration:Fp, now:Fp, start:Fp }
impl H { fn read(&mut self,name:&'static str)->Result<(),String>{self.log.push(name);if self.fail==Some(name){Err(name.into())}else{Ok(())}} }
impl Host for H {
    fn enter(&mut self,_:u32)->Result<(),String>{self.read("enter")}
    fn wait_for_casting(&mut self)->Result<bool,String>{self.read("casting")?;Ok(self.casting)}
    fn check_early_finish(&mut self)->Result<bool,String>{self.read("early")?;Ok(self.early)}
    fn fixed_yield(&mut self)->Result<Yield,String>{self.read("fixed")?;Ok(Yield::FixedUpdate)}
    fn base_pre(&mut self)->Result<Yield,String>{self.read("base_pre")?;Ok(Yield::BasePre)}
    fn base_post(&mut self)->Result<Yield,String>{self.read("base_post")?;Ok(Yield::BasePost)}
    fn duration_snapshot(&mut self)->Result<Fp,String>{self.read("duration")?;Ok(self.duration)}
    fn fixed_time(&mut self)->Result<Fp,String>{self.read("now")?;Ok(self.now)}
    fn real_start(&mut self)->Result<Fp,String>{self.read("start")?;Ok(self.start)}
    fn wait_while_buffs(&mut self,remaining:Fp)->Result<Yield,String>{self.read("predicate_wait")?;Ok(Yield::WhileBuffs(remaining))}
}

#[test]
fn both_noncasting_iterators_yield_once_without_reading_timing_or_predicate_inputs() {
    for kind in [Kind::Pre,Kind::Post] {
        let mut wait=Wait::new(kind);let mut h=H::default();
        assert_eq!(wait.move_next(&mut h).unwrap(),Some(Yield::FixedUpdate));assert_eq!(wait.state,1);
        assert_eq!(h.log,vec!["enter","casting","fixed"]);
        h.fail=Some("casting");assert_eq!(wait.move_next(&mut h).unwrap(),None);assert_eq!(wait.state,-1);
        assert_eq!(wait.move_next(&mut h).unwrap(),None);
    }
}

#[test]
fn casting_iterators_keep_their_distinct_base_and_conditional_branches() {
    let mut h=H{casting:true,..Default::default()};let mut pre=Wait::new(Kind::Pre);
    assert_eq!(pre.move_next(&mut h).unwrap(),Some(Yield::BasePre));assert_eq!(pre.state,2);
    assert_eq!(h.log,vec!["enter","casting","base_pre"]);
    h.log.clear();let mut post=Wait::new(Kind::Post);
    assert_eq!(post.move_next(&mut h).unwrap(),Some(Yield::BasePost));assert_eq!(post.state,3);
    assert_eq!(h.log,vec!["enter","casting","early","base_post"]);
    h.early=true;h.duration=Fp::from_int(8);h.now=Fp::from_int(5);h.start=Fp::ONE;h.log.clear();
    let mut post=Wait::new(Kind::Post);
    assert_eq!(post.move_next(&mut h).unwrap(),Some(Yield::WhileBuffs(Fp::from_int(4))));assert_eq!(post.state,2);
    assert_eq!(h.log,vec!["enter","casting","early","duration","now","start","predicate_wait"]);
    h.now=Fp::from_int(20);assert_eq!(Wait::new(Kind::Post).move_next(&mut h).unwrap(),Some(Yield::WhileBuffs(Fp::ZERO)));
}

#[test]
fn failed_dependencies_preserve_minus_one_and_completed_states_do_not_restart() {
    for fail in ["casting","fixed"] {
        let mut wait=Wait::new(Kind::Pre);let mut h=H{fail:Some(fail),..Default::default()};
        assert!(wait.move_next(&mut h).is_err());assert_eq!(wait.state,-1);
        assert_eq!(wait.move_next(&mut h).unwrap(),None);
    }
    let mut wait=Wait::new(Kind::Post);let mut h=H{casting:true,early:true,fail:Some("now"),..Default::default()};
    assert!(wait.move_next(&mut h).is_err());assert_eq!(wait.state,-1);assert!(!h.log.contains(&"start"));
    for kind in [Kind::Pre,Kind::Post] { for state in [-2,-1,9] {
        let mut w=Wait{kind,state};let mut h=H{fail:Some("casting"),..Default::default()};
        assert_eq!(w.move_next(&mut h).unwrap(),None);assert_eq!(w.state,state);
    }}
}

#[test]
fn original_wait_flags_are_preserved_for_every_catalog_instance_and_missing_is_not_false() {
    use crate::active_buff_wait::original_bool;
    for input in &crate::active_buff_lifetime::catalog().records {
        original_bool(input,"_waitForCasting").unwrap();original_bool(input,"_checkBuffEarlyFinish").unwrap();
    }
    let mut input=crate::active_buff_lifetime::catalog().records[0].clone();
    input.other_fields.as_object_mut().unwrap().remove("_waitForCasting");assert!(original_bool(&input,"_waitForCasting").is_err());
    input.other_fields["_waitForCasting"]=serde_json::json!(3);assert!(original_bool(&input,"_waitForCasting").is_err());
}

fn battle(native:bool,mask:u32)->crate::battle::Battle<crate::event::NullSink>{
    crate::battle::Battle::new_with(crate::c10e_tests::data().unwrap(),
        &crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_b-2","rogue_1"),crate::event::NullSink,false,
        crate::battle::BattleOpts{..Default::default()}).unwrap()
}

#[test]
fn actual_skill_runs_pre_and_spell_in_the_same_snapshot_then_post_in_the_next() {
    let mut b=battle(true,0);
    for _ in 0..36000 {b.tick();if !b.active_buff_waits.is_empty(){break;}}
    let (&key,p)=b.active_buff_waits.first_key_value().unwrap();let id=p.id;
    assert_eq!(p.stage,Stage::Post,"newborn before SimulateTick belongs to that snapshot");
    assert_eq!(p.wait.state,1);assert!(b.active_buff_spell_states.contains_key(&key));
    assert!(b.native_coroutines.iter().any(|(n,t)|*n==id && matches!(t,crate::common_ability::NativeCoroutineTarget::ActiveBuff{..})));
    let held=b.active_buff_spell_states[&key].held.clone();b.tick();
    assert_eq!(b.active_buff_waits[&key].stage,Stage::WaitsComplete);
    assert_eq!(b.active_buff_spell_states[&key].held,held);
    assert!(!b.native_coroutines.iter().any(|(n,_)|*n==id));assert!(b.active_buff_casts.is_empty());
    assert!(b.refused.iter().any(|(_,s)|s.contains("native outer FinishIfNot/OnCastEnd")));
}

#[test]
fn missing_native_clock_refuses_without_falling_back_to_immediate_spell() {
    let mut b=battle(false,0);
    for _ in 0..36000 {b.tick();if b.refused.iter().any(|(_,s)|s.contains("ActiveBuff coroutine clock unavailable")){break;}}
    assert!(b.refused.iter().any(|(_,s)|s.contains("ActiveBuff coroutine clock unavailable")));
    assert!(b.active_buff_waits.is_empty());assert!(b.active_buff_spell_states.is_empty());assert!(b.active_buff_casts.is_empty());
}

#[test]
fn dead_owner_is_a_missing_cancellation_host_not_a_completed_wait() {
    let mut b=battle(true,0);
    for _ in 0..36000 {b.tick();if !b.active_buff_waits.is_empty(){break;}}
    let (&(u,i),p)=b.active_buff_waits.first_key_value().unwrap();let id=p.id;
    // A second cached handler also lacks cancellation. The first failure
    // must stop this snapshot before touching the second handler's state.
    let mut second=p.clone();second.id=id+100;let second_id=second.id;
    b.active_buff_waits.insert((u,i+1),second);
    b.native_coroutines.push((second_id,crate::common_ability::NativeCoroutineTarget::ActiveBuff{owner:u,skill:i+1}));
    b.world.alive[u as usize]=false;b.phase_native_coroutines();
    let p=&b.active_buff_waits[&(u,i)];assert_eq!(p.stage,Stage::Failed);
    assert!(p.failure.as_ref().unwrap().contains("cancellation Host missing"));
    assert!(!b.native_coroutines.iter().any(|(n,_)|*n==id));
    assert_eq!(b.active_buff_waits[&(u,i+1)].stage,Stage::Post);
    assert!(b.native_coroutines.iter().any(|(n,_)|*n==second_id));
}

#[test]
fn wait_rollback_preserves_the_prior_leaf_candidate_and_default_isolation() {
    let mut old=battle(false,4);
    for _ in 0..36000 {old.tick();if !old.active_buff_spell_states.is_empty(){break;}}
    assert!(!old.active_buff_spell_states.is_empty());assert!(old.active_buff_waits.is_empty());
    let mut isolated=battle(true,49152|2);
    for _ in 0..2500 {isolated.tick();}
    assert!(isolated.active_buff_waits.is_empty());assert!(isolated.active_buff_spell_states.is_empty());
}
