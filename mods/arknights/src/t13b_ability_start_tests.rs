use crate::{ability_start::{Host, State}, fp::Fp};

struct H {
    log: Vec<String>, fail: Option<String>, frame: u32, own: (bool,f32),
    behaviours: Vec<(bool,f32)>, exists: bool, callback: Option<u8>,
    interrupt: bool, duration: Fp,
}
impl Default for H {
    fn default()->Self{Self{log:vec![],fail:None,frame:37,own:(false,1.0),behaviours:vec![],
        exists:true,callback:Some(9),interrupt:false,duration:Fp::from_int(6)}}
}
impl H {
    fn call(&mut self,s:String)->Result<(),String>{self.log.push(s.clone());
        if self.fail.as_ref()==Some(&s){Err(s)}else{Ok(())}}
    fn read(&mut self,s:&str)->Result<(),String>{self.call(s.into())}
}
impl Host for H {
    type Owner=u32;type Callback=u8;
    fn enter(&mut self,t:u32)->Result<(),String>{self.call(format!("{t:08x}"))}
    fn fixed_frame(&mut self)->Result<u32,String>{self.read("frame")?;Ok(self.frame)}
    fn own_playback(&mut self,t:u8,out:&mut f32,_:&mut State)->Result<bool,String>{assert_eq!(t,1);self.read("own_speed")?;*out=self.own.1;Ok(self.own.0)}
    fn behaviour_count(&mut self)->Result<usize,String>{self.read("count")?;Ok(self.behaviours.len())}
    fn behaviour_playback(&mut self,i:usize,t:u8,out:&mut f32,_:&mut State)->Result<bool,String>{assert_eq!(t,1);self.call(format!("speed{i}"))?;*out=self.behaviours[i].1;Ok(self.behaviours[i].0)}
    fn set_playback(&mut self,v:f32,s:&mut State)->Result<(),String>{self.read("set_speed")?;s.playback_speed=Some(v);Ok(())}
    fn owner(&mut self)->Result<u32,String>{self.read("owner")?;Ok(42)}
    fn emit_start_audio(&mut self,_:&mut State)->Result<(),String>{self.read("audio")}
    fn owner_exists(&mut self,u:u32)->Result<bool,String>{assert_eq!(u,42);self.read("exists")?;Ok(self.exists)}
    fn subscribe(&mut self,u:u32,e:u8,m:usize,_:&mut State)->Result<(),String>{assert_eq!(u,42);assert_eq!(m,match e{20=>0x670,25=>0x680,26=>0x690,33=>0x6a0,_=>panic!("unexpected event")});self.call(format!("sub{e}"))}
    fn owner_start(&mut self,u:u32,s:&mut State)->Result<(),String>{assert_eq!(u,42);assert_eq!(s.subscriptions.len(),4);self.read("owner_start")}
    fn start_callback(&mut self,_:&mut State)->Result<Option<u8>,String>{self.read("callback_field")?;Ok(self.callback)}
    fn invoke_start_callback(&mut self,c:u8,s:&mut State)->Result<(),String>{assert_eq!(c,9);self.read("invoke")?;if self.interrupt{s.is_casting=Some(false);}Ok(())}
    fn duration(&mut self,_:&mut State)->Result<Fp,String>{self.read("duration")?;Ok(self.duration)}
}

#[test]
fn native_start_writes_fields_then_preserves_standard_owner_delegate_snapshot_order() {
    let mut s=State::default();let mut h=H::default();s.start_internal(&mut h).unwrap();
    assert_eq!(s.is_casting,Some(true));assert_eq!(s.cast_frame,Some(37));assert_eq!(s.attack_finished,Some(false));
    assert_eq!(s.playback_speed,None);assert_eq!(s.duration_snapshot,Some(Fp::from_int(6)));
    assert_eq!(s.subscriptions,[(20,0x670),(25,0x680),(26,0x690),(33,0x6a0)]);
    assert_eq!(h.log,["0600f686","frame","060166cc","0600f6c0","0600f6a6","0600f6d0","own_speed","count","owner","audio","exists","sub20","sub25","sub26","sub33","owner_start","0600f675","callback_field","invoke","duration"]);
}

