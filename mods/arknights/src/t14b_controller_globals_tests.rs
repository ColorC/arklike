use crate::controller_globals::{self as n,Host,Factory,Global,Store,FieldHost};
use std::{num::NonZeroUsize,collections::VecDeque};
use crate::global_buff_list::{ArrayId,BINDING,ADD_BINDING};
fn handle(n:usize)->NonZeroUsize{NonZeroUsize::new(n).unwrap()}
// Explicit controlled original class/array/allocator-field inputs. These
// fixtures are not producers in Battle::new or permission to infer zero.
fn schema(s:&mut Store){
    s.arrays.add_method.write(Some(ADD_BINDING));s.arrays.list_class.write(handle(700));let c=s.arrays.class_fields(handle(700));
    c.binding.write(BINDING);c.initialized.write(true);c.array_class.write(handle(701));c.empty.write(Some(ArrayId(handle(702))));
    let a=s.arrays.array_fields(ArrayId(handle(702)));a.class.write(handle(701));a.length.write(0);
    s.arrays.items_barrier.write(true);s.arrays.array_barrier.write(true);
}
fn fixture_list(s:&mut Store,array:usize)->crate::controller_globals::ListId{
    schema(s);let id=s.allocate();s.construct(id).unwrap();let a=ArrayId(handle(array));
    let f=s.arrays.array_fields(a);f.class.write(handle(701));f.length.write(8);
    let l=s.get(id).unwrap();l.items.write(Some(a));l.size.write(0);l.version.write(0);s.assign(id).unwrap();id
}
fn global(i:usize)->Global{Global(NonZeroUsize::new(i).unwrap())}
fn factory()->Factory{Factory(NonZeroUsize::new(1).unwrap())}
fn row(key:&str)->Option<Option<String>>{Some(Some(key.into()))}

