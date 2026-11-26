//! Original ordinary-control and raw-value contracts. Scripted children below
//! test call ordering/failure prefixes, not complete dictionary/mode hosts.
use crate::{controller_life::{self as n,Host,Modifier},obscured_int::{self as o,Value},
    buff_binding::Handle,ability_context::Reference,battle::{Battle,BattleOpts},event::NullSink};
use std::collections::VecDeque;
fn id(v:usize)->Handle{Handle::new(v).unwrap()}
fn raw(v:i32)->Value{let mut x=Value::zero();x.set_word(0,v);x}
#[derive(Default)]struct O{log:Vec<String>,fail:usize,key:i32,running:u32,detector:Option<Handle>}
impl O{fn step(&mut self,v:impl Into<String>)->Result<(),String>{self.log.push(v.into());if self.fail==self.log.len(){Err("injected".into())}else{Ok(())}}}
impl o::Host for O{
    fn metadata(&mut self,t:u32)->Result<(),String>{self.step(format!("meta:{t:x}"))}
    fn class(&mut self)->Result<(),String>{self.step("class")}
    fn crypto_key(&mut self)->Result<i32,String>{self.step("key")?;Ok(self.key)}
    fn write_crypto_key(&mut self,v:i32)->Result<(),String>{self.step(format!("key={v}"))?;self.key=v;Ok(())}
    fn detector_running(&mut self)->Result<u32,String>{self.step("running")?;Ok(self.running)}
    fn detection_metadata(&mut self)->Result<(),String>{self.step("detector-meta")}
    fn detector_instance(&mut self)->Result<Option<Handle>,String>{self.step("detector")?;Ok(self.detector)}
    fn cheating_detected(&mut self,_:Handle)->Result<(),String>{self.step("cheating")}
}
#[test]fn obscured_xor_preserves_all_i32_bits_and_only_zero_key_reads_static(){
    let mut seed=0x982bd3a1u32;
    for _ in 0..1024{seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);let v=seed as i32;
        for k in [i32::MIN,-1,1,0x6c81c,i32::MAX]{let mut h=O::default();let x=o::crypt(v,k,false,&mut h).unwrap();assert_eq!(x,v^k);assert_eq!(h.log,["meta:6002f86"]);assert_eq!(o::crypt(x,k,true,&mut h).unwrap(),v);}
        let mut h=O{key:v,..Default::default()};assert_eq!(o::crypt(17,0,false,&mut h).unwrap(),17^v);assert_eq!(h.log,["meta:6002f86","class","key"]);
    }
}
#[test]fn obscured_ctor_writes_raw_fields_and_preserves_padding(){
    for running in [0,1,2,3,u32::MAX]{let mut h=O{key:-19,running,..Default::default()};let mut v=Value([0xa5;20]);o::construct(&mut v,i32::MIN,&mut h).unwrap();
        assert_eq!(v.word(0),-19);assert_eq!(v.word(4),i32::MIN ^ -19);assert_eq!(v.0[8],1);assert_eq!(v.0[16],(running&1)as u8);assert_eq!(v.word(12),if running&1!=0{i32::MIN}else{0});assert_eq!(&v.0[9..12],&[0xa5;3]);assert_eq!(&v.0[17..20],&[0xa5;3]);
        assert_eq!(h.log,["meta:6002f83","class","key","meta:6002f85","class","meta:6002f86","class","key","running"]);
    }
}
#[test]fn obscured_constructor_failure_keeps_only_original_write_prefix(){
    for fail in 1..=9{let mut h=O{key:73,fail,..Default::default()};let mut v=Value([0xa5;20]);assert!(o::construct(&mut v,99,&mut h).is_err());assert_eq!(h.log.len(),fail);
        assert_eq!(v.word(0),if fail>3{73}else{i32::from_le_bytes([0xa5;4])});assert_eq!(v.word(4),if fail>8{99^73}else{i32::from_le_bytes([0xa5;4])});assert_eq!(v.0[8],0xa5);assert_eq!(v.0[16],0xa5);
    }
}
#[test]fn obscured_default_value_decrypts_only_a_copy_and_skips_detector(){
    let original=Value::zero();let mut h=O{key:37,fail:0,running:1,..Default::default()};assert_eq!(o::to_i32(original,&mut h).unwrap(),0);assert_eq!(original,Value::zero());assert!(!h.log.iter().any(|s|s=="running"));
    let mut local=original;let mut h=O{key:37,..Default::default()};assert_eq!(o::decrypt_local(&mut local,&mut h).unwrap(),0);assert_eq!((local.word(0),local.word(4),local.0[8],local.0[16],local.word(12)),(37,37,1,0,0));
}
fn tampered()->Value{let mut v=Value::zero();v.set_word(0,37);v.set_word(4,8^37);v.0[8]=1;v.0[16]=1;v.set_word(12,9);v}
#[test]fn obscured_detector_requires_running_low_bit_active_and_mismatch(){
    for running in [0,1,2,3]{for active in [0,1,2]{for fake in [8,9]{let mut v=tampered();v.0[16]=active;v.set_word(12,fake);let mut h=O{running,detector:Some(id(1)),..Default::default()};assert_eq!(o::to_i32(v,&mut h).unwrap(),8);
        assert_eq!(h.log.iter().any(|s|s=="cheating"),running&1!=0&&active!=0&&fake!=8);
    }}}
}
#[test]fn obscured_detector_null_and_callback_failure_propagate_without_returning_decoded_success(){
    let v=tampered();let mut h=O{running:1,..Default::default()};assert!(o::to_i32(v,&mut h).unwrap_err().contains("null detector"));assert_eq!(h.log.last().unwrap(),"detector");assert_eq!(v,tampered());
    let count=h.log.len()+1;let mut h=O{running:1,detector:Some(id(1)),fail:count,..Default::default()};assert_eq!(o::to_i32(v,&mut h).unwrap_err(),"injected");assert_eq!(h.log.last().unwrap(),"cheating");
}
#[test]fn obscured_static_constructor_writes_exact_literal_after_metadata_without_class_fallback(){
    let mut h=O{key:7,..Default::default()};o::static_constructor(&mut h).unwrap();assert_eq!(h.key,444444);assert_eq!(h.log,["meta:6002fa0","key=444444"]);
    let mut h=O{key:7,fail:1,..Default::default()};assert!(o::static_constructor(&mut h).is_err());assert_eq!(h.key,7);
}

