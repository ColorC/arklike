use crate::{fp::Fp, standard_tick::{self as native, Host}, world::PeriodicTimer};
use crate::battle::{ Battle, BattleOpts};
use crate::{component::CKind, event::NullSink};

struct H {
    array: Option<Vec<Option<i32>>>, timer: Option<PeriodicTimer>,
    log: Vec<String>, fail: Option<String>, change: u8, deltas: Vec<Fp>,
}
impl Default for H {
    fn default()->Self{Self{array:Some(vec![Some(10),Some(20)]),
        timer:Some(PeriodicTimer{period:Fp::from_int(3),remaining:Fp::from_int(3)}),
        log:vec![],fail:None,change:0,deltas:vec![]}}
}
impl H {
    fn step(&mut self,s:String)->Result<(),String>{self.log.push(s.clone());
        if self.fail.as_ref()==Some(&s){Err(s)}else{Ok(())}}
}
impl Host for H {
    fn enter(&mut self,t:u32)->Result<(),String>{assert_eq!(t,0x0600f6c9);self.step("enter".into())}
    fn base_tick(&mut self,d:Fp)->Result<(),String>{self.step("base".into())?;
        self.timer.as_mut().ok_or("null timer")?.update(d);self.deltas.push(d);Ok(())}
    fn behaviour_count(&mut self)->Result<usize,String>{self.step("count".into())?;
        Ok(self.array.as_ref().ok_or("null array")?.len())}
    fn behaviour_tick(&mut self,i:usize,d:Fp)->Result<(),String>{self.step(format!("tick{i}"))?;
        let value=self.array.as_ref().ok_or("null array")?.get(i).ok_or("index")?.ok_or("null element")?;
        self.log.push(format!("effect{value}"));self.deltas.push(d);
        if i==0{match self.change{1=>self.array.as_mut().unwrap().push(Some(30)),
            2=>self.array.as_mut().unwrap().truncate(1),3=>self.array=None,_=>{}}}Ok(())}
}

#[test]
fn timer_precedes_every_callback_and_the_exact_fp_delta_is_forwarded(){
    let mut h=H::default();let d=Fp::from_raw((1<<32)+17);native::on_tick(d,&mut h).unwrap();
    assert_eq!(h.log,["enter","base","count","tick0","effect10","count","tick1","effect20","count"]);
    assert_eq!(h.deltas,[d,d,d]);assert_eq!(h.timer.unwrap().remaining,Fp::from_int(3)-d);
}
#[test]
fn base_is_required_before_empty_or_null_behaviour_arrays(){
    for array in [Some(vec![]),None]{let mut h=H{array,timer:None,..Default::default()};
        assert_eq!(native::on_tick(Fp::ONE,&mut h).unwrap_err(),"null timer");assert_eq!(h.log,["enter","base"]);}
    let mut h=H{array:Some(vec![]),..Default::default()};native::on_tick(Fp::ONE,&mut h).unwrap();
    assert_eq!(h.timer.unwrap().remaining,Fp::from_int(2));assert_eq!(h.log,["enter","base","count"]);
}
#[test]
fn tick_has_no_readiness_casting_or_first_frame_shortcut_and_does_not_finish(){
    let mut h=H::default();h.timer.as_mut().unwrap().remaining=Fp::ZERO;
    native::on_tick(Fp::ONE,&mut h).unwrap();native::on_tick(Fp::ZERO,&mut h).unwrap();
    assert_eq!(h.log.iter().filter(|s|s.as_str()=="effect20").count(),2);
    assert!(h.timer.unwrap().is_ready());
    let mut h=H::default();native::on_tick(Fp::from_int(-1),&mut h).unwrap();
    assert_eq!(h.timer.unwrap().remaining,Fp::from_int(4));
}
#[test]
fn array_growth_shrink_and_null_replacement_are_seen_after_the_callback(){
    let mut h=H{change:1,..Default::default()};native::on_tick(Fp::ONE,&mut h).unwrap();assert!(h.log.contains(&"effect30".into()));
    let mut h=H{change:2,..Default::default()};native::on_tick(Fp::ONE,&mut h).unwrap();assert!(!h.log.contains(&"effect20".into()));
    let mut h=H{change:3,..Default::default()};assert_eq!(native::on_tick(Fp::ONE,&mut h).unwrap_err(),"null array");
    assert!(h.log.contains(&"effect10".into()));assert_eq!(h.timer.unwrap().remaining,Fp::from_int(2));
}
#[test]
fn null_array_or_element_keeps_the_executed_timer_and_callback_prefix(){
    let mut h=H{array:None,..Default::default()};assert_eq!(native::on_tick(Fp::ONE,&mut h).unwrap_err(),"null array");
    assert_eq!(h.timer.unwrap().remaining,Fp::from_int(2));
    let mut h=H{array:Some(vec![Some(10),None,Some(30)]),..Default::default()};
    assert_eq!(native::on_tick(Fp::ONE,&mut h).unwrap_err(),"null element");
    assert!(h.log.contains(&"effect10".into()));assert!(!h.log.contains(&"effect30".into()));
}
#[test]
fn independent_method_and_callback_failures_do_not_continue_or_undo_the_prefix(){
    for fail in ["enter","base","count","tick0","tick1"]{
        let mut h=H{fail:Some(fail.into()),..Default::default()};
        assert_eq!(native::on_tick(Fp::ONE,&mut h).unwrap_err(),fail);assert_eq!(h.log.last().unwrap(),fail);
        assert_eq!(h.timer.unwrap().remaining,if matches!(fail,"enter"|"base"){Fp::from_int(3)}else{Fp::from_int(2)});
    }
}

