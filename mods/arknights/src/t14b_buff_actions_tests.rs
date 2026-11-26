use crate::buff_actions::{self as n,Host,ContextHost};
use std::collections::VecDeque;

struct H{
    log:Vec<String>,fail:Option<String>,dispose_error:bool,context:Option<u32>,controller:Option<u32>,
    owners:VecDeque<Option<u32>>,sources:VecDeque<Option<u32>>,owner_count:u8,source_count:u8,
    alive:bool,tile:Option<u32>,actions:Option<u32>,result:bool,seen_actions:Vec<Option<u32>>,
}
impl Default for H{
    fn default()->Self{Self{log:vec![],fail:None,dispose_error:false,context:Some(1),controller:Some(2),
        owners:[Some(11),Some(12),Some(13),Some(14)].into(),sources:[Some(21),Some(22)].into(),owner_count:0,source_count:0,
        alive:true,tile:Some(31),actions:Some(41),result:true,seen_actions:vec![]}}
}
impl H{fn step(&mut self,s:&str)->Result<(),String>{self.log.push(s.into());if self.fail.as_deref()==Some(s){Err(s.into())}else{Ok(())}}}
impl Host for H{
    type Context=u32;type Guard=u32;type Entity=u32;type Tile=u32;type Actions=u32;type Blackboard=u32;type Snapshot=Vec<String>;
    fn enter(&mut self)->Result<(),String>{self.step("enter")}
    fn buff_context(&mut self)->Result<Option<u32>,String>{self.step("context")?;Ok(self.context)}
    fn begin(&mut self,c:u32)->Result<u32,String>{self.step(&format!("begin{c}"))?;Ok(c)}
    fn set_buff(&mut self,g:&mut u32)->Result<(),String>{assert_eq!(*g,1);self.step("buff")}
    fn source(&mut self)->Result<Option<u32>,String>{self.source_count+=1;self.step(&format!("source{}",self.source_count))?;self.sources.pop_front().ok_or("source supply".into())}
    fn set_source(&mut self,_:&mut u32,r:Option<u32>)->Result<(),String>{self.step(&format!("set_source{r:?}"))}
    fn owner(&mut self)->Result<Option<u32>,String>{self.owner_count+=1;self.step(&format!("owner{}",self.owner_count))?;self.owners.pop_front().ok_or("owner supply".into())}
    fn set_target(&mut self,_:&mut u32,r:Option<u32>)->Result<(),String>{self.step(&format!("target{r:?}"))}
    fn alive(&mut self,o:u32)->Result<bool,String>{self.step(&format!("alive{o}"))?;Ok(self.alive)}
    fn root_tile(&mut self,o:u32)->Result<Option<u32>,String>{self.step(&format!("root{o}"))?;Ok(self.tile)}
    fn set_tile(&mut self,_:&mut u32,t:Option<u32>)->Result<(),String>{self.step(&format!("tile{t:?}"))}
    fn actions(&mut self,e:u32)->Result<Option<u32>,String>{self.step(&format!("actions{e}"))?;Ok(self.actions)}
    fn controller_context(&mut self)->Result<Option<u32>,String>{self.step("controller")?;Ok(self.controller)}
    fn snapshot(&mut self,c:u32)->Result<Vec<String>,String>{self.step(&format!("snapshot{c}"))?;Ok(vec![format!("snapshot{c}")])}
    fn blackboard(&mut self)->Result<u32,String>{self.step("board")?;Ok(51)}
    fn run_actions(&mut self,a:Option<u32>,k:i32,bb:u32,s:&mut Vec<String>)->Result<bool,String>{assert_eq!(k,1);assert_eq!(bb,51);self.step("run")?;self.seen_actions.push(a);s.push("modified".into());Ok(self.result)}
    fn dispose(&mut self,g:&mut u32)->Result<(),String>{assert_eq!(*g,1);self.step("dispose")?;if self.dispose_error{Err("dispose error".into())}else{Ok(())}}
}
#[test]
fn writer_requeries_owner_and_source_and_snapshots_the_fresh_controller_context(){
    let mut h=H::default();let out=n::run(7,true,&mut h).unwrap();
    assert_eq!(out,["snapshot2","modified"]);
    assert_eq!(h.log,["enter","context","begin1","buff","source1","set_sourceSome(21)","owner1","targetSome(11)","owner2","alive12","owner3","root13","tileSome(31)","actions7","owner4","source2","controller","snapshot2","board","run","dispose"]);
}
#[test]
fn false_action_result_is_ignored_and_modified_snapshot_is_still_returned(){
    let mut h=H{result:false,..Default::default()};assert_eq!(n::run(2,true,&mut h).unwrap(),["snapshot2","modified"]);assert_eq!(h.log.last().unwrap(),"dispose");
}
#[test]
fn null_action_list_still_reads_snapshot_and_board_and_calls_actionutil(){
    let mut h=H{actions:None,..Default::default()};n::run(0,true,&mut h).unwrap();assert_eq!(h.seen_actions,[None]);assert!(h.log.iter().any(|x|x=="snapshot2"));assert!(h.log.iter().any(|x|x=="board"));
}
#[test]
fn target_false_and_owner_not_alive_preserve_the_inherited_target_and_tile(){
    let mut h=H{alive:false,..Default::default()};n::run(9,false,&mut h).unwrap();
    assert_eq!(h.owner_count,2);assert_eq!(h.source_count,2);
    assert!(!h.log.iter().any(|s|s.starts_with("target")||s.starts_with("tile")||s.starts_with("root")));
}
#[test]
fn null_tile_is_written_when_owner_alive_instead_of_reusing_the_ambient_tile(){
    let mut h=H{tile:None,..Default::default()};n::run(14,false,&mut h).unwrap();assert!(h.log.iter().any(|s|s=="tileNone"));
}
#[test]
fn optional_target_accepts_null_then_the_second_owner_is_checked_independently(){
    let mut h=H::default();h.owners[0]=None;n::run(0,true,&mut h).unwrap();assert!(h.log.iter().any(|s|s=="targetNone"));assert!(h.log.iter().any(|s|s=="alive12"));
    let mut h=H::default();h.owners[1]=None;assert!(n::run(0,true,&mut h).unwrap_err().contains("before alive"));assert_eq!(h.log.last().unwrap(),"dispose");
    let mut h=H::default();h.owners[2]=None;assert!(n::run(0,true,&mut h).unwrap_err().contains("before rootTile"));assert_eq!(h.log.last().unwrap(),"dispose");
}
#[test]
fn null_source_and_unused_late_null_getters_are_not_replaced_with_the_owner(){
    let mut h=H::default();h.sources[0]=None;h.sources[1]=None;h.owners[3]=None;n::run(0,true,&mut h).unwrap();assert!(h.log.iter().any(|s|s=="set_sourceNone"));assert_eq!(h.owner_count,4);
}
#[test]
fn enter_context_and_partial_begin_errors_do_not_invent_a_guard_or_dispose(){
    for fail in ["enter","context","begin1"]{let mut h=H{fail:Some(fail.into()),..Default::default()};assert_eq!(n::run(0,true,&mut h).unwrap_err(),fail);assert!(!h.log.iter().any(|s|s=="dispose"));}
    let mut h=H{context:None,..Default::default()};assert!(n::run(0,true,&mut h).unwrap_err().contains("null Context"));assert_eq!(h.log,["enter","context"]);
}
#[test]
fn every_protected_body_failure_disposes_once_and_preserves_the_error_prefix(){
    for fail in ["buff","source1","set_sourceSome(21)","owner1","targetSome(11)","owner2","alive12","owner3","root13","tileSome(31)","actions7","owner4","source2","controller","snapshot2","board","run"]{
        let mut h=H{fail:Some(fail.into()),..Default::default()};assert_eq!(n::run(7,true,&mut h).unwrap_err(),fail);assert_eq!(h.log.last().unwrap(),"dispose");assert_eq!(h.log.iter().filter(|s|*s=="dispose").count(),1);
        assert_eq!(&h.log[h.log.len()-2],fail);
    }
}
#[test]
fn cleanup_error_replaces_body_error_and_normal_dispose_failure_does_not_dispose_twice(){
    for fail in [None,Some("run".into())]{let mut h=H{dispose_error:true,fail,..Default::default()};assert_eq!(n::run(0,true,&mut h).unwrap_err(),"dispose error");assert_eq!(h.log.iter().filter(|s|*s=="dispose").count(),1);}
}
#[test]
fn null_fresh_controller_context_fails_after_unused_getters_and_still_disposes_old_guard(){
    let mut h=H{controller:None,..Default::default()};assert!(n::run(0,true,&mut h).unwrap_err().contains("Controller Context"));assert_eq!(&h.log[h.log.len()-4..],["owner4","source2","controller","dispose"]);
}

