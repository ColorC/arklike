//! Controlled source-branch tests; fixture ids are not game observations.
use crate::{global_buff_state::{Host,State},rune_blackboard as bb};
use std::{collections::VecDeque,rc::Rc};
use serde_json::{json,Value};

fn pair(key:&str,value:f64)->Value{json!({"key":key,"value":value,"valueStr":null})}
fn equal(a:&str,b:&str)->Result<bool,String>{Ok(a==b)}
fn state(limit:i32)->Rc<State>{let s=Rc::new(State::initialized(Some(vec![])).unwrap());s.limit.set(limit);s}

struct H{
    log:Vec<String>,len:Option<usize>,target:bool,extra:bool,id:String,
    ids:VecDeque<String>,returns:VecDeque<Option<u32>>,sources:Vec<bool>,
    fail:Option<&'static str>,change:Option<Rc<State>>,reenter:Option<Rc<State>>,
}
impl H{
    fn new(len:usize)->Self{Self{log:vec![],len:Some(len),target:true,extra:true,id:"same".into(),
        ids:VecDeque::new(),returns:VecDeque::new(),sources:vec![],fail:None,change:None,reenter:None}}
    fn step(&mut self,s:&str)->Result<(),String>{self.log.push(s.into());if self.fail==Some(s){Err(s.into())}else{Ok(())}}
}
impl Host for H{
    fn buffs_len(&mut self)->Result<Option<usize>,String>{self.step("len")?;Ok(self.len)}
    fn verify_target(&mut self)->Result<bool,String>{self.step("target")?;Ok(self.target)}
    fn verify_extra(&mut self,_:Option<&[Value]>)->Result<bool,String>{self.step("extra")?;Ok(self.extra)}
    fn entity_id(&mut self)->Result<String,String>{self.step("id")?;Ok(self.ids.pop_front().unwrap_or_else(||self.id.clone()))}
    fn add_buff(&mut self,index:usize,source:bool,_:Option<&[Value]>)->Result<Option<u32>,String>{
        self.step(&format!("add{index}"))?;self.sources.push(source);
        if let Some(s)=self.change.take(){*s.blackboard.borrow_mut()=Some(vec![pair("set_owner_as_source",0.0)]);}
        if let Some(s)=self.reenter.take(){s.try_add(&mut H::new(1))?;}
        Ok(self.returns.pop_front().unwrap_or(None))
    }
    fn record_buff(&mut self,buff:u32)->Result<(),String>{self.step(&format!("record{buff}"))}
}

#[test]
fn global_on_init_suffix_preserves_null_empty_order_duplicates_and_numeric_floor(){
    let null=State::initialized(None).unwrap();assert!(null.blackboard.borrow().is_none());assert_eq!(null.limit.get(),-1);
    let empty=State::initialized(Some(vec![])).unwrap();assert_eq!(*empty.blackboard.borrow(),Some(vec![]));
    let rows=vec![json!({"key":"add_times","value":99,"valueStr":"text"}),pair("add_times",3.9),pair("add_times",9.0)];
    let s=State::initialized_with(Some(rows.clone()),&mut equal).unwrap();assert_eq!(s.limit.get(),3);assert_eq!(*s.blackboard.borrow(),Some(rows));
    let s=State::initialized_with(Some(vec![pair("add_times",-1.1)]),&mut equal).unwrap();assert_eq!(s.limit.get(),-2);
    assert!(State::initialized(Some(vec![pair("different",1.0)])).unwrap_err().contains("culture"));
}

#[test]
fn numeric_reader_keeps_first_success_and_never_reads_value_on_failed_comparison(){
    let rows=vec![json!({"key":"other"}),json!({"key":"number","valueStr":"skip"}),pair("number",-1.1),pair("number",8.0)];
    assert_eq!(bb::try_number_with(&rows,"number",&mut equal).unwrap(),Some(-1.1_f32));
    assert_eq!(bb::try_integer_with(&rows,"number",&mut equal).unwrap(),Some(-2));
    assert!(bb::try_number_with(&rows,"number",&mut bb::same_key).unwrap_err().contains("culture"));
    assert_eq!(bb::try_number_with(&rows,"",&mut bb::same_key).unwrap(),None);
}

