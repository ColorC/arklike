//! G1-6 source predicates; no operator/enemy ID-specific implementation.
use crate::battle::{Battle};
use crate::buff::{BuffSpec,SourceKind};
use crate::event::NullSink;
use crate::nodes::{BbRef,Op,Role};
use crate::fp::Fp;
use crate::attributes::{Attr,FormulaItem};
use crate::systems::nodes::Ctx;
use serde_json::{json,Value};
fn battle()->(Battle<NullSink>,u32){
 let d=crate::c10e_tests::data().expect("gamedata");
 let mut s=crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_1-1","rogue_1");
 s.squad=vec![crate::opcombo::entry(d,"char_123_fang",0).expect("operator")];
 let b0=Battle::new(d,&s,NullSink,false).unwrap();s.deploy_script=crate::sweep::auto_deploy(&b0.level,&b0.ops);
 let mut b=Battle::new(d,&s,NullSink,false).unwrap();
 for _ in 0..36000 {b.tick();if !b.live_ops.is_empty()&&!b.live_enemies.is_empty(){break;}}
 assert_eq!(b.live_ops.len(),1,"real Character deployed");let e=*b.live_enemies.first().expect("live enemy");(b,e)
}
fn compile(mask:u32,class:&str,mut v:Value,keys:&[&str])->Result<crate::nodes::Graph,String>{
 v["$type"]=json!(format!("Torappu.Battle.Action.Nodes+{class}, Assembly-CSharp"));
 crate::nodes::with_rt_keys(keys,||crate::nodes::compile("g1_simple_probe",&json!({"eventToActions":{"ON_BUFF_START":[v]}}),&|_|None,&|_|None))
}
fn actor(b:&Battle<NullSink>)->u32{b.world.op.iter().position(Option::is_some).expect("represented Character fixture") as u32}
fn parent(b:&mut Battle<NullSink>,e:u32)->u32{let s=b.buffs.register(BuffSpec::simple("simple_node_bb",SourceKind::EnemyTalent,None,vec![]));b.add_buff(s,e,Some(e)).unwrap()}
#[test]
fn profession_static_group_matches_mask_semantics_including_zero(){
 let (mut b,e)=battle();let u=actor(&b);let ti=b.world.op[u as usize].as_ref().unwrap().template as usize;
 b.ops[ti].profession="MEDIC".into();
 let g=compile(0,"CheckTargetProfession",json!({"_targetType":"TARGET","_profession":["MEDIC","CASTER"],"_readProfessionFromBlackboard":false,"_checkSubProfession":false,"_subProfessions":null}),&[]).unwrap();
 assert!(b.run_list(&Ctx{target:Some(u),..Default::default()},&g.events[0].1));
 assert!(!b.run_list(&Ctx{target:Some(e),..Default::default()},&g.events[0].1));
 b.ops[ti].profession="NONE".into();assert!(b.run_list(&Ctx{target:Some(u),..Default::default()},&[Op::CheckProfession{at:Role::Target,mask:0}]));
 assert!(compile(0,"CheckTargetProfession",json!({"_targetType":"TARGET","_profession":["MEDIC"],"_readProfessionFromBlackboard":true}),&[]).is_err());
 assert!(compile(128,"CheckTargetProfession",json!({"_targetType":"TARGET","_profession":["MEDIC"]}),&[]).is_err());
}
#[test]
fn character_key_is_ordinal_and_does_not_exclude_token_professions(){
 let (mut b,e)=battle();let u=actor(&b);let ti=b.world.op[u as usize].as_ref().unwrap().template as usize;
 let key=b.ops[ti].char_id.clone();b.ops[ti].profession="TRAP".into();
 let g=compile(0,"FilterCharacterKey",json!({"_sourceType":"TARGET","_key":key}),&[]).unwrap();
 assert!(b.run_list(&Ctx{target:Some(u),..Default::default()},&g.events[0].1));
 assert!(!b.run_list(&Ctx{target:Some(e),..Default::default()},&g.events[0].1));
 assert!(!b.run_list(&Ctx{target:Some(u),..Default::default()},&[Op::FilterCharacterKey{at:Role::Target,key:Some(b.ops[ti].char_id.to_uppercase())}]));
}
#[test]
fn is_character_calls_the_native_profession_filter_after_inheritance(){
 let (mut b,e)=battle();let u=actor(&b);let ti=b.world.op[u as usize].as_ref().unwrap().template as usize;
 let g=compile(0,"IsCharacter",json!({"_targetType":"TARGET"}),&[]).unwrap();let cx=Ctx{target:Some(u),..Default::default()};
 b.ops[ti].profession="PIONEER".into();assert!(b.run_list(&cx,&g.events[0].1));
 for prof in ["TOKEN","TRAP"]{b.ops[ti].profession=prof.into();assert!(!b.run_list(&cx,&g.events[0].1));}
 assert!(!b.run_list(&Ctx{target:Some(e),..Default::default()},&g.events[0].1));
}
#[test]
fn if_target_checks_motion_alive_and_actual_class_without_replacing_missing_getters(){
 let (mut b,e)=battle();let u=actor(&b);
 let v=json!({"_targetType":"TARGET","_motionMask":"WALK_ONLY","_checkTargetAlive":true,"_checkTargetUnitType":true,"_unitType":"CHARACTER","_checkApplyWay":false,"_checkTargetFree":false,"_checkMotionTargetFree":false});
 let g=compile(0,"IfTarget",v.clone(),&[]).unwrap();
 assert!(b.run_list(&Ctx{target:Some(u),..Default::default()},&g.events[0].1));assert!(!b.run_list(&Ctx{target:Some(e),..Default::default()},&g.events[0].1));
 b.world.alive[u as usize]=false;assert!(!b.run_list(&Ctx{target:Some(u),..Default::default()},&g.events[0].1));
 for flag in ["_checkApplyWay","_checkMotionTargetFree"]{let mut v=v.clone();v[flag]=json!(true);assert!(compile(0,"IfTarget",v,&[]).is_err());}
 // A7: _checkTargetFree fails a target-free target (Entity.get_isTargetFree ).
 let free=Op::IfTarget{at:Role::Target,motion:3,alive:false,unit_type:None,target_free:true};
 assert!(b.run_list(&Ctx{target:Some(e),..Default::default()},&[free.clone()]));
 b.world.abnormal[e as usize]|=crate::buff::ABN_INVISIBLE;assert!(!b.run_list(&Ctx{target:Some(e),..Default::default()},&[free]));
 b.world.abnormal[e as usize]&=!crate::buff::ABN_INVISIBLE;
 {let mut v=v.clone();v["_checkTargetFree"]=json!(true);assert!(compile(0,"IfTarget",v,&[]).is_ok());}
 let a=Op::IfTarget{at:Role::Target,motion:1,alive:false,unit_type:Some(2),target_free:false};assert!(b.run_list(&Ctx{target:Some(e),..Default::default()},&[a.clone()]));
 assert!(b.change_motion_mode(e,1,false));assert!(!b.run_list(&Ctx{target:Some(e),..Default::default()},&[a]));
}
#[test]
fn blackboard_zero_uses_fp_epsilon_and_missing_value_default(){
 let (mut b,e)=battle();let p=parent(&mut b,e);let cx=Ctx{buff:Some(p),..Default::default()};
 let g=compile(0,"IsBlackboardZero",json!({"_var":"v","_noVarShowWarning":false}),&["v"]).unwrap();
 b.rt_bb.insert(p,vec![None].into_boxed_slice());assert!(b.run_list(&cx,&g.events[0].1));
 b.bb_set(p,0,1e-6);assert!(b.run_list(&cx,&g.events[0].1));b.bb_set(p,0,0.1);assert!(!b.run_list(&cx,&g.events[0].1));
 assert!(compile(128,"IsBlackboardZero",json!({"_var":"v"}),&["v"]).is_err());
}
#[test]
fn raw_attribute_overwrite_keeps_buff_modifiers_and_reads_current_bb(){
 let (mut b,e)=battle();b.clear_buffs(e,"controlled_raw_attribute_test");let p=parent(&mut b,e);
 let s=b.buffs.register(BuffSpec::simple("raw_plus20",SourceKind::EnemyTalent,None,vec![(Attr::Def,FormulaItem::Addition,Fp::from_int(20))]));b.add_buff(s,e,Some(e));
 let g=compile(0,"UpdateAttributeRawData",json!({"_targetType":"TARGET","_attributeType":"DEF","_valueKey":"value"}),&["value"]).unwrap();
 b.rt_bb.insert(p,vec![Some(101.25)].into_boxed_slice());let cx=Ctx{buff:Some(p),target:Some(e),..Default::default()};
 assert!(b.run_list(&cx,&g.events[0].1));assert_eq!(b.world.attrs[e as usize].raw[Attr::Def.idx()],Fp::from_f32(101.25));assert_eq!(b.world.attrs[e as usize].get(Attr::Def),Fp::from_f32(121.25));
 b.bb_set(p,0,50.0);assert!(b.run_list(&cx,&g.events[0].1));assert_eq!(b.world.attrs[e as usize].get(Attr::Def),Fp::from_int(70));
 b.rt_bb.get_mut(&p).unwrap()[0]=None;assert!(b.run_list(&cx,&g.events[0].1));assert_eq!(b.world.attrs[e as usize].raw[Attr::Def.idx()],Fp::ONE);
 assert_eq!(b.bb_get(p,BbRef::Rt(0)),None);
}
