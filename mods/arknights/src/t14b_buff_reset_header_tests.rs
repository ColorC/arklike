use crate::{ability_context::{Pointer,Reference},buff_binding::{self,Handle,ResetHost},buff_reset_header::{self as r,Args,Config,ConfigHost,Host,Slot}};
use std::{collections::VecDeque,num::NonZeroUsize};
fn id(n:usize)->Handle{NonZeroUsize::new(n).unwrap()}
fn args()->Args{Args{config:Config{template:Some(id(2)),data:Some(id(1))},container:Some(id(3)),source:Some(Reference::Entity{owner:4}),ability:Some(Reference::Ability{owner:5,index:0,enemy_skill:false}),projectile:Some(Reference::Object(std::num::NonZeroU64::new(6).unwrap())),extra_blackboard:Some(id(7)),extra_blackboard2:Some(id(8))}}
struct H {
    cfg:Config,fields:buff_binding::Fields,log:Vec<String>,fail:Option<usize>,
    override_effect:Option<Handle>,template_effect:Option<Handle>,override_priority:u8,
    data_reads:VecDeque<Option<Handle>>,change_after_string:bool,change_after_priority:bool,
    unity:bool,character:bool,array:Option<Handle>,lengths:VecDeque<i32>,
    hooks:VecDeque<(bool,Option<Handle>)>,change_audio:bool,
}
impl H {
    fn new()->Self{Self{cfg:args().config,fields:Default::default(),log:vec![],fail:None,override_effect:Some(id(11)),template_effect:Some(id(12)),override_priority:2,data_reads:VecDeque::new(),change_after_string:false,change_after_priority:false,unity:true,character:true,array:Some(id(30)),lengths:VecDeque::from([2,2]),hooks:VecDeque::from([(false,Some(id(90))),(true,None)]),change_audio:false}}
    fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.fail==Some(self.log.len()-1){Err("injected child failure".into())}else{Ok(())}}
    fn audio_on(&mut self){self.fields.header.audio.write(Some(id(13)));}
}
impl ResetHost for H{
    fn enter(&mut self)->Result<(),String>{self.step("enter")}
    fn write_data(&mut self,v:Option<Handle>)->Result<(),String>{self.step("bind_data")?;self.fields.data.write(v);Ok(())}
    fn data_barrier(&mut self)->Result<(),String>{self.step("data_barrier")}
    fn write_container(&mut self,v:Option<Handle>)->Result<(),String>{self.step("bind_container")?;self.fields.container.write(v);Ok(())}
    fn container_barrier(&mut self)->Result<(),String>{self.step("container_barrier")}
}
impl ConfigHost for H{
    fn config_data(&mut self)->Result<Option<Handle>,String>{self.step("config_data")?;Ok(self.data_reads.pop_front().unwrap_or(self.cfg.data))}
    fn config_template(&mut self)->Result<Option<Handle>,String>{self.step("config_template")?;Ok(self.cfg.template)}
    fn override_effect(&mut self,d:Handle)->Result<Option<Handle>,String>{self.step(format!("override_effect:{d}"))?;Ok(if d==id(9){Some(id(19))}else{self.override_effect})}
    fn template_effect(&mut self,t:Handle)->Result<Option<Handle>,String>{self.step(format!("template_effect:{t}"))?;Ok(self.template_effect)}
    fn string_empty(&mut self,s:Option<Handle>)->Result<bool,String>{self.step(format!("empty:{s:?}"))?;if self.change_after_string{self.cfg.data=Some(id(9));}Ok(s.is_none()||s==Some(id(99)))}
    fn override_priority(&mut self,d:Handle)->Result<u8,String>{self.step(format!("override_priority:{d}"))?;if self.change_after_priority{self.cfg.data=Some(id(9));}Ok(self.override_priority)}
    fn data_priority(&mut self,d:Handle)->Result<i32,String>{self.step(format!("data_priority:{d}"))?;Ok(-12)}
    fn template_priority(&mut self,t:Handle)->Result<i32,String>{self.step(format!("template_priority:{t}"))?;Ok(14)}
}
impl Host for H {
    fn data_key(&mut self,d:Handle)->Result<Option<Handle>,String>{self.step(format!("data_key:{d}"))?;Ok(Some(id(10)))}
    fn set_key(&mut self,s:Option<Handle>)->Result<(),String>{self.step("set_key")?;self.fields.header.key.write(s);Ok(())}
    fn set_effect(&mut self,s:Option<Handle>)->Result<(),String>{self.step("set_effect")?;self.fields.header.effect.write(s);Ok(())}
    fn data_direction(&mut self,d:Handle)->Result<u8,String>{self.step(format!("direction:{d}"))?;Ok(3)}
    fn set_direction(&mut self,v:u8)->Result<(),String>{self.step("set_direction")?;self.fields.header.direction.write(v&1);Ok(())}
    fn set_priority(&mut self,v:i32)->Result<(),String>{self.step("set_priority")?;self.fields.header.priority.write(v);Ok(())}
    fn data_audio(&mut self,d:Handle)->Result<Option<Handle>,String>{self.step(format!("data_audio:{d}"))?;Ok(self.fields.header.audio.read().flatten())}
    fn set_audio(&mut self,s:Option<Handle>)->Result<(),String>{self.step(format!("set_audio:{s:?}"))?;self.fields.header.audio.write(s);Ok(())}
    fn audio(&mut self)->Result<Option<Handle>,String>{self.step("get_audio")?;Ok(self.fields.header.audio.read().unwrap())}
    fn source_unity_nonnull(&mut self,s:Option<Reference>)->Result<bool,String>{self.step(format!("unity:{s:?}"))?;Ok(self.unity)}
    fn source_is_character(&mut self,s:Reference)->Result<bool,String>{self.step(format!("character:{s:?}"))?;Ok(self.character)}
    fn audio_targets(&mut self)->Result<Option<Handle>,String>{self.step("audio_array")?;Ok(self.array)}
    fn audio_length(&mut self,a:Handle)->Result<i32,String>{self.step(format!("audio_length:{a}"))?;Ok(self.lengths.pop_front().unwrap_or(0))}
    fn audio_target(&mut self,a:Handle,i:u32)->Result<Option<Handle>,String>{self.step(format!("audio_target:{a}:{i}"))?;Ok(Some(id(40+i as usize)))}
    fn hook_audio(&mut self,s:Reference,signal:Option<Handle>,sub:Option<Handle>)->Result<(bool,Option<Handle>),String>{self.step(format!("hook:{s:?}:{signal:?}:{sub:?}"))?;if self.change_audio{self.fields.header.audio.write(Some(id(50)));}Ok(self.hooks.pop_front().unwrap_or((false,None)))}
    fn wrap(&mut self,s:Slot,o:Option<Reference>)->Result<Pointer,String>{self.step(format!("wrap:{s:?}:{o:?}"))?;Ok(Pointer{object:o,instance:100+s as i32})}
    fn write_pointer(&mut self,s:Slot,p:Pointer)->Result<(),String>{self.step(format!("pointer:{s:?}"))?;match s{Slot::Source=>&self.fields.source,Slot::Ability=>&self.fields.ability,Slot::Projectile=>&self.fields.projectile}.publish(p);Ok(())}
    fn pointer_barrier(&mut self,s:Slot)->Result<(),String>{self.step(format!("barrier:{s:?}"))}
    fn data_gate(&mut self,d:Handle,i:usize)->Result<u8,String>{self.step(format!("gate:{d}:{i}"))?;Ok(2+i as u8*2)}
    fn write_gate(&mut self,i:usize,v:u8)->Result<(),String>{self.step(format!("write_gate:{i}:{v}"))?;self.fields.header.gates[i].write(v);Ok(())}
}
#[test]
fn effect_selector_rereads_data_and_returns_raw_template_null(){
    let mut h=H::new();h.change_after_string=true;assert_eq!(r::effect(&mut h).unwrap(),Some(id(19)));
    assert_eq!(h.log,["config_data","override_effect:1","empty:Some(11)","config_data","override_effect:9"]);
    for empty in [None,Some(id(99))]{let mut h=H::new();h.override_effect=empty;h.template_effect=None;assert_eq!(r::effect(&mut h).unwrap(),None);assert!(h.log.ends_with(&["config_template".into(),"template_effect:2".into()]));}
}
#[test]
fn config_nulls_and_priority_branches_preserve_original_loads(){
    let mut h=H::new();h.change_after_priority=true;assert_eq!(r::priority(&mut h).unwrap(),-12);assert_eq!(h.log,["config_data","override_priority:1","data_priority:1"]);
    let mut h=H::new();h.override_priority=0;assert_eq!(r::priority(&mut h).unwrap(),14);assert_eq!(h.log,["config_data","override_priority:1","config_template","template_priority:2"]);
    let mut h=H::new();h.cfg.data=None;assert!(r::effect(&mut h).unwrap_err().contains("null data"));assert_eq!(h.log,["config_data"]);
    let mut h=H::new();h.cfg.template=None;h.override_effect=None;assert!(r::effect(&mut h).unwrap_err().contains("null template"));
    let mut h=H::new();h.cfg.template=None;h.override_priority=0;assert!(r::priority(&mut h).unwrap_err().contains("null template"));
    let mut h=H::new();h.data_reads=VecDeque::from([Some(id(1)),None]);assert!(r::effect(&mut h).unwrap_err().contains("after string test"));
}
#[test]
fn selector_fallbacks_and_every_fresh_config_null_keep_their_own_failure_prefix(){
    for effect in [true,false]{let mut good=H::new();good.override_effect=None;good.override_priority=0;if effect{r::effect(&mut good).unwrap();}else{r::priority(&mut good).unwrap();}for i in 0..good.log.len(){let mut h=H::new();h.override_effect=None;h.override_priority=0;h.fail=Some(i);let e=if effect{r::effect(&mut h).map(|_|())}else{r::priority(&mut h).map(|_|())};assert_eq!(e.unwrap_err(),"injected child failure");assert_eq!(h.log,good.log[..=i]);}}
    for n in 0..6{let mut h=H::new();h.data_reads=std::iter::repeat_n(Some(id(1)),n).chain([None]).collect();assert!(r::run(args(),&mut h).unwrap_err().contains("null data"));assert_eq!(h.fields.container.read(),Some(args().container));assert!(h.fields.header.gates.iter().all(|g|g.read().is_none()));if n==5{assert!(h.fields.projectile.get().is_some());}}
}
#[test]
fn header_orders_binding_selectors_pointer_publication_and_raw_gate_copies(){
    let mut h=H::new();r::run(args(),&mut h).unwrap();
    assert_eq!(&h.log[..8],["enter","bind_data","data_barrier","bind_container","container_barrier","data_key:1","set_key","config_data"]);
    assert_eq!(h.fields.header.key.read(),Some(Some(id(10))));assert_eq!(h.fields.header.effect.read(),Some(Some(id(11))));assert_eq!(h.fields.header.direction.read(),Some(1));assert_eq!(h.fields.header.priority.read(),Some(-12));
    assert_eq!(h.fields.source.get(),Some(Pointer{object:args().source,instance:100}));assert_eq!(h.fields.ability.get().unwrap().instance,101);assert_eq!(h.fields.projectile.get().unwrap().instance,102);
    for i in 0..7{assert_eq!(h.fields.header.gates[i].read(),Some(2+i as u8*2));}
    let p=h.log.iter().position(|s|s.starts_with("wrap:Source")).unwrap();assert_eq!(h.log[p+1],"pointer:Source");assert_eq!(h.log[p+2],"barrier:Source");assert_eq!(h.log[p+4],"pointer:Ability");assert!(!h.log.iter().any(|s|s.starts_with("unity:")));
}
#[test]
fn null_data_checks_after_both_stores_and_does_not_touch_header(){
    let mut a=args();a.config.data=None;let mut h=H::new();assert!(r::run(a,&mut h).unwrap_err().contains("after binding"));assert_eq!(h.log,["enter","bind_data","data_barrier","bind_container","container_barrier"]);assert_eq!(h.fields.data.read(),Some(None));assert_eq!(h.fields.container.read(),Some(a.container));assert!(h.fields.header.key.read().is_none());
}
#[test]
fn audio_short_circuits_empty_unity_raw_null_and_character_in_order(){
    for (audio,unity,source,character,expected) in [(Some(id(99)),true,args().source,true,0),(Some(id(13)),false,args().source,true,1),(Some(id(13)),true,None,true,1),(Some(id(13)),true,args().source,false,2)]{
        let mut h=H::new();h.fields.header.audio.write(audio);h.unity=unity;h.character=character;let mut a=args();a.source=source;r::run(a,&mut h).unwrap();assert_eq!(h.log.iter().filter(|s|s.starts_with("unity:")||s.starts_with("character:")).count(),expected);assert!(!h.log.iter().any(|s|s=="audio_array"));
    }
}
#[test]
fn audio_reloads_subsignal_and_length_and_uses_handled_null_second_out(){
    let mut h=H::new();h.audio_on();h.change_audio=true;r::run(args(),&mut h).unwrap();
    let hooks:Vec<_>=h.log.iter().filter(|s|s.starts_with("hook:")).cloned().collect();assert_eq!(hooks,["hook:Entity { owner: 4 }:Some(40):Some(13)","hook:Entity { owner: 4 }:Some(41):Some(50)"]);
    assert_eq!(h.log.iter().filter(|s|s.starts_with("audio_length:")).count(),2);assert_eq!(h.fields.header.audio.read(),Some(None));assert!(h.fields.source.get().is_some());
}
#[test]
fn audio_false_callback_shrinking_length_stops_and_null_array_preserves_header(){
    let mut h=H::new();h.audio_on();h.lengths=VecDeque::from([2,0]);r::run(args(),&mut h).unwrap();assert_eq!(h.log.iter().filter(|s|s.starts_with("hook:")).count(),1);assert_eq!(h.fields.header.audio.read(),Some(Some(id(13))));
    let mut h=H::new();h.audio_on();h.array=None;assert!(r::run(args(),&mut h).unwrap_err().contains("null audio signal array"));assert_eq!(h.fields.header.priority.read(),Some(-12));assert!(h.fields.source.get().is_none());
    let mut h=H::new();h.audio_on();h.lengths=VecDeque::from([0]);r::run(args(),&mut h).unwrap();assert!(!h.log.iter().any(|s|s.starts_with("hook:")));
}
#[test]
fn every_child_failure_retains_exact_prefix_without_cleanup_or_continuation(){
    for audio in [false,true]{let mut good=H::new();if audio{good.audio_on();}r::run(args(),&mut good).unwrap();for i in 0..good.log.len(){let mut h=H::new();if audio{h.audio_on();}h.fail=Some(i);assert_eq!(r::run(args(),&mut h).unwrap_err(),"injected child failure","{i}");assert_eq!(h.log,good.log[..=i],"prefix {i}");}}
}
#[test]
fn wrap_failure_never_publishes_failed_return_and_barrier_failure_keeps_prior_store(){
    let mut good=H::new();r::run(args(),&mut good).unwrap();
    for (tag,ability) in [("wrap:Ability:",false),("barrier:Ability",true)]{let mut h=H::new();h.fail=Some(good.log.iter().position(|s|s.starts_with(tag)).unwrap());assert!(r::run(args(),&mut h).is_err());assert!(h.fields.source.get().is_some());assert_eq!(h.fields.ability.get().is_some(),ability);assert!(h.fields.projectile.get().is_none());assert!(h.fields.header.gates[0].read().is_none());}
}