#[test]
fn source_dependencies_preserve_the_precise_written_prefix_and_prior_snapshot() {
    for (fail,frame,finished) in [("frame",None,None),("060166cc",Some(37),None),("0600f6a6",Some(37),None),
        ("own_speed",Some(37),Some(false)),("owner",Some(37),Some(false)),("audio",Some(37),Some(false)),
        ("callback_field",Some(37),Some(false)),("duration",Some(37),Some(false))] {
        let mut s=State{duration_snapshot:Some(Fp::from_int(99)),..Default::default()};
        let mut h=H{fail:Some(fail.into()),..Default::default()};assert!(s.start_internal(&mut h).is_err());
        assert_eq!(s.is_casting,Some(true));assert_eq!(s.cast_frame,frame);assert_eq!(s.attack_finished,finished);
        assert_eq!(s.duration_snapshot,Some(Fp::from_int(99)));assert_eq!(h.log.last().unwrap(),fail);
    }
    let mut s=State{cast_frame:Some(8),..Default::default()};let mut h=H{fail:Some("frame".into()),..Default::default()};
    assert!(s.start_internal(&mut h).is_err());assert_eq!(s.cast_frame,Some(8));
}

#[test]
fn playback_uses_reverse_callbacks_and_the_last_accepted_out_value() {
    let mut s=State::default();let mut h=H{own:(true,7.0),behaviours:vec![(true,2.0),(false,99.0),(true,4.0)],..Default::default()};
    assert!(s.update_playback(1,&mut h).unwrap());assert_eq!(s.playback_speed,Some(2.0));
    assert_eq!(h.log,["0600f6d0","own_speed","count","speed2","speed1","speed0","set_speed"]);
    let mut s=State{playback_speed:Some(11.0),..Default::default()};
    let mut h=H{own:(false,1.0),behaviours:vec![(false,8.0)],..Default::default()};
    assert!(!s.update_playback(1,&mut h).unwrap());assert_eq!(s.playback_speed,Some(11.0));assert!(!h.log.iter().any(|x|x=="set_speed"));
}

#[test]
fn playback_floor_and_nan_follow_native_comparison_and_setter_errors_propagate() {
    for (input,expected) in [(-9.0,0.01),(0.001,0.01),(3.0,3.0)] {
        let mut s=State::default();let mut h=H{own:(true,input),..Default::default()};
        assert!(s.update_playback(1,&mut h).unwrap());assert_eq!(s.playback_speed,Some(expected));
    }
    let mut s=State::default();let mut h=H{own:(true,f32::NAN),..Default::default()};s.update_playback(1,&mut h).unwrap();
    assert!(s.playback_speed.unwrap().is_nan());
    let mut s=State{playback_speed:Some(12.0),..Default::default()};
    let mut h=H{own:(true,3.0),fail:Some("set_speed".into()),..Default::default()};
    assert!(s.update_playback(1,&mut h).is_err());assert_eq!(s.playback_speed,Some(12.0));
}

#[test]
fn unity_null_owner_skips_owner_callbacks_but_still_calls_base_and_duration() {
    let mut s=State::default();let mut h=H{exists:false,..Default::default()};s.start_internal(&mut h).unwrap();
    assert!(s.subscriptions.is_empty());assert!(!h.log.iter().any(|x|x.starts_with("sub")||x=="owner_start"));
    assert!(h.log.iter().any(|x|x=="invoke"));assert_eq!(s.duration_snapshot,Some(h.duration));
}

#[test]
fn subscription_failure_keeps_prior_registrations_and_never_invokes_later_callbacks() {
    let mut s=State::default();let mut h=H{fail:Some("sub26".into()),..Default::default()};
    assert!(s.start_internal(&mut h).is_err());assert_eq!(s.subscriptions,[(20,0x670),(25,0x680)]);
    assert_eq!(s.duration_snapshot,None);assert!(!h.log.iter().any(|x|x=="owner_start"||x=="callback_field"));
}

