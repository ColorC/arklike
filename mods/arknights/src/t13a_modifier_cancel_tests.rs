//! Current81 source branches, scalar limits and the actual packet/node Hosts.

use crate::buff::{BuffSpec,Effect,SourceKind};
use crate::data::DamageType;
use crate::fp::Fp;
use crate::nodes::{BbRef,Ev,Graph,Op,RtInit};
use crate::systems::damage::NodePacket;
use crate::systems::nodes::{CancelReason,Ctx,HpZero,LiveModifier,ModInfo};
use serde_json::{json,Value};

fn actors()->(crate::c10o_tests::B,u32,u32){
    use crate::c10o_tests::{data,field,top};let d=data().expect("gamedata");
    let(mut b,s)=field(d,top(d,"char_102_texas",0),1);let t=b.live_enemies[0];
    b.world.abnormal[t as usize]=0;b.world.hp[t as usize]=Fp::from_int(10000);(b,s,t)
}
fn info(value:Fp)->ModInfo{ModInfo{damage:true,heal:false,dtype:DamageType::True,
    attack_type:None,value,cancelled:false,shared:0,ignore_for_sp:true}}
fn filter()->Value{json!({"$type":"Torappu.Battle.Action.Nodes+FilterDamageModifer, Assembly-CSharp",
    "_filterModifierCancelled":true,"_filterAttackType":false,"_filterDamageType":false,"_filterSharedMask":false})}
fn compile(node:Value)->Result<Graph,String>{crate::nodes::compile("cancel_probe",
    &json!({"eventToActions":{"ON_BUFF_TRIGGER":[node]}}),&|_|None,&|_|None)}
fn count()->Op{Op::BbAdd{key:BbRef::Rt(0),add:None,addition:1,max:None,out:0,float:false}}
fn attach(b:&mut crate::c10o_tests::B,u:u32,events:Vec<(Ev,Vec<Op>)>)->u32{
    let g=Graph{events,rt_keys:vec!["count".into()],rt:vec![RtInit{init:Some(0.0),own:true}],..Default::default()};
    let mut s=BuffSpec::simple("cancel_counter",SourceKind::Talent,None,vec![]);
    b.graph_ev_mask|=g.ev_mask();s.graph=Some(std::sync::Arc::new(g));let s=b.buffs.register(s);
    b.add_buff(s,u,Some(u)).unwrap()
}
fn packet(s:u32,t:u32,value:Fp)->NodePacket{NodePacket{src:Some(s),at:t,dst:t,atk:value,
    dtype:DamageType::True,attack_type:Some(crate::damage_context::SourceAttackType::NORMAL),
    calc:false,skip:false,unhurtable:true,ignore_for_sp:true}}

#[test]
fn restored_whole_method_and_callee_identities_are_current_and_not_the_broken_c_span(){
    let r:Value=serde_json::from_str(crate::rule_data_str!("modifier_cancel.json")).unwrap();
    assert_eq!(r["version"],"2.7.81");assert_eq!(r["methods"]["0x06011533"]["bytes"],264);
    let a=r["methods"]["0x06011533"]["asm"].as_array().unwrap();assert_eq!(a.len(),66);
    for (va,op,args) in [("0x283eeb8","bl","#0x283ece0"),("0x283eebc","cbz","w0, #0x283ef10"),
        ("0x283eedc","bl","#0x283ef18"),("0x283ef0c","b","#0x950f2c4")]{
        assert!(a.iter().any(|i|i["va"]==va&&i["mnemonic"]==op&&i["operands"]==args));
    }
}

#[test]
fn zero_delta_short_circuits_the_missing_value_and_nonzero_delta_propagates_it(){
    use crate::damage_context::modifier_is_cancelled as query;
    assert_eq!(query(true,||Err::<Fp,_>("unread value")),Ok(true));
    assert_eq!(query(false,||Err::<Fp,_>("value Host missing")),Err("value Host missing"));
}

#[test]
fn numerical_cancellation_uses_strict_absolute_epsilon_in_both_directions(){
    for (raw,want) in [(0,true),(1,true),(-1,true),(42949,true),(-42949,true),
        (42950,false),(-42950,false),(42951,false),(-42951,false),(-1i64<<32,false),(1i64<<32,false)]{
        assert_eq!(crate::damage_context::modifier_is_cancelled(false,||Ok::<_,()>(Fp::from_raw(raw))),Ok(want),"{raw}");
    }
}

#[test]
fn real_cancel_filter_binds_and_rollback_does_not_borrow_other_predicates(){
    let raw:Value=serde_json::from_str(crate::rule_data_str!("unit_prefabs.json")).unwrap();
    let node=raw["templates"]["enemy_wlshd_t_shield"]["body"]["eventToActions"]["ON_TAKE_DAMAGE"][0]["_conditionNode"].clone();
    assert!(node["_filterModifierCancelled"]==true);
    let g=compile(node.clone()).unwrap();assert!(matches!(g.events[0].1[0],Op::FilterDamageContext{exclude_cancelled:true,attack:None,damage:None,shared:None}));
    }

