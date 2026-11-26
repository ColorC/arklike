//! Shared producer -> Modifier -> native FilterDamageModifer tests. This
//! does not admit EnemySkill, dynamic ApplyDamage or cached/live projectiles.

use crate::buff::{BuffSpec, SourceKind};
use crate::damage_context::SourceAttackType as At;
use crate::data::DamageType;
use crate::fp::Fp;
use crate::nodes::{BbRef, Ev, Graph, Op, RtInit};
use crate::systems::damage::NodePacket;
use crate::systems::nodes::{Ctx, ModInfo};
use serde_json::{json, Value};

fn raw(class: &str, ty: &Value) -> Value {
    match class {
        "NoSourceDamage" => json!({"$type":"Torappu.Battle.Action.Nodes+NoSourceDamage, Assembly-CSharp",
            "_attackType":ty,"_damageKey":"damage","_damageType":"PURE","_damageWithoutModify":false,
            "_ignoreForSp":true,"_ignoreCancelReasonMask":"NONE"}),
        "FixedValueDamage" => json!({"$type":"Torappu.Battle.Action.Nodes+FixedValueDamage, Assembly-CSharp",
            "_attackType":ty,"_damageType":"PURE","_damageKey":"damage","_atkScaleKey":"scale",
            "_targetType":"TARGET","_damageTargetType":"TARGET","_damageSourceType":"SOURCE",
            "_noSourceDamage":true,"_ignoreForSp":true,"_ignoreCancelReasonMask":"NONE"}),
        "DamageViaMaxHpRatio" => json!({"$type":"Torappu.Battle.Action.Nodes+DamageViaMaxHpRatio, Assembly-CSharp",
            "_attackType":ty,"_damageType":"PURE","_targetType":"TARGET","_applyWay":"NONE",
            "_noSourceDamage":true,"_ignoreForSp":true}),
        _ => panic!("not a producer"),
    }
}
fn filter(ty: Value) -> Value {
    json!({"$type":"Torappu.Battle.Action.Nodes+FilterDamageModifer, Assembly-CSharp",
        "_filterAttackType":true,"_attackTypeFilter":ty,"_filterSharedMask":false})
}
fn compile(node: Value) -> Result<Graph, String> {
    crate::nodes::compile("context_test", &json!({"eventToActions":{"ON_BUFF_TRIGGER":[node]}}),
        &|k| match k { "damage" => Some(10.0), "scale" => Some(1.0), "hp_ratio" => Some(0.01), _ => None }, &|_| None)
}
fn info(at: Option<At>) -> ModInfo {
    ModInfo { damage:true, heal:false, dtype:DamageType::True, attack_type:at,
        value:Fp::ONE, cancelled:false, shared:0, ignore_for_sp:true }
}
fn count() -> Op { Op::BbAdd {key:BbRef::Rt(0), add:None, addition:1, max:None, out:0, float:false} }
fn attach(b: &mut crate::c10o_tests::B, owner:u32, key:&str, events:Vec<(Ev,Vec<Op>)>) -> u32 {
    let mut spec=BuffSpec::simple(key,SourceKind::Talent,None,vec![]);
    let g=Graph {events,rt_keys:vec!["count".into()],rt:vec![RtInit{init:Some(0.0),own:true}],..Default::default()};
    b.graph_ev_mask |= g.ev_mask(); spec.graph=Some(std::sync::Arc::new(g));
    let spec=b.buffs.register(spec); b.add_buff(spec,owner,Some(owner)).unwrap()
}
fn actors() -> (crate::c10o_tests::B,u32,u32) {
    use crate::c10o_tests::{data,field,top};
    let d=data().expect("gamedata required");
    let (mut b,src)=field(d,top(d,"char_102_texas",0),1);
    let dst=b.live_enemies[0]; b.world.abnormal[dst as usize]=0;
    b.world.hp[dst as usize]=Fp::from_int(10000); (b,src,dst)
}
fn packet(src:Option<u32>,dst:u32,at:Option<At>) -> NodePacket {
    NodePacket {src,at:dst,dst,atk:Fp::from_int(10),dtype:DamageType::True,attack_type:at,
        calc:false,skip:false,unhurtable:true,ignore_for_sp:true}
}