struct AfterDependencies<'a>{input:&'a crate::after_affecting::Input,timer:PeriodicTimer,known_base:Option<bool>,adds:usize}
impl crate::after_affecting::Host for AfterDependencies<'_>{
    fn enter_method(&mut self,_:u32)->Result<(),String>{Ok(())}
    fn base_set_data(&mut self)->Result<(),String>{Ok(())} // full120B ordinary base
    fn base_on_event(&mut self,_:i32)->Result<(),String>{Ok(())} // full120B ordinary base
    fn base_on_tick(&mut self,_:Fp)->Result<(),String>{Ok(())} // full120B ordinary base
    fn is_affecting(&mut self)->Result<bool,String>{
        crate::after_affecting::active_buff_is_affecting(||Ok(()),
            ||self.known_base.ok_or("actual owner casting/virtual affecting Host missing".into()),||Ok(self.timer.is_ready()))
    }
    fn buff_count(&mut self)->Result<usize,String>{Ok(self.input.buff_keys.as_ref().ok_or("null buffs")?.len())}
    fn add_buff(&mut self,_:usize,_:&mut crate::after_affecting::State)->Result<(),String>{
        self.adds+=1;Err("actual Entity.AddBuff owner/ability/blackboard Host missing".into())
    }
}
struct AfterParent<'a>{state:crate::after_affecting::State,deps:AfterDependencies<'a>}
impl Host for AfterParent<'_>{
    fn enter(&mut self,_:u32)->Result<(),String>{Ok(())}
    fn base_tick(&mut self,d:Fp)->Result<(),String>{self.deps.timer.update(d);Ok(())}
    fn behaviour_count(&mut self)->Result<usize,String>{Ok(1)}
    fn behaviour_tick(&mut self,i:usize,d:Fp)->Result<(),String>{assert_eq!(i,0);self.state.on_tick(&mut self.deps,d)}
}
fn after_parent(input:&crate::after_affecting::Input,known_base:Option<bool>)->AfterParent<'_>{
    let mut h=AfterParent{state:crate::after_affecting::State::unbound(input),deps:AfterDependencies{
        input,timer:PeriodicTimer{period:Fp::ONE,remaining:Fp::ONE},known_base,adds:0}};
    h.state.set_data(&mut h.deps).unwrap();h.state.on_event(&mut h.deps,2).unwrap();h
}
#[test]
fn every_original_after_tick_keeps_unknown_owner_affecting_as_a_dependency_error(){
    let records=&crate::after_affecting::catalog().records;assert_eq!(records.len(),223);
    for input in records{
        let mut h=after_parent(input,None);let result=native::on_tick(Fp::ONE,&mut h);
        if input.only_check_on_stop_affect{result.unwrap();}else{assert!(result.unwrap_err().contains("affecting Host missing"));}
        assert_eq!(h.state.pending,Some(true));assert_eq!(h.deps.timer.remaining,Fp::ZERO);assert_eq!(h.deps.adds,0);
    }
}
#[test]
fn after_observes_the_updated_timer_and_clears_pending_before_the_unhosted_addbuff(){
    let input=crate::after_affecting::catalog().records.iter().find(|r|!r.only_check_on_stop_affect
        && r.owner_classes.iter().any(|c|c.as_deref()==Some("ActiveBuffAbility"))).unwrap();
    // Controlled native isCasting=false. This is a method-order probe,
    // not evidence that the real serialized owner's Finish has run.
    let mut h=after_parent(input,Some(false));native::on_tick(Fp::ZERO,&mut h).unwrap();
    assert_eq!(h.state.pending,Some(true));assert_eq!(h.deps.adds,0);
    assert!(native::on_tick(Fp::ONE,&mut h).unwrap_err().contains("Entity.AddBuff"));
    assert_eq!(h.state.pending,Some(false));assert_eq!(h.deps.adds,1);
}

type B=Battle<NullSink>;

