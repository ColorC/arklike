use crate::buff_new::{self,Host};

#[derive(Default)]
struct H {
    log:Vec<String>,fail:Option<usize>,anti:[bool;3],unity:bool,source:Option<u32>,
    owners:Vec<Option<u32>>,flags:[bool;2],pools:Vec<Option<u32>>,loan:Option<u32>,
    custom_empty:bool,status:bool,list:Option<u32>,registry:Option<u32>,owner_started:bool,
    finished:bool,key_empty:bool,group:Option<u32>,group_add:bool,buff_started:bool,
}
impl H {
    fn normal()->Self{Self{anti:[true;3],source:Some(7),owners:vec![Some(8),Some(9)],pools:vec![Some(1),Some(2)],loan:Some(10),custom_empty:true,status:true,list:Some(3),registry:Some(4),owner_started:true,key_empty:true,group:Some(5),group_add:true,..Default::default()}}
    fn step(&mut self,s:impl Into<String>)->Result<(),String>{self.log.push(s.into());if self.fail==Some(self.log.len()){Err(format!("failed:{}",self.log.last().unwrap()))}else{Ok(())}}
}
macro_rules! read {
    ($name:ident,$field:ident,$ret:ty) => {fn $name(&mut self)->Result<$ret,String>{self.step(stringify!($name))?;Ok(self.$field)}};
}
macro_rules! buff_read {
    ($name:ident,$field:ident,$ret:ty) => {fn $name(&mut self,b:u32)->Result<$ret,String>{self.step(format!("{}:{b}",stringify!($name)))?;Ok(self.$field)}};
}
impl Host for H {
    type Buff=u32;type Pool=u32;type Entity=u32;type List=u32;type Pointer=(u64,u64);type Registry=u32;type Group=u32;
    fn enter(&mut self)->Result<(),String>{self.step("enter")}
    fn check_finished(&mut self)->Result<(),String>{self.step("check_finished")}
    fn abnormal_anti(&mut self)->Result<bool,String>{self.step("abnormal_anti")?;Ok(self.anti[0])}
    fn levitate_condition(&mut self)->Result<bool,String>{self.step("levitate_condition")?;Ok(self.anti[1])}
    fn ground_bound_condition(&mut self)->Result<bool,String>{self.step("ground_bound_condition")?;Ok(self.anti[2])}
    read!(source_unity_nonnull,unity,bool);read!(source,source,Option<u32>);
    fn owner(&mut self)->Result<Option<u32>,String>{self.step("owner")?;Ok(self.owners.remove(0))}
    fn abnormal(&mut self,e:u32,f:u32)->Result<bool,String>{self.step(format!("abnormal:{e}:{f}"))?;Ok(self.flags[(f-37) as usize])}
    fn pool(&mut self)->Result<Option<u32>,String>{self.step("pool")?;Ok(self.pools.remove(0))}
    fn loan(&mut self,p:u32)->Result<Option<u32>,String>{self.step(format!("loan:{p}"))?;Ok(self.loan)}
    fn reset(&mut self,b:u32)->Result<(),String>{self.step(format!("reset:{b}"))}
    read!(custom_effect_empty,custom_empty,bool);
    fn override_effect(&mut self,b:u32)->Result<(),String>{self.step(format!("override_effect:{b}"))}
    buff_read!(status_resistable_anti,status,bool);
    fn release(&mut self,p:u32,b:u32)->Result<(),String>{self.step(format!("release:{p}:{b}"))}
    read!(list,list,Option<u32>);
    fn pointer(&mut self,b:u32)->Result<(u64,u64),String>{self.step(format!("pointer:{b}"))?;Ok((0x1234,0xfedcba9876543210))}
    fn add_list(&mut self,l:u32,p:(u64,u64))->Result<(),String>{self.step(format!("add_list:{l}:{:x}:{:x}",p.0,p.1))}
    read!(registry,registry,Option<u32>);
    fn instance_uid(&mut self,b:u32)->Result<u32,String>{self.step(format!("instance_uid:{b}"))?;Ok(0xfffffff1)}
    fn add_registry(&mut self,r:u32,u:u32,b:u32)->Result<(),String>{self.step(format!("add_registry:{r}:{u}:{b}"))}
    fn owner_started(&mut self,o:u32)->Result<bool,String>{self.step(format!("owner_started:{o}"))?;Ok(self.owner_started)}
    fn start(&mut self,b:u32)->Result<(),String>{self.step(format!("start:{b}"))}
    fn abnormal_anti_mask(&mut self,b:u32)->Result<i64,String>{self.step(format!("abnormal_anti_mask:{b}"))?;Ok(-2147483647)}
    fn filter_abnormal_anti(&mut self,m:i64)->Result<(),String>{self.step(format!("filter_abnormal_anti:{m}"))}
    buff_read!(finished,finished,bool);buff_read!(override_key_empty,key_empty,bool);
    fn enable(&mut self,b:u32)->Result<(),String>{self.step(format!("enable:{b}"))}
    buff_read!(group,group,Option<u32>);
    fn add_group(&mut self,g:u32,b:u32)->Result<bool,String>{self.step(format!("add_group:{g}:{b}"))?;Ok(self.group_add)}
    buff_read!(buff_started,buff_started,bool);
    fn finish_remove(&mut self,b:u32)->Result<(),String>{self.step(format!("finish_remove:{b}"))}
}
fn has(h:&H,s:&str)->bool{h.log.iter().any(|x|x==s)}

