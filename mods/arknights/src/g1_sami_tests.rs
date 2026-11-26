//! G1-4 source contracts, including shared FP boundaries.
use crate::attributes::{Attr,FormulaItem};
use crate::battle::{Battle};
use crate::buff::{BuffSpec,OverrideType,SourceKind};
use crate::event::NullSink;
use crate::fp::Fp;
use crate::nodes::{BbRef,Cmp,Op,Role};
use crate::systems::nodes::Ctx;
use serde_json::{json,Value};
fn battle()->(Battle<NullSink>,u32){crate::c21_tests::battle_with_enemy().expect("gamedata and live enemy")}
fn add(b:&mut Battle<NullSink>,e:u32,key:&str)->u32{
 let s=b.buffs.register(BuffSpec::simple(key,SourceKind::EnemyTalent,None,vec![]));b.add_buff(s,e,Some(e)).unwrap()
}
fn compile(_unused_config:u32,keys:&[&str],class:&str,mut v:Value)->Result<crate::nodes::Graph,String>{

 v["$type"]=json!(format!("Torappu.Battle.Action.Nodes+{class}, Assembly-CSharp"));
 let body=json!({"eventToActions":{"ON_BUFF_START":[v]}});
 crate::nodes::with_rt_keys(keys,||crate::nodes::compile("g1_sami_probe",&body,&|k|(k=="max_stack_cnt").then_some(4.0),&|_|None))
}
#[test]
fn shared_fp_delegate_boundaries_and_assign_fp_single_rounding_follow_source(){
 let z=Fp::ZERO;let e=Fp::from_raw(42_950);
 assert!(!Cmp::Gt.test_source(e,z,true));assert!(Cmp::Gt.test_source(e+Fp::from_raw(1),z,true));
 assert!(!Cmp::Lt.test_source(-e,z,true));assert!(Cmp::Lt.test_source(-e-Fp::from_raw(1),z,true));
 assert!(!Cmp::Le.test_source(e,z,true));assert!(!Cmp::Ge.test_source(-e,z,true));
 assert!(Cmp::Eq.test_source(e-Fp::from_raw(1),z,true));assert!(!Cmp::Eq.test_source(e,z,true));
 assert!(Cmp::Gt.test_source(e,z,false));
 let x=Fp::from_raw((1_i64<<62)+(1_i64<<38)+1);
 assert_eq!(x.as_f32(),(1u64<<30) as f32+128.0);
 assert_ne!(x.as_f32(),x.to_f64() as f32,"FP.AsFloat must not round via double");
}
#[test]
fn execute_bb_filter_needs_no_action_target_and_uses_runtime_or_native_defaults(){
 let v=json!({"_blackboardKey":"x","_anotherKeyToCompare":"cap","_valueToCompare":2,"_condType":"GT"});
 let g=compile(0, &["x","cap"], "FilterByExecuteBlackboardValue", v.clone()).unwrap();
 assert!(compile(64,&["x","cap"],"FilterByExecuteBlackboardValue",v).is_err());
 let (mut b,e)=battle();let p=add(&mut b,e,"execute_bb_probe");
 b.rt_bb.insert(p,vec![Some(2.0+1e-6),None].into_boxed_slice());
 let cx=Ctx{buff:Some(p),..Default::default()};
 assert!(!b.run_list(&cx,&g.events[0].1));
 assert!(b.run_list(&cx,&g.events[0].1));
 b.bb_set(p,0,3.0);assert!(b.run_list(&cx,&g.events[0].1));
 b.bb_set(p,1,4.0);assert!(!b.run_list(&cx,&g.events[0].1));
 let missing=compile(0, &[], "FilterByExecuteBlackboardValue", json!({"_blackboardKey":"missing","_anotherKeyToCompare":null,"_valueToCompare":0,"_condType":"EQUALS"})).unwrap();
 assert!(b.run_list(&cx,&missing.events[0].1));
}
#[test]
fn assign_attribute_reads_current_get_value_scales_and_writes_execute_bb(){
 let v=json!({"_targetType":"TARGET","_attributeType":"ATK","_scaleVar":"scale","_blackboardKey":"out"});
 let g=compile(0, &["out","scale"], "AssignAttributeToBB", v.clone()).unwrap();
 assert!(compile(0,&[],"AssignAttributeToBB",v.clone()).unwrap_err().contains("run-time"));
 let mut unknown=v.clone();unknown["_attributeType"]=json!("UNSUPPORTED_ATTRIBUTE");assert!(compile(0,&["out"],"AssignAttributeToBB",unknown).is_err());
 let (mut b,e)=battle();let p=add(&mut b,e,"attr_bb_probe");
 b.rt_bb.insert(p,vec![None,None].into_boxed_slice());let cx=Ctx{buff:Some(p),target:Some(e),..Default::default()};
 let atk=b.world.attrs[e as usize].get(Attr::Atk);
 assert!(b.run_list(&cx,&g.events[0].1));assert_eq!(b.bb_get(p,BbRef::Rt(0)),Some(atk.as_f32()));
 b.bb_set(p,1,0.5);assert!(b.run_list(&cx,&g.events[0].1));assert_eq!(b.bb_get(p,BbRef::Rt(0)),Some(atk.mul(Fp::from_f32(0.5)).as_f32()));
 assert!(!b.run_list(&Ctx{target:None,..cx},&g.events[0].1));
}
#[test]
fn finish_derived_key_retains_list_and_only_decrements_matching_children(){
 let (mut b,e)=battle();let p=add(&mut b,e,"derived_parent_probe");
 let mut s=BuffSpec::simple("wanted",SourceKind::EnemyTalent,None,vec![]);s.override_type=OverrideType::Stack;s.max_stack=3;
 let s=b.buffs.register(s);let a=b.add_buff(s,e,Some(e)).unwrap();b.add_buff(s,e,Some(e));b.add_buff(s,e,Some(e));
 let other=add(&mut b,e,"other");
 let mut s=BuffSpec::simple("wanted",SourceKind::EnemyTalent,None,vec![]);s.override_key.clear();let s=b.buffs.register(s);
 let c=b.add_buff(s,e,Some(e)).unwrap();let unlinked=b.add_buff(s,e,Some(e)).unwrap();
 b.derived_buffs.insert(p,vec![a,other,c]);
 let cx=Ctx{buff:Some(p),..Default::default()};
 let g=compile(0, &[], "FinishDerivedBuffById", json!({"_buffKey":"wanted","_decCntIfStack":true,"_updateOverrideMap":true})).unwrap();
 assert!(b.run_list(&cx,&g.events[0].1));assert_eq!(b.buffs.insts[a as usize].stack,2);
 assert!(b.buffs.insts[c as usize].finished);assert!(!b.buffs.insts[other as usize].finished);assert!(!b.buffs.insts[unlinked as usize].finished);
 assert_eq!(b.derived_buffs[&p],[a,other,c]);
 assert!(compile(0,&[],"FinishDerivedBuffById",json!({"_buffKey":"wanted","_decCntIfStack":false,"_updateOverrideMap":false})).is_err());
}
#[test]
fn count_modifier_replaces_instance_channels_not_spec_or_per_stack_values(){
 let (mut b,e)=battle();let old=b.world.attrs[e as usize];b.world.attrs[e as usize].raw[Attr::Def.idx()]=Fp::from_int(100);b.recompute_attrs(e,&old);
 let mut s=BuffSpec::simple("counted",SourceKind::EnemyTalent,None,vec![]);s.override_type=OverrideType::Stack;s.max_stack=4;let s=b.buffs.register(s);
 b.add_buff(s,e,Some(e));b.add_buff(s,e,Some(e));
 let s=b.buffs.register(BuffSpec::simple("modifier_probe",SourceKind::EnemyTalent,None,vec![(Attr::Def,FormulaItem::Addition,Fp::from_int(50)),(Attr::Def,FormulaItem::FinalScaler,Fp::from_int(2))]));
 let p=b.add_buff(s,e,Some(e)).unwrap();assert_eq!(b.world.attrs[e as usize].get(Attr::Def),Fp::from_int(300));
 b.rt_bb.insert(p,vec![Some(-0.6),None].into_boxed_slice());
 let cx=Ctx{buff:Some(p),target:Some(e),..Default::default()};
 let op=Op::AttributeByBuffCount{at:Role::Target,attr:Attr::Def,formula:1,max:4,key:"counted".into(),value:BbRef::Rt(0),one_min:false,out:Some(1)};
 let scaled=Fp::from_f32(-0.6).mul(Fp::from_f32(0.5));
 assert!(b.run_list(&cx,&[op.clone()]));assert_eq!(b.world.attrs[e as usize].get(Attr::Def),Fp::from_int(100).mul(Fp::ONE+scaled));
 assert_eq!(b.bb_get(p,BbRef::Rt(1)),Some(scaled.as_f32()));assert_eq!(b.buffs.specs[s as usize].mods.len(),2);
 assert_eq!(b.buffs.channel_overrides[&p].len(),1);
 assert!(b.run_list(&cx,&[op]));assert_eq!(b.buffs.channel_overrides[&p].len(),1);
 let fields=json!({"_targetType":"TARGET","_attributeType":"DEF","_formulaType":"MULTIPLIER","_maxCnt":4,"_buffKey":"counted","_useOneAsMinCnt":false,"_writeModifyValueToBB":true,"_writeToBBKey":"out"});
 assert!(compile(0,&["out","max_stack_cnt"],"AttributeModifierWithCertainBuffCount",fields.clone()).unwrap_err().contains("node-field cache"));
 assert!(compile(0,&["out"],"AttributeModifierWithCertainBuffCount",fields).is_ok());
}