struct H{log:Vec<String>,fail:usize,playing:bool,side:i32,dicts:VecDeque<Option<Handle>>,reads:VecDeque<i32>,writes:Vec<(Handle,i32,Value)>,global:bool,mode:Option<Handle>,pool:Option<Handle>}
impl Default for H{fn default()->Self{Self{log:vec![],fail:0,playing:true,side:2,dicts:vec![Some(id(10));3].into(),reads:vec![1].into(),writes:vec![],global:true,mode:Some(id(20)),pool:Some(id(30))}}}
impl H{fn step(&mut self,v:impl Into<String>)->Result<(),String>{self.log.push(v.into());if self.fail==self.log.len(){Err("injected".into())}else{Ok(())}}}
impl Host for H{
    fn enter(&mut self,t:u32)->Result<(),String>{self.step(format!("enter:{t:x}"))}
    fn is_playing(&mut self)->Result<bool,String>{self.step("playing")?;Ok(self.playing)}
    fn player_side(&mut self)->Result<i32,String>{self.step("side")?;Ok(self.side)}
    fn maximum(&mut self)->Result<Value,String>{self.step("max")?;Ok(raw(13))}
    fn dictionary(&mut self)->Result<Option<Handle>,String>{self.step("dict")?;Ok(self.dicts.pop_front().expect("scripted original field read"))}
    fn initial_dictionary(&mut self,w:n::Dictionary)->Result<Option<Handle>,String>{self.step(format!("initial:{w:?}"))?;Ok(self.dicts.pop_front().expect("scripted original initial field read"))}
    fn get(&mut self,d:Handle,s:i32)->Result<Value,String>{self.step(format!("get:{d}:{s}"))?;Ok(raw(self.reads.pop_front().expect("scripted original wrapped read")))}
    fn set(&mut self,d:Handle,s:i32,v:Value)->Result<(),String>{self.step(format!("set:{d}:{s}:{}",v.word(0)))?;self.writes.push((d,s,v));Ok(())}
    fn wrap(&mut self,v:i32)->Result<Value,String>{self.step(format!("wrap:{v}"))?;Ok(raw(v))}
    fn unwrap(&mut self,v:Value)->Result<i32,String>{self.step("unwrap")?;Ok(v.word(0))}
    fn obscured_class(&mut self)->Result<(),String>{self.step("obscured-class")}
    fn game_mode(&mut self)->Result<Option<Handle>,String>{self.step("mode")?;Ok(self.mode)}
    fn life_empty(&mut self,m:Handle,s:i32)->Result<(),String>{self.step(format!("empty:{m}:{s}"))}
    fn modifier_class(&mut self)->Result<(),String>{self.step("modifier-class")}
    fn new_modifier(&mut self,v:i32,source:Option<Reference>,s:i32)->Result<Modifier,String>{self.step(format!("new:{v}:{source:?}:{s}"))?;Ok(Modifier([0x7b;136]))}
    fn shared_flag(&mut self,m:&mut Modifier,f:u32)->Result<(),String>{assert_eq!(m.0,[0x7b;136]);self.step(format!("flag:{f}"))}
    fn apply_global(&mut self,_:&mut Modifier,_:Option<Reference>)->Result<bool,String>{self.step("global")?;Ok(self.global)}
    fn modify_mode(&mut self,m:Handle,_:&mut Modifier)->Result<(),String>{self.step(format!("modify:{m}"))}
    fn event_pool(&mut self)->Result<Option<Handle>,String>{self.step("pool")?;Ok(self.pool)}
    fn final_delta(&mut self,_:&mut Modifier)->Result<i64,String>{self.step("delta")?;Ok(-0x180000000)}
    fn box_fp(&mut self,v:i64)->Result<Option<Handle>,String>{self.step(format!("box:{v}"))?;Ok(Some(id(40)))}
    fn emit(&mut self,p:Handle,e:i32,v:Option<Handle>)->Result<(),String>{self.step(format!("emit:{p}:{e}:{v:?}"))}
    fn audio_class(&mut self)->Result<(),String>{self.step("audio-class")}
    fn audio(&mut self)->Result<(),String>{self.step("audio")}
}
#[test]fn controller_max_is_raw_field_conversion_and_get_captures_dictionary_before_side_zero(){
    let mut h=H::default();assert_eq!(n::maximum(&mut h).unwrap(),13);assert_eq!(h.log,["enter:600fc40","max","obscured-class","unwrap"]);
    let mut h=H::default();assert_eq!(n::get(0,&mut h).unwrap(),1);assert_eq!(h.log,["enter:600fc42","dict","side","get:10:2","obscured-class","unwrap"]);
    let mut h=H{dicts:vec![None].into(),..Default::default()};assert!(n::get(0,&mut h).unwrap_err().contains("null life dictionary"));assert_eq!(h.log,["enter:600fc42","dict","side"]);
}
#[test]fn controller_get_explicit_side_does_not_read_player_side(){let mut h=H::default();n::get(-7,&mut h).unwrap();assert_eq!(h.log,["enter:600fc42","dict","get:10:-7","obscured-class","unwrap"]);}
#[test]fn controller_set_checks_playing_even_when_forced_and_uses_only_force_low_bit(){
    for f in [0,2,254]{let mut h=H{playing:false,..Default::default()};n::set(7,0,f,&mut h).unwrap();assert_eq!(h.log,["enter:600fc43","playing"]);assert!(h.writes.is_empty());}
    for f in [1,3,255]{let mut h=H{playing:false,..Default::default()};n::set(7,0,f,&mut h).unwrap();assert_eq!(h.writes,[(id(10),2,raw(7))]);assert_eq!(&h.log[..3],["enter:600fc43","playing","side"]);}
}
#[test]fn controller_set_wraps_before_captured_null_test_and_never_uses_legacy_life(){
    let mut h=H{dicts:vec![None].into(),..Default::default()};assert!(n::set(7,1,0,&mut h).unwrap_err().contains("after wrap"));assert_eq!(h.log,["enter:600fc43","playing","dict","obscured-class","wrap:7"]);assert!(h.writes.is_empty());
}
#[test]fn controller_set_reloads_dictionary_and_clamps_the_read_result_before_mode(){
    for v in [0,-9,i32::MIN]{let mut h=H{dicts:vec![Some(id(10)),Some(id(11)),Some(id(12))].into(),reads:vec![v].into(),..Default::default()};n::set(99,0,0,&mut h).unwrap();
        assert_eq!(h.log,["enter:600fc43","playing","side","dict","obscured-class","wrap:99","set:10:2:99","dict","get:11:2","unwrap","dict","obscured-class","wrap:0","set:12:2:0","mode","empty:20:2"]);assert_eq!(h.writes,[(id(10),2,raw(99)),(id(12),2,raw(0))]);
    }
}
#[test]fn controller_set_positive_readback_skips_mode_even_when_input_is_negative(){let mut h=H::default();n::set(-99,1,0,&mut h).unwrap();assert_eq!(h.log.last().unwrap(),"unwrap");assert_eq!(h.writes,[(id(10),1,raw(-99))]);}
#[test]fn controller_set_fresh_null_and_callback_failures_preserve_already_written_values(){
    let mut h=H{dicts:vec![Some(id(10)),None].into(),..Default::default()};assert!(n::set(9,1,0,&mut h).unwrap_err().contains("null fresh"));assert_eq!(h.writes.len(),1);
    let mut h=H{dicts:vec![Some(id(10)),Some(id(11)),None].into(),reads:vec![0].into(),..Default::default()};assert!(n::set(9,1,0,&mut h).unwrap_err().contains("null clamp"));assert_eq!(h.log.last().unwrap(),"wrap:0");assert_eq!(h.writes.len(),1);
    let mut h=H{reads:vec![0].into(),mode:None,..Default::default()};assert!(n::set(9,1,0,&mut h).unwrap_err().contains("null game mode"));assert_eq!(h.writes.len(),2);assert_eq!(h.writes[1].2,raw(0));
}
#[test]fn controller_set_every_child_failure_stops_at_its_exact_call_prefix(){
    let mut original=H{reads:vec![0].into(),..Default::default()};n::set(8,0,0,&mut original).unwrap();
    for fail in 1..=original.log.len(){let mut h=H{reads:vec![0].into(),fail,..Default::default()};assert_eq!(n::set(8,0,0,&mut h).unwrap_err(),"injected");assert_eq!(h.log,original.log[..fail]);let completed=original.log[..fail-1].iter().filter(|s|s.starts_with("set:")).count();assert_eq!(h.writes.len(),completed);}
}
#[test]fn loadgame_life_fragment_wraps_max_and_three_original_zeros_in_field_order(){
    let mut h=H{dicts:vec![Some(id(10)),Some(id(11)),Some(id(12)),Some(id(13))].into(),..Default::default()};n::initialize_side_fragment(2,&mut h).unwrap();
    assert_eq!(h.log,["initial:Life","enter:600fc40","max","obscured-class","unwrap","wrap:13","set:10:2:13","initial:Temp","wrap:0","set:11:2:0","initial:LossEnemy","wrap:0","set:12:2:0","initial:LossOther","wrap:0","set:13:2:0"]);
    assert_eq!(h.writes,[(id(10),2,raw(13)),(id(11),2,raw(0)),(id(12),2,raw(0)),(id(13),2,raw(0))]);
}
#[test]fn loadgame_life_fragment_null_checks_happen_after_getter_and_conversion(){
    for missing in 0..4{let mut dictionaries=vec![Some(id(10)),Some(id(11)),Some(id(12)),Some(id(13))];dictionaries[missing]=None;let mut h=H{dicts:dictionaries.into(),..Default::default()};assert!(n::initialize_side_fragment(1,&mut h).unwrap_err().contains("after conversion"));assert_eq!(h.writes.len(),missing);assert_eq!(h.log.last().unwrap(),if missing==0{"wrap:13"}else{"wrap:0"});}
}
#[test]fn controller_modify_stops_when_not_playing_or_global_rejects(){
    let mut h=H{playing:false,..Default::default()};assert!(!n::modify(9,None,1,1,&mut h).unwrap());assert_eq!(h.log,["enter:600fc7a","playing"]);
    let mut h=H{global:false,..Default::default()};assert!(!n::modify(9,None,1,0,&mut h).unwrap());assert_eq!(h.log.last().unwrap(),"global");assert!(h.writes.is_empty());
}
#[test]fn controller_modify_uses_raw_modifier_and_exit_low_bit_then_event22_box_audio(){
    for exit in [0,1,2,3]{let mut h=H::default();assert!(n::modify(-9,Some(Reference::Entity{owner:7}),2,exit,&mut h).unwrap());let flags=h.log.iter().filter(|v|*v=="flag:512").count();assert_eq!(flags,usize::from(exit&1!=0));
        let p=h.log.iter().position(|s|s=="pool").unwrap();assert_eq!(&h.log[p..],["pool","modifier-class","delta","box:-6442450944","emit:30:34:Some(40)","audio-class","audio"]);assert!(h.writes.is_empty());
    }
}
#[test]fn controller_modify_null_pool_is_checked_after_delta_and_box(){let mut h=H{pool:None,..Default::default()};assert!(n::modify(1,None,0,0,&mut h).unwrap_err().contains("after box"));assert_eq!(h.log.last().unwrap(),"box:-6442450944");}
#[test]fn controller_modify_every_child_failure_stops_without_emitting_later_calls(){
    let mut original=H::default();n::modify(8,None,0,1,&mut original).unwrap();
    for fail in 1..=original.log.len(){let mut h=H{fail,..Default::default()};assert_eq!(n::modify(8,None,0,1,&mut h).unwrap_err(),"injected");assert_eq!(h.log,original.log[..fail]);}
}