struct C{log:Vec<&'static str>,container:Option<u32>,context:Option<u32>,fail:Option<&'static str>}
impl ContextHost for C{
    type Container=u32;type Context=u32;
    fn enter_buff_getter(&mut self)->Result<(),String>{self.log.push("enter");if self.fail==Some("enter"){Err("enter".into())}else{Ok(())}}
    fn container(&mut self)->Result<Option<u32>,String>{self.log.push("field");if self.fail==Some("field"){Err("unknown field".into())}else{Ok(self.container)}}
    fn container_context(&mut self,_:u32)->Result<Option<u32>,String>{self.log.push("container getter");if self.fail==Some("getter"){Err("getter".into())}else{Ok(self.context)}}
}
#[test]
fn buff_getter_uses_the_original_container_field_and_keeps_unknown_null_and_null_context_distinct(){
    let mut h=C{log:vec![],container:Some(1),context:None,fail:None};assert_eq!(n::context(&mut h).unwrap(),None);assert_eq!(h.log,["enter","field","container getter"]);
    let mut h=C{log:vec![],container:None,context:Some(2),fail:None};assert!(n::context(&mut h).unwrap_err().contains("null container"));assert_eq!(h.log,["enter","field"]);
    let mut h=C{log:vec![],container:Some(1),context:Some(2),fail:Some("field")};assert_eq!(n::context(&mut h).unwrap_err(),"unknown field");
    let mut h=C{log:vec![],container:Some(1),context:Some(2),fail:Some("enter")};assert_eq!(n::context(&mut h).unwrap_err(),"enter");assert_eq!(h.log,["enter"]);
}