#[test]
fn cancelled_filter_precedes_unknown_attack_and_does_not_turn_host_errors_into_false(){
    let(mut b,_,_)=actors();let mut n=filter();n["_filterAttackType"]=json!(true);n["_attackTypeFilter"]=json!("NORMAL");
    let g=compile(n).unwrap();let ops=&g.events[0].1;let before=b.refused.len();
    assert!(!b.run_list(&Ctx{modk:Some(info(Fp::ZERO)),..Default::default()},ops));assert_eq!(b.refused.len(),before);
    assert!(!b.run_list(&Ctx{modk:Some(info(Fp::ONE)),..Default::default()},&[ops[0].clone(),Op::IfNot,Op::AlwaysNext]));
    assert!(b.refused.iter().any(|(_,s)|s.contains("attackType producer")));
    let mut heal=info(Fp::ONE);heal.dtype=DamageType::Heal;
    assert!(!b.run_list(&Ctx{modk:Some(heal),..Default::default()},ops));
}

#[test]
fn scalar_changes_in_one_native_list_are_visible_to_the_following_query(){
    let(mut b,_,_)=actors();let graph=compile(filter()).unwrap();let f=graph.events[0].1[0].clone();
    let cx=Ctx{modk:Some(info(Fp::ONE)),packet_base:Some(Fp::ONE),..Default::default()};b.packet_value=Some(Fp::ONE);
    let scale=Op::PacketDamageScale{mask:None,value:BbRef::Lit(Some(0.0)),one_minus:false};
    assert!(!b.run_list(&cx,&[scale,f]));assert_eq!(b.packet_value,Some(Fp::ZERO));
    assert!(!b.run_list(&Ctx{modk:Some(info(Fp::ZERO)),packet_base:Some(Fp::ZERO),..Default::default()},
        &[Op::PacketDamageScale{mask:None,value:BbRef::Lit(Some(2.0)),one_minus:false}]));
}

#[test]
fn cancel_on_an_already_numerically_zero_modifier_preserves_the_reason_and_value(){
    let(mut b,s,t)=actors();b.live_modifier=Some(LiveModifier{source:Some(s),target:t,cancelled:None});
    assert!(!b.cancel_live_modifier(CancelReason::Interrupt,Fp::from_raw(1)));assert_eq!(b.live_modifier.unwrap().cancelled,None);
    assert!(b.cancel_live_modifier(CancelReason::None,Fp::ONE));
    assert!(!b.cancel_live_modifier(CancelReason::Miss,Fp::ONE));assert_eq!(b.live_modifier.unwrap().cancelled,Some(CancelReason::None));
    b.live_modifier.as_mut().unwrap().cancelled=None;
    assert!(b.cancel_live_modifier(CancelReason::Interrupt,Fp::ZERO),"explicit old flag-only Cancel remains reproducible");
}

#[test]
fn damage_scale_preserves_the_original_non_damage_exception(){
    let(mut b,_,_)=actors();let mut m=info(Fp::ZERO);m.damage=true;m.dtype=DamageType::Heal;m.heal=true;
    b.packet_value=Some(Fp::ZERO);
    assert!(b.run_list(&Ctx{modk:Some(m),packet_base:Some(Fp::ZERO),..Default::default()},
        &[Op::PacketDamageScale{mask:None,value:BbRef::Lit(Some(2.0)),one_minus:false}]));
}

#[test]
fn hp_zero_consumer_and_heal_via_damage_use_the_same_scalar_query(){
    let(mut b,_,_)=actors();b.hpz=Some(HpZero{delta:Fp::from_raw(-1),cancelled:false});
    let consume=Op::ConsumeHpZero{block:true,dont_when_undeadable:false};
    assert!(!b.run_list(&Ctx::default(),&[consume.clone()]));assert!(!b.hpz.unwrap().cancelled);
    let heal=Op::HealViaDamage{scale:None,value:BbRef::Lit(Some(0.0)),filter_cancelled:true};
    assert!(!b.run_list(&Ctx{modk:Some(info(Fp::ZERO)),..Default::default()},&[heal]));
    assert!(!b.run_list(&Ctx::default(),&[Op::HealViaDamage{scale:None,value:BbRef::Lit(Some(0.0)),filter_cancelled:true},Op::IfNot,Op::AlwaysNext]));
    assert!(b.refused.iter().any(|(_,s)|s.contains("Modifier delta/value Host missing")));
    assert!(b.run_list(&Ctx::default(),&[consume]));
}