struct H{
    log:Vec<String>,rows:Vec<Option<Option<String>>>,count:Option<i32>,factory:Option<Factory>,
    objects:VecDeque<Option<Global>>,nulls:VecDeque<bool>,store:Store,keys:Vec<Option<String>>,inits:Vec<Option<Option<String>>>,
    fail:Option<&'static str>,replace_after_create:Option<Option<Option<String>>>,shrink_after_equal:bool,
    grow_after_init:bool,shrink_after_init:bool,replace_list_after_init:bool,
}
impl H{
    fn new(rows:Vec<Option<Option<String>>>)->Self{let mut s=Store::default();fixture_list(&mut s,900);
        Self{log:vec![],rows,count:None,factory:Some(factory()),objects:[Some(global(1)),Some(global(2))].into(),nulls:[false,false].into(),store:s,
        keys:vec![],inits:vec![],fail:None,replace_after_create:None,shrink_after_equal:false,grow_after_init:false,shrink_after_init:false,replace_list_after_init:false}}
    fn step(&mut self,s:&str)->Result<(),String>{self.log.push(s.into());if self.fail==Some(s){Err(s.into())}else{Ok(())}}
    fn added(&mut self)->Vec<Global>{let l=self.store.get(self.store.current().unwrap()).unwrap().clone();let n=l.size.read().unwrap();let a=l.items.read().unwrap().unwrap();let a=self.store.arrays.array_fields(a);(0..n as u32).map(|i|a.slots[&i].read().unwrap().unwrap()).collect()}
}
impl Host for H{
    type Data=Option<String>;
    fn enter(&mut self,t:u32)->Result<(),String>{self.step(&format!("enter{t:x}"))}
    fn count(&mut self)->Result<i32,String>{self.step("count")?;Ok(self.count.unwrap_or(self.rows.len() as i32))}
    fn factory(&mut self)->Result<Option<Factory>,String>{self.step("factory")?;Ok(self.factory)}
    fn item(&mut self,i:i32)->Result<Option<Self::Data>,String>{self.step(&format!("item{i}"))?;self.rows.get(i as usize).cloned().ok_or("index".into())}
    fn key(&mut self,d:&Self::Data)->Result<Option<String>,String>{self.step("key")?;Ok(d.clone())}
    fn create(&mut self,_:Factory,key:Option<&str>)->Result<Option<Global>,String>{self.step("create")?;self.keys.push(key.map(str::to_owned));
        if let Some(replace)=self.replace_after_create.take(){self.rows[0]=replace;}
        self.objects.pop_front().ok_or("object supply".into())}
    fn unity_null(&mut self,_:Option<Global>)->Result<bool,String>{self.step("equal")?;if self.shrink_after_equal{self.rows.clear();}
        self.nulls.pop_front().ok_or("Unity result supply".into())}
    fn log_failure(&mut self,d:Option<&Self::Data>)->Result<(),String>{self.step("log")?;if d.is_none(){return Err("log null data".into());}Ok(())}
    fn on_init(&mut self,_:Global,d:Option<&Self::Data>)->Result<(),String>{self.step("init")?;self.inits.push(d.cloned());
        if self.grow_after_init{self.rows.push(row("added"));}if self.shrink_after_init{self.rows.clear();}
        if self.replace_list_after_init{fixture_list(&mut self.store,901);}
        Ok(())}
    fn append(&mut self,o:Global)->Result<(),String>{self.step("append")?;self.store.append(o)}
}
#[test]
fn bulk_zero_and_negative_count_do_not_read_factory_or_data(){
    for count in [0,-1]{let mut h=H::new(vec![row("unused")]);h.count=Some(count);n::create_all(&mut h).unwrap();
        assert_eq!(h.log,["enter600fd1b","count"]);assert!(h.added().is_empty());}
}
#[test]
fn bulk_preserves_original_key_case_and_rereads_the_row_after_factory_and_unity(){
    let mut h=H::new(vec![row("MiXeD")]);h.replace_after_create=Some(row("fresh"));n::create_all(&mut h).unwrap();
    assert_eq!(h.keys,[Some("MiXeD".into())]);assert_eq!(h.inits,[row("fresh")]);assert_eq!(h.added(),[global(1)]);
    assert_eq!(h.log,["enter600fd1b","count","factory","item0","key","create","equal","item0","init","append"]);
}
#[test]
fn bulk_unity_null_logs_skips_init_and_continues_to_the_next_row(){
    let mut h=H::new(vec![row("bad"),row("good")]);h.nulls=[true,false].into();n::create_all(&mut h).unwrap();
    assert_eq!(h.inits,[row("good")]);assert_eq!(h.added(),[global(2)]);assert_eq!(h.log.iter().filter(|s|*s=="log").count(),1);
}
#[test]
fn single_unity_null_with_raw_nonnull_logs_then_still_initializes_and_appends(){
    let mut h=H::new(vec![]);h.nulls=[true].into();let data=Some("MiXeD".into());
    assert_eq!(n::create_one(Some(&data),&mut h).unwrap(),global(1));assert_eq!(h.added(),[global(1)]);
    assert_eq!(h.log,["enter600fd1c","factory","key","create","equal","log","init","append"]);
}
#[test]
fn single_raw_null_logs_before_raising_and_never_initializes_or_adds(){
    let mut h=H::new(vec![]);h.objects=[None].into();h.nulls=[true].into();
    assert!(n::create_one(Some(&None),&mut h).unwrap_err().contains("raw null"));
    assert_eq!(h.log,["enter600fd1c","factory","key","create","equal","log"]);assert!(h.added().is_empty());
}
#[test]
fn factory_getter_and_data_null_checks_keep_the_original_order(){
    let mut h=H::new(vec![None]);assert!(n::create_all(&mut h).unwrap_err().contains("null GlobalBuffData"));assert_eq!(h.log,["enter600fd1b","count","factory","item0"]);
    let mut h=H::new(vec![row("x")]);h.factory=None;assert!(n::create_all(&mut h).unwrap_err().contains("null BattleFactory"));assert_eq!(h.log,["enter600fd1b","count","factory","item0"]);
    let mut h=H::new(vec![]);assert!(n::create_one(None,&mut h).unwrap_err().contains("null GlobalBuffData"));assert_eq!(h.log,["enter600fd1c","factory"]);
}
#[test]
fn cached_initial_count_ignores_growth_but_shrink_is_an_index_error_after_prior_effects(){
    let mut h=H::new(vec![row("first")]);h.grow_after_init=true;n::create_all(&mut h).unwrap();assert_eq!(h.rows.len(),2);assert_eq!(h.added(),[global(1)]);
    let mut h=H::new(vec![row("first"),row("second")]);h.shrink_after_init=true;
    assert_eq!(n::create_all(&mut h).unwrap_err(),"index");assert_eq!(h.added(),[global(1)]);
    assert_eq!(&h.log[h.log.len()-2..],["factory","item1"]);
}
#[test]
fn second_indexer_failure_stops_even_the_null_logging_branch_after_object_creation(){
    let mut h=H::new(vec![row("first")]);h.shrink_after_equal=true;h.nulls=[true].into();
    assert_eq!(n::create_all(&mut h).unwrap_err(),"index");assert_eq!(h.objects.len(),1);assert!(h.added().is_empty());assert!(!h.log.iter().any(|s|s=="log"));
}
#[test]
fn second_null_row_is_passed_to_init_instead_of_being_silently_replaced_with_the_first(){
    let mut h=H::new(vec![row("first")]);h.replace_after_create=Some(None);n::create_all(&mut h).unwrap();assert_eq!(h.inits,[None]);
}
#[test]
fn callback_errors_keep_prefix_and_list_is_reread_after_successful_init(){
    for fail in ["factory","create","equal","init","append"]{
        let mut h=H::new(vec![row("x")]);h.fail=Some(fail);assert_eq!(n::create_all(&mut h).unwrap_err(),fail);assert!(h.added().is_empty());
        if fail=="init"{assert!(!h.log.iter().any(|s|s=="append"));}
    }
    let mut h=H::new(vec![row("x")]);let old=h.store.current().unwrap();h.replace_list_after_init=true;n::create_all(&mut h).unwrap();
    assert_ne!(old,h.store.current().unwrap());assert!(h.store.get(old).unwrap().size.read()==Some(0));assert_eq!(h.added(),[global(1)]);
}
#[test]
fn list_field_unknown_null_and_null_backing_are_distinct_and_version_increments_before_backing_error(){
    let mut s=Store::default();assert!(s.append(global(1)).unwrap_err().contains("producer missing"));s.list=Some(None);assert!(s.append(global(1)).unwrap_err().contains("is null"));
    schema(&mut s);let id=s.allocate();s.assign(id).unwrap();assert!(s.append(global(1)).unwrap_err().contains("version+1c"));assert!(s.get(id).unwrap().version.read().is_none());
    let l=s.get(id).unwrap();l.version.write(0);l.items.write(None);assert!(s.append(global(1)).unwrap_err().contains("null backing"));assert_eq!(s.get(id).unwrap().version.read(),Some(1));
    s.construct(id).unwrap();let l=s.get(id).unwrap();l.version.write(u32::MAX);l.size.write(0);l.items.write(Some(ArrayId(handle(900))));let a=s.arrays.array_fields(ArrayId(handle(900)));a.class.write(handle(701));a.length.write(2);
    s.append(global(1)).unwrap();assert_eq!(s.get(id).unwrap().version.read(),Some(0));assert_eq!(s.arrays.array_fields(ArrayId(handle(900))).slots[&0].read(),Some(Some(global(1))));
}
struct F{log:Vec<&'static str>,fail:Option<&'static str>,field:Option<u32>}
impl FieldHost for F{
    type List=u32;
    fn allocate(&mut self)->Result<Option<u32>,String>{self.log.push("allocate");if self.fail==Some("allocate"){return Err("allocate".into());}Ok((self.fail!=Some("null")).then_some(2))}
    fn construct(&mut self,_:u32)->Result<(),String>{self.log.push("construct");if self.fail==Some("construct"){Err("construct".into())}else{Ok(())}}
    fn assign(&mut self,v:u32)->Result<(),String>{self.log.push("assign");if self.fail==Some("assign"){Err("assign".into())}else{self.field=Some(v);Ok(())}}
}
#[test]
fn field_initializer_constructs_before_publication_and_all_failures_keep_the_old_field(){
    let mut h=F{log:vec![],fail:None,field:Some(1)};n::initialize_field(&mut h).unwrap();assert_eq!(h.field,Some(2));assert_eq!(h.log,["allocate","construct","assign"]);
    for fail in ["allocate","null","construct","assign"]{let mut h=F{log:vec![],fail:Some(fail),field:Some(1)};assert!(n::initialize_field(&mut h).is_err());assert_eq!(h.field,Some(1));}
}

