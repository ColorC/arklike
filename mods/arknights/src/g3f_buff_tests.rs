//! enabled query and deferred FinishBuff, production graph paths.
use crate::buff::{BuffSpec,SourceKind};
use crate::nodes::{BbRef,Ev,Graph,Op,Role,RtInit};
use crate::systems::nodes::Ctx;
use std::sync::Arc;
#[test]
fn g3f_contains_ignores_suppressed_key_and_observes_promotion() {
 let(mut b,e)=crate::c21_tests::battle_with_enemy().expect("references required");
 let mut low=BuffSpec::simple("g3f_contains_low",SourceKind::EnemyTalent,None,vec![]);
 low.override_key="g3f_contains_group".into(); low.priority=1;
 let mut high=low.clone();high.key="g3f_contains_high".into();high.priority=2;
 let low=b.buffs.register(low);let high=b.buffs.register(high);
 let p=b.add_buff(low,e,Some(e)).unwrap();let q=b.add_buff(high,e,Some(e)).unwrap();
 assert!(!b.buffs.insts[p as usize].enabled);
 let cx=Ctx{target:Some(e),..Default::default()};
 let check=|keys:&[&str],all|Op::CheckContainsBuff{at:Role::Target,keys:keys.iter().map(|s|s.to_string()).collect(),all,source:None};
 assert!(!b.run_list(&cx,&[check(&["g3f_contains_low"],false)]));
 assert!(b.run_list(&cx,&[check(&["g3f_contains_low","g3f_contains_high"],false)]));
 assert!(!b.run_list(&cx,&[check(&["g3f_contains_low","g3f_contains_high"],true)]));
 assert!(!b.run_list(&cx,&[check(&[],true)]));

 assert!(b.run_list(&cx,&[check(&["g3f_contains_low"],false)]));
 b.remove_buff(q,"test_promote");
 assert!(b.run_list(&cx,&[check(&["g3f_contains_low"],true)]));
 assert!(!b.buffs.contains_enabled(e,"g3f_contains_low",Some(e+100)));
 assert!(b.buffs.contains_enabled(e,"g3f_contains_low",Some(e)));
}
#[test]
fn g3f_finish_node_tail_runs_before_deferred_finish_graph() {
 let(mut b,e)=crate::c21_tests::battle_with_enemy().expect("references required");
 let mut spec=BuffSpec::simple("g3f_finish",SourceKind::EnemyTalent,None,vec![]);
 spec.graph=Some(Arc::new(Graph{events:vec![(Ev::BuffFinish,vec![Op::BbAssign{key:1,copy:Some(BbRef::Rt(0)),value:0.0}])],rt:vec![RtInit{init:Some(0.0),own:true};2],..Default::default()}));
 let s=b.buffs.register(spec);let p=b.add_buff(s,e,Some(e)).unwrap();
 let cx=Ctx{buff:Some(p),target:Some(e),..Default::default()};
 assert!(b.run_list(&cx,&[Op::FinishBuff,Op::BbAssign{key:0,copy:None,value:7.0}]));
 assert!(b.buffs.insts[p as usize].finished);
 assert_eq!(b.bb_get(p,BbRef::Rt(1)),Some(0.0));
 b.tick_buffs(e);assert_eq!(b.bb_get(p,BbRef::Rt(1)),Some(7.0));
 b.tick_buffs(e);assert_eq!(b.bb_get(p,BbRef::Rt(1)),Some(7.0));
}
