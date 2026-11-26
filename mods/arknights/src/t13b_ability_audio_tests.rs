use crate::ability_audio::{self as native, Host, Locals, Position, PositionHost};
use std::collections::VecDeque;

struct H {
    log: Vec<String>, fail: Option<String>, signal: Option<String>, exists: bool,
    owners: VecDeque<Option<u32>>, position: Position,
    emitted: Option<(String, Option<String>, Position, Option<u32>)>,
}
impl Default for H {
    fn default()->Self{Self{log:vec![],fail:None,signal:Some("skill.alias".into()),exists:true,
        owners:[Some(1),Some(2),Some(3)].into(),position:Position([1.25,-0.0,7.5]),emitted:None}}
}
impl H {
    fn call(&mut self,s:String)->Result<(),String>{self.log.push(s.clone());
        if self.fail.as_ref()==Some(&s){Err(s)}else{Ok(())}}
}
impl Host for H {
    fn enter(&mut self,t:u32)->Result<(),String>{self.call(format!("{t:08x}"))}
    fn signal_id(&mut self)->Result<Option<String>,String>{self.call("signal".into())?;Ok(self.signal.clone())}
    fn owner(&mut self)->Result<Option<u32>,String>{self.call("owner".into())?;Ok(self.owners.pop_front().expect("unexpected owner read"))}
    fn owner_exists(&mut self,o:Option<u32>)->Result<bool,String>{self.call(format!("exists{o:?}"))?;Ok(self.exists)}
    fn world_position(&mut self,o:u32)->Result<Position,String>{self.call(format!("position{o}"))?;Ok(self.position)}
    fn play_audio_at_pos(&mut self,s:&str,k:Option<&str>,p:Position,o:Option<u32>)->Result<(),String>{
        self.call("play".into())?;self.emitted=Some((s.into(),k.map(str::to_owned),p,o));Ok(())}
}

#[test]
fn cast_audio_preserves_signal_then_three_independent_owner_reads_and_literal(){
    let mut l=Locals::default();let mut h=H::default();native::emit_cast_start(&mut l,&mut h).unwrap();
    assert_eq!(h.log,["0600f6d5","signal","owner","existsSome(1)","owner","position2","owner","play"]);
    assert_eq!(l.signal_id,Some(Some("skill.alias".into())));assert_eq!(l.position,Some(h.position));assert_eq!(l.bind_to,Some(Some(3)));
    assert_eq!(h.emitted,Some(("ON_ABILITY_START".into(),Some("skill.alias".into()),h.position,Some(3))));
    assert_eq!(l.position.unwrap().0[1].to_bits(),(-0.0f32).to_bits());
}

#[test]
fn unity_null_skips_world_position_but_rereads_bind_owner_and_dispatches_zero(){
    for first in [None,Some(8)]{ // destroyed managed object can be non-null
        let mut l=Locals::default();let mut h=H{exists:false,owners:[first,Some(9)].into(),..Default::default()};
        native::emit_cast_start(&mut l,&mut h).unwrap();
        assert!(!h.log.iter().any(|x|x.starts_with("position")));assert_eq!(l.position,Some(Position::ZERO));
        assert_eq!(l.bind_to,Some(Some(9)));assert!(h.emitted.is_some());assert!(h.owners.is_empty());
    }
}

#[test]
fn nullable_empty_signal_and_null_final_bind_are_passed_without_early_success(){
    for signal in [None,Some(String::new())]{
        let mut l=Locals::default();let mut h=H{signal:signal.clone(),owners:[Some(1),Some(2),None].into(),..Default::default()};
        native::emit_cast_start(&mut l,&mut h).unwrap();assert_eq!(l.signal_id,Some(signal.clone()));
        assert_eq!(l.bind_to,Some(None));assert_eq!(h.emitted.unwrap().1,signal);
    }
}

#[test]
fn owner_becoming_null_between_unity_test_and_position_raises_before_bind_or_play(){
    let mut l=Locals::default();let mut h=H{owners:[Some(1),None,Some(3)].into(),..Default::default()};
    assert!(native::emit_cast_start(&mut l,&mut h).unwrap_err().contains("re-read is null"));
    assert!(l.signal_id.is_some());assert!(l.position.is_none());assert!(l.bind_to.is_none());assert!(h.emitted.is_none());
    assert_eq!(h.owners.len(),1);
}

#[test]
fn cast_audio_dependency_failures_retain_exact_local_prefix_without_dispatch(){
    for (fail,signal,position,bind) in [("0600f6d5",false,false,false),("signal",false,false,false),
        ("owner",true,false,false),("existsSome(1)",true,false,false),("position2",true,false,false),("play",true,true,true)]{
        let mut l=Locals::default();let mut h=H{fail:Some(fail.into()),..Default::default()};
        assert_eq!(native::emit_cast_start(&mut l,&mut h).unwrap_err(),fail);
        assert_eq!(l.signal_id.is_some(),signal);assert_eq!(l.position.is_some(),position);assert_eq!(l.bind_to.is_some(),bind);
        assert!(h.emitted.is_none());assert_eq!(h.log.last().unwrap(),fail);
    }
}