struct FactoryH{log:Vec<&'static str>,object:Option<Global>,null:bool,transforms:VecDeque<Option<u32>>,fail:Option<&'static str>,scales:Vec<(u32,[u32;3])>}
impl Default for FactoryH{fn default()->Self{Self{log:vec![],object:Some(global(1)),null:false,transforms:[Some(10),Some(20),Some(30)].into(),fail:None,scales:vec![]}}}
impl FactoryH{fn step(&mut self,s:&'static str)->Result<(),String>{self.log.push(s);if self.fail==Some(s){Err(s.into())}else{Ok(())}}}
impl n::FactoryHost for FactoryH{
    type Transform=u32;
    fn enter(&mut self)->Result<(),String>{self.step("enter")}
    fn path(&mut self,_:Option<&str>)->Result<String,String>{self.step("path")?;Ok("controlled resource path".into())}
    fn resource_class(&mut self)->Result<(),String>{self.step("resource_class")}
    fn pool_allocate(&mut self,_:&str)->Result<Option<Global>,String>{self.step("pool_allocate")?;Ok(self.object)}
    fn unity_class(&mut self)->Result<(),String>{self.step("unity_class")}
    fn unity_null(&mut self,_:Option<Global>)->Result<bool,String>{self.step("equal")?;Ok(self.null)}
    fn transform(&mut self,_:Global)->Result<Option<u32>,String>{self.step("transform")?;self.transforms.pop_front().ok_or("transform supply".into())}
    fn parent(&mut self)->Result<Option<u32>,String>{self.step("parent")?;Ok(None)}
    fn set_parent(&mut self,_:u32,_:Option<u32>)->Result<(),String>{self.step("set_parent")}
    fn vector_metadata(&mut self,which:n::VectorLiteral)->Result<(),String>{self.step(match which{n::VectorLiteral::One=>"one_metadata",n::VectorLiteral::Zero=>"zero_metadata"})}
    fn one(&mut self)->Result<[u32;3],String>{self.step("one")?;Ok([1.0f32.to_bits();3])}
    fn set_scale(&mut self,t:u32,v:[u32;3])->Result<(),String>{self.step("scale")?;self.scales.push((t,v));Ok(())}
    fn zero(&mut self)->Result<[u32;3],String>{self.step("zero")?;Ok([0;3])}
    fn set_position(&mut self,t:u32,v:[u32;3])->Result<(),String>{self.step("position")?;self.scales.push((t,v));Ok(())}
}
#[test]
fn factory_requeries_transform_three_times_and_keeps_parent_scale_position_order(){
    let mut h=FactoryH::default();assert_eq!(n::factory_create(Some("MiXeD"),&mut h).unwrap(),Some(global(1)));
    assert_eq!(h.log,["enter","path","resource_class","pool_allocate","unity_class","equal","transform","parent","set_parent","transform","one_metadata","one","scale","transform","zero_metadata","zero","position"]);
    assert_eq!(h.scales,[(20,[1.0f32.to_bits();3]),(30,[0;3])]);
}
#[test]
fn factory_unity_null_returns_null_and_never_touches_transform_or_parent(){
    let mut h=FactoryH{null:true,..Default::default()};assert_eq!(n::factory_create(None,&mut h).unwrap(),None);assert_eq!(h.log.last(),Some(&"equal"));assert!(h.transforms.len()==3);
    let mut h=FactoryH{object:None,..Default::default()};assert!(n::factory_create(None,&mut h).unwrap_err().contains("raw null"));
}
#[test]
fn factory_failure_prefixes_do_not_replay_or_replace_unavailable_scene_values(){
    for fail in ["path","resource_class","pool_allocate","unity_class","equal","parent","set_parent","one_metadata","one","scale","zero_metadata","zero","position"]{
        let mut h=FactoryH{fail:Some(fail),..Default::default()};assert_eq!(n::factory_create(Some("x"),&mut h).unwrap_err(),fail);
        assert_eq!(h.log.iter().filter(|s|**s==fail).count(),1);
    }
    for at in 0..3{let mut h=FactoryH::default();h.transforms[at]=None;assert!(n::factory_create(Some("x"),&mut h).unwrap_err().contains("null Transform"));assert_eq!(h.log.iter().filter(|s|**s=="transform").count(),at+1);}
}
#[test]
fn second_null_transform_still_prepares_one_metadata_but_does_not_read_static_one(){
    let mut h=FactoryH::default();h.transforms[1]=None;
    assert!(n::factory_create(None,&mut h).unwrap_err().contains("second null Transform"));
    assert_eq!(h.log.last(),Some(&"one_metadata"));assert!(!h.log.iter().any(|s|*s=="one"));
    let mut h=FactoryH{fail:Some("one_metadata"),..Default::default()};h.transforms[1]=None;
    assert_eq!(n::factory_create(None,&mut h).unwrap_err(),"one_metadata");
}
#[test]
fn third_null_transform_prepares_zero_metadata_after_scale_before_null_error(){
    let mut h=FactoryH::default();h.transforms[2]=None;
    assert!(n::factory_create(None,&mut h).unwrap_err().contains("third null Transform"));
    assert_eq!(h.log.last(),Some(&"zero_metadata"));assert!(!h.log.iter().any(|s|*s=="zero"));assert_eq!(h.scales,[(20,[1.0f32.to_bits();3])]);
    let mut h=FactoryH{fail:Some("zero_metadata"),..Default::default()};h.transforms[2]=None;
    assert_eq!(n::factory_create(None,&mut h).unwrap_err(),"zero_metadata");
}
#[test]
fn first_null_transform_never_starts_either_vector_metadata_request(){
    let mut h=FactoryH::default();h.transforms[0]=None;
    assert!(n::factory_create(None,&mut h).unwrap_err().contains("first null Transform"));
    assert_eq!(h.log.last(),Some(&"transform"));assert!(!h.log.iter().any(|s|s.ends_with("metadata")));
}
struct P{log:Vec<&'static str>,fail:Option<&'static str>,seen:Option<Option<String>>}
impl n::PathHost for P{
    fn file_util_class(&mut self)->Result<(),String>{self.log.push("class");if self.fail==Some("class"){Err("class".into())}else{Ok(())}}
    fn prefix(&mut self)->Result<String,String>{self.log.push("prefix");if self.fail==Some("prefix"){Err("prefix".into())}else{Ok("battle/prefabs/[uc]globalbuffs".into())}}
    fn combine(&mut self,p:&str,k:Option<&str>)->Result<String,String>{self.log.push("combine");self.seen=Some(k.map(str::to_owned));Ok(format!("{p}/{}",k.unwrap_or("")))}
}
#[test]
fn resource_path_keeps_key_case_and_null_and_does_not_skip_independent_fileutil_init(){
    for key in [None,Some("MiXeD")]{let mut h=P{log:vec![],fail:None,seen:None};n::global_buff_path(key,&mut h).unwrap();assert_eq!(h.seen,Some(key.map(str::to_owned)));assert_eq!(h.log,["class","prefix","combine"]);}
    let mut h=P{log:vec![],fail:Some("class"),seen:None};assert_eq!(n::global_buff_path(Some("x"),&mut h).unwrap_err(),"class");assert_eq!(h.log,["class"]);
}

use crate::{battle::{Battle,BattleOpts},event::NullSink};
use serde_json::{Value,json};
fn battle(mask:u32)->Battle<NullSink>{
    // Isolate constructor for the later Factory-consumer contracts. A real
    // unproduced Controller constructor is tested explicitly below.
    let mut b=Battle::new_with(crate::c10e_tests::data().unwrap(),&crate::c13_tests::basic(),NullSink,false,BattleOpts{..Default::default()}).unwrap();b
}
fn data(key:&str)->Value{json!({"prefabKey":key,"blackboard":[{"key":"damage","value":7.0,"valueStr":null},{"key":"interval","value":0.5,"valueStr":null}],"overrideCameraEffect":null,"passProfessionMaskFlag":false,"professionMask":0,"playerSideMask":0,"useExtraData":false,"extraRuntimeData":null,"source":null})}
#[test]
fn actual_controller_requires_real_class_and_ctor_does_not_produce_zero_size_or_version(){
    let result=Battle::new_with(crate::c10e_tests::data().unwrap(),&crate::c13_tests::basic(),NullSink,false,BattleOpts{..Default::default()});
    assert!(match result{Err(e)=>e.contains("actual class/rgctx"),Ok(_)=>false});
    let mut b=battle(2);assert!(b.controller_create_level_globals().is_ok());assert!(b.controller_globals.current().is_err());
    schema(&mut b.controller_globals);b.initialize_controller_global_list().unwrap();let id=b.controller_globals.current().unwrap();let l=b.controller_globals.get(id).unwrap();
    assert!(l.version.read().is_none());assert!(l.size.read().is_none());assert_eq!(l.items.read(),Some(Some(ArrayId(handle(702)))));
    b.initialize_controller_global_list().unwrap();assert_ne!(b.controller_globals.current().unwrap(),id);
}
#[test]
fn actual_nonempty_controller_path_refuses_unproduced_factory_and_never_uses_lowercase_catalog_as_a_unity_object(){
    let mut b=battle(2);
    b.level.global_buffs=vec![data("PERIODIC_DAMAGE")];b.register_level_globals();
    assert!(b.refused.iter().any(|(_,s)|s.contains("_factory+38")));assert!(b.level_global_specs.is_empty());
    assert!(b.controller_globals.current().is_err());
    assert_eq!(b.level.global_buffs[0]["prefabKey"],"PERIODIC_DAMAGE");
}
#[test]
fn actual_known_null_factory_and_single_argument_errors_are_not_unknown_or_default_success(){
    let mut b=battle(2);
    assert!(b.controller_create_global_buff(None).unwrap_err().contains("scene field binding"));
    b.controller_globals.factory=Some(None);assert!(b.controller_create_global_buff(None).unwrap_err().contains("null GlobalBuffData"));
    assert!(b.controller_create_global_buff(Some(&data("x"))).unwrap_err().contains("null BattleFactory"));
    b.level.global_buffs=vec![data("x")];assert!(b.controller_create_level_globals().unwrap_err().contains("null BattleFactory"));
}
#[test]
fn explicit_controller_rollback_preserves_the_old_global_contract_without_producing_a_native_list(){
    let mut b=battle(49152|16384);assert!(b.controller_globals.current().is_err());
    b.level.global_buffs=vec![data("PERIODIC_DAMAGE")];b.register_level_globals();assert_eq!(b.level_global_specs.len(),1);

}

// the strict Controller/fc00 boundary remains reachable with mask2.
#[test]
fn gate03_levels_keep_default_global_contract_and_explicit_candidate_factory_refusal(){
    let data=crate::c10e_tests::data().expect("original gamedata");
    for level in ["Obt/Roguelike/RO3/level_rogue3_2-4","Obt/Roguelike/RO3/level_rogue3_ev-5"]{
        let snap=crate::c13_tests::level_snap(level,"rogue_3");
        let default=Battle::new_with(data,&snap,NullSink,false,BattleOpts::default()).unwrap();
        let rollback=Battle::new_with(data,&snap,NullSink,false,BattleOpts{..Default::default()}).unwrap();
        let candidate=Battle::new_with(data,&snap,NullSink,false,BattleOpts{..Default::default()});
        assert!(default.level.global_buffs.iter().any(|r|r["prefabKey"].as_str()==Some("mainline12_sightManager")),"{level}: original level input");
        let keys=|b:&Battle<NullSink>|b.level_global_specs.iter().map(|s|s.key.clone()).collect::<Vec<_>>();
        assert!(keys(&default).iter().any(|s|s=="mainline12_sightManager"),"{level}: explicit compatibility path");

        assert!(default.controller_globals.current().is_err());
        assert!(!default.refused.iter().any(|(_,s)|s.contains("_factory+38")));
        assert!(match candidate{Err(e)=>e.contains("actual class/rgctx"),Ok(_)=>false},"{level}: missing actual List class must precede the later Factory Host");
    }
}