#[test]
fn delegate_null_unknown_and_synchronous_interrupt_remain_distinct() {
    let mut s=State::default();let mut h=H{callback:None,..Default::default()};s.start_internal(&mut h).unwrap();
    assert!(!h.log.iter().any(|x|x=="invoke"));assert_eq!(s.duration_snapshot,Some(h.duration));
    let mut s=State::default();let mut h=H{fail:Some("callback_field".into()),..Default::default()};
    assert!(s.start_internal(&mut h).is_err());assert_eq!(s.duration_snapshot,None);
    let mut s=State::default();let mut h=H{interrupt:true,..Default::default()};s.start_internal(&mut h).unwrap();
    assert_eq!(s.is_casting,Some(false));assert_eq!(s.duration_snapshot,Some(h.duration));
}

fn battle(mask:u32,native:bool)->crate::battle::Battle<crate::event::NullSink>{
    crate::battle::Battle::new_with(crate::c10e_tests::data().unwrap(),
        &crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_b-2","rogue_1"),crate::event::NullSink,false,
        crate::battle::BattleOpts{..Default::default()}).unwrap()
}
fn until_start(b:&mut crate::battle::Battle<crate::event::NullSink>){
    for _ in 0..36000{b.tick();if !b.active_buff_starts.is_empty(){return;}}panic!("native source start must execute");
}

#[test]
fn actual_start_produces_native_fields_then_refuses_audio_without_parent_or_spell() {
    let mut b=battle(0,true);until_start(&mut b);
    let (&(u,i),s)=b.active_buff_starts.first_key_value().unwrap();
    assert_eq!(s.is_casting,Some(true));assert_eq!(s.cast_frame,Some(b.frame));assert_eq!(s.attack_finished,Some(false));
    assert_eq!(s.playback_speed,None);assert_eq!(s.duration_snapshot,None);assert!(s.subscriptions.is_empty());
    assert!(!s.completed);assert!(s.failure.as_ref().unwrap().contains("Ability.Options.signalId"));
    assert!(b.active_buff_is_casting(u,i).unwrap(),"real field remains true even when a later dependency throws");
    assert!(b.active_buff_waits.is_empty());assert!(b.active_buff_spell_states.is_empty());assert!(b.active_buff_casts.is_empty());
    assert!(!b.native_coroutines.iter().any(|(_,t)|matches!(t,crate::common_ability::NativeCoroutineTarget::ActiveBuff{..})));
    let old=s.clone();let cd=b.world.enemy_skill_cd[u as usize][i];b.tick();
    assert_eq!(b.active_buff_starts[&(u,i)].cast_frame,old.cast_frame);assert_eq!(b.world.enemy_skill_cd[u as usize][i],cd);
}

#[test]
fn start_precedes_coroutine_clock_selection_and_missing_clock_cannot_skip_it() {
    let mut b=battle(0,false);until_start(&mut b);
    let s=b.active_buff_starts.first_key_value().unwrap().1;
    assert_eq!(s.is_casting,Some(true));assert!(s.failure.as_ref().unwrap().contains("Options.signalId"));
    assert!(b.active_buff_waits.is_empty());
    let mut old=battle(16,false);
    for _ in 0..2500{old.tick();}
    assert!(old.active_buff_starts.is_empty());assert!(old.refused.iter().any(|(_,s)|s.contains("coroutine clock unavailable")));
}

#[test]
fn explicit_start_rollback_retains_the_prior_parent_candidate_and_default_isolation() {

    let mut b=battle(16|1024,true);
    for _ in 0..36000{b.tick();if !b.active_buff_waits.is_empty(){break;}}
    assert!(b.active_buff_starts.is_empty());assert!(!b.active_buff_spell_states.is_empty());
    let (&(u,i),p)=b.active_buff_waits.first_key_value().unwrap();
    assert!(p.failure.as_ref().unwrap().contains("isCasting producer missing"));assert!(b.active_buff_is_casting(u,i).is_err());
    let mut b=battle(49152|2,true);for _ in 0..2500{b.tick();}
    assert!(b.active_buff_starts.is_empty());assert!(b.active_buff_waits.is_empty());assert!(b.active_buff_spell_states.is_empty());
}