struct P { transform:Option<u32>,fail:Option<&'static str>,log:Vec<&'static str>,position:Position }
impl PositionHost for P {
    type Transform=u32;
    fn enter_position(&mut self)->Result<(),String>{self.log.push("enter");if self.fail==Some("enter"){Err("enter".into())}else{Ok(())}}
    fn component_transform(&mut self,o:u32)->Result<Option<u32>,String>{assert_eq!(o,5);self.log.push("transform");
        if self.fail==Some("transform"){Err("icall".into())}else{Ok(self.transform)}}
    fn transform_position(&mut self,t:u32)->Result<Position,String>{assert_eq!(t,99);self.log.push("position");
        if self.fail==Some("position"){Err("position".into())}else{Ok(self.position)}}
}
fn p()->P{P{transform:Some(99),fail:None,log:vec![],position:Position([1.0,2.0,3.0])}}

#[test]
fn visual_world_position_uses_component_transform_and_returns_actual_single_components(){
    let mut h=p();assert_eq!(native::world_position(5,&mut h).unwrap(),h.position);assert_eq!(h.log,["enter","transform","position"]);
}

#[test]
fn visual_null_transform_raises_and_missing_icall_never_becomes_zero_or_alive_fallback(){
    let mut h=p();h.transform=None;assert!(native::world_position(5,&mut h).unwrap_err().contains("Transform is null"));
    assert_eq!(h.log,["enter","transform"]);
    for (fail,last) in [("enter","enter"),("transform","transform"),("position","position")]{
        let mut h=p();h.fail=Some(fail);assert!(native::world_position(5,&mut h).is_err());assert_eq!(h.log.last().copied(),Some(last));
    }
}

fn battle(mask:u32)->crate::battle::Battle<crate::event::NullSink>{
    crate::battle::Battle::new_with(crate::c10e_tests::data().unwrap(),
        &crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_b-2","rogue_1"),crate::event::NullSink,false,
        crate::battle::BattleOpts{..Default::default()}).unwrap()
}
fn until_start(b:&mut crate::battle::Battle<crate::event::NullSink>){
    for _ in 0..36000{b.tick();if !b.active_buff_starts.is_empty(){return;}}panic!("authored source start must execute");
}

#[test]
fn actual_audio_enters_visual_getter_and_refuses_the_specific_component_icall(){
    let mut b=battle(0);until_start(&mut b);let (&(u,i),s)=b.active_buff_starts.first_key_value().unwrap();
    let l=s.audio_locals.as_ref().unwrap();assert_eq!(l.signal_id,Some(Some("TakeOff".into())));
    assert_eq!(l.position,None);assert_eq!(l.bind_to,None);assert_eq!(s.audio_signal,l.signal_id);
    assert!(s.failure.as_ref().unwrap().contains("Component::get_transform icall Host missing"));
    assert_eq!(s.is_casting,Some(true));assert_eq!(s.cast_frame,Some(b.frame));assert_eq!(s.attack_finished,Some(false));
    assert!(!s.completed);assert!(s.subscriptions.is_empty());assert!(s.duration_snapshot.is_none());
    assert!(b.active_buff_is_casting(u,i).unwrap());assert!(b.active_buff_waits.is_empty());
    assert!(b.active_buff_spell_states.is_empty());assert!(b.active_buff_casts.is_empty());
    let frame=s.cast_frame;b.tick();assert_eq!(b.active_buff_starts[&(u,i)].cast_frame,frame);
}

#[test]
fn audio_rollback_keeps_the_prior_options_candidate_and_older_options_dependency(){
    let mut b=battle(64);until_start(&mut b);
    let s=b.active_buff_starts.first_key_value().unwrap().1;assert!(s.audio_locals.is_none());
    assert_eq!(s.audio_signal,Some(Some("TakeOff".into())));assert!(s.failure.as_ref().unwrap().contains("map-layer/TryHookAudio"));
    let mut b=battle(32);until_start(&mut b);
    let s=b.active_buff_starts.first_key_value().unwrap().1;assert!(s.audio_locals.is_none());assert!(s.audio_signal.is_none());
    assert!(s.failure.as_ref().unwrap().contains("Options.signalId"));
}

#[test]
fn gate07_default_isolation_still_prevents_native_start_or_audio_prefix(){
    let mut b=battle(49152|2);for _ in 0..2500{b.tick();}
    assert!(b.active_buff_options.is_empty());assert!(b.active_buff_starts.is_empty());assert!(b.active_buff_waits.is_empty());
}
