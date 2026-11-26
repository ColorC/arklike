use crate::standard_event::{self as native,Host};
use crate::battle::{Battle,BattleOpts};
use crate::{component::CKind,event::NullSink};

struct H{array:Option<Vec<Option<i32>>>,log:Vec<String>,fail:Option<String>,change:u8}
impl Default for H{fn default()->Self{Self{array:Some(vec![Some(10),Some(20)]),log:vec![],fail:None,change:0}}}
impl H{fn call(&mut self,s:String)->Result<(),String>{self.log.push(s.clone());if self.fail.as_ref()==Some(&s){Err(s)}else{Ok(())}}}
impl Host for H{
    fn enter(&mut self)->Result<(),String>{self.call("enter".into())}
    fn run_actions(&mut self,e:i32)->Result<(),String>{self.call(format!("actions{e}"))}
    fn behaviour_count(&mut self)->Result<usize,String>{self.call("count".into())?;Ok(self.array.as_ref().ok_or("null array")?.len())}
    fn behaviour_event(&mut self,i:usize,e:i32)->Result<(),String>{self.call(format!("callback{i}:{e}"))?;
        let item=self.array.as_ref().ok_or("null array")?.get(i).ok_or("index")?.ok_or("null behaviour")?;
        self.log.push(format!("effect{item}"));if i==0{match self.change{
            1=>self.array.as_mut().unwrap().push(Some(30)),2=>self.array.as_mut().unwrap().truncate(1),3=>self.array=None,_=>{}}}Ok(())}
}

#[test]
fn false_skips_actions_but_dispatches_each_behaviour_and_rereads_array(){
    let mut h=H{fail:Some("actions4".into()),..Default::default()};native::dispatch(4,false,&mut h).unwrap();
    assert_eq!(h.log,["enter","count","callback0:4","effect10","count","callback1:4","effect20","count"]);
}
#[test]
fn true_requires_actions_before_even_empty_or_null_array_and_propagates_failure(){
    for array in [Some(vec![]),None]{let mut h=H{array,fail:Some("actions2".into()),..Default::default()};
        assert_eq!(native::dispatch(2,true,&mut h).unwrap_err(),"actions2");assert_eq!(h.log,["enter","actions2"]);}
    let mut h=H{array:Some(vec![]),..Default::default()};native::dispatch(0,true,&mut h).unwrap();assert_eq!(h.log,["enter","actions0","count"]);
}
#[test]
fn callback_growth_and_shrink_are_visible_to_the_next_native_array_read(){
    let mut h=H{change:1,..Default::default()};native::dispatch(2,false,&mut h).unwrap();assert!(h.log.contains(&"effect30".into()));
    let mut h=H{change:2,..Default::default()};native::dispatch(2,false,&mut h).unwrap();assert!(!h.log.contains(&"effect20".into()));
}
#[test]
fn null_array_or_element_is_not_an_empty_list_and_keeps_earlier_callback_effects(){
    let mut h=H{array:None,..Default::default()};assert_eq!(native::dispatch(4,false,&mut h).unwrap_err(),"null array");
    let mut h=H{array:Some(vec![Some(10),None,Some(30)]),..Default::default()};
    assert_eq!(native::dispatch(4,false,&mut h).unwrap_err(),"null behaviour");assert!(h.log.contains(&"effect10".into()));assert!(!h.log.contains(&"effect30".into()));
    let mut h=H{change:3,..Default::default()};assert_eq!(native::dispatch(4,false,&mut h).unwrap_err(),"null array");assert_eq!(h.log.last().unwrap(),"count");
}
#[test]
fn enter_and_callback_errors_stop_without_replaying_or_rolling_back_prefix(){
    for fail in ["enter","callback0:4","callback1:4"]{
        let mut h=H{fail:Some(fail.into()),..Default::default()};assert_eq!(native::dispatch(4,false,&mut h).unwrap_err(),fail);
        assert_eq!(h.log.last().unwrap(),fail);assert_eq!(h.log.iter().filter(|x|x==&&"effect10".to_string()).count(),usize::from(fail=="callback1:4"));
    }
}
#[test]
fn parent_preserves_signed_event_values_without_enum_clamping(){
    let mut h=H{array:Some(vec![Some(10)]),..Default::default()};native::dispatch(-7,false,&mut h).unwrap();assert!(h.log.contains(&"callback0:-7".into()));
}

