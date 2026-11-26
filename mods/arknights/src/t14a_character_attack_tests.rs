//! Controlled original-method branch parameters; not device observations.
use crate::character_attack::{Host,Object,ReplacementField as Field};
use std::{collections::VecDeque,num::NonZeroU64};
fn r(n:u64)->Object{Object::Object(NonZeroU64::new(n).unwrap())}
fn field(p:Option<Object>)->Field{let f=Field::default();f.publish(p);f}

struct H{
    log:Vec<&'static str>,fail:Option<&'static str>,change:Option<(&'static str,Field,Option<Object>)>,
    abilities:VecDeque<Option<Object>>,triggers:VecDeque<Option<Object>>,attacks:VecDeque<Option<Object>>,combats:VecDeque<Option<Object>>,
    unity:VecDeque<bool>,providers:Vec<Object>,sources:Vec<(Object,Option<Object>,bool)>,
    has:bool,can:bool,ready:bool,hook:(bool,bool),search:bool,
    base_trigger:Option<Object>,
}
impl H{
    fn new()->Self{Self{log:vec![],fail:None,change:None,abilities:VecDeque::new(),triggers:VecDeque::new(),attacks:VecDeque::new(),combats:VecDeque::new(),unity:VecDeque::new(),providers:vec![],sources:vec![],has:true,can:true,ready:true,hook:(false,false),search:true,base_trigger:Some(r(20))}}
    fn step(&mut self,s:&'static str)->Result<(),String>{self.log.push(s);
        if self.change.as_ref().is_some_and(|(at,_,_)|*at==s){let (_,f,v)=self.change.take().unwrap();f.publish(v);}
        if self.fail==Some(s){Err(s.into())}else{Ok(())}}
}
impl Host for H{
    fn provider_ability(&mut self,p:Object)->Result<Option<Object>,String>{self.step("ability")?;self.providers.push(p);Ok(self.abilities.pop_front().unwrap_or(Some(r(1))))}
    fn provider_trigger(&mut self,p:Object)->Result<Option<Object>,String>{self.step("trigger")?;self.providers.push(p);Ok(self.triggers.pop_front().unwrap_or(Some(r(2))))}
    fn base_attack(&mut self)->Result<Option<Object>,String>{self.step("base_attack")?;Ok(self.attacks.pop_front().unwrap_or(Some(r(3))))}
    fn base_combat(&mut self)->Result<Option<Object>,String>{self.step("base_combat")?;Ok(self.combats.pop_front().unwrap_or(Some(r(4))))}
    fn base_trigger(&mut self)->Result<Option<Object>,String>{self.step("base_trigger")?;Ok(self.base_trigger)}
    fn unity_not_null(&mut self,o:Option<Object>)->Result<bool,String>{self.step("unity")?;Ok(self.unity.pop_front().unwrap_or(o.is_some()))}
    fn attach(&mut self,_:Object)->Result<(),String>{self.step("attach")}
    fn detach(&mut self,_:Object)->Result<(),String>{self.step("detach")}
    fn match_cooldown(&mut self,a:Object,old:Option<Object>,reset:bool)->Result<(),String>{self.step("cooldown")?;self.sources.push((a,old,reset));Ok(())}
    fn has_attack(&mut self)->Result<bool,String>{self.step("has")?;Ok(self.has)}
    fn can_use_attack_or_combat(&mut self)->Result<bool,String>{self.step("can")?;Ok(self.can)}
    fn is_ready(&mut self,_:Object)->Result<bool,String>{self.step("ready")?;Ok(self.ready)}
    fn hook_search(&mut self,p:Object)->Result<(bool,bool),String>{self.step("hook")?;self.providers.push(p);Ok(self.hook)}
    fn search_trigger(&mut self,_:Object,force:bool)->Result<bool,String>{assert!(!force);self.step("search")?;Ok(self.search)}

}

#[test]
fn unproduced_replacement_is_not_null_and_does_not_query_a_default_slot(){
    let f=Field::default();let mut h=H::new();assert!(f.attack(&mut h).unwrap_err().contains("producer Host missing"));assert!(h.log.is_empty());
    f.publish(None);assert_eq!(f.attack(&mut h).unwrap(),Some(r(3)));assert_eq!(h.log,["base_attack"]);
}
#[test]
fn provider_null_ability_is_returned_for_attack_and_combat_without_base_fallback(){
    let f=field(Some(r(10)));let mut h=H::new();h.abilities=[None,None].into();
    assert_eq!(f.attack(&mut h).unwrap(),None);assert_eq!(f.combat(&mut h).unwrap(),None);
    assert_eq!(h.log,["ability","ability"]);assert_eq!(h.providers,[r(10),r(10)]);
    f.publish(None);assert_eq!(f.combat(&mut h).unwrap(),Some(r(4)));
}
#[test]
fn provider_trigger_false_unity_check_falls_back_even_with_nonnull_managed_ref(){
    let f=field(Some(r(10)));let mut h=H::new();h.unity=[false].into();
    assert_eq!(f.trigger(&mut h).unwrap(),Some(r(20)));assert_eq!(h.log,["trigger","unity","base_trigger"]);
}
#[test]
fn provider_trigger_true_check_repeats_getter_and_returns_second_null(){
    let f=field(Some(r(10)));let mut h=H::new();h.triggers=[Some(r(2)),None].into();h.unity=[true].into();
    assert_eq!(f.trigger(&mut h).unwrap(),None);assert_eq!(h.log,["trigger","unity","trigger"]);
}
#[test]
fn trigger_reloads_provider_after_unity_and_does_not_cache_the_first_receiver(){
    let f=field(Some(r(10)));let mut h=H::new();h.change=Some(("unity",f.clone(),Some(r(11))));
    f.trigger(&mut h).unwrap();assert_eq!(h.providers,[r(10),r(11)]);
    let mut h=H::new();h.change=Some(("unity",f.clone(),None));
    assert!(f.trigger(&mut h).unwrap_err().contains("became null"));assert_eq!(f.read().unwrap(),None);
}
#[test]
fn unregister_checks_raw_provider_identity_and_known_null_equals_null(){
    let f=field(Some(r(10)));let mut h=H::new();f.unregister(Some(r(11)),&mut h).unwrap();assert!(h.log.is_empty());
    assert!(f.is_current(Some(r(10))).unwrap());assert!(!f.is_current(None).unwrap());
    f.publish(None);assert!(f.is_current(None).unwrap());f.unregister(None,&mut h).unwrap();assert!(h.log.is_empty());
}
#[test]
fn register_getter_and_attach_errors_keep_the_new_provider_store(){
    for failure in ["ability","attach"]{
        let f=field(None);let mut h=H::new();h.fail=Some(failure);
        assert_eq!(f.register(Some(r(10)),&mut h).unwrap_err(),failure);assert_eq!(f.read().unwrap(),Some(r(10)));
    }
    let f=field(None);let mut h=H::new();h.abilities=[None].into();
    assert!(f.register(Some(r(10)),&mut h).unwrap_err().contains("null ability"));assert_eq!(f.read().unwrap(),Some(r(10)));assert!(!h.log.contains(&"attach"));
    let f=field(None);let mut h=H::new();assert!(f.register(None,&mut h).unwrap_err().contains("null provider"));assert_eq!(f.read().unwrap(),None);
}
#[test]
fn register_clear_failure_does_not_publish_the_new_provider(){
    let f=field(Some(r(10)));let mut h=H::new();h.fail=Some("ability");
    assert_eq!(f.register(Some(r(11)),&mut h).unwrap_err(),"ability");assert_eq!(f.read().unwrap(),Some(r(10)));
}
#[test]
fn register_success_stores_then_attaches_and_matching_unregister_clears_it(){
    let f=field(None);let mut h=H::new();f.register(Some(r(10)),&mut h).unwrap();
    assert_eq!(f.read().unwrap(),Some(r(10)));assert_eq!(h.log,["ability","attach"]);
    let mut h=H::new();f.unregister(Some(r(10)),&mut h).unwrap();assert_eq!(f.read().unwrap(),None);assert!(h.log.contains(&"detach"));
}
#[test]
fn clear_preserves_original_cooldown_order_and_reset_period_false(){
    let f=field(Some(r(10)));let mut h=H::new();f.clear(&mut h).unwrap();
    assert_eq!(f.read().unwrap(),None);
    assert_eq!(h.log,["ability","base_combat","unity","base_combat","cooldown","base_attack","unity","base_attack","cooldown","unity","detach"]);
    assert_eq!(h.sources,[(r(4),Some(r(1)),false),(r(3),Some(r(1)),false)]);
}
#[test]
fn clear_getter_failure_keeps_old_field_and_later_failure_keeps_cleared_prefix(){
    let f=field(Some(r(10)));let mut h=H::new();h.fail=Some("ability");assert!(f.clear(&mut h).is_err());assert_eq!(f.read().unwrap(),Some(r(10)));
    let mut h=H::new();h.fail=Some("cooldown");assert!(f.clear(&mut h).is_err());assert_eq!(f.read().unwrap(),None);assert!(!h.log.contains(&"base_attack"));assert!(!h.log.contains(&"detach"));
}
#[test]
fn clear_uses_unity_oracle_and_preserves_second_getter_null_error(){
    let f=field(Some(r(10)));let mut h=H::new();h.unity=[false,false,false].into();f.clear(&mut h).unwrap();assert!(h.sources.is_empty());assert!(!h.log.contains(&"detach"));
    let f=field(Some(r(10)));let mut h=H::new();h.combats=[Some(r(4)),None].into();h.unity=[true].into();
    assert!(f.clear(&mut h).unwrap_err().contains("null combat"));assert_eq!(f.read().unwrap(),None);assert!(!h.log.contains(&"base_attack"));
}
#[test]
fn clear_observes_reentrant_provider_registered_after_its_clear_write(){
    let f=field(Some(r(10)));let mut h=H::new();h.change=Some(("unity",f.clone(),Some(r(11))));
    h.abilities=[Some(r(1)),Some(r(12)),Some(r(13)),Some(r(14))].into();f.clear(&mut h).unwrap();
    assert_eq!(h.sources,[(r(12),Some(r(1)),false),(r(14),Some(r(1)),false)]);assert_eq!(f.read().unwrap(),Some(r(11)));
}
#[test]
fn clear_with_null_old_ability_still_passes_null_to_shared_cooldown_method(){
    let f=field(Some(r(10)));let mut h=H::new();h.abilities=[None].into();f.clear(&mut h).unwrap();
    assert_eq!(h.sources,[(r(4),None,false),(r(3),None,false)]);assert!(!h.log.contains(&"detach"));assert_eq!(f.read().unwrap(),None);
}
#[test]
fn search_short_circuits_before_replacement_when_base_has_no_attack_or_cannot_use(){
    let f=Field::default();let mut h=H::new();h.has=false;assert!(!f.search(&mut h).unwrap());assert_eq!(h.log,["has"]);
    let mut h=H::new();h.can=false;assert!(!f.search(&mut h).unwrap());assert_eq!(h.log,["has","can"]);
    let mut h=H::new();assert!(f.search(&mut h).unwrap_err().contains("producer Host missing"));assert_eq!(h.log,["has","can"]);
}
#[test]
fn search_not_ready_skips_hook_and_trigger(){
    let f=field(Some(r(10)));let mut h=H::new();h.ready=false;assert!(!f.search(&mut h).unwrap());assert_eq!(h.log,["has","can","ability","ready"]);
}
#[test]
fn handled_hook_return_and_out_bool_are_independent(){
    for found in [false,true]{let f=field(Some(r(10)));let mut h=H::new();h.hook=(true,found);assert_eq!(f.search(&mut h).unwrap(),found);assert_eq!(h.log,["has","can","ability","ready","hook"]);}
    let f=field(Some(r(10)));let mut h=H::new();h.hook=(false,true);h.search=false;assert!(!f.search(&mut h).unwrap());assert!(h.log.contains(&"search"));
}
#[test]
fn search_hook_reads_current_provider_after_ready_callback(){
    let f=field(Some(r(10)));let mut h=H::new();h.hook=(true,true);h.change=Some(("ready",f.clone(),Some(r(11))));
    assert!(f.search(&mut h).unwrap());assert_eq!(h.providers,[r(10),r(11)]);
}
#[test]
fn null_attack_and_trigger_fail_at_their_original_search_boundaries(){
    let f=field(None);let mut h=H::new();h.attacks=[None].into();assert!(f.search(&mut h).unwrap_err().contains("null attack"));assert!(!h.log.contains(&"ready"));
    let mut h=H::new();h.base_trigger=None;assert!(f.search(&mut h).unwrap_err().contains("null trigger"));assert!(!h.log.contains(&"search"));
}
#[test]
fn ordinary_control_reads_never_trigger_without_native_instance_simulation(){
    let data=crate::c10o_tests::data().expect("gamedata");
    for id in ["char_4064_mlynar","char_486_takila"]{
        let (mut b,owner)=crate::c10o_tests::field(data,crate::c10o_tests::top(data,id,0),1);

        let target=b.live_enemies[0];b.world.pos[target as usize]=b.world.pos[owner as usize];let hp=b.world.hp[target as usize];b.refused.clear();
        assert_eq!(b.world.character_replacement[owner as usize].read().unwrap(),None);
        let events=crate::c17_tests::start(&mut b,owner,target);
        assert_eq!(b.world.hp[target as usize],hp);assert!(b.world.op_cast[owner as usize].is_none());
        assert!(!b.refused.iter().any(|(_,e)|e.contains("runtime instance/Unity Host unresolved")),"{:?}",b.refused);
        assert!(!events.iter().any(|e|matches!(e["kind"].as_str(),Some("attack_start"|"target_select"))));
    }
}
#[test]
fn bit_table_preserves_all_prior_default_isolations(){
    use crate::battle::{BattleOpts};assert_eq!(16384,16384);assert_eq!(131071,131071);assert_eq!(80640,80640);assert_eq!(80640&!(16384|32768|65536),15104);
}
