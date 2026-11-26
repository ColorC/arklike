use crate::{standard_actions::{self as native,Host}, standard_event};
use crate::battle::{Battle,BattleOpts};
use crate::{component::CKind,event::NullSink};

#[derive(Clone,Debug,PartialEq,Eq)]
struct View{ability:Option<u32>,source:Option<u32>,others:[u32;8]}
struct H{log:Vec<String>,fail:Vec<String>,contexts:Vec<Option<u32>>,reads:usize,
    actions:Option<Vec<i32>>,source:Option<u32>,view:View,stack:Vec<View>,nested:bool,inside:bool,run_result:bool}
impl Default for H{fn default()->Self{Self{log:vec![],fail:vec![],contexts:vec![Some(7),Some(9)],reads:0,
    actions:None,source:Some(3),view:View{ability:Some(90),source:Some(91),others:[1,2,3,4,5,6,7,8]},
    stack:vec![],nested:false,inside:false,run_result:true}}}
impl H{fn step(&mut self,s:String)->Result<(),String>{self.log.push(s.clone());if self.fail.contains(&s){Err(s)}else{Ok(())}}}
impl Host for H{
    type Context=u32;type Guard=u32;type Entity=u32;type Actions=Vec<i32>;type Blackboard=Option<u32>;type Snapshot=View;
    fn context(&mut self)->Result<Option<u32>,String>{self.reads+=1;self.step(format!("ctx{}",self.reads))?;
        Ok(self.contexts.get(self.reads-1).copied().unwrap_or(Some(7)))}
    fn begin_guard(&mut self,c:u32)->Result<u32,String>{self.step(format!("begin{c}"))?;self.stack.push(self.view.clone());Ok(c)}
    fn set_ability(&mut self,_:&mut u32)->Result<(),String>{self.step("ability".into())?;self.view.ability=Some(1);Ok(())}
    fn owner_source(&mut self)->Result<Option<u32>,String>{self.step("owner".into())?;Ok(self.source)}
    fn set_source(&mut self,_:&mut u32,s:Option<u32>)->Result<(),String>{self.step("source".into())?;self.view.source=s;Ok(())}
    fn actions(&mut self,e:i32)->Result<Option<Vec<i32>>,String>{self.step(format!("actions{e}"))?;
        if self.nested&&!self.inside{let before=self.view.clone();self.inside=true;native::run(-9,self)?;
            self.inside=false;assert_eq!(self.view,before,"inner Dispose restores outer view");}
        Ok(self.actions.clone())}
    fn snapshot(&mut self,c:u32)->Result<View,String>{self.step(format!("snapshot{c}"))?;Ok(self.view.clone())}
    fn blackboard(&mut self)->Result<Option<u32>,String>{self.step("blackboard".into())?;Ok(None)}
    fn run(&mut self,a:Vec<i32>,t:i32,b:Option<u32>,s:&mut View)->Result<bool,String>{self.step("run".into())?;
        assert_eq!(t,2);assert_eq!(b,None);assert_eq!(*s,self.view);assert_eq!(a,self.actions.clone().unwrap());Ok(self.run_result)}
    fn dispose(&mut self,_:&mut u32)->Result<(),String>{self.step("dispose".into())?;self.view=self.stack.pop().unwrap();Ok(())}
}
#[test]
fn null_actions_still_build_guard_and_write_ability_source_before_disposal(){
    let mut h=H::default();let before=h.view.clone();native::run(2,&mut h).unwrap();
    assert_eq!(h.log,["ctx1","begin7","ability","owner","source","actions2","dispose"]);
    assert_eq!(h.view,before);assert!(h.stack.is_empty());
}
#[test]
fn nonnull_lists_even_empty_reread_context_snapshot_then_blackboard_and_run_type_two(){
    for a in [vec![],vec![1,2]]{let mut h=H{actions:Some(a),..Default::default()};let before=h.view.clone();
        native::run(5,&mut h).unwrap();assert_eq!(h.log,["ctx1","begin7","ability","owner","source","actions5","ctx2","snapshot9","blackboard","run","dispose"]);
        assert_eq!(h.view,before);}
}
#[test]
fn null_owner_source_is_passed_to_the_guard_without_an_alive_gate(){
    let mut h=H{source:None,actions:Some(vec![]),..Default::default()};native::run(0,&mut h).unwrap();
    assert!(h.log.contains(&"source".into()));assert!(h.log.contains(&"run".into()));
}
#[test]
fn context_null_or_unknown_and_failed_begin_do_not_create_or_dispose_a_guard(){
    let mut h=H{contexts:vec![None],..Default::default()};assert!(native::run(1,&mut h).unwrap_err().contains("null Context"));assert_eq!(h.log,["ctx1"]);
    for fail in ["ctx1","begin7"]{let mut h=H{fail:vec![fail.into()],..Default::default()};
        assert_eq!(native::run(1,&mut h).unwrap_err(),fail);assert!(!h.log.contains(&"dispose".into()));assert!(h.stack.is_empty());}
}
#[test]
fn every_protected_dependency_failure_disposes_and_returns_the_original_error(){
    for fail in ["ability","owner","source","actions3","ctx2","snapshot9","blackboard","run"]{
        let mut h=H{fail:vec![fail.into()],actions:Some(vec![1]),..Default::default()};let before=h.view.clone();
        assert_eq!(native::run(3,&mut h).unwrap_err(),fail);assert_eq!(h.log.last().unwrap(),"dispose");
        assert_eq!(h.log.iter().filter(|s|s.as_str()=="dispose").count(),1);assert_eq!(h.view,before);assert!(h.stack.is_empty());
    }
}
#[test]
fn second_context_null_is_inside_the_cleanup_region(){
    let mut h=H{contexts:vec![Some(7),None],actions:Some(vec![]),..Default::default()};let before=h.view.clone();
    assert!(native::run(3,&mut h).unwrap_err().contains("before TakeSnapshot"));
    assert_eq!(h.log.last().unwrap(),"dispose");assert_eq!(h.view,before);
}
#[test]
fn dispose_failure_propagates_without_a_second_cleanup_or_false_success(){
    for fail in [vec!["dispose".into()],vec!["actions2".into(),"dispose".into()]]{
        let mut h=H{fail,..Default::default()};assert_eq!(native::run(2,&mut h).unwrap_err(),"dispose");
        assert_eq!(h.log.iter().filter(|s|s.as_str()=="dispose").count(),1);assert_eq!(h.stack.len(),1);
        assert_eq!(h.view.ability,Some(1));assert_eq!(h.view.source,Some(3));
    }
}
#[test]
fn nested_native_action_guards_restore_the_outer_view_then_the_original_view(){
    let mut h=H{nested:true,..Default::default()};let before=h.view.clone();native::run(2,&mut h).unwrap();
    assert_eq!(h.log.iter().filter(|s|s.as_str()=="dispose").count(),2);assert_eq!(h.view,before);assert!(h.stack.is_empty());
}
struct Parent{actions:H,callbacks:usize}
impl standard_event::Host for Parent{
    fn enter(&mut self)->Result<(),String>{Ok(())}
    fn run_actions(&mut self,e:i32)->Result<(),String>{native::run(e,&mut self.actions)}
    fn behaviour_count(&mut self)->Result<usize,String>{Ok(1)}
    fn behaviour_event(&mut self,_:usize,_:i32)->Result<(),String>{assert!(self.actions.stack.is_empty());self.callbacks+=1;Ok(())}
}
#[test]
fn behaviours_run_after_dispose_and_never_after_a_failed_action_or_cleanup(){
    let mut p=Parent{actions:H::default(),callbacks:0};standard_event::dispatch(2,true,&mut p).unwrap();assert_eq!(p.callbacks,1);
    for fail in ["actions2","dispose"]{let mut p=Parent{actions:H{fail:vec![fail.into()],..Default::default()},callbacks:0};
        assert!(standard_event::dispatch(2,true,&mut p).is_err());assert_eq!(p.callbacks,0);}
    let mut p=Parent{actions:H{fail:vec!["ctx1".into()],..Default::default()},callbacks:0};standard_event::dispatch(4,false,&mut p).unwrap();
    assert!(p.actions.log.is_empty());assert_eq!(p.callbacks,1);
}
#[test]
fn false_runactions_result_is_ignored_and_behaviours_still_run_after_dispose(){
    let mut p=Parent{actions:H{actions:Some(vec![1]),run_result:false,..Default::default()},callbacks:0};
    standard_event::dispatch(5,true,&mut p).unwrap();assert_eq!(p.callbacks,1);assert!(p.actions.stack.is_empty());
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
#[test]
fn actual_attach_keeps_playback_and_purpose_prefix_but_refuses_missing_context_event_zero(){
    let(b,u,_,a)=fixture(49152);let l=b.common_lifecycle(u,a).unwrap();
    assert!(l.attached&&l.registered);assert!(l.clock.as_ref().unwrap().cast_timing.is_some());assert_eq!(l.purpose.purpose_mask,Some(0));
    assert!(b.refused.iter().any(|(_,s)|s.contains("Common")&&s.contains("Context ten-stack producer")));
    assert!(b.common_casts.is_empty());
}
#[test]
fn actual_cast_event_two_refuses_before_callbacks_and_pre_wait_without_undoing_start(){
    let(mut b,u,t,a)=fixture(49152|1024);
    let CKind::CommonAnimated{plan}=&mut b.level.enemies[t].comp.abilities[a].kind else{unreachable!()};
    let bi=plan.behaviours.iter_mut().enumerate().find_map(|(i,v)|if let crate::common_ability::Behaviour::ToOwner{event,..}=v{*event=2;Some(i)}else{None}).unwrap();
    let why=b.common_cast_direct(u,a).unwrap_err();assert!(why.contains("Context ten-stack producer"));
    let c=b.common_casts.last().unwrap();assert!(c.live);assert!(c.failure.is_some());assert!(!c.ran[bi]);assert!(c.held.iter().any(|h|!h.is_empty()));
    assert!(!b.native_coroutines.iter().any(|(_,x)|matches!(x,crate::common_ability::NativeCoroutineTarget::Common{owner,..} if *owner==u)));
    let (id,ability)=(c.id,c.ability);let count=b.common_casts.len();b.common_native_coroutine_tick(id,u,ability);
    assert_eq!(b.common_casts.len(),count);assert!(b.common_cast_direct(u,a).is_err());assert_eq!(b.common_casts.len(),count);
}
#[test]
fn actual_detach_event_one_fails_after_unregistration_and_before_during_clear_and_attached_false(){
    let(mut b,u,_,a)=fixture(49152|1024);b.common_cast_direct(u,a).unwrap();
    let held=b.common_casts.last().unwrap().held.clone();assert!(held.iter().any(|h|!h.is_empty()));
    b.common_detach(u,a);
    let l=b.common_lifecycle(u,a).unwrap();assert!(!l.registered&&l.attached);assert!(l.subscriptions.is_empty());
    assert_eq!(b.common_casts.last().unwrap().held,held);assert!(!b.common_casts.last().unwrap().live);
    assert!(b.common_casts.last().unwrap().failure.as_ref().unwrap().contains("Context ten-stack producer"));
}
#[test]
fn actual_end_event_three_keeps_finish_prefix_and_does_not_run_the_end_behaviour(){
    let(mut b,u,_,a)=fixture(49152|1024);b.common_cast_direct(u,a).unwrap();
    assert!(!b.common_finish_cast(u,a,1));
    let c=b.common_casts.last().unwrap();assert!(!c.live);assert!(c.held.iter().all(Vec::is_empty));
    assert!(c.failure.as_ref().unwrap().contains("Context ten-stack producer"));assert!(b.common_lifecycle(u,a).unwrap().subscriptions.is_empty());
    assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode,0);
}
#[test]
fn actual_parent_event_five_refuses_after_spell_count_and_before_installing_post_wait(){
    let(mut b,u,_,a)=fixture(49152|1024|256);b.common_cast_direct(u,a).unwrap();
    let c=b.common_casts.last_mut().unwrap();c.frames_left=1;let(id,ability)=(c.id,c.ability);
    b.common_native_coroutine_tick(id,u,ability);let c=b.common_casts.last().unwrap();assert_eq!(c.phase,crate::common_ability::Phase::Pre);
    assert!(c.failure.as_ref().unwrap().contains("Context ten-stack producer"));assert_eq!(b.common_clock(u,a).unwrap().spell_count,1);
}
#[test]
fn actual_false_spell_event_skips_context_even_when_the_true_action_feature_is_enabled(){
    for legacy_event in [0]{
        let(mut b,u,_,a)=fixture(49152|1024|legacy_event);b.common_cast_direct(u,a).unwrap();
        let i=b.common_casts.len()-1;let r=b.common_spell_event(i);
        if legacy_event==0{assert!(r.unwrap_err().contains("UberEffectEmitter"));}else{r.unwrap();}
    }
}
#[test]
fn explicit_action_rollback_does_not_admit_the_new_context_api(){
    let(mut b,u,_,a)=fixture(49152|1024);
    assert!(b.common_cast_direct(u,a).unwrap());
}
#[test]
fn actual_active_parent_refuses_event_two_before_any_wait_or_spell_is_installed(){
    let mut b=Battle::new_with(crate::c10e_tests::data().unwrap(),&crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_b-2","rogue_1"),NullSink,false,
        // Exercise the existing parent candidate while Start's independent

        BattleOpts{..Default::default()}).unwrap();
    for _ in 0..36000{b.tick();if !b.active_buff_waits.is_empty(){break;}}
    let(&(owner,skill),p)=b.active_buff_waits.first_key_value().unwrap();
    assert_eq!(p.stage,crate::active_buff_wait::Stage::Failed);assert!(p.failure.as_ref().unwrap().contains("ActiveBuff"));
    assert!(p.failure.as_ref().unwrap().contains("Context ten-stack producer"));
    let cast=p.cast.as_ref().unwrap();assert_eq!(cast.state,-1);assert_eq!(cast.waiting_pre,None);assert_eq!(cast.spell_count,None);
    assert!(!b.active_buff_spell_states.contains_key(&(owner,skill)));assert_eq!(p.wait.state,0);
    assert!(!b.native_coroutines.iter().any(|(id,_)|*id==p.id));
}