#[derive(Default)]
struct AfterBase{calls:Vec<u32>}
impl crate::after_affecting::Host for AfterBase{
    fn enter_method(&mut self,t:u32)->Result<(),String>{self.calls.push(t);Ok(())}
    fn base_set_data(&mut self)->Result<(),String>{self.calls.push(0x0600f6f2);Ok(())} // full120B ordinary return
    fn base_on_event(&mut self,_:i32)->Result<(),String>{self.calls.push(0x0600f6f6);Ok(())} // full120B ordinary return
    fn base_on_tick(&mut self,_:crate::fp::Fp)->Result<(),String>{Err("Tick Host not part of this event probe".into())}
    fn is_affecting(&mut self)->Result<bool,String>{Err("actual affecting producer missing".into())}
    fn buff_count(&mut self)->Result<usize,String>{Err("actual buff-array Host missing".into())}
    fn add_buff(&mut self,_:usize,_:&mut crate::after_affecting::State)->Result<(),String>{Err("actual AddBuff Host missing".into())}
}
struct AfterParent{state:crate::after_affecting::State,base:AfterBase}
impl Host for AfterParent{
    fn enter(&mut self)->Result<(),String>{Ok(())}
    fn run_actions(&mut self,_:i32)->Result<(),String>{Err("actual Context/ChangeGuard Host missing".into())}
    fn behaviour_count(&mut self)->Result<usize,String>{Ok(1)}
    fn behaviour_event(&mut self,i:usize,e:i32)->Result<(),String>{assert_eq!(i,0);self.state.on_event(&mut self.base,e)}
}
#[test]
fn every_original_after_input_receives_event_two_even_when_actions_are_false(){
    let records=&crate::after_affecting::catalog().records;assert_eq!(records.len(),223);
    for input in records{
        let mut h=AfterParent{state:crate::after_affecting::State::unbound(input),base:AfterBase::default()};
        assert_eq!(h.state.pending,None);native::dispatch(2,false,&mut h).unwrap();assert_eq!(h.state.pending,Some(true));
        native::dispatch(4,false,&mut h).unwrap();assert_eq!(h.state.pending,Some(true));
        h.state.set_data(&mut h.base).unwrap();assert_eq!(h.state.pending,Some(false));
        assert_eq!(h.base.calls,[0x06016fad,0x0600f6f6,0x06016fad,0x0600f6f6,0x06016fac,0x0600f6f2]);
    }
}
#[test]
fn missing_true_context_cannot_be_hidden_by_a_known_after_behaviour(){
    let mut h=AfterParent{state:crate::after_affecting::State::unbound(&crate::after_affecting::catalog().records[0]),base:AfterBase::default()};
    assert!(native::dispatch(2,true,&mut h).unwrap_err().contains("Context/ChangeGuard"));assert_eq!(h.state.pending,None);assert!(h.base.calls.is_empty());
}

type B=Battle<NullSink>;