use crate::ability_context::{Store,Slot,Guard,Reference,Pointer,PointerHost,Value};
struct P{fail_make:bool}
impl PointerHost for P{
    fn resolve(&mut self,p:Pointer)->Result<Option<Reference>,String>{Ok(p.object)}
    fn make(&mut self,r:Reference)->Result<Pointer,String>{if self.fail_make{Err("controlled conversion".into())}else{Ok(Pointer{object:Some(r),instance:71})}}
    fn make_null(&mut self)->Result<Pointer,String>{Ok(Pointer{object:None,instance:0})}
}
#[test]
fn three_guard_setters_use_shared_stacks_and_a_failed_conversion_keeps_the_pop_prefix(){
    let mut store=Store::default();let id=store.construct();let mut p=P{fail_make:false};
    let old=Reference::Buff{instance:17};store.get_mut(id).unwrap().push(Slot::Buff,Value::Reference(Some(old)),&mut p).unwrap();
    let g=store.begin(id,&mut p).unwrap();p.fail_make=true;assert_eq!(store.set_buff(&g,Some(Reference::Buff{instance:18}),&mut p).unwrap_err(),"controlled conversion");
    assert_eq!(store.get(id).unwrap().depth(Slot::Buff).unwrap(),1);assert_eq!(store.get(id).unwrap().peek(Slot::Buff,&mut p).unwrap(),Value::Reference(Some(old)));
    p.fail_make=false;store.set_target(&g,Some(Reference::Entity{owner:23}),&mut p).unwrap();store.set_tile(&g,None,&mut p).unwrap();
    let snapshot=store.get(id).unwrap().snapshot(&mut p).unwrap();assert_eq!(snapshot.values[Slot::Target as usize],Value::Reference(Some(Reference::Entity{owner:23})));assert_eq!(snapshot.values[Slot::Tile as usize],Value::Reference(None));
    store.dispose(&g,&mut p).unwrap();assert_eq!(store.get(id).unwrap().depth(Slot::Buff).unwrap(),0);
}
#[test]
fn new_guard_setters_reject_null_context_and_never_establish_unknown_ambient_scope(){
    let mut s=Store::default();let id=s.construct();s.assign_controller_field(id).unwrap();let g=Guard{context:Some(id)};let mut p=P{fail_make:false};
    assert!(s.set_buff(&g,None,&mut p).unwrap_err().contains("shared writer-scope"));assert!(!s.get(id).unwrap().scope_known());
    assert!(s.set_target(&Guard{context:None},None,&mut p).unwrap_err().contains("null Context"));
    assert!(s.set_tile(&Guard{context:None},None,&mut p).unwrap_err().contains("null Context"));
}

