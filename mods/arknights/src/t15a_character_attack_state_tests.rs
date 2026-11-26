//! Controlled source branch parameters, not native object observations.
use crate::{character_attack::Object,character_attack_state::{start,Host}};
use std::{collections::VecDeque,num::NonZeroU64};
fn r(n:u64)->Object{Object::Object(NonZeroU64::new(n).unwrap())}
struct H{
    calls:Vec<(&'static str,Option<Object>)>,fail:Option<usize>,
    data:VecDeque<Option<Object>>,attacks:VecDeque<Option<Object>>,
    patch:Option<bool>,dialog:bool,before:bool,changed:bool,cast:bool,
    callback:Option<Object>,target:Option<Object>,
    changes:VecDeque<(&'static str,Option<Object>)>,
    before_args:Vec<(Object,Option<Object>,bool)>,mode_args:Vec<(Object,i32)>,
    cast_args:Vec<(Object,Option<Object>,Object,bool)>,after_args:Vec<(Object,Object,bool,i32)>,
}
impl H{
    fn new()->Self{Self{calls:vec![],fail:None,data:(1..=7).map(|i|Some(r(i))).collect(),attacks:[Some(r(20)),Some(r(21))].into(),patch:None,dialog:false,before:true,changed:false,cast:false,callback:Some(r(30)),target:Some(r(40)),changes:VecDeque::new(),before_args:vec![],mode_args:vec![],cast_args:vec![],after_args:vec![]}}
    fn step(&mut self,name:&'static str,receiver:Option<Object>)->Result<(),String>{
        self.calls.push((name,receiver));
        if self.changes.front().is_some_and(|(at,_)|*at==name){let (_,value)=self.changes.pop_front().unwrap();*self.data.front_mut().expect("controlled next data")=value;}
        if self.fail==Some(self.calls.len()){Err(format!("host:{name}"))}else{Ok(())}
    }
    fn names(&self)->Vec<&'static str>{self.calls.iter().map(|c|c.0).collect()}
}
impl Host for H{
    fn prepare(&mut self)->Result<(),String>{self.step("prepare",None)}
    fn override_start(&mut self,_:bool)->Result<Option<bool>,String>{self.step("override",None)?;Ok(self.patch)}
    fn data(&mut self)->Result<Option<Object>,String>{self.step("data",None)?;self.data.pop_front().ok_or("unproduced data".into())}
    fn mode_index(&mut self,c:Object)->Result<i32,String>{self.step("mode",Some(c))?;Ok(17)}
    fn dialog_target(&mut self,c:Object)->Result<bool,String>{self.step("dialog",Some(c))?;Ok(self.dialog)}
    fn attack(&mut self,c:Object)->Result<Option<Object>,String>{self.step("attack",Some(c))?;self.attacks.pop_front().ok_or("unproduced attack".into())}
    fn before(&mut self,c:Object,a:Option<Object>,b:bool)->Result<bool,String>{self.step("before",Some(c))?;self.before_args.push((c,a,b));Ok(self.before)}
    fn mode_changed(&mut self,c:Object,old:i32)->Result<bool,String>{self.step("changed",Some(c))?;self.mode_args.push((c,old));Ok(self.changed)}
    fn target(&mut self)->Result<Option<Object>,String>{self.step("target",None)?;Ok(self.target)}
    fn allocate_callback(&mut self)->Result<Option<Object>,String>{self.step("allocate",None)?;Ok(self.callback)}
    fn construct_callback(&mut self,c:Object)->Result<(),String>{self.step("construct",Some(c))}
    fn cast(&mut self,a:Object,t:Option<Object>,cb:Object,first:bool)->Result<bool,String>{self.step("cast",Some(a))?;self.cast_args.push((a,t,cb,first));Ok(self.cast)}
    fn after(&mut self,c:Object,a:Object,b:bool,reason:i32)->Result<(),String>{self.step("after",Some(c))?;self.after_args.push((c,a,b,reason));Ok(())}
}

#[test]
fn seven_data_reads_use_distinct_receivers_and_keep_casted_ability(){
    let mut h=H::new();assert!(!start(true,&mut h).unwrap());
    assert_eq!(h.calls.iter().filter(|c|c.0=="data").count(),7);
    assert_eq!(h.calls.iter().filter(|c|matches!(c.0,"mode"|"dialog"|"attack"|"before"|"changed"|"after")).copied().collect::<Vec<_>>(),[
        ("mode",Some(r(1))),("dialog",Some(r(2))),("attack",Some(r(4))),("before",Some(r(3))),("changed",Some(r(5))),("attack",Some(r(6))),("after",Some(r(7)))]);
    assert_eq!(h.before_args,[(r(3),Some(r(20)),false)]);
    assert_eq!(h.mode_args,[(r(5),17)]);
    assert_eq!(h.cast_args,[(r(21),Some(r(40)),r(30),true)]);
    assert_eq!(h.after_args,[(r(7),r(21),false,1)]);
}
#[test]
fn same_receiver_is_allowed_but_never_used_to_skip_data_calls(){
    let mut h=H::new();h.data=vec![Some(r(1));7].into();assert!(!start(false,&mut h).unwrap());assert_eq!(h.names().iter().filter(|n|**n=="data").count(),7);
}
#[test]
fn metadata_failure_precedes_patch_and_unknown_data(){
    let mut h=H::new();h.fail=Some(1);h.data.clear();assert_eq!(start(true,&mut h).unwrap_err(),"host:prepare");assert_eq!(h.names(),["prepare"]);
}
#[test]
fn own_override_returns_both_results_without_any_data_read(){
    for result in [false,true]{let mut h=H::new();h.patch=Some(result);h.data.clear();assert_eq!(start(false,&mut h).unwrap(),result);assert_eq!(h.names(),["prepare","override"]);}
}
#[test]
fn override_failure_does_not_enter_ordinary_branch(){
    let mut h=H::new();h.fail=Some(2);assert_eq!(start(false,&mut h).unwrap_err(),"host:override");assert_eq!(h.names(),["prepare","override"]);
}
#[test]
fn dialog_true_reads_only_mode_and_fresh_dialog_receivers(){
    let mut h=H::new();h.dialog=true;assert!(!start(false,&mut h).unwrap());assert_eq!(h.names(),["prepare","override","data","mode","data","dialog"]);
}
#[test]
fn nullable_before_ability_and_veto_skip_mode_check_and_cast(){
    let mut h=H::new();h.attacks[0]=None;h.before=false;assert!(!start(true,&mut h).unwrap());assert_eq!(h.before_args,[(r(3),None,false)]);assert_eq!(h.names().last(),Some(&"before"));assert!(h.mode_args.is_empty());
}
#[test]
fn mode_check_uses_original_callee_result_and_saved_index(){
    let mut h=H::new();h.changed=true;assert!(start(true,&mut h).unwrap());assert_eq!(h.mode_args,[(r(5),17)]);assert_eq!(h.names().last(),Some(&"changed"));assert!(h.cast_args.is_empty());
}
#[test]
fn before_receiver_null_is_checked_after_second_data_and_virtual_getter(){
    let mut h=H::new();h.data[2]=None;assert!(start(false,&mut h).unwrap_err().contains("null StateNode.data"));assert_eq!(h.names().last(),Some(&"attack"));assert!(h.before_args.is_empty());assert_eq!(h.data.len(),3);
}
#[test]
fn getter_receiver_null_precedes_captured_before_null_and_getter(){
    let mut h=H::new();h.data[2]=None;h.data[3]=None;assert!(start(false,&mut h).unwrap_err().contains("null StateNode.data"));assert_eq!(h.names().last(),Some(&"data"));assert!(h.attacks.len()==2);
}
#[test]
fn failing_getter_wins_over_captured_null_before_receiver(){
    let mut h=H::new();h.data[2]=None;h.fail=Some(9);assert_eq!(start(false,&mut h).unwrap_err(),"host:attack");assert_eq!(h.names().last(),Some(&"attack"));
}
#[test]
fn before_receiver_is_captured_even_if_getter_changes_next_data_to_null(){
    let mut h=H::new();h.changes.push_back(("attack",None));assert!(start(false,&mut h).unwrap_err().contains("null StateNode.data"));assert_eq!(h.before_args,[(r(3),Some(r(20)),false)]);assert_eq!(h.names().last(),Some(&"data"));assert!(h.mode_args.is_empty());
}
#[test]
fn before_callback_changes_mode_check_receiver(){
    let mut h=H::new();h.changes.push_back(("before",Some(r(50))));start(false,&mut h).unwrap();assert_eq!(h.mode_args,[(r(50),17)]);
}
#[test]
fn mode_check_can_replace_target_phase_data_and_failure_keeps_before_prefix(){
    let mut h=H::new();h.changes.push_back(("changed",None));assert!(start(false,&mut h).unwrap_err().contains("null StateNode.data"));assert_eq!(h.before_args.len(),1);assert!(h.names().contains(&"target"));assert!(!h.names().contains(&"allocate"));
}
#[test]
fn target_callback_changes_cast_getter_receiver_and_preserves_null_target(){
    let mut h=H::new();h.target=None;h.changes.push_back(("target",Some(r(60))));start(false,&mut h).unwrap();assert!(h.calls.contains(&("attack",Some(r(60)))));assert_eq!(h.cast_args,[(r(21),None,r(30),false)]);
}
#[test]
fn false_cast_reads_fresh_after_receiver_changed_during_cast(){
    let mut h=H::new();h.changes.push_back(("cast",Some(r(70))));start(false,&mut h).unwrap();assert_eq!(h.after_args,[(r(70),r(21),false,1)]);
}
#[test]
fn successful_cast_skips_seventh_data_and_after(){
    for first in [false,true]{let mut h=H::new();h.cast=true;h.data.truncate(6);assert!(start(first,&mut h).unwrap());assert_eq!(h.cast_args[0].3,first);assert!(h.after_args.is_empty());assert_eq!(h.names().last(),Some(&"cast"));}
}
#[test]
fn null_after_receiver_fails_after_cast_without_after_or_fake_success(){
    let mut h=H::new();h.data[6]=None;assert!(start(true,&mut h).unwrap_err().contains("null StateNode.data"));assert_eq!(h.cast_args.len(),1);assert!(h.after_args.is_empty());
}
#[test]
fn null_attack_still_allocates_and_constructs_callback_before_throw(){
    let mut h=H::new();h.attacks[1]=None;assert_eq!(start(false,&mut h).unwrap_err(),"AttackState._StartAttack null attack");assert_eq!(h.names().last(),Some(&"construct"));assert!(h.cast_args.is_empty());
}
#[test]
fn null_allocation_skips_constructor_and_precedes_null_attack(){
    let mut h=H::new();h.attacks[1]=None;h.callback=None;assert!(start(false,&mut h).unwrap_err().contains("callback allocation"));assert_eq!(h.names().last(),Some(&"allocate"));
}
#[test]
fn callback_constructor_error_precedes_null_attack_and_keeps_allocation(){
    let mut base=H::new();start(false,&mut base).unwrap();let at=base.names().iter().position(|n|*n=="construct").unwrap()+1;
    let mut h=H::new();h.attacks[1]=None;h.fail=Some(at);assert_eq!(start(false,&mut h).unwrap_err(),"host:construct");assert_eq!(h.names().last(),Some(&"construct"));
}
#[test]
fn every_host_failure_stops_at_exact_original_prefix_without_retry(){
    let mut base=H::new();start(false,&mut base).unwrap();
    for at in 1..=base.calls.len(){let mut h=H::new();h.fail=Some(at);let e=start(false,&mut h).unwrap_err();assert_eq!(e,format!("host:{}",base.calls[at-1].0));assert_eq!(h.calls,base.calls[..at]);}
}
#[test]
fn all_seven_null_positions_preserve_original_evaluation_order(){
    for at in 0..7{let mut h=H::new();h.data[at]=None;assert!(start(false,&mut h).unwrap_err().contains("null StateNode.data"),"{at}");let reads=h.names().iter().filter(|n|**n=="data").count();assert_eq!(reads,if at==2{4}else{at+1});assert_eq!(h.names().last(),Some(if at==2{&"attack"}else{&"data"}));}
}
#[test]
fn unknown_data_result_is_not_known_null_or_captured_character(){
    let mut h=H::new();h.data.truncate(6);assert_eq!(start(false,&mut h).unwrap_err(),"unproduced data");assert_eq!(h.cast_args.len(),1);assert!(h.after_args.is_empty());
}