#[test]
fn numerical_zero_is_rejected_before_events_and_a_buff_can_cancel_after_the_first_read(){
    let(mut b,s,t)=actors();let id=attach(&mut b,t,vec![(Ev::BeforeApplyingModifier,vec![count()])]);let hp=b.world.hp[t as usize];
    assert!(!b.node_damage(packet(s,t,Fp::from_raw(42949))));assert_eq!(b.world.hp[t as usize],hp);assert_eq!(b.bb_get(id,BbRef::Rt(0)),Some(0.0));
    let mut spec=BuffSpec::simple("native_zero_scale",SourceKind::Talent,None,vec![]);
    let p=b.programs.len()as u32;b.programs.push(vec![(crate::template::Trigger::TakeDamage,
        crate::template::Node::DamageScale{mask:crate::template::DamageMask::ALL,scale:Fp::ZERO})]);spec.effect=Effect::Template(p);
    let spec=b.buffs.register(spec);b.add_buff(spec,t,Some(t));
    assert!(!b.node_damage(packet(s,t,Fp::from_int(10))));assert_eq!(b.world.hp[t as usize],hp);
    assert_eq!(b.bb_get(id,BbRef::Rt(0)),Some(1.0),"the later zero check cannot erase the earlier event");
}

#[test]
fn heal_raw_value_has_the_same_gate_while_a_capped_nonzero_heal_still_dispatches(){
    let(mut b,s,_)=actors();let id=attach(&mut b,s,vec![(Ev::BeforeApplyingModifier,vec![count()])]);
    b.world.hp[s as usize]=b.world.stats[s as usize].max_hp;
    b.heal_ex(Some(s),s,Fp::ZERO,false);assert_eq!(b.bb_get(id,BbRef::Rt(0)),Some(0.0));
    b.heal_ex(Some(s),s,Fp::ONE,false);assert_eq!(b.bb_get(id,BbRef::Rt(0)),Some(1.0));
    assert_eq!(b.world.hp[s as usize],b.world.stats[s as usize].max_hp);
    b.heal_ex(Some(s),s,Fp::ZERO,false);
    assert_eq!(b.bb_get(id,BbRef::Rt(0)),Some(2.0));
}

#[test]
fn original_shield_template_consumes_one_nonzero_packet_and_keeps_later_hits(){
    let raw:Value=serde_json::from_str(crate::rule_data_str!("unit_prefabs.json")).unwrap();
    let input=crate::prefab::PrefabBuff{template:"enemy_wlshd_t_shield".into(),..Default::default()};
    // Use the real shared scan/binding scope; compile alone has no runtime
    // Blackboard family. The controlled input board is empty until BuffStart.
    let g=crate::nodes::with_rt_family(&input,||crate::nodes::with_owner_side(true,||{
        let mut g=crate::nodes::compile("enemy_wlshd_t_shield",&raw["templates"]["enemy_wlshd_t_shield"]["body"],&|_|None,&|_|None).unwrap();
        g.rt_keys=crate::nodes::rt_keys();g.rt=crate::nodes::rt_inits(&|_|None,&|_|false);g
    }));
    let active=u8::try_from(g.rt_keys.iter().position(|k|k=="active").unwrap()).unwrap();
    let(mut b,s,t)=actors();let before=b.refused.clone();b.graph_ev_mask|=g.ev_mask();
    let mut spec=BuffSpec::simple("source_shield",SourceKind::Talent,None,vec![]);spec.graph=Some(std::sync::Arc::new(g));
    let spec=b.buffs.register(spec);let id=b.add_buff(spec,t,Some(t)).unwrap();let hp=b.world.hp[t as usize];
    assert_eq!(b.bb_get(id,BbRef::Rt(active)),Some(0.0));
    assert!(!b.node_damage(packet(s,t,Fp::ZERO)));assert_eq!(b.bb_get(id,BbRef::Rt(active)),Some(0.0));
    assert!(!b.node_damage(packet(s,t,Fp::from_int(10))));assert_eq!(b.world.hp[t as usize],hp);
    assert_eq!(b.bb_get(id,BbRef::Rt(active)),Some(1.0));
    assert!(b.node_damage(packet(s,t,Fp::from_int(10))));assert_eq!(b.world.hp[t as usize],hp-Fp::from_int(10));
    assert_eq!(b.refused,before,"the source template must not add a refusal");
}

#[test]
fn query_refusals_stop_hp_and_later_callbacks_with_the_attack_type_feature_rolled_back(){
    let(mut b,s,t)=actors();
    let filter=Op::FilterDamageContext{exclude_cancelled:true,attack:None,damage:None,shared:None};
    let bad=attach(&mut b,t,vec![(Ev::BeforeApplyingModifier,vec![filter.clone(),Op::IfNot,Op::AlwaysNext])]);
    let later=attach(&mut b,t,vec![(Ev::TakeDamage,vec![count()])]);let hp=b.world.hp[t as usize];
    assert!(!b.node_damage(packet(s,t,Fp::from_int(10))));assert_eq!(b.world.hp[t as usize],hp);
    assert_eq!(b.bb_get(later,BbRef::Rt(0)),Some(0.0));
    assert!(b.refused.iter().any(|(_,why)|why.contains("attackType Host disabled")));
    b.remove_buff(bad,"test_scope");
    let _bad_heal=attach(&mut b,s,vec![(Ev::BeforeApplyingModifier,vec![filter])]);
    b.world.hp[s as usize]=Fp::from_int(1);b.heal_ex(Some(s),s,Fp::from_int(10),false);
    assert_eq!(b.world.hp[s as usize],Fp::from_int(1),"a refusal cannot become a successful heal");
}