use crate::{battle::{Battle},event::NullSink};
fn actual()->Battle<NullSink>{crate::c21_tests::battle_with_enemy().unwrap().0}
fn populate(b:&mut Battle<NullSink>){let d=b.buff_reset_inputs.data_fields(id(1));d.key.write(None);d.override_effect.write(None);d.direction.write(3);d.override_priority.write(0);d.audio.write(None);let t=b.buff_reset_inputs.template_fields(id(2));t.effect.write(Some(id(12)));t.priority.write(-7);}
#[test]
fn actual_input_interfaces_keep_null_unknown_and_shared_fields_distinct(){
    let mut b=actual();let a=args();assert!(b.native_buff_reset(77,a).unwrap_err().contains("actual object/field producer"));let f=b.buff_bindings.buff(77).unwrap();assert_eq!(f.data.read(),Some(a.config.data));assert_eq!(f.container.read(),Some(a.container));assert!(f.header.key.read().is_none());
    let d=b.buff_reset_inputs.data_fields(id(1));assert!(d.key.read().is_none());d.key.write(None);assert_eq!(b.buff_reset_inputs.data(id(1)).unwrap().key.read(),Some(None));assert!(b.native_buff_reset(77,a).unwrap_err().contains("overrideEffectKey"));assert_eq!(f.header.key.read(),Some(None));assert!(f.header.effect.read().is_none());assert!(b.buff_reset_inputs.template(id(2)).is_err());
}
#[test]
fn actual_header_produces_source_fields_then_refuses_wrap_even_for_null_input(){
    let mut b=actual();populate(&mut b);let mut a=args();a.source=None;a.ability=None;a.projectile=None;
    let f=b.buff_bindings.reset_fields(77);let old=Pointer{object:Some(Reference::Entity{owner:33}),instance:456};f.source.publish(old);
    assert!(b.native_buff_reset(77,a).unwrap_err().contains("WrapRgctx"));assert_eq!(f.header.key.read(),Some(None));assert_eq!(f.header.effect.read(),Some(Some(id(12))));assert_eq!(f.header.direction.read(),Some(1));assert_eq!(f.header.priority.read(),Some(-7));assert_eq!(f.header.audio.read(),Some(None));assert_eq!(f.source.get(),Some(old));assert!(f.ability.get().is_none());assert!(f.header.gates.iter().all(|g|g.read().is_none()));
}
#[test]
fn actual_override_paths_do_not_require_template_or_substitute_unknown_string_length(){
    let mut b=actual();populate(&mut b);let d=b.buff_reset_inputs.data_fields(id(1));d.override_effect.write(Some(id(11)));d.override_priority.write(2);d.priority.write(8);let mut a=args();a.config.template=None;
    assert!(b.native_buff_reset(77,a).unwrap_err().contains("length+10"));b.buff_reset_inputs.string_length(id(11)).write(2);assert!(b.native_buff_reset(77,a).unwrap_err().contains("WrapRgctx"));let f=b.buff_bindings.buff(77).unwrap();assert_eq!(f.header.effect.read(),Some(Some(id(11))));assert_eq!(f.header.priority.read(),Some(8));
}
#[test]
fn actual_audio_requires_unity_call_before_raw_null_or_pointer_shortcuts(){
    let mut b=actual();populate(&mut b);b.buff_reset_inputs.data_fields(id(1)).audio.write(Some(id(13)));b.buff_reset_inputs.string_length(id(13)).write(1);let mut a=args();a.source=None;
    assert!(b.native_buff_reset(77,a).unwrap_err().contains("op_Inequality"));let f=b.buff_bindings.buff(77).unwrap();assert_eq!(f.header.audio.read(),Some(Some(id(13))));assert!(f.source.get().is_none());
}
#[test]
fn actual_rollback_keeps_old_binding_refusal_and_existing_header_unchanged(){
    let mut b=actual();populate(&mut b);let f=b.buff_bindings.reset_fields(77);f.header.key.write(Some(id(55)));
    assert!(b.native_buff_reset(77,args()).unwrap_err().contains("binding prefix written"));assert_eq!(f.header.key.read(),Some(Some(id(55))));assert_eq!(f.data.read(),Some(args().config.data));assert!(f.source.get().is_none());assert_eq!(49152,49152);
}
#[test]
fn source_string_empty_reads_native_length_without_treating_unproduced_as_zero(){
    let mut inputs=r::Inputs::default();assert!(inputs.string_empty(None).unwrap());assert!(inputs.string_empty(Some(id(4))).unwrap_err().contains("length+10"));let f=inputs.string_length(id(4));assert!(f.read().is_none());f.write(0);assert!(inputs.string_empty(Some(id(4))).unwrap());f.write(2);assert!(!inputs.string_empty(Some(id(4))).unwrap());
}
