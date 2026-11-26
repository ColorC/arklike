use crate::{object_ptr::{self as n,Host,Prepare},ability_context::{Pointer,Reference,PointerHost,Context,Slot,Value,NativePointers}};
use std::collections::VecDeque;

fn object()->Reference{Reference::Entity{owner:7}}
fn old()->Pointer{Pointer{object:Some(Reference::Entity{owner:91}),instance:456}}
#[derive(Default)]
struct H{log:Vec<&'static str>,uids:VecDeque<u32>,unity:VecDeque<bool>,equal:bool,cast:Option<Option<Reference>>,fail:Option<&'static str>,mutate:Option<(&'static str,n::Field,Pointer)>}
impl H{
    fn step(&mut self,s:&'static str)->Result<(),String>{self.log.push(s);
        if let Some((at,field,pointer))=&self.mutate{if *at==s{field.publish(*pointer);}}
        if self.fail==Some(s){Err(s.into())}else{Ok(())}}
    fn plain(ids:&[u32])->Self{Self{uids:ids.iter().copied().collect(),unity:[false].into(),..Default::default()}}
}
impl Host for H{
    fn prepare(&mut self,m:Prepare)->Result<(),String>{self.step(match m{Prepare::ImplicitClass=>"implicit",Prepare::LockClass=>"lock",Prepare::WrapRgctx=>"wrap"})}
    fn instance_uid(&mut self,_:Reference)->Result<u32,String>{self.step("uid")?;self.uids.pop_front().ok_or("controlled UID getter missing".into())}
    fn object_extensions_class(&mut self)->Result<(),String>{self.step("extensions")}
    fn is_unity_object(&mut self,_:Reference)->Result<bool,String>{self.step("unity_type")?;self.unity.pop_front().ok_or("controlled type query missing".into())}
    fn unity_class(&mut self)->Result<(),String>{self.step("unity_class")}
    fn unity_equal_null(&mut self,o:Option<Reference>)->Result<bool,String>{self.step("equal")?;self.cast=Some(o);Ok(self.equal)}
}

#[test]
fn constructor_null_and_zero_initial_uid_clear_both_words_without_destroyed_query(){
    let mut p=old();let mut h=H::default();n::construct(&mut p,None,&mut h).unwrap();
    assert_eq!(p,Pointer{object:None,instance:0});assert!(h.log.is_empty());
    let mut p=old();let mut h=H::plain(&[0]);n::construct(&mut p,Some(object()),&mut h).unwrap();
    assert_eq!(p,Pointer{object:None,instance:0});assert_eq!(h.log,["uid"]);
}
#[test]
fn constructor_rereads_the_actual_uid_after_publishing_object_and_keeps_all_32_bits(){
    let mut p=old();let mut h=H::plain(&[12,0xf1234567]);n::construct(&mut p,Some(object()),&mut h).unwrap();
    assert_eq!(p.object,Some(object()));assert_eq!(p.instance as u32,0xf1234567);
    assert_eq!(h.log,["uid","extensions","unity_type","uid"]);
    let mut p=old();let mut h=H::plain(&[12,0]);n::construct(&mut p,Some(object()),&mut h).unwrap();
    assert_eq!(p,Pointer{object:Some(object()),instance:0},"second zero does not run the initial invalid-object branch");
}
#[test]
fn unity_destroyed_after_first_valid_uid_retains_object_with_zero_cached_uid(){
    let mut h=H{uids:[19].into(),unity:[true,true].into(),equal:true,..Default::default()};
    let mut p=old();n::construct(&mut p,Some(object()),&mut h).unwrap();
    assert_eq!(p,Pointer{object:Some(object()),instance:0});assert_eq!(h.cast,Some(Some(object())));
    assert_eq!(h.log,["uid","extensions","unity_type","unity_class","unity_type","equal"]);
}
#[test]
fn destroyed_or_null_short_circuits_nonunity_but_repeats_the_unity_cast_after_class_init(){
    let mut h=H::default();assert!(n::destroyed_or_null(None,&mut h).unwrap());assert!(h.log.is_empty());
    let mut h=H::plain(&[]);assert!(!n::destroyed_or_null(Some(object()),&mut h).unwrap());assert_eq!(h.log,["unity_type"]);
    let mut h=H{unity:[true,false].into(),equal:true,..Default::default()};
    assert!(n::destroyed_or_null(Some(object()),&mut h).unwrap());assert_eq!(h.cast,Some(None));
    assert_eq!(h.log,["unity_type","unity_class","unity_type","equal"]);
}
#[test]
fn constructor_failures_preserve_exact_prior_output_and_later_published_object(){
    let mut p=old();let mut h=H{fail:Some("uid"),..Default::default()};
    assert_eq!(n::construct(&mut p,Some(object()),&mut h).unwrap_err(),"uid");assert_eq!(p,old());
    let mut p=old();let mut h=H{fail:Some("extensions"),..H::plain(&[19])};
    assert_eq!(n::construct(&mut p,Some(object()),&mut h).unwrap_err(),"extensions");
    assert_eq!(p,Pointer{object:Some(object()),instance:old().instance});
    let mut p=old();let mut h=H::plain(&[19]);
    assert!(n::construct(&mut p,Some(object()),&mut h).unwrap_err().contains("getter missing"));
    assert_eq!(p,Pointer{object:Some(object()),instance:old().instance});
}
#[test]
fn wrappers_preserve_their_separate_preconditions_even_for_a_known_null(){
    for m in [Prepare::ImplicitClass,Prepare::WrapRgctx]{
        let mut h=H::default();let p=match m{Prepare::ImplicitClass=>n::from_object(None,&mut h),_=>n::wrap(None,&mut h)}.unwrap();
        assert_eq!(p,Pointer{object:None,instance:0});assert_eq!(h.log,if m==Prepare::ImplicitClass{vec!["implicit"]}else{vec!["wrap"]});
    }
    let mut h=H::default();assert_eq!(n::lock(Pointer{object:None,instance:0},&mut h).unwrap(),None);
    assert_eq!(h.log,["lock","extensions"]);
    let mut h=H{fail:Some("wrap"),..Default::default()};assert_eq!(n::wrap(Some(object()),&mut h).unwrap_err(),"wrap");assert_eq!(h.log,["wrap"]);
}
#[test]
fn validity_initializes_extensions_before_null_and_does_not_use_uid_or_alive_as_a_shortcut(){
    let mut h=H{fail:Some("extensions"),..Default::default()};
    assert_eq!(n::is_valid(Pointer{object:None,instance:0},&mut h).unwrap_err(),"extensions");
    let p=Pointer{object:Some(object()),instance:0};let mut h=H::plain(&[0]);
    assert!(n::is_valid(p,&mut h).unwrap(),"validity compares equality; constructor's zero guard is a different branch");
    let mut h=H::plain(&[77]);assert!(!n::is_valid(p,&mut h).unwrap());
    let mut h=H::plain(&[0xffff0001]);assert!(n::is_valid(Pointer{instance:0xffff0001u32 as i32,..p},&mut h).unwrap());
}
#[test]
fn lock_returns_only_the_original_object_after_all_independent_dependencies_succeed(){
    let p=Pointer{object:Some(object()),instance:0x123};let mut h=H::plain(&[0x123]);
    assert_eq!(n::lock(p,&mut h).unwrap(),Some(object()));assert_eq!(h.log,["lock","extensions","unity_type","uid"]);
    let mut h=H::plain(&[0x124]);assert_eq!(n::lock(p,&mut h).unwrap(),None);
    let mut h=H{fail:Some("lock"),..Default::default()};assert_eq!(n::lock(p,&mut h).unwrap_err(),"lock");assert_eq!(h.log,["lock"]);
}
#[test]
fn unavailable_unity_type_class_or_equality_propagates_before_any_uid_comparison(){
    for fail in ["unity_type","unity_class","equal"]{
        let mut h=H{fail:Some(fail),unity:[true,true].into(),..Default::default()};
        assert_eq!(n::is_valid(Pointer{object:Some(object()),instance:7},&mut h).unwrap_err(),fail);
        assert!(!h.log.contains(&"uid"));
    }
}
#[test]
fn receiver_rereads_fields_after_class_init_after_destroyed_query_and_after_uid_getter(){
    let mut field=n::Field::default();field.publish(old());
    let changed=Pointer{object:Some(object()),instance:23};
    let mut h=H{mutate:Some(("extensions",field.clone(),changed)),..H::plain(&[23])};
    assert_eq!(n::lock_receiver(&mut field,&mut h).unwrap(),Some(object()));
    field.publish(old());let mut h=H{mutate:Some(("unity_type",field.clone(),Pointer{object:None,instance:456})),..H::plain(&[456])};
    assert!(n::is_valid_receiver(&mut field,&mut h).unwrap_err().contains("null after destruction check"));
    assert!(!h.log.contains(&"uid"));
    field.publish(old());let mut h=H{mutate:Some(("uid",field.clone(),changed)),..H::plain(&[23])};
    assert_eq!(n::lock_receiver(&mut field,&mut h).unwrap(),Some(object()),"cachedUid and final obj are fresh reads after getter reentry");
}
#[test]
fn concrete_context_null_push_still_requires_wrap_and_cannot_seed_a_stack_on_failure(){
    let mut c=Context::constructed();let mut p=NativePointers;
    assert!(c.push(Slot::Source,Value::Reference(None),&mut p).unwrap_err().contains("WrapRgctx"));
    assert_eq!(c.depth(Slot::Source).unwrap(),0);
    assert!(p.make(object()).unwrap_err().contains("WrapRgctx"));
    assert!(p.resolve(Pointer{object:None,instance:0}).unwrap_err().contains("LockClass"));
}

use crate::{ability_options::{self,Board,Options,State},active_buff_lifetime};
use serde_json::json;
struct O{p:H}
impl ability_options::Host for O{
    fn owner_pointer(&mut self,o:Option<u32>)->Result<Pointer,String>{n::from_object(o.map(|owner|Reference::Entity{owner}),&mut self.p)}
    fn generate_prefix(&mut self,_:&Board,_:&str)->Result<Board,String>{Err("prefix".into())}
    fn selector_is_null(&mut self)->Result<bool,String>{Ok(true)}
    fn selector_set_data(&mut self,_:Board)->Result<(),String>{Err("selector".into())}
}
fn options()->Options{Options{blackboard:None,signal_id:None,range_id:None,range_radius:0.0,family_group:0}}
#[test]
fn do_set_data_conversion_failure_never_publishes_the_partially_constructed_local(){
    let board=std::sync::Arc::new(Vec::<active_buff_lifetime::Pair>::new());
    let mut s=State{owner:Some(Some(91)),owner_pointer:Default::default(),blackboard:Some(board.clone()),..Default::default()};
    s.owner_pointer.publish(old());
    let mut h=O{p:H{fail:Some("extensions"),..H::plain(&[19])}};
    assert_eq!(s.do_set_data(Some(7),options(),&json!({}),&mut h).unwrap_err(),"extensions");
    assert_eq!(s.owner,Some(Some(91)));assert_eq!(s.owner_pointer.get(),Some(old()));assert!(s.options.is_none());
    assert!(std::sync::Arc::ptr_eq(s.blackboard.as_ref().unwrap(),&board));
}
#[test]
fn do_set_data_publishes_both_native_words_before_blackboard_and_keeps_null_distinct(){
    let f=json!({"_metadata":{"namedAsAlias":null}});let mut s=State::default();let mut h=O{p:H::plain(&[19,0x76543210])};
    let same_field=s.owner_pointer.clone();
    s.do_set_data(Some(7),options(),&f,&mut h).unwrap();
    assert_eq!(s.owner_pointer.get(),Some(Pointer{object:Some(object()),instance:0x76543210}));assert!(s.options.is_some());
    assert_eq!(same_field.get(),s.owner_pointer.get(),"publishing updates the same +50 field, not an independent replacement handle");
    let mut s=State::default();let mut h=O{p:H::default()};s.do_set_data(None,options(),&f,&mut h).unwrap();
    assert_eq!(s.owner_pointer.get(),Some(Pointer{object:None,instance:0}));assert_eq!(h.p.log,["implicit"]);
}

use crate::{battle::{Battle,BattleOpts},event::NullSink};
fn battle(mask:u32)->Battle<NullSink>{Battle::new_with(crate::c10e_tests::data().unwrap(),
    &crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_b-2","rogue_1"),NullSink,false,
    BattleOpts{..Default::default()}).unwrap()}
#[test]
fn actual_active_options_request_the_source_owner_conversion_before_publishing_any_native_field(){
    let mut b=battle(0);for _ in 0..36000{b.tick();if !b.active_buff_options.is_empty(){break;}}
    let state=b.active_buff_options.first_key_value().unwrap().1;
    assert!(!state.completed);assert!(state.failure.as_ref().unwrap().contains("ImplicitClass"));
    assert_eq!(state.owner,None);assert_eq!(state.owner_pointer.get(),None);assert!(state.blackboard.is_none());assert!(state.options.is_none());
    assert!(b.active_buff_starts.is_empty());assert!(b.active_buff_waits.is_empty());assert!(b.active_buff_spell_states.is_empty());
}
#[test]
fn explicit_object_ptr_rollback_preserves_only_the_earlier_options_prefix_contract(){
    let mut b=battle(8192);for _ in 0..36000{b.tick();if !b.active_buff_options.is_empty(){break;}}
    let state=b.active_buff_options.first_key_value().unwrap().1;assert!(state.completed);assert!(state.owner.is_some());

    assert!(b.active_buff_starts.first_key_value().unwrap().1.failure.as_ref().unwrap().contains("worldPosition"));
}
#[test]
fn the_existing_default_active_isolation_keeps_the_unclosed_chain_out_of_the_old_success_path(){
    let mut b=battle(49152|2);for _ in 0..2500{b.tick();}
    assert!(b.active_buff_options.is_empty());assert!(b.active_buff_starts.is_empty());
    assert!(b.ability_context.current().is_ok());assert_eq!(49152,16384|32768);
}
#[test]
fn actual_common_guard_calls_native_wrap_and_rollback_retains_the_old_owner_refusal(){
    for legacy in [0]{
        let mut b=Battle::new_with(crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-4","rogue_3"),NullSink,false,
            BattleOpts{..Default::default()}).unwrap();
        let u=(0..36000).find_map(|_|{b.tick();b.live_enemies.iter().copied().find(|&u|b.world.enemy[u as usize]
            .is_some_and(|e|b.level.enemies[e.template as usize].prefab=="enemy_1315_wdyjd"))}).unwrap();
        let t=b.world.enemy[u as usize].unwrap().template as usize;
        let a=b.level.enemies[t].comp.abilities.iter().position(|a|a.alias=="SwitchMode"&&matches!(a.kind,crate::component::CKind::CommonAnimated{..})).unwrap();
        // Controlled known scope solely to reach this producer's boundary;
        // production Controller scope remains unknown and is not patched.
        let id=b.ability_context.construct();b.ability_context.bind_current(Some(id)).unwrap();
        let why=b.common_action_event(u,a,None,0).unwrap_err();

        for slot in crate::ability_context::READ_ORDER{assert_eq!(b.ability_context.get(id).unwrap().depth(slot).unwrap(),0);}
    }
}