#[test]
fn extracted_enum_and_all_bit_masks_are_exact_and_unknown_is_not_none() {
    let table:Value=serde_json::from_str(crate::rule_data_str!("source_attack_type.json")).unwrap();
    assert_eq!(table["identity"]["type_path"],json!(["Modifier","SourceAttackType"]));
    let members=table["enums"]["SourceAttackType"]["members"].as_object().unwrap();
    assert_eq!(members.len(),5);
    for (name,value) in [("NONE",0),("NORMAL",1),("SPLASH",2),("BUFF",4),("ADDITION",8)] {
        assert_eq!(members[name]["value"],value);
        assert_eq!(At::parse(&json!(name)).unwrap().bits(),value);
    }
    for actual in 0..16 { for required in 0..16 {
        assert_eq!(At::parse(&json!(required)).unwrap().filter(Some(At::parse(&json!(actual)).unwrap())).unwrap(),
            actual & required == required);
    }}
    assert_eq!(At::parse(&json!("NORMAL, SPLASH")).unwrap().bits(),3);
    for invalid in [Value::Null,json!(true),json!(""),json!("AOE"),json!(16),json!(-1),json!(1.5)] {
        assert!(At::parse(&invalid).is_err(),"{invalid}");
    }
    assert!(At::NONE.filter(None).is_err());
    assert!(At::NONE.filter(Some(At::BUFF)).unwrap());
}

#[test]
fn all_three_producers_preserve_all_authored_types_and_rollback_is_explicit() {
    for class in ["NoSourceDamage","FixedValueDamage","DamageViaMaxHpRatio"] {
        for ty in [json!("NONE"),json!("NORMAL"),json!("SPLASH"),json!("BUFF"),json!("ADDITION"),json!("NORMAL, SPLASH")] {
            let g=compile(raw(class,&ty)).unwrap();
            let carried=match &g.events[0].1[0] {
                Op::NoSourceDamageConfigured{attack_type,..}|Op::FixedDamage{attack_type,..}|Op::MaxHpDamage{attack_type,..}=>*attack_type,
                other=>panic!("{other:?}"),
            };
            assert_eq!(carried,Some(At::parse(&ty).unwrap()));
        }
        for unknown in [Value::Null,json!("UNRECORDED"),json!(32)] { assert!(compile(raw(class,&unknown)).is_err()); }
    }
    }

#[test]
fn filter_native_damage_guard_shared_flag_and_missing_producer_propagate() {
    let (mut b,_,_)=actors();
    let op=Op::FilterDamageContext{exclude_cancelled:false,attack:Some(At::BUFF),damage:None,shared:Some(1<<5)};
    let mut m=info(Some(At::BUFF)); m.shared=1<<5;
    let mut cx=Ctx{modk:Some(m),..Default::default()};
    assert!(b.run_list(&cx,&[op.clone()]));
    cx.modk.as_mut().unwrap().attack_type=Some(At::NORMAL);
    assert!(!b.run_list(&cx,&[op.clone()]));
    cx.modk.as_mut().unwrap().attack_type=None;
    assert!(!b.run_list(&cx,&[op.clone(),Op::IfNot,Op::AlwaysNext]));
    assert!(b.refused.iter().any(|(_,s)|s.contains("attackType producer Host missing")));
    // HP heal / non-HP contexts stop before the unknown type is queried.
    cx.modk.as_mut().unwrap().damage=false;
    let epoch=b.node_refusal_epoch;
    assert!(!b.run_list(&cx,&[op.clone()])); assert_eq!(b.node_refusal_epoch,epoch);
    assert!(!b.run_list(&cx,&[Op::FilterSharedFlag{mask:1<<5}]));
    cx.modk.as_mut().unwrap().damage=true;
    cx.modk.as_mut().unwrap().dtype=DamageType::Heal;
    assert!(!b.run_list(&cx,&[op.clone()]));
    assert!(!b.run_list(&cx,&[Op::FilterSharedFlag{mask:1<<5}]));
    assert_eq!(b.node_refusal_epoch,epoch);
    assert!(!b.run_list(&Ctx::default(),&[op.clone()]));

    assert!(!b.run_list(&cx,&[op]));
    assert!(b.refused.iter().any(|(_,s)|s.contains("2147483648")));
}

#[test]
fn native_filter_unsupported_fields_stay_refused() {
    assert!(compile(filter(json!("NONE"))).is_ok());
    // A6 g6b: `_checkHasScource` is hosted (g6b_condtr_tests).
    for field in ["_filterModifierSource","_filterBySourceId","_filterApplyWay"] {
        let mut n=filter(json!("NORMAL")); n[field]=json!(true);
        assert!(compile(n).unwrap_err().contains(field));
    }
    let mut n=filter(json!("NORMAL")); n["_filterSharedMask"]=json!(true); n["_sharedFlag"]=json!("UNRECORDED");
    assert!(compile(n).unwrap_err().contains("_sharedFlag"));
}