use crate::{battle::{Battle},event::NullSink,nodes::Ev};
fn actual()->(Battle<NullSink>,u32){crate::c21_tests::battle_with_enemy().expect("original gamedata and ordinary enemy fixture")}
#[test]
fn actual_writer_refuses_unproduced_container_even_for_no_graph_and_does_not_reset_shared_context(){
    // Supply only RunActions own entry, so this fixture still reaches its intended container boundary.
    fn entry(b:&mut Battle<NullSink>){use crate::buff_binding::Handle;let c=Handle::new(500).unwrap();let s=Handle::new(600).unwrap();b.buff_modifier.buff_class.write(Some(c));b.buff_modifier.once.entry(crate::buff_entry::RUN_ACTIONS).or_default().write(1);b.controller_life.dictionaries.class(c).initialized.write(1);b.controller_life.dictionaries.class(c).static_fields.write(Some(s));b.buff_modifier.patches.entry((s,0x658)).or_default().write(None);}

    let (mut b,owner)=actual();entry(&mut b);let context=b.ability_context.current().unwrap();let epoch=b.node_refusal_epoch;
    let spec=b.buffs.register(crate::buff::BuffSpec::simple("native_buff_context_probe",crate::buff::SourceKind::EnemyTalent,None,vec![]));
    b.strict=true;let buff=b.add_buff(spec,owner,Some(owner)).unwrap();
    assert!(b.refused.iter().any(|(_,s)|s.contains("Buff._RunActions0600fee9")&&s.contains("container+10")));
    assert!(b.strict_error.is_some());assert!(b.node_refusal_epoch>epoch);assert_eq!(b.ability_context.current().unwrap(),context);
    assert!(b.native_buff_run_actions(buff,Ev::BuffTrigger).unwrap_err().contains("container+10"));
}
#[test]
fn original_wrapper_arguments_keep_target_roles_and_distinct_output_finish_event_values(){
    use crate::systems::buff_actions::arguments as a;
    assert_eq!(a(Ev::TargetKilled),(9,false));assert_eq!(a(Ev::CalculateDamage),(14,false));
    assert_eq!(a(Ev::OutputDamage),(11,true));assert_eq!(a(Ev::SkillFinish),(20,true));assert_eq!(a(Ev::OwnerPostBorn),(35,true));
    assert_eq!(a(Ev::BuffStart),(0,true));assert_eq!(a(Ev::BuffFinish),(1,true));assert_eq!(a(Ev::BuffTrigger),(2,true));
}
#[test]
fn actual_missing_native_fields_never_fall_through_to_the_old_graph_and_rollback_is_explicit(){
    let (mut b,owner)=actual();
    let node=serde_json::json!({"eventToActions":{"ON_BUFF_TRIGGER":[{"$type":"Torappu.Battle.Action.Nodes+ModifyCost, Assembly-CSharp","_blackboardKey":"delta","_sourceType":"SOURCE"}]}});
    let graph=crate::nodes::with_owner_side(false,||crate::nodes::compile("native_writer_transport_probe",&node,&|key|if key=="delta"{Some(7.0)}else{None},&|_|None)).unwrap();
    let mut spec=crate::buff::BuffSpec::simple("native_writer_transport_probe",crate::buff::SourceKind::EnemyTalent,None,vec![]);
    spec.graph=Some(std::sync::Arc::new(graph));let sid=b.buffs.register(spec);let buff=b.add_buff(sid,owner,Some(owner)).unwrap();
    b.cost=50;let epoch=b.node_refusal_epoch;
    b.run_buff_graph(buff,Ev::BuffTrigger);assert_eq!(b.cost,50);assert!(b.node_refusal_epoch>epoch);
    b.run_buff_graph(buff,Ev::BuffTrigger);assert_eq!(b.cost,57);

}