#[test]
fn complete_normal_order_keeps_pointer_halves_and_real_uid_distinct_from_logical_buff(){
    let mut h=H::normal();assert_eq!(buff_new::run(&mut h).unwrap(),Some(10));
    assert_eq!(h.log,["enter","check_finished","abnormal_anti","levitate_condition","ground_bound_condition","source_unity_nonnull","pool","loan:1","reset:10","custom_effect_empty","status_resistable_anti:10","list","pointer:10","add_list:3:1234:fedcba9876543210","registry","instance_uid:10","add_registry:4:4294967281:10","owner","owner_started:8","start:10","abnormal_anti_mask:10","filter_abnormal_anti:-2147483647","finished:10","override_key_empty:10","enable:10"]);
}
#[test]
fn all_three_admission_tests_short_circuit_after_check_finished(){
    for i in 0..3{let mut h=H::normal();h.anti[i]=false;assert_eq!(buff_new::run(&mut h).unwrap(),None);assert_eq!(h.log.len(),i+3);assert!(!has(&h,"pool"));assert!(has(&h,"check_finished"));}
}
#[test]
fn source_unity_gate_and_two_native_flags_have_independent_owners_and_short_circuits(){
    let mut h=H::normal();h.unity=true;h.flags=[true,false];assert_eq!(buff_new::run(&mut h).unwrap(),Some(10));
    assert!(has(&h,"abnormal:7:37"));assert!(has(&h,"abnormal:8:38"));assert!(has(&h,"owner_started:9"));
    let mut h=H::normal();h.unity=true;h.flags=[true,true];assert_eq!(buff_new::run(&mut h).unwrap(),None);assert!(!has(&h,"pool"));
    let mut h=H::normal();h.unity=true;h.flags=[false,true];buff_new::run(&mut h).unwrap();assert!(!has(&h,"abnormal:8:38"));assert!(has(&h,"owner_started:8"));
    let mut h=H::normal();h.unity=true;h.source=None;assert!(buff_new::run(&mut h).unwrap_err().contains("source null"));assert!(!has(&h,"pool"));
}
#[test]
fn source_null_anti_owner_null_and_start_owner_null_are_not_successful_admission(){
    let mut h=H::normal();h.unity=true;h.flags=[true,false];h.owners[0]=None;assert!(buff_new::run(&mut h).unwrap_err().contains("anti owner null"));assert!(!has(&h,"pool"));
    let mut h=H::normal();h.owners[0]=None;assert!(buff_new::run(&mut h).unwrap_err().contains("start owner null"));assert!(has(&h,"add_registry:4:4294967281:10"));assert!(!has(&h,"enable:10"));
}
#[test]
fn reset_precedes_custom_effect_and_status_failure_releases_to_fresh_pool_only(){
    let mut h=H::normal();h.custom_empty=false;h.status=false;assert_eq!(buff_new::run(&mut h).unwrap(),None);
    assert_eq!(&h.log[8..],["reset:10","custom_effect_empty","override_effect:10","status_resistable_anti:10","pool","release:2:10"]);
    let mut h=H::normal();h.status=false;h.pools[1]=None;assert!(buff_new::run(&mut h).unwrap_err().contains("release pool null"));assert!(!h.log.iter().any(|x|x.starts_with("release:")));
}
#[test]
fn null_pool_or_null_loan_never_calls_reset_or_fabricates_a_buff(){
    let mut h=H::normal();h.pools[0]=None;assert!(buff_new::run(&mut h).unwrap_err().contains("pool null"));assert!(!has(&h,"loan:1"));
    let mut h=H::normal();h.loan=None;assert!(buff_new::run(&mut h).unwrap_err().contains("null Buff"));assert!(!has(&h,"reset:10"));
}
#[test]
fn list_and_dictionary_null_checks_keep_earlier_conversion_and_uid_side_effects(){
    let mut h=H::normal();h.list=None;assert!(buff_new::run(&mut h).unwrap_err().contains("list null"));assert_eq!(h.log.last().unwrap(),"pointer:10");assert!(!has(&h,"registry"));
    let mut h=H::normal();h.registry=None;assert!(buff_new::run(&mut h).unwrap_err().contains("registry null"));assert_eq!(h.log.last().unwrap(),"instance_uid:10");assert!(has(&h,"add_list:3:1234:fedcba9876543210"));
}
#[test]
fn inactive_owner_skips_start_but_still_updates_anti_and_can_enable(){
    let mut h=H::normal();h.owner_started=false;assert_eq!(buff_new::run(&mut h).unwrap(),Some(10));assert!(!has(&h,"start:10"));assert!(has(&h,"filter_abnormal_anti:-2147483647"));assert!(has(&h,"enable:10"));
}
#[test]
fn finished_unstarted_buff_is_retained_but_started_finished_buff_is_removed(){
    for started in [false,true]{let mut h=H::normal();h.finished=true;h.buff_started=started;assert_eq!(buff_new::run(&mut h).unwrap(),if started{None}else{Some(10)});assert_eq!(has(&h,"finish_remove:10"),started);assert!(!has(&h,"override_key_empty:10"));assert!(!has(&h,"enable:10"));}
}
#[test]
fn override_group_acceptance_rejection_and_null_are_distinct(){
    for accepted in [true,false]{let mut h=H::normal();h.key_empty=false;h.group_add=accepted;assert_eq!(buff_new::run(&mut h).unwrap(),if accepted{Some(10)}else{None});assert_eq!(has(&h,"finish_remove:10"),!accepted);assert!(!has(&h,"enable:10"));}
    let mut h=H::normal();h.key_empty=false;h.group=None;assert!(buff_new::run(&mut h).unwrap_err().contains("group null"));assert!(!has(&h,"finish_remove:10"));
}
#[test]
fn every_normal_host_failure_preserves_exact_prefix_without_implicit_cleanup(){
    let mut good=H::normal();buff_new::run(&mut good).unwrap();
    for i in 1..=good.log.len(){let mut h=H::normal();h.fail=Some(i);assert!(buff_new::run(&mut h).is_err());assert_eq!(h.log,good.log[..i]);assert!(!has(&h,"release:1:10"));assert!(!has(&h,"finish_remove:10"));}
    // Include callbacks on the two non-normal tails, not just the enable lane.
    for lane in 0..3{let mut good=H::normal();match lane{0=>{good.status=false;good.custom_empty=false},1=>{good.key_empty=false;good.group_add=false},_=>{good.finished=true;good.buff_started=true}};buff_new::run(&mut good).unwrap();for i in 1..=good.log.len(){let mut h=H::normal();match lane{0=>{h.status=false;h.custom_empty=false},1=>{h.key_empty=false;h.group_add=false},_=>{h.finished=true;h.buff_started=true}};h.fail=Some(i);assert!(buff_new::run(&mut h).is_err());assert_eq!(h.log,good.log[..i]);}}
}