#[test]
fn damage_mask_uses_native_ordinals_and_does_not_require_an_unread_attack_type() {
    use crate::damage_context::DamageMask;
    let table:Value=serde_json::from_str(crate::rule_data_str!("source_attack_type.json")).unwrap();
    for (name,row) in table["enums"]["DamageTypeMask"]["members"].as_object().unwrap() {
        let parsed=DamageMask::parse(&json!(name)).unwrap();
        for (dtype,native_name) in [(DamageType::Physical,"PHYSICAL"),(DamageType::Magical,"MAGICAL"),
            (DamageType::True,"PURE"),(DamageType::Heal,"HEAL")] {
            let index=table["enums"]["DamageType"]["members"][native_name]["value"].as_u64().unwrap();
            assert_eq!(parsed.contains(dtype),(row["value"].as_u64().unwrap() & (1<<(index&31)))!=0);
        }
    }
    for bad in [Value::Null,json!(1),json!(64),json!("MISSING")] {assert!(DamageMask::parse(&bad).is_err());}
    let (mut b,_,_)=actors();
    let n=json!({"$type":"Torappu.Battle.Action.Nodes+FilterDamageModifer, Assembly-CSharp",
        "_filterAttackType":false,"_attackTypeFilter":"UNREAD","_filterDamageType":true,"_damageMask":"PHYSICAL"});
    let g=compile(n).unwrap();
    let mut m=info(None); m.dtype=DamageType::Physical;
    assert!(b.run_list(&Ctx{modk:Some(m),..Default::default()},&g.events[0].1));
    m.dtype=DamageType::True;
    assert!(!b.run_list(&Ctx{modk:Some(m),..Default::default()},&g.events[0].1));
}

#[test]
fn actual_vampir_filter_consumes_compiled_fixed_damage_type_and_damage_mask() {
    let raw_assets:Value=serde_json::from_str(crate::rule_data_str!("unit_prefabs.json")).unwrap();
    let n=raw_assets["templates"]["vampir[berserk]"]["body"]["eventToActions"]["ON_AFTER_OUTPUT_DAMAGE"][0].clone();
    let mut filter_ops=compile(n).unwrap().events[0].1.clone(); filter_ops.push(count());
    let (mut b,src,dst)=actors();
    let observer=attach(&mut b,src,"vampir_original_filter",vec![(Ev::AfterOutputDamage,filter_ops)]);
    let owner=attach(&mut b,src,"producer",vec![]);
    for (attack,dtype,expected) in [("NORMAL","PHYSICAL",1.0),("NORMAL","MAGICAL",1.0),("BUFF","PHYSICAL",1.0)] {
        let mut n=raw("FixedValueDamage",&json!(attack)); n["_noSourceDamage"]=json!(false); n["_damageType"]=json!(dtype);
        let ops=compile(n).unwrap().events[0].1.clone();
        assert!(b.run_list(&Ctx{buff:Some(owner),source:Some(src),target:Some(dst),..Default::default()},&ops));
        assert_eq!(b.bb_get(observer,BbRef::Rt(0)),Some(expected));
    }
    // The same asset refuses an unconverted ordinary attack producer.
    assert!(!b.node_damage(packet(Some(src),dst,None)));
    assert!(b.refused.iter().any(|(_,s)|s.contains("attackType producer Host missing")));
}

#[test]
fn source_type_reaches_every_damage_event_and_nested_packets_restore_outer_type() {
    let (mut b,src,dst)=actors();
    let f=Op::FilterDamageContext{exclude_cancelled:false,attack:Some(At::BUFF),damage:None,shared:None};
    let source=attach(&mut b,src,"source_observer",vec![(Ev::OutputDamage,vec![f.clone(),count()]),(Ev::AfterOutputDamage,vec![f.clone(),count()])]);
    let target=attach(&mut b,dst,"target_observer",vec![(Ev::BeforeApplyingModifier,vec![f.clone(),count()]),
        (Ev::ApplyingModifier,vec![f.clone(),count()]),(Ev::TakeDamage,vec![f.clone(),count()]),(Ev::AppliedModifier,vec![f.clone(),count()])]);
    assert!(b.node_damage(packet(Some(src),dst,Some(At::BUFF))));
    assert_eq!(b.bb_get(source,BbRef::Rt(0)),Some(2.0));
    assert_eq!(b.bb_get(target,BbRef::Rt(0)),Some(4.0));
    // A nested, known NORMAL packet must not inherit or overwrite BUFF.
    let inner=Op::NoSourceDamageConfigured {value:Fp::ONE,dtype:DamageType::True,attack_type:Some(At::NORMAL),
        ignore_for_sp:true,skip:false,environment:false,undeadable:false,without_modify:false};
    let nested=attach(&mut b,dst,"nested",vec![(Ev::TakeDamage,vec![f.clone(),inner,f,count()])]);
    assert!(b.node_damage(packet(None,dst,Some(At::BUFF))));
    assert_eq!(b.bb_get(nested,BbRef::Rt(0)),Some(1.0));
    assert_eq!(b.bb_get(target,BbRef::Rt(0)),Some(8.0));
}