fn fixture(mask:u32)->(B,u32,usize,usize){
    let mut b=Battle::new_with(crate::c10e_tests::data().unwrap(),&crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-4","rogue_3"),NullSink,false,
        BattleOpts{..Default::default()}).unwrap();
    let u=(0..36000).find_map(|_|{b.tick();b.live_enemies.iter().copied().find(|&u|b.world.enemy[u as usize]
        .is_some_and(|e|b.level.enemies[e.template as usize].prefab=="enemy_1315_wdyjd"))}).unwrap();
    let t=b.world.enemy[u as usize].unwrap().template as usize;let a=b.level.enemies[t].comp.abilities.iter().position(|a|a.alias=="SwitchMode" && matches!(a.kind,CKind::CommonAnimated{..})).unwrap();(b,u,t,a)
}
fn set_spell_event(b:&mut B,t:usize,a:usize)->usize{
    let CKind::CommonAnimated{plan}=&mut b.level.enemies[t].comp.abilities[a].kind else{unreachable!()};
    plan.behaviours.iter_mut().enumerate().find_map(|(i,v)|if let crate::common_ability::Behaviour::ToOwner{event,..}=v{*event=4;Some(i)}else{None}).unwrap()
}
#[test]
fn native_slots_retain_uber_effect_emitter_in_its_original_array_position(){
    use crate::common_ability::EventSlot::*;
    let slots=crate::common_ability::event_slots("enemy_1315_wdyjd/CommonAbilities/SwitchMode").unwrap();
    assert_eq!(slots,[Compiled(0),Compiled(1),UberEffectEmitter]);
    assert!(crate::common_ability::event_slots("enemy_6029_solzac/CommonAbilities/summon[first]").unwrap().is_empty());
    assert!(crate::common_ability::event_slots("not_an_original_common_object").is_err());
}
#[test]
fn actual_false_dispatch_reaches_the_real_unsupported_emitter_after_prior_callbacks(){
    let(mut b,u,t,a)=fixture(49152);let bi=set_spell_event(&mut b,t,a);assert!(b.comp_trigger_ability(u,"SwitchMode"));let i=b.common_casts.len()-1;
    assert!(!b.common_casts[i].ran[bi]);assert!(b.common_spell_event(i).unwrap_err().contains("UberEffectEmitter.OnEvent entry-list(+50)"));
    assert!(b.common_casts[i].ran[bi],"callback effect before the missing emitter is retained");
}
#[test]
fn actual_spell_failure_does_not_increment_spell_count_or_start_the_post_wait(){
    let(mut b,u,_,a)=fixture(49152);assert!(b.comp_trigger_ability(u,"SwitchMode"));let i=b.common_casts.len()-1;
    for _ in 0..20{b.tick();if b.refused.iter().any(|(_,s)|s.contains("UberEffectEmitter.OnEvent entry-list")){break;}}
    assert!(b.refused.iter().any(|(_,s)|s.contains("UberEffectEmitter.OnEvent entry-list")));
    assert_eq!(b.common_clock(u,a).unwrap().spell_count,0);assert_eq!(b.common_casts[i].phase,crate::common_ability::Phase::Pre);
    assert!(b.common_casts[i].failure.is_some());assert!(b.common_casts[i].live,"failure is not a fabricated Finish");
    assert!(!b.native_coroutines.iter().any(|(_,v)|matches!(v,crate::common_ability::NativeCoroutineTarget::Common{owner,ability} if *owner==u && *ability as usize==a)));
}
#[test]
fn failed_event_is_cached_without_replaying_callbacks_or_sending_finish(){
    let(mut b,u,_,a)=fixture(49152);assert!(b.comp_trigger_ability(u,"SwitchMode"));let i=b.common_casts.len()-1;
    let first=b.common_spell_event(i).unwrap_err();let ran=b.common_casts[i].ran.clone();let buffs=b.buffs.insts.len();let refused=b.refused.len();let id=b.common_casts[i].id;
    assert_eq!(b.common_spell_event(i).unwrap_err(),first);b.common_native_coroutine_tick(id,u,a as u16);
    assert_eq!(b.common_casts[i].ran,ran);assert_eq!(b.buffs.insts.len(),buffs);assert_eq!(b.refused.len(),refused);
    assert!(b.common_casts[i].live);assert!(!b.common_cast_is_live(id,u,a as u16));
}
#[test]
fn common_callback_failure_stops_this_snapshot_and_preserves_later_queue_order(){
    let(mut b,u,t,a)=fixture(49152);
    let mut second=b.level.enemies[t].comp.abilities[a].clone();second.alias="SecondEventProbe".into();
    let a2=b.level.enemies[t].comp.abilities.len();b.level.enemies[t].comp.abilities.push(second);
    let specs=b.comp_specs[t][a].clone();b.comp_specs[t].push(specs);b.comp_attach(u,t,a2);
    assert!(b.comp_trigger_ability(u,"SwitchMode"));let first=b.common_casts.len()-1;
    assert!(b.comp_trigger_ability(u,"SecondEventProbe"));let second=b.common_casts.len()-1;
    for _ in 0..20{b.tick();if b.common_casts[first].failure.is_some(){break;}}
    assert!(b.common_casts[first].failure.is_some());assert!(b.common_casts[second].failure.is_none());
    let pending:Vec<_>=b.native_coroutines.iter().filter_map(|(_,v)|if let crate::common_ability::NativeCoroutineTarget::Common{owner,ability}=v{
        (*owner==u).then_some(*ability as usize)}else{None}).collect();
    assert_eq!(pending,[a2]);b.tick();assert!(b.common_casts[second].failure.is_some());
}
#[test]
fn explicit_event_rollback_retains_the_previous_common_spell_contract(){
    let(mut b,u,t,a)=fixture(49152|256);let bi=set_spell_event(&mut b,t,a);assert!(b.comp_trigger_ability(u,"SwitchMode"));let i=b.common_casts.len()-1;
    b.common_spell_event(i).unwrap();assert!(b.common_casts[i].ran[bi]);
}
#[test]
fn actual_missing_cast_identity_is_an_error_and_does_not_become_an_empty_array(){
    let(mut b,_,_,_)=fixture(49152);assert!(b.common_spell_event(usize::MAX).unwrap_err().contains("identity missing"));
}
