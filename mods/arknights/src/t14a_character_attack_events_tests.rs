//! Controlled method parameters, not observed native instances.
use crate::character_attack::Object;
use crate::character_attack_events::{self as ev,Host};
use std::{collections::VecDeque,num::NonZeroU64};
fn r(n:u64)->Object{Object::Object(NonZeroU64::new(n).unwrap())}
struct H {
    log:Vec<&'static str>,fail:Option<&'static str>,before_override:Option<bool>,after_override:bool,
    skills:VecDeque<Option<Object>>,unity:VecDeque<bool>,skill_ok:bool,controller:Option<Object>,
    ability:Option<Object>,count:i32,talents:VecDeque<Result<Option<Object>,String>>,modes:VecDeque<Option<Object>>,
    filter:VecDeque<bool>,veto:VecDeque<bool>,buffs:Option<Object>,indices:Vec<i32>,combat_getters:Vec<bool>,
    calls:Vec<(&'static str,Object,Option<Object>,bool,Option<i32>)>,buff_after:Vec<(Object,Option<Object>)>,
}
impl H {
    fn new()->Self{Self{log:vec![],fail:None,before_override:None,after_override:false,skills:VecDeque::new(),unity:VecDeque::new(),skill_ok:true,controller:Some(r(3)),ability:Some(r(4)),count:0,talents:VecDeque::new(),modes:VecDeque::new(),filter:VecDeque::new(),veto:VecDeque::new(),buffs:Some(r(5)),indices:vec![],combat_getters:vec![],calls:vec![],buff_after:vec![]}}
    fn step(&mut self,s:&'static str)->Result<(),String>{self.log.push(s);if self.fail==Some(s){Err(s.into())}else{Ok(())}}
}
impl Host for H {
    fn override_before(&mut self,_:Option<Object>,_:bool)->Result<Option<bool>,String>{self.step("override_before")?;Ok(self.before_override)}
    fn override_after(&mut self,_:Option<Object>,_:bool,_:i32)->Result<bool,String>{self.step("override_after")?;Ok(self.after_override)}
    fn main_skill(&mut self)->Result<Option<Object>,String>{self.step("skill")?;Ok(self.skills.pop_front().unwrap_or(Some(r(1))))}
    fn unity_not_null(&mut self,o:Option<Object>)->Result<bool,String>{self.step("unity")?;Ok(self.unity.pop_front().unwrap_or(o.is_some()))}
    fn skill_before(&mut self,s:Object,a:Option<Object>,c:bool)->Result<bool,String>{self.step("skill_before")?;self.calls.push(("skill_before",s,a,c,None));Ok(self.skill_ok)}
    fn skill_after(&mut self,s:Object,a:Option<Object>,c:bool,why:i32)->Result<(),String>{self.step("skill_after")?;self.calls.push(("skill_after",s,a,c,Some(why)));Ok(())}
    fn controller(&mut self)->Result<Option<Object>,String>{self.step("controller")?;Ok(self.controller)}
    fn controller_attack(&mut self,_:Object)->Result<(),String>{self.step("controller_attack")}
    fn current_ability(&mut self,c:bool)->Result<Option<Object>,String>{self.step("ability")?;self.combat_getters.push(c);Ok(self.ability)}
    fn talent_count(&mut self)->Result<i32,String>{self.step("count")?;Ok(self.count)}
    fn talent_at(&mut self,i:i32)->Result<Option<Object>,String>{self.step("at")?;self.indices.push(i);self.talents.pop_front().unwrap_or(Ok(Some(r(2))))}
    fn current_mode(&mut self)->Result<Option<Object>,String>{self.step("mode")?;Ok(self.modes.pop_front().unwrap_or(Some(r(6))))}
    fn root_or_valid_mode(&mut self,_:Object,_:Option<Object>)->Result<bool,String>{self.step("filter")?;Ok(self.filter.pop_front().unwrap_or(true))}
    fn talent_before(&mut self,t:Object,a:Option<Object>,c:bool)->Result<bool,String>{self.step("talent_before")?;self.calls.push(("talent_before",t,a,c,None));Ok(self.veto.pop_front().unwrap_or(true))}
    fn talent_after(&mut self,t:Object,a:Option<Object>,c:bool,why:i32)->Result<(),String>{self.step("talent_after")?;self.calls.push(("talent_after",t,a,c,Some(why)));Ok(())}
    fn buff_container(&mut self)->Result<Option<Object>,String>{self.step("buffs")?;Ok(self.buffs)}
    fn buffs_before(&mut self,_:Object)->Result<(),String>{self.step("buffs_before")}
    fn buffs_after(&mut self,b:Object,a:Option<Object>)->Result<(),String>{self.step("buffs_after")?;self.buff_after.push((b,a));Ok(())}
}
#[test]
fn before_hotfix_true_and_false_return_without_reading_ordinary_fields(){
    for value in [false,true]{let mut h=H::new();h.before_override=Some(value);assert_eq!(ev::before(None,true,&mut h).unwrap(),value);assert_eq!(h.log,["override_before"]);}
}
#[test]
fn after_hotfix_returns_without_skill_talents_or_buffs(){let mut h=H::new();h.after_override=true;ev::after(None,false,-17,&mut h).unwrap();assert_eq!(h.log,["override_after"]);}
#[test]
fn unknown_hotfix_dispatch_never_defaults_to_ordinary_success(){
    let mut h=H::new();h.fail=Some("override_before");assert!(ev::before(None,false,&mut h).is_err());assert_eq!(h.log,["override_before"]);
    let mut h=H::new();h.fail=Some("override_after");assert!(ev::after(None,false,1,&mut h).is_err());assert_eq!(h.log,["override_after"]);
}
#[test]
fn unity_false_skips_nonnull_skill_and_continues_with_controller(){
    let mut h=H::new();h.unity.push_back(false);assert!(ev::before(None,false,&mut h).unwrap());assert_eq!(h.log,["override_before","skill","unity","controller","controller_attack","ability","count","buffs","buffs_before"]);
}
#[test]
fn skill_reference_is_reloaded_after_unity_in_both_methods(){
    let mut h=H::new();h.skills=[Some(r(10)),Some(r(11))].into();ev::before(Some(r(20)),true,&mut h).unwrap();assert_eq!(h.calls[0],("skill_before",r(11),Some(r(20)),true,None));
    let mut h=H::new();h.skills=[Some(r(10)),Some(r(12))].into();ev::after(None,true,98,&mut h).unwrap();assert_eq!(h.calls[0],("skill_after",r(12),None,true,Some(98)));
}
#[test]
fn second_skill_null_throws_at_original_receiver_boundary(){
    let mut h=H::new();h.skills=[Some(r(1)),None].into();assert!(ev::before(None,false,&mut h).unwrap_err().contains("null main skill"));assert_eq!(h.log,["override_before","skill","unity","skill"]);
    let mut h=H::new();h.skills=[Some(r(1)),None].into();assert!(ev::after(None,false,1,&mut h).unwrap_err().contains("null main skill"));assert!(!h.log.contains(&"count"));
}
#[test]
fn skill_veto_precedes_controller_getter_and_all_later_calls(){let mut h=H::new();h.skill_ok=false;assert!(!ev::before(None,false,&mut h).unwrap());assert_eq!(h.log.last(),Some(&"skill_before"));assert!(!h.log.contains(&"controller"));}
#[test]
fn skill_errors_propagate_without_controller_or_talent_suffix(){
    let mut h=H::new();h.fail=Some("skill_before");assert!(ev::before(None,false,&mut h).is_err());assert!(!h.log.contains(&"controller"));
    let mut h=H::new();h.fail=Some("skill_after");assert!(ev::after(None,false,1,&mut h).is_err());assert!(!h.log.contains(&"count"));
}
#[test]
fn null_controller_throws_without_fresh_ability_or_count(){let mut h=H::new();h.controller=None;assert!(ev::before(None,false,&mut h).unwrap_err().contains("null BattleController"));assert!(!h.log.contains(&"ability"));assert!(!h.log.contains(&"count"));}
#[test]
fn controller_event_failure_keeps_skill_prefix_and_stops_before_fresh_ability(){let mut h=H::new();h.fail=Some("controller_attack");assert!(ev::before(None,false,&mut h).is_err());assert_eq!(h.calls.len(),1);assert!(!h.log.contains(&"ability"));}
#[test]
fn fresh_ability_error_happens_after_controller_before_talents(){let mut h=H::new();h.fail=Some("ability");assert!(ev::before(None,true,&mut h).is_err());assert!(h.log.contains(&"controller_attack"));assert!(!h.log.contains(&"count"));}
#[test]
fn before_skill_gets_original_ability_and_talent_gets_fresh_selected_slot(){
    for combat in [false,true]{let mut h=H::new();h.count=1;h.ability=None;assert!(ev::before(Some(r(20)),combat,&mut h).unwrap());assert_eq!(h.combat_getters,[combat]);assert_eq!(h.calls,[("skill_before",r(1),Some(r(20)),combat,None),("talent_before",r(2),None,combat,None)]);}
}
#[test]
fn initial_count_is_fixed_but_each_talent_is_read_twice(){
    let mut h=H::new();h.count=2;h.talents=[Ok(Some(r(10))),Ok(Some(r(11))),Ok(Some(r(12))),Ok(Some(r(13)))].into();ev::before(None,false,&mut h).unwrap();
    assert_eq!(h.indices,[0,0,1,1]);assert_eq!(h.log.iter().filter(|&&s|s=="count").count(),1);assert_eq!(h.log.iter().filter(|&&s|s=="mode").count(),2);assert_eq!(h.calls[1].1,r(11));assert_eq!(h.calls[2].1,r(13));
}
#[test]
fn rejected_mode_skips_second_array_read_and_talent_callback(){let mut h=H::new();h.count=1;h.filter.push_back(false);h.modes.push_back(None);assert!(ev::before(None,false,&mut h).unwrap());assert_eq!(h.indices,[0]);assert_eq!(h.calls.len(),1);assert!(h.log.contains(&"buffs_before"));}
#[test]
fn null_talent_still_reads_current_mode_before_throwing(){
    let mut h=H::new();h.count=1;h.talents.push_back(Ok(None));assert!(ev::before(None,false,&mut h).unwrap_err().contains("predicate receiver"));assert_eq!(h.log.last(),Some(&"mode"));assert!(!h.log.contains(&"filter"));
    let mut h=H::new();h.count=1;h.talents.push_back(Ok(None));assert!(ev::after(None,false,1,&mut h).unwrap_err().contains("predicate receiver"));assert_eq!(h.log.last(),Some(&"mode"));
}
#[test]
fn predicate_error_has_no_second_getter_or_callback(){let mut h=H::new();h.count=1;h.fail=Some("filter");assert!(ev::before(None,false,&mut h).is_err());assert_eq!(h.indices,[0]);assert!(!h.log.contains(&"buffs"));}
#[test]
fn predicate_true_rereads_array_and_second_null_is_not_skipped(){
    let mut h=H::new();h.count=1;h.talents=[Ok(Some(r(2))),Ok(None)].into();assert!(ev::before(None,false,&mut h).unwrap_err().contains("callback receiver"));assert_eq!(h.indices,[0,0]);assert_eq!(h.calls.len(),1);
    let mut h=H::new();h.count=1;h.talents=[Ok(Some(r(2))),Ok(None)].into();assert!(ev::after(None,false,1,&mut h).unwrap_err().contains("callback receiver"));assert!(!h.log.contains(&"buffs"));
}
#[test]
fn array_replacement_bounds_or_null_host_error_preserves_prefix(){let mut h=H::new();h.count=1;h.talents=[Ok(Some(r(2))),Err("fresh array out of range".into())].into();assert_eq!(ev::before(None,false,&mut h).unwrap_err(),"fresh array out of range");assert!(h.log.contains(&"filter"));assert!(!h.log.contains(&"talent_before"));}
#[test]
fn talent_veto_stops_later_items_and_buff_container(){let mut h=H::new();h.count=2;h.veto.push_back(false);assert!(!ev::before(None,false,&mut h).unwrap());assert_eq!(h.indices,[0,0]);assert!(!h.log.contains(&"buffs"));}
#[test]
fn zero_and_negative_count_skip_arrays_but_keep_buff_suffix(){
    for count in [0,-1]{let mut h=H::new();h.count=count;ev::before(None,false,&mut h).unwrap();assert!(h.indices.is_empty());assert_eq!(h.log.last(),Some(&"buffs_before"));
        let mut h=H::new();h.count=count;ev::after(None,true,1,&mut h).unwrap();assert!(h.indices.is_empty());assert_eq!(h.log.last(),Some(&"buffs_after"));}
}
#[test]
fn missing_or_failing_buff_container_never_returns_success(){
    let mut h=H::new();h.buffs=None;assert!(ev::before(None,false,&mut h).unwrap_err().contains("null BuffContainer"));
    let mut h=H::new();h.fail=Some("buffs_before");assert!(ev::before(None,false,&mut h).is_err());
    let mut h=H::new();h.buffs=None;assert!(ev::after(None,false,1,&mut h).unwrap_err().contains("null BuffContainer"));
    let mut h=H::new();h.fail=Some("buffs_after");assert!(ev::after(None,false,1,&mut h).is_err());
}
#[test]
fn after_preserves_original_args_and_has_no_controller_or_fresh_ability(){
    let mut h=H::new();h.count=1;h.talents=[Ok(Some(r(10))),Ok(Some(r(11)))].into();ev::after(Some(r(20)),true,-9,&mut h).unwrap();
    assert_eq!(h.calls,[("skill_after",r(1),Some(r(20)),true,Some(-9)),("talent_after",r(11),Some(r(20)),true,Some(-9))]);assert_eq!(h.buff_after,[(r(5),Some(r(20)))]);
    assert!(!h.log.contains(&"controller"));assert!(!h.log.contains(&"ability"));assert_eq!(h.indices,[0,0]);
    assert_eq!(h.log,["override_after","skill","unity","skill","skill_after","count","at","mode","filter","at","talent_after","buffs","buffs_after"]);
}
#[test]
fn after_unity_false_skips_skill_but_preserves_nullable_original_ability(){let mut h=H::new();h.unity.push_back(false);h.count=1;ev::after(None,false,7,&mut h).unwrap();assert_eq!(h.calls,[("talent_after",r(2),None,false,Some(7))]);assert_eq!(h.buff_after,[(r(5),None)]);}
#[test]
fn after_talent_error_stops_before_later_items_and_buff_suffix(){let mut h=H::new();h.count=2;h.fail=Some("talent_after");assert!(ev::after(None,false,1,&mut h).is_err());assert_eq!(h.indices,[0,0]);assert!(!h.log.contains(&"buffs"));}
#[test]
fn count_and_mode_host_errors_are_not_empty_or_invalid_mode_filters(){
    let mut h=H::new();h.fail=Some("count");assert!(ev::before(None,false,&mut h).is_err());assert!(!h.log.contains(&"buffs"));
    let mut h=H::new();h.count=1;h.fail=Some("mode");assert!(ev::after(None,false,1,&mut h).is_err());assert!(!h.log.contains(&"filter"));
}
#[test]
fn actual_event_entry_requires_source_dispatch_and_never_installs_fake_fields(){
    let data=crate::c10o_tests::data().expect("gamedata");let(mut b,owner)=crate::c10o_tests::field(data,crate::c10o_tests::top(data,"char_123_fang",0),1);

    assert!(ev::before_runtime(&mut b,owner,None,false).unwrap_err().contains("+6f0 dispatch state Host unproduced"));
    assert!(ev::after_runtime(&mut b,owner,None,false,1).unwrap_err().contains("+6f8 dispatch state Host unproduced"));
    assert_eq!(b.world.character_replacement[owner as usize].read().unwrap(),None);assert!(b.world.op_cast[owner as usize].is_none());
}