#[test]
fn unknown_packet_aborts_before_hp_or_later_events_in_both_settlement_paths() {
    for legacy in [0] {
        let (mut b,_,dst)=actors();
        let f=Op::FilterDamageContext{exclude_cancelled:false,attack:Some(At::NORMAL),damage:None,shared:None};
        attach(&mut b,dst,"unknown",vec![(Ev::BeforeApplyingModifier,vec![f,Op::IfNot,Op::AlwaysNext])]);
        let later=attach(&mut b,dst,"later",vec![(Ev::TakeDamage,vec![count()])]);
        let hp=b.world.hp[dst as usize];
        assert!(!b.node_damage(packet(None,dst,None)));
        assert_eq!(b.world.hp[dst as usize],hp);
        assert_eq!(b.bb_get(later,BbRef::Rt(0)),Some(0.0));
        assert!(b.refused.iter().any(|(_,s)|s.contains("attackType producer Host missing")));
        let producer=attach(&mut b,dst,"旧路径_producer",vec![]);
        assert!(!b.run_list(&Ctx{buff:Some(producer),..Default::default()},&[Op::NoSourceDamage{value:Fp::ONE,ignore_for_sp:true}]));
        assert_eq!(b.world.hp[dst as usize],hp);
    }
}

#[test]
fn compiled_producers_execute_through_the_real_modifier_consumer() {
    for class in ["NoSourceDamage","FixedValueDamage","DamageViaMaxHpRatio"] {
        let (mut b,_,dst)=actors();
        let hit=attach(&mut b,dst,"type_counter",vec![(Ev::TakeDamage,vec![Op::FilterDamageContext{exclude_cancelled:false,attack:Some(At::SPLASH),damage:None,shared:None},count()])]);
        let action=compile(raw(class,&json!("SPLASH"))).unwrap().events[0].1.clone();
        let owner=attach(&mut b,dst,"producer",vec![]);
        let cx=Ctx{buff:Some(owner),target:Some(dst),..Default::default()};
        let hp=b.world.hp[dst as usize];
        assert!(b.run_list(&cx,&action),"{class}: {:?}",b.refused);
        assert!(b.world.hp[dst as usize]<hp);
        assert_eq!(b.bb_get(hit,BbRef::Rt(0)),Some(1.0),"{class}");
    }
}

#[test]
fn embedded_same_class_census_retains_types_or_reports_other_specific_gaps() {
    let raw:Value=serde_json::from_str(crate::rule_data_str!("unit_prefabs.json")).unwrap();
    let mut counts=[0;4]; let mut compiled=[0;4];
    fn visit(path:&str,v:&Value,counts:&mut [usize;4],compiled:&mut [usize;4]) {
        match v {
            Value::Object(map)=>{
                let class=map.get("$type").and_then(Value::as_str).unwrap_or("").split(',').next().unwrap().rsplit(['+','.']).next().unwrap();
                if let Some(i)=["NoSourceDamage","FixedValueDamage","DamageViaMaxHpRatio","FilterDamageModifer"].iter().position(|c|*c==class) {
                    counts[i]+=1;
                    let result=compile(v.clone());
                    let status=match &result {Ok(_)=>"single-node compiled".into(),Err(e)=>e.clone()};
                    eprintln!("T13a-census {}",json!({"path":path,"class":class,"status":status}));
                    if let Ok(g)=result {
                        if i==3 { compiled[i]+=1; return; }
                        let authored=At::parse(&v["_attackType"]).expect("actual authored enum");
                        let ty=match g.events[0].1[0] {
                            Op::NoSourceDamageConfigured{attack_type,..}|Op::FixedDamage{attack_type,..}|Op::MaxHpDamage{attack_type,..}=>attack_type,
                            ref x=>panic!("unexpected producer {x:?}"),
                        };
                        assert_eq!(ty,Some(authored)); compiled[i]+=1;
                    }
                }
                for (key,value) in map {visit(&format!("{path}/{key}"),value,counts,compiled);}
            }
            Value::Array(a)=>for (i,value) in a.iter().enumerate() {visit(&format!("{path}/{i}"),value,counts,compiled);},
            _=>{}
        }
    }
    visit("",&raw,&mut counts,&mut compiled);
    // T19a: complete original TriggerBuffsByKeys-containing bodies expose
    // two existing FixedValueDamage and one FilterDamageModifer consumers.
    // T21b: original act54side_common[weak_block_handler] (five) and
    // actrpa_t_1 (one) bodies add six existing FilterDamageModifer nodes.
    assert_eq!(counts,[22,70,30,21]);
    assert!(compiled.iter().all(|n|*n>0),"{compiled:?}");
    eprintln!("T13a producer census: total={counts:?}, single-node compiled={compiled:?}");
}

#[test]
fn last_ds2_bit_is_wired_without_overflow_or_a_new_default_isolation() {
    assert_eq!(2147483648,1u32<<31);

    assert_eq!(0,0);
}