use crate::{buff_binding::{self,Handle,ResetHost},ability_context::{Pointer,Reference},object_ptr};
fn handle(i:usize)->Handle{Handle::new(i).unwrap()}
#[derive(Default)]struct R{log:Vec<&'static str>,fail:Option<usize>,data:Option<Option<Handle>>,container:Option<Option<Handle>>}
impl R{fn step(&mut self,s:&'static str)->Result<(),String>{self.log.push(s);if self.fail==Some(self.log.len()){Err(s.into())}else{Ok(())}}}
impl ResetHost for R{
    fn enter(&mut self)->Result<(),String>{self.step("enter")}
    fn write_data(&mut self,d:Option<Handle>)->Result<(),String>{self.step("data")?;self.data=Some(d);Ok(())}
    fn data_barrier(&mut self)->Result<(),String>{self.step("data_barrier")}
    fn write_container(&mut self,c:Option<Handle>)->Result<(),String>{self.step("container")?;self.container=Some(c);Ok(())}
    fn container_barrier(&mut self)->Result<(),String>{self.step("container_barrier")}
}
#[test]
fn reset_binding_writes_both_fields_before_null_data_check_and_retains_failure_prefix(){
    let mut r=R::default();assert!(buff_binding::reset_binding(None,None,&mut r).unwrap_err().contains("after binding"));assert_eq!((r.data,r.container),(Some(None),Some(None)));assert_eq!(r.log,["enter","data","data_barrier","container","container_barrier"]);
    for i in 1..=5{let mut r=R{fail:Some(i),..Default::default()};assert!(buff_binding::reset_binding(Some(handle(2)),Some(handle(3)),&mut r).is_err());assert_eq!(r.data.is_some(),i>2);assert_eq!(r.container.is_some(),i>4);}
    let mut r=R::default();assert_eq!(buff_binding::reset_binding(Some(handle(2)),None,&mut r).unwrap(),handle(2));assert_eq!(r.container,Some(None));
}
struct O{container:Result<Option<Handle>,String>,owner:Result<Option<Reference>,String>,calls:usize}
impl buff_binding::OwnerHost for O{
    fn enter(&mut self)->Result<(),String>{Ok(())}
    fn container(&mut self)->Result<Option<Handle>,String>{self.container.clone()}
    fn enter_container(&mut self,_:Handle)->Result<(),String>{Ok(())} // explicit ordinary child fixture
    fn owner(&mut self,_:Handle)->Result<Option<Reference>,String>{self.calls+=1;self.owner.clone()}
}
#[test]
fn raw_owner_getter_distinguishes_unproduced_container_null_container_and_null_owner(){
    let mut h=O{container:Err("unknown".into()),owner:Ok(None),calls:0};assert_eq!(buff_binding::owner(&mut h).unwrap_err(),"unknown");assert_eq!(h.calls,0);
    h.container=Ok(None);assert!(buff_binding::owner(&mut h).unwrap_err().contains("null container"));assert_eq!(h.calls,0);
    h.container=Ok(Some(handle(1)));assert_eq!(buff_binding::owner(&mut h).unwrap(),None);assert_eq!(h.calls,1);
    h.owner=Ok(Some(Reference::Entity{owner:99}));assert_eq!(buff_binding::owner(&mut h).unwrap(),Some(Reference::Entity{owner:99}));
}
struct P{log:Vec<&'static str>,field:object_ptr::Field}
impl object_ptr::Host for P{
    fn prepare(&mut self,_:object_ptr::Prepare)->Result<(),String>{self.log.push("prepare");Ok(())}
    fn object_extensions_class(&mut self)->Result<(),String>{self.log.push("class");Ok(())}
    fn instance_uid(&mut self,_:Reference)->Result<u32,String>{self.log.push("uid");self.field.publish(Pointer{object:Some(Reference::Entity{owner:88}),instance:7});Ok(7)}
    fn is_unity_object(&mut self,_:Reference)->Result<bool,String>{self.log.push("type");Ok(false)}
    fn unity_class(&mut self)->Result<(),String>{Err("unexpected Unity".into())}
    fn unity_equal_null(&mut self,_:Option<Reference>)->Result<bool,String>{Err("unexpected Unity".into())}
}
#[test]
fn source_and_projectile_lock_re_read_shared_field_after_uid_callback(){
    for projectile in [false,true]{let f=object_ptr::Field::default();let mut p=P{log:vec![],field:f.clone()};let err=buff_binding::source(f.clone(),projectile,&mut p).unwrap_err();assert!(err.contains(if projectile{"projectile+38"}else{"source+18"}));assert_eq!(p.log,["prepare","class"]);
        f.publish(Pointer{object:Some(Reference::Entity{owner:77}),instance:1});p.log.clear();assert_eq!(buff_binding::source(f.clone(),projectile,&mut p).unwrap(),Some(Reference::Entity{owner:88}));assert_eq!(p.log,["prepare","class","type","uid"]);
        f.publish(Pointer{object:None,instance:0});assert_eq!(buff_binding::source(f.clone(),projectile,&mut p).unwrap(),None);
        assert!(buff_binding::source(f,projectile,&mut object_ptr::Missing).unwrap_err().contains("generic class/rgctx"));
    }
}

use crate::{battle::{Battle},event::NullSink,nodes::Ev};
fn actual()->(Battle<NullSink>,u32){crate::c21_tests::battle_with_enemy().expect("original gamedata")}
#[test]
fn actual_source_new_precedes_compatibility_mutation_and_preserves_default_isolation(){
    let (mut b,o)=actual();let s=b.buffs.register(crate::buff::BuffSpec::simple("new_source_probe",crate::buff::SourceKind::EnemyTalent,None,vec![]));let n=b.buffs.insts.len();let before=b.world.attrs[o as usize];
    b.strict=true;let epoch=b.node_refusal_epoch;
    assert_eq!(b.add_buff(s,o,Some(o)),None);assert_eq!(b.buffs.insts.len(),n);for attr in crate::attributes::ALL_ATTRS{assert_eq!(b.world.attrs[o as usize].get(attr),before.get(attr));}assert!(b.strict_error.is_some());assert!(b.node_refusal_epoch>epoch);assert!(b.refused.iter().any(|(_,s)|s.contains("NewBuff0600ff24")&&s.contains("Entity BuffContainer")));
    assert_eq!(49152,49152);
    assert!(b.add_buff(s,o,Some(o)).is_some());
}
#[test]
fn actual_known_null_and_known_container_never_become_an_empty_or_successful_native_list(){
    let (mut b,o)=actual();let s=b.buffs.register(crate::buff::BuffSpec::simple("new_field_probe",crate::buff::SourceKind::EnemyTalent,None,vec![]));let n=b.buffs.insts.len();
    b.buff_bindings.entity_container(o).write(None);assert_eq!(b.add_buff(s,o,None),None);assert!(b.refused.iter().any(|(_,s)|s.contains("NewBuff0600ff24")&&s.contains("field null")));
    let epoch=b.node_refusal_epoch;b.buff_bindings.entity_container(o).write(Some(handle(9)));assert_eq!(b.add_buff(s,o,None),None);assert!(b.node_refusal_epoch>epoch);assert!(b.refused.iter().any(|(_,s)|s.contains("NewBuff0600ff24")&&s.contains("sorted double-buffered")));assert_eq!(b.buffs.insts.len(),n);
    assert!(b.add_buff(s,o,None).is_some());
}
#[test]
fn actual_reset_binding_is_a_shared_field_prefix_and_cannot_complete_reset_or_context_scope(){
    // Explicit own entry before testing the later shared Reset/context fields.
    fn entry(b:&mut Battle<NullSink>){let c=handle(500);let s=handle(600);b.buff_modifier.buff_class.write(Some(c));b.buff_modifier.once.entry(crate::buff_entry::RUN_ACTIONS).or_default().write(1);b.controller_life.dictionaries.class(c).initialized.write(1);b.controller_life.dictionaries.class(c).static_fields.write(Some(s));b.buff_modifier.patches.entry((s,0x658)).or_default().write(None);}

    let (mut b,o)=actual();let s=b.buffs.register(crate::buff::BuffSpec::simple("reset_field_probe",crate::buff::SourceKind::EnemyTalent,None,vec![]));let id=b.add_buff(s,o,None).unwrap();let context=b.ability_context.current().unwrap();
    entry(&mut b);
    assert!(b.native_buff_run_actions(id,Ev::BuffStart).unwrap_err().contains("field producer"));
    assert!(b.native_buff_reset_binding(id,None,Some(handle(17))).unwrap_err().contains("after binding"));let fields=b.buff_bindings.buff(id).unwrap();assert_eq!(fields.data.read(),Some(None));assert_eq!(fields.container.read(),Some(Some(handle(17))));assert!(fields.source.get().is_none());
    assert!(b.native_buff_run_actions(id,Ev::BuffStart).unwrap_err().contains("shared writer-scope"));assert_eq!(b.ability_context.current().unwrap(),context);assert!(!b.ability_context.get(context.unwrap()).unwrap().scope_known());
    assert!(b.native_buff_reset_binding(id,Some(handle(6)),None).unwrap_err().contains("binding prefix written"));assert_eq!(fields.data.read(),Some(Some(handle(6))));assert_eq!(fields.container.read(),Some(None));assert!(b.native_buff_run_actions(id,Ev::BuffStart).unwrap_err().contains("null container+10"));
    assert!(b.native_buff_run_actions(id,Ev::BuffStart).unwrap_err().contains("producer Host missing"));
}