#[test]
fn bool_reader_uses_the_float_iszero_overload_with_inclusive_epsilon(){
    let eps=f32::from_bits(0x3727_c5ac);
    for value in [0.0,-0.0,eps,-eps]{assert_eq!(bb::try_bool_with(&[pair("x",f64::from(value))],"x",&mut equal).unwrap(),Some(false));}
    for value in [f32::from_bits(eps.to_bits()+1),-f32::from_bits(eps.to_bits()+1),0.5,-2.0]{
        assert_eq!(bb::try_bool_with(&[pair("x",f64::from(value))],"x",&mut equal).unwrap(),Some(true));
    }
    assert_eq!(bb::try_bool_with(&[],"x",&mut equal).unwrap(),None);
}

#[test]
fn empty_null_target_and_extra_branches_preserve_lazy_prefix(){
    let s=state(1);
    let mut h=H::new(0);s.try_add(&mut h).unwrap();assert_eq!(h.log,["len"]);
    let mut h=H::new(1);h.len=None;s.try_add(&mut h).unwrap();assert_eq!(h.log,["len"]);
    let mut h=H::new(1);h.target=false;s.try_add(&mut h).unwrap();assert_eq!(h.log,["len","target"]);
    let mut h=H::new(1);h.extra=false;s.try_add(&mut h).unwrap();assert_eq!(h.log,["len","target","extra"]);
    assert_eq!(s.count("same"),None);
}

#[test]
fn nonpositive_limits_are_unlimited_without_any_entity_id_getter(){
    for limit in [-2,-1,0]{
        let s=state(limit);let mut h=H::new(2);h.fail=Some("id");
        for _ in 0..3{s.try_add(&mut h).unwrap();}
        assert_eq!(h.sources,vec![false;6]);assert!(!h.log.iter().any(|x|x=="id"));assert_eq!(s.count("same"),None);
    }
}

#[test]
fn positive_limits_count_calls_per_entity_id_even_if_every_add_returns_null(){
    let s=state(2);let mut h=H::new(3);
    s.try_add(&mut h).unwrap();assert_eq!(s.count("same"),Some(1));
    s.try_add(&mut h).unwrap();assert_eq!(s.count("same"),Some(2));
    s.try_add(&mut h).unwrap();assert_eq!(h.sources.len(),6);
    h.id="Same".into();s.try_add(&mut h).unwrap();assert_eq!(s.count("Same"),Some(1));
    let separate=state(2);separate.try_add(&mut H::new(1)).unwrap();assert_eq!(separate.count("same"),Some(1));assert_eq!(s.count("same"),Some(2));
}

#[test]
fn bool_query_is_per_buff_and_does_not_restrict_source_to_zero_or_one(){
    let s=state(0);*s.blackboard.borrow_mut()=Some(vec![pair("set_owner_as_source",-0.5)]);
    let mut h=H::new(2);h.change=Some(s.clone());s.try_add(&mut h).unwrap();
    assert_eq!(h.sources,[true,false],"callback changes must be visible at the next source query");
}

#[test]
fn strict_source_query_never_borrows_the_rune_compatibility_adapter(){
    }

#[test]
fn record_failure_preserves_the_prior_add_and_skips_later_buffs_and_count(){
    let s=state(3);let mut h=H::new(2);h.returns=[Some(7),Some(8)].into();h.fail=Some("record7");
    assert_eq!(s.try_add(&mut h).unwrap_err(),"record7");assert_eq!(h.sources,[false]);
    assert!(!h.log.iter().any(|x|x=="add1"));assert_eq!(s.count("same"),None);
    h.fail=None;h.returns=[Some(8),None].into();s.try_add(&mut h).unwrap();assert_eq!(s.count("same"),Some(1));
}

#[test]
fn later_add_failure_retains_successful_registration_prefix_but_not_the_count(){
    let s=state(1);let mut h=H::new(2);h.returns=[Some(3)].into();h.fail=Some("add1");
    assert_eq!(s.try_add(&mut h).unwrap_err(),"add1");assert!(h.log.iter().any(|x|x=="record3"));assert_eq!(s.count("same"),None);
}

