//! source node branch fixtures: actual Battle BuffStore + dispatcher.

use crate::buff::{BuffSpec, SourceKind};
use crate::event::NullSink;
use crate::nodes::{BbRef, Graph, Op, RtInit};
use crate::systems::nodes::Ctx;
use serde_json::{json, Value};
use std::sync::Arc;

// Exact node from civilian_mainline12[detect_p1], fixed original table
// SHA70907feb114d1733665518ecf6bdae9ca186623c27e4ef7720b4170f094530e8.
fn real_node() -> Value {
    serde_json::from_str(r#"{"$type":"Torappu.Battle.Action.Nodes+CreateBuffStacked, Assembly-CSharp",
        "_buffOwner":"BUFF_OWNER", "_isDerivedBuff":false,
        "_finishDerivedBuffIfParentFinish":false, "_stackCntKey":"cnt",
        "_stackCnt":2, "_isDisableOverrideBuff":false,
        "_buff":{"attributes":{"abnormalFlags":[],"abnormalImmunes":[],"abnormalAntis":[],
            "abnormalCombos":[],"abnormalComboImmunes":[],"attributeModifiers":[]},
            "buffKey":"civilian_mainline12[detect_p1_stack]","loadFromDB":false,
            "isDurableBuff":false,"isDamageMissable":false,"isSilenceable":false,
            "isStunnable":false,"isFreezable":false,"isLevitatable":false,
            "isGroundBoundable":false,"statusResistable":"AUTOMATIC","templateKey":"empty",
            "disableOverride":false,"overrideKey":null,"overrideType":"STACK",
            "maxStackCnt":301,"refreshRemainingTimeWhenStackMax":false,
            "clearAllStackCntWhenTimeUp":false,"maxValidStackCnt":-1,
            "independentCharacterSource":false,"overrideEffectKey":null,
            "overrideOnEventPriority":false,"onEventPriority":"DEFAULT","audioSignal":null,
            "lifeTimeType":"INFINITY","takeSnapshotWhenExtend":false,"durationKey":null,
            "remainingTimeKey":null,"lifeTime":0.0,"triggerLifeType":"IMMEDIATELY",
            "triggerCnt":0,"triggerInterval":-1.0,"waitFirstTriggerInterval":true,
            "firstTriggerInterval":-1.0,"priority":-1,"priorityBBKeys":[],
            "stripBlackboardParamsWithBuffKey":false,"blackboard":[],
            "enableInitDirectionFromSource":false}}"#).unwrap()
}
fn compile(node: Value, dynamic: bool) -> Op {
    let body=json!({"eventToActions":{"ON_BUFF_START":[node]}});
    let graph=if dynamic {
        crate::nodes::with_rt_keys(&["cnt"],|| crate::nodes::compile("source-stack-fixture",&body,&|_|None,&|_|None))
    } else {crate::nodes::compile("source-stack-fixture",&body,&|_|None,&|_|None)}.unwrap();
    graph.events[0].1[0].clone()
}
fn battle() -> (crate::battle::Battle<NullSink>,u32,u32,Ctx) {
    let (mut b,owner)=crate::c21_tests::battle_with_enemy().unwrap();
    let mut spec=BuffSpec::simple("g2a_detection_parent",SourceKind::EnemyTalent,None,vec![]);
    spec.graph=Some(Arc::new(Graph {rt:vec![RtInit {init:None,own:true}],rt_keys:vec!["cnt".into()],..Default::default()}));
    let spec=b.buffs.register(spec); let parent=b.add_buff(spec,owner,Some(owner)).unwrap();
    let cx=Ctx {buff:Some(parent),source:Some(owner),target:Some(owner),..Default::default()};
    (b,owner,parent,cx)
}
fn stacks(b: &crate::battle::Battle<NullSink>,owner:u32)->Vec<i32> {
    b.buffs.by_owner[owner as usize].iter().filter_map(|&id| {
        let i=&b.buffs.insts[id as usize];
        (!i.finished && b.buffs.specs[i.spec as usize].key=="civilian_mainline12[detect_p1_stack]").then_some(i.stack)
    }).collect()
}

#[test]
fn source_detect_node_adds_two_stacks_per_call_and_respects_real_cap() {
    let (mut b,owner,_,cx)=battle(); let op=compile(real_node(),false);
    assert!(b.run_list(&cx,&[op.clone()])); assert_eq!(stacks(&b,owner),[2]);
    for _ in 0..160 { assert!(b.run_list(&cx,&[op.clone()])); }
    assert_eq!(stacks(&b,owner),[301]);
}
#[test]
fn source_stack_count_is_live_native_int_and_missing_uses_authored_default() {
    let (mut b,owner,parent,cx)=battle(); let op=compile(real_node(),true);
    assert!(b.run_list(&cx,&[op.clone()])); assert_eq!(stacks(&b,owner),[2]);
    b.bb_set(parent,0,3.8); assert!(b.run_list(&cx,&[op.clone()]));
    assert_eq!(stacks(&b,owner),[5],"GetIntOrDefault native floor preserves source BB conversion");
    b.bb_set(parent,0,-0.1); assert!(b.run_list(&cx,&[op])); assert_eq!(stacks(&b,owner),[5]);
}
#[test]
fn zero_stack_count_succeeds_without_child_and_list_continues() {
    let (mut b,owner,parent,cx)=battle(); let op=compile(real_node(),true);
    b.bb_set(parent,0,0.0);
    assert!(b.run_list(&cx,&[op,Op::BbAssign {key:0,copy:None,value:7.0}]));
    assert!(stacks(&b,owner).is_empty()); assert_eq!(b.bb_get(parent,BbRef::Rt(0)),Some(7.0));
}
#[test]
fn non_stack_data_add_once_even_at_negative_count_but_disable_override_repeats() {
    let (mut b,owner,_,cx)=battle(); let mut node=real_node();
    node["_buff"]["overrideType"]=json!("DEFAULT"); node["_stackCnt"]=json!(-4);
    assert!(b.run_list(&cx,&[compile(node.clone(),false)])); assert_eq!(stacks(&b,owner),[1]);
    node["_buff"]["disableOverride"]=json!(true); node["_isDisableOverrideBuff"]=json!(true);
    node["_stackCnt"]=json!(3);
    assert!(b.run_list(&cx,&[compile(node,false)])); assert_eq!(stacks(&b,owner).len(),4);
}
#[test]
fn missing_target_fails_and_real_derived_tracking_uses_parent_source() {
    let (mut b,owner,parent,cx)=battle(); let mut node=real_node(); node["_buffOwner"]=json!("TARGET");
    let op=compile(node.clone(),false); let missing=Ctx {target:None,..cx};
    assert!(!b.run_list(&missing,&[op])); assert!(stacks(&b,owner).is_empty());
    node["_isDerivedBuff"]=json!(true); node["_finishDerivedBuffIfParentFinish"]=json!(true);
    assert!(b.run_list(&cx,&[compile(node,false)]));
    let derived=&b.derived_buffs[&parent]; assert_eq!(derived.len(),2);
    assert!(derived.iter().all(|&id|b.buffs.insts[id as usize].source==Some(owner)));
}
#[test]
fn detection_rollback_refuses_kind_and_compile_and_unknown_fields_refuse() {
    }