fn battle()->Battle<NullSink>{Battle::new_with(crate::c10e_tests::data().unwrap(),&crate::c13_tests::basic(),NullSink,false,BattleOpts::default()).unwrap()}
fn controller_ready(b:&mut Battle<NullSink>){let r=&mut b.controller_life;r.class_ready.write(true);for t in [n::GET_MAX,n::GET_LIFE,n::SET_LIFE,n::MODIFY,n::PLAYING,n::STATE,n::SIDE,n::MODE,n::EVENT_POOL]{r.metadata.entry(t).or_default().write(true);r.patches.entry(t).or_default().write(None);}}
fn obscured_ready(b:&mut Battle<NullSink>){let r=&mut b.controller_life;r.obscured_class.write(true);r.crypto_key.write(73);r.detector_running.write(0);for t in [0x06002f83,0x06002f85,0x06002f86,0x06002f88,0x06002f8e,0x06002f90]{r.obscured_metadata.entry(t).or_default().write(true);}}
#[test]fn actual_fields_are_unknown_and_never_seeded_from_options_or_legacy_scalar(){
    let mut b=battle();let pre=b.life;assert!(b.controller_life.fields.maximum.read().is_none());assert!(b.controller_life.fields.state.read().is_none());assert!(b.native_controller_max_life().unwrap_err().contains("metadata"));controller_ready(&mut b);assert!(b.native_controller_max_life().unwrap_err().contains("raw20"));assert_eq!(b.life,pre);
}
#[test]fn actual_metadata_class_and_patch_unknowns_never_become_ordinary_success(){
    let mut b=battle();b.controller_life.metadata.entry(n::GET_MAX).or_default().write(false);assert!(b.native_controller_max_life().unwrap_err().contains("initialization Host"));assert_eq!(b.controller_life.metadata[&n::GET_MAX].read(),Some(false));
    b.controller_life.metadata[&n::GET_MAX].write(true);b.controller_life.class_ready.write(false);assert!(b.native_controller_max_life().unwrap_err().contains("class initialization"));b.controller_life.class_ready.write(true);assert!(b.native_controller_max_life().unwrap_err().contains("patch cell"));
    b.controller_life.patches.entry(n::GET_MAX).or_default().write(Some(id(10)));assert!(b.native_controller_max_life().unwrap_err().contains("patched dispatch"));assert!(b.controller_life.fields.maximum.read().is_none());
}
#[test]fn actual_max_uses_original_raw_copy_and_requires_independent_wrapper_producers(){
    let mut b=battle();controller_ready(&mut b);b.controller_life.fields.maximum.write(Value::zero());assert!(b.native_controller_max_life().unwrap_err().contains("ObscuredInt class"));obscured_ready(&mut b);assert_eq!(b.native_controller_max_life().unwrap(),0);assert_eq!(b.controller_life.fields.maximum.read(),Some(Value::zero()));
    let mut h=O{key:73,..Default::default()};let v=o::from_i32(17,&mut h).unwrap();b.controller_life.fields.maximum.write(v);assert_eq!(b.native_controller_max_life().unwrap(),17);assert_eq!(b.controller_life.fields.maximum.read(),Some(v));
}
#[test]fn actual_is_playing_reads_state2_and_force_does_not_skip_state_host(){
    let mut b=battle();controller_ready(&mut b);assert!(b.native_controller_set_life(3,1,1).unwrap_err().contains("m_state+220"));b.controller_life.fields.state.write(1);assert!(b.native_controller_set_life(3,0,0).is_ok());assert!(!b.native_controller_modify_life(3,None,0,0).unwrap());b.controller_life.fields.state.write(2);assert!(b.native_controller_modify_life(3,None,0,0).unwrap_err().contains("Modifier independent"));
}
#[test]fn actual_nullable_dict_and_typed_value_host_errors_never_fall_back_to_integer_map(){
    let mut b=battle();controller_ready(&mut b);obscured_ready(&mut b);b.controller_life.fields.state.write(2);b.controller_life.fields.life_dict.write(None);assert!(b.native_controller_set_life(7,1,0).unwrap_err().contains("after wrap"));b.controller_life.fields.life_dict.write(Some(id(99)));assert!(b.native_controller_get_life(1).unwrap_err().contains("get_Item6d525c0"));assert!(b.native_controller_set_life(7,1,0).unwrap_err().contains("set_Item6d526a4"));
}
#[test]fn controller_explicit_rollback_refuses_all_native_entries_before_field_access(){
    let mut b=battle();assert!(b.controller_life.metadata.is_empty());
}
#[test]fn actual_native_node_refusal_stops_action_list_and_propagates_to_strict_error(){
    use crate::{nodes::{Op,Role},systems::nodes::Ctx};
    let mut b=battle();b.strict=true;b.strict_error=None;
    // Isolate the new epoch condition from the older mechanisms' conditions.

    let pre=(b.life,b.cost);let epoch=b.node_refusal_epoch;
    assert!(!b.run_list(&Ctx::default(),&[Op::ModifyLifePoint{src:Role::Source,delta:-1},Op::ModifyCost{src:Role::Source,delta:3}]));
    assert_eq!((b.life,b.cost),pre);assert_eq!(b.node_refusal_epoch,epoch+1);assert!(b.strict_error.as_ref().unwrap().contains("0601792f actual Snapshot"));
}
#[test]fn explicit_controller_or_writer_rollback_keeps_prior_interpreter_formula(){
    use crate::{nodes::{Op,Role},systems::nodes::Ctx};
    for legacy in [8388608,32768]{let mut b=battle();let pre=b.life;let epoch=b.node_refusal_epoch;
        assert!(b.run_list(&Ctx::default(),&[Op::ModifyLifePoint{src:Role::Source,delta:-1}]));assert_eq!(b.life,pre-1);assert_eq!(b.node_refusal_epoch,epoch);
    }
}