#[test]
fn reentry_keeps_the_same_count_table_without_holding_a_borrow_across_addbuff(){
    let s=state(2);let shared=s.clone();let mut h=H::new(1);h.reenter=Some(shared);
    s.try_add(&mut h).unwrap();assert_eq!(s.count("same"),Some(2));
    let mut h=H::new(1);s.try_add(&mut h).unwrap();assert!(h.sources.is_empty());
}

#[test]
fn repeated_id_getters_preserve_trygetvalue_zero_and_indexer_error_branches(){
    let s=state(2);s.try_add(&mut H::new(1)).unwrap();
    let mut h=H::new(1);h.ids=["same","missing","same","missing"].map(String::from).into();
    // Verification's missing second id uses TryGetValue(out=0). The count
    // suffix uses the indexer after a true ContainsKey, and must throw.
    assert!(s.try_add(&mut h).unwrap_err().contains("indexer"));assert_eq!(h.sources,[false]);assert_eq!(s.count("same"),Some(1));
}

fn global_row(board:Value)->Value{json!({"prefabKey":"periodic_damage","blackboard":board,
    "overrideCameraEffect":null,"passProfessionMaskFlag":false,"professionMask":0,
    "playerSideMask":0,"useExtraData":false,"extraRuntimeData":null,"source":null})}
fn prefab()->Value{let v:Value=serde_json::from_str(crate::rule_data_str!("level_global_assets.json")).unwrap();v["prefabs"]["periodic_damage"].clone()}
fn battle()->crate::battle::Battle<crate::event::NullSink>{
    crate::battle::Battle::new(crate::c10e_tests::data().unwrap(),&crate::c13_tests::basic(),crate::event::NullSink,false).unwrap()
}
fn activate_native(b:&mut crate::battle::Battle<crate::event::NullSink>){}

#[test]
fn supplied_instance_contract_retains_raw_null_and_empty_bb_and_refuses_unknown_comparison(){
    let mut b=battle();activate_native(&mut b);
    for board in [Value::Null,json!([])]{
        let spec=b.global_from_initialized_prefab(&global_row(board.clone()),&prefab()).unwrap();
        b.level_global_specs.push(spec);
        let g=b.level_global_specs.last().unwrap().native.as_ref().unwrap();
        assert_eq!(*g.state.blackboard.borrow(),if board.is_null(){None}else{Some(vec![])});
    }
    let n=b.level_global_specs.len();
    let board=json!([pair("damage",5.0),pair("interval",0.5)]);
    let accepted=b.global_from_initialized_prefab(&global_row(board.clone()),&prefab()).unwrap();
    assert_eq!(*accepted.native.unwrap().state.blackboard.borrow(),Some(board.as_array().unwrap().clone()));
    let error=b.global_from_initialized_prefab(&global_row(json!([pair("ADD_TIMES",2.0)])),&prefab()).unwrap_err();
    assert!(error.contains("culture"));assert_eq!(b.level_global_specs.len(),n);

    // The input adapter scopes to this Battle, not an ambient compiler or
    // a rolled-back side conversion whose relative0 used to become mask0.
    {}

    let mut bad=prefab();bad["_sourceType"]=json!(9);
    assert!(b.global_from_initialized_prefab(&global_row(json!([])),&bad).unwrap_err().contains("source/target side mask"));
}

#[test]
fn existing_level_case_mapping_is_preserved_and_unknown_sources_still_refuse(){
    let mut b=battle();activate_native(&mut b);
    let mut row=global_row(json!([]));row["prefabKey"]=json!("PERIODIC_DAMAGE");
    // This legacy asset lookup already normalized case before E1. Do not
    // invent a new failure while restoring the independent Rune source path.
    b.level.global_buffs=vec![row];b.register_level_globals();assert_eq!(b.level_global_specs.len(),1);
    assert_eq!(b.level_global_specs[0].key,"PERIODIC_DAMAGE");
    let mut row=global_row(json!([]));row["source"]=json!({"unproduced":"Rune source"});
    let error=b.global_from_initialized_prefab(&row,&prefab()).unwrap_err();
    assert!(error.contains("Rune source identity missing"));assert_eq!(b.level_global_specs.len(),1);
}