fn fixture(mask:u32)->(B,u32,usize,usize){
    let mut b=Battle::new_with(crate::c10e_tests::data().unwrap(),&crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-4","rogue_3"),NullSink,false,
        BattleOpts{..Default::default()}).unwrap();
    let u=(0..36000).find_map(|_|{b.tick();b.live_enemies.iter().copied().find(|&u|b.world.enemy[u as usize]
        .is_some_and(|e|b.level.enemies[e.template as usize].prefab=="enemy_1315_wdyjd"))}).unwrap();
    let t=b.world.enemy[u as usize].unwrap().template as usize;
    let a=b.level.enemies[t].comp.abilities.iter().position(|a|a.alias=="SwitchMode" && matches!(a.kind,CKind::CommonAnimated{..})).unwrap();(b,u,t,a)
}
fn clock(b:&mut B,u:u32,a:usize)->&mut crate::common_clock::Clock{
    b.world.comp[u as usize].as_mut().unwrap().standard_lifecycle.get_mut(&a).unwrap().clock.as_mut().unwrap()
}
#[test]
fn actual_common_tick_walks_original_slots_including_inherited_uber_base(){
    let(mut b,u,_,a)=fixture(49152);
    assert_eq!(crate::common_ability::event_slots("enemy_1315_wdyjd/CommonAbilities/SwitchMode").unwrap().len(),3);
    clock(&mut b,u,a).timer.remaining=Fp::from_int(2);
    b.common_standard_tick(u,a,Fp::ONE).unwrap();assert_eq!(b.common_clock(u,a).unwrap().timer.remaining,Fp::ONE);
    b.common_standard_tick(u,a,Fp::ONE).unwrap();assert!(b.common_clock(u,a).unwrap().timer.is_ready());
    assert!(b.common_casts.is_empty(),"ready timer does not manufacture a cast, Finish or Stop");
}
#[test]
fn actual_missing_array_or_compiled_element_refuses_after_the_timer_write(){
    let(mut b,u,t,a)=fixture(49152);clock(&mut b,u,a).timer.remaining=Fp::from_int(2);
    let path=b.level.enemies[t].comp.abilities[a].path.clone();b.level.enemies[t].comp.abilities[a].path="missing-original-path".into();
    assert!(b.common_standard_tick(u,a,Fp::ONE).unwrap_err().contains("original component input missing"));
    assert_eq!(clock(&mut b,u,a).timer.remaining,Fp::ONE);
    b.level.enemies[t].comp.abilities[a].path=path;
    let CKind::CommonAnimated{plan}=&mut b.level.enemies[t].comp.abilities[a].kind else{unreachable!()};plan.behaviours.pop();
    assert!(b.common_standard_tick(u,a,Fp::ONE).unwrap_err().contains("compiled Behaviour identity missing"));
    assert_eq!(clock(&mut b,u,a).timer.remaining,Fp::ZERO);
}
#[test]
fn actual_tail_first_frame_guard_stays_outside_kernel_and_failed_prefix_is_not_replayed(){
    let(mut b,u,t,a)=fixture(49152);clock(&mut b,u,a).timer.remaining=Fp::from_int(2);
    b.level.enemies[t].comp.abilities[a].path="missing-original-path".into();
    let frame=b.frame;b.world.comp[u as usize].as_mut().unwrap().standard_lifecycle.get_mut(&a).unwrap().cast_frame=frame;
    b.common_clock_tick(u).unwrap();assert_eq!(clock(&mut b,u,a).timer.remaining,Fp::from_int(2));
    b.frame+=1;let why=b.common_clock_tick(u).unwrap_err();assert!(why.contains("original component input missing"));
    let after=clock(&mut b,u,a).timer.remaining;assert_eq!(after,Fp::from_int(2)-b.dt);
    assert_eq!(b.common_clock_tick(u).unwrap_err(),why);b.frame+=1;assert_eq!(b.common_clock_tick(u).unwrap_err(),why);
    assert_eq!(clock(&mut b,u,a).timer.remaining,after);assert!(b.common_clock(u,a).is_err());
    assert!(b.common_lifecycle(u,a).unwrap().attached);assert!(b.common_casts.is_empty());
}
#[test]
fn explicit_tick_rollback_keeps_previous_clock_contract_and_cannot_call_new_kernel(){
    let(mut b,u,t,a)=fixture(49152|512);
    clock(&mut b,u,a).timer.remaining=Fp::from_int(2);b.level.enemies[t].comp.abilities[a].path="missing-original-path".into();

    assert_eq!(clock(&mut b,u,a).timer.remaining,Fp::from_int(2));
    b.frame+=1;b.common_clock_tick(u).unwrap();let expected=Fp::from_int(2)-b.dt;assert_eq!(clock(&mut b,u,a).timer.remaining,expected);
}
#[test]
fn actual_unknown_timer_or_disabled_parent_cannot_be_replaced_with_a_ready_clock(){
    let(mut b,u,_,a)=fixture(49152);
    b.world.comp[u as usize].as_mut().unwrap().standard_lifecycle.get_mut(&a).unwrap().clock=None;
    assert!(b.common_standard_tick(u,a,Fp::ONE).unwrap_err().contains("timer producer missing"));
    assert!(b.common_standard_tick(u,a+1000,Fp::ONE).unwrap_err().contains("lifecycle producer missing"));
    let(mut b,u,_,a)=fixture(49152|1);

}