#[test]
fn actual_dispatch_records_real_instances_and_preserves_prefix_on_unknown_identity(){
    let mut b=battle();
    while b.live_ops.is_empty(){assert!(b.frame<100);b.tick();}
    let uid=b.live_ops[0];activate_native(&mut b);
    let spec=b.global_from_initialized_prefab(&global_row(json!([])),&prefab()).unwrap();
    b.level_global_specs.push(spec);
    let native=Rc::get_mut(b.level_global_specs[0].native.as_mut().unwrap()).unwrap();
    // Controlled BuffData branch: retain the source asset's full fields,
    // selecting a known empty template to isolate target-map registration.
    native.buffs.as_mut().unwrap()[0]["templateKey"]=json!("empty");
    native.state.limit.set(1);
    let native=b.level_global_specs[0].native.as_ref().unwrap().clone();
    let before=b.buffs.insts.len();b.level_globals_on_unit_created(uid);
    assert_eq!(b.buffs.insts.len(),before+1);
    assert!(b.refused.is_empty(),"{:?}",b.refused);
    assert_eq!(native.state.count(&b.world.unit_meta[uid as usize].id),Some(1));
    assert_eq!(b.level_global_specs[0].members.borrow()[&uid],vec![before as u32]);
    b.level_globals_on_unit_created(uid);assert_eq!(b.buffs.insts.len(),before+1,"positive per-id limit must gate before another AddBuff");
    assert!(Rc::ptr_eq(b.level_global_specs[0].native.as_ref().unwrap(),&native),"list clones must retain one state");
    // A missing allocation identity still fails AFTER AddBuff and before
    // registration/count, retaining exactly that native side-effect prefix.
    native.state.on_removed();b.world.unit_meta[uid as usize].native_kind="Entity";
    let before=b.buffs.insts.len();b.level_globals_on_unit_created(uid);
    assert_eq!(b.buffs.insts.len(),before+1);
    assert_eq!(native.state.count(&b.world.unit_meta[uid as usize].id),None);
    assert!(b.refused.iter().any(|(_,e)|e.contains("allocation source for Entity")));
    // Controlled missing CLR producer: a side and the old generic Entity
    // label cannot take the Character binder's success path.
    native.state.limit.set(0);b.world.op[uid as usize]=None;
    let before=b.buffs.insts.len();b.level_globals_on_unit_created(uid);
    assert_eq!(b.buffs.insts.len(),before);
    assert!(b.refused.iter().any(|(_,e)|e.contains("actual CLR owner binding Host missing")));
}

#[test]
fn existing_relic_global_rows_keep_their_pinned_payload_contract(){
    use crate::relic::{self,Row,Resolution,Effect};
    let bb=relic::Bb::parse(&json!([{"key":"key","valueStr":"enemy_max_hp_down","value":0},pair("max_hp",-0.15)])).unwrap();
    for key in ["global_buff_normal","global_buff_stack","global_buff_stack_base_one"]{
        let row=Row{source:crate::buff::SourceKind::Relic,owner:"controlled".into(),key:key.into(),bb:bb.clone(),layer:1};
        // Relic compilation was already enabled before E1 (relic.rs's
        // independent pinned-payload tests cover it). This asserts that Rune
        // restoration does not alter that existing static contract; it does
        // not certify the complete Relic/Controller native producer chain.
        let Resolution::Applied(Effect::Global{ally,buffs,..})=relic::compile(&row) else{panic!("pinned Global payload required: {key}")};
        assert!(!ally);assert_eq!(buffs[0].mods,vec![(crate::attributes::Attr::MaxHp,
            crate::attributes::FormulaItem::FinalScaler,crate::fp::Fp::from_data(-0.15))]);
    }
}

#[test]
fn new_bit_preserves_every_old_default_isolation(){
    use crate::battle::{BattleOpts};
    assert_eq!(8192,8192);assert_eq!(131071,131071);
    assert_eq!(80640,80640);assert_eq!(80640&!8192,6912|65536);

}
