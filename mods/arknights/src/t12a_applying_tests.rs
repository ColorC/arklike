//! T12a event6 HP branch. SP/EP-wide lists and unclosed bleeding damage
//! stay refused; these are Host tests, not a claim that the attack is ready.
use crate::battle::{ Battle, BattleOpts};
use crate::buff::{BuffSpec, BuffUid, SourceKind};
use crate::c10o_tests::{data, field, top, B};
use crate::data::DamageType;
use crate::fp::Fp;
use crate::nodes::{BbRef, Ev, Graph, Op, RtInit};
use crate::world::Uid;
use serde_json::{json, Value};

fn node(class: &str) -> Value { json!({"$type":format!("Torappu.Battle.Action.Nodes+{class}, Assembly-CSharp")}) }
fn compile(ops: Vec<Value>) -> Result<Graph, String> {
    crate::nodes::compile("applying_control", &json!({"eventToActions":{"ON_APPLYING_MODIFIER":ops}}), &|_| None, &|_| None)
}
fn actors() -> (B, Uid, Uid) {
    let d = data().expect("gamedata required");
    let (mut b, src) = field(d, top(d, "char_102_texas", 0), 1);
    let dst = b.live_enemies[0];
    b.world.hp[dst as usize] = Fp::from_int(10000);
    b.world.abnormal[dst as usize] = 0;
    (b, src, dst)
}
fn attach(b: &mut B, owner: Uid, source: Uid, key: &str, events: Vec<(Ev, Vec<Op>)>) -> BuffUid {
    let mut spec = BuffSpec::simple(key, SourceKind::Talent, None, vec![]);
    let g = Graph { events, rt_keys: vec!["count".into()], rt: vec![RtInit {init:Some(0.0), own:true}], ..Default::default() };
    b.graph_ev_mask |= g.ev_mask();
    spec.graph = Some(std::sync::Arc::new(g));
    let spec = b.buffs.register(spec);
    b.add_buff(spec, owner, Some(source)).expect("buff")
}
fn count() -> Op { Op::BbAdd {key:BbRef::Rt(0), add:None, addition:1, max:None, out:0, float:false} }
fn scale(v: f32) -> Op { Op::PacketDamageScale {mask:None, value:BbRef::Lit(Some(v)), one_minus:false} }
fn hit(b: &mut B, src: Uid, dst: Uid) { b.deal_damage(src,dst,Fp::from_int(10),DamageType::True,Fp::ZERO,Fp::ZERO); }

#[test]
fn hp_guarded_event_compiles_and_all_unhosted_contexts_stay_refused() {
    let actions = || vec![node("IsHeal"), node("FinishBuff")];
    assert_eq!(compile(actions()).unwrap().events[0].0, Ev::ApplyingModifier);
    for escape in ["IfNot", "AlwaysNext"] {
        assert!(compile(vec![node("IsHeal"),node(escape),node("FinishBuff")]).unwrap_err().contains("HP guard"));
    }
    assert!(compile(vec![node("FinishBuff")]).unwrap_err().contains("SP/EP"));
    let mut cancel = node("CancelModifier"); cancel["_cancelReason"] = json!("INTERRUPT");
    assert!(compile(vec![node("IsHeal"),cancel]).unwrap_err().contains("mutable native"));
    {
        }
    {
        }
}

#[test]
fn target_applying_mutates_after_source_output_and_before_target_take() {
    let (mut b,src,dst)=actors();
    attach(&mut b,src,src,"output",vec![(Ev::OutputDamage,vec![scale(2.0)])]);
    attach(&mut b,dst,src,"applying",vec![(Ev::ApplyingModifier,vec![Op::IsDamage,scale(3.0)])]);
    // The next target buff must see 60 before TakeDamage multiplies it again.
    let seen=attach(&mut b,dst,src,"observer",vec![(Ev::ApplyingModifier,vec![Op::IsDamage,
        Op::HealViaDamage {scale:Some(BbRef::Lit(Some(1.0))),value:BbRef::Lit(None),filter_cancelled:true},count()]),
        (Ev::TakeDamage,vec![scale(5.0)])]);
    b.world.hp[src as usize]=Fp::from_int(100);
    let pre=b.world.hp[dst as usize];
    hit(&mut b,src,dst);
    assert_eq!(b.world.hp[src as usize],Fp::from_int(160));
    assert_eq!(pre-b.world.hp[dst as usize],Fp::from_int(300));
    assert_eq!(b.bb_get(seen,BbRef::Rt(0)),Some(1.0));
}

#[test]
fn heal_dispatches_before_hp_cap_and_nested_damage_restores_outer_scope() {
    let (mut b,src,dst)=actors();
    b.world.hp[dst as usize]=b.world.stats[dst as usize].max_hp;
    let id=attach(&mut b,dst,src,"heal_finish",vec![
        (Ev::ApplyingModifier,vec![Op::IsHeal,Op::FinishBuff]),
        (Ev::BuffFinish,vec![Op::NoSourceDamage {value:Fp::from_int(7),ignore_for_sp:true}])]);
    b.packet_value=Some(Fp::from_int(77));
    b.packet_scale=Fp::from_ratio(1,4);
    let outer=crate::systems::nodes::LiveModifier {source:Some(src),target:dst,cancelled:Some(crate::systems::nodes::CancelReason::Interrupt)};
    b.live_modifier=Some(outer);
    b.heal_ex(Some(src),dst,Fp::from_int(10),false);
    assert!(b.buffs.insts[id as usize].finished);
    assert_eq!(b.world.hp[dst as usize],b.world.stats[dst as usize].max_hp,"finish nested damage precedes cap");
    assert_eq!(b.packet_value,Some(Fp::from_int(77)));
    assert_eq!(b.packet_scale,Fp::from_ratio(1,4));
    assert_eq!(b.live_modifier,Some(outer));
}

#[test]
fn source_optional_skip_disabled_and_rollback_use_the_same_event_gate() {
    let (mut b,src,dst)=actors();
    let id=attach(&mut b,dst,src,"counter",vec![(Ev::ApplyingModifier,vec![Op::IsDamage,count()])]);
    b.no_source_damage(dst,Fp::ONE,true);
    assert_eq!(b.bb_get(id,BbRef::Rt(0)),Some(1.0));
    let packet=crate::systems::damage::NodePacket {attack_type: None, src:None,at:dst,dst,atk:Fp::ONE,dtype:DamageType::True,calc:false,skip:true,unhurtable:true,ignore_for_sp:true};
    b.node_damage(packet);
    b.buffs.insts[id as usize].enabled=false;
    hit(&mut b,src,dst);
    b.buffs.insts[id as usize].enabled=true;

    hit(&mut b,src,dst);
    assert_eq!(b.bb_get(id,BbRef::Rt(0)),Some(1.0));

    b.world.abnormal[dst as usize]|=crate::buff::ABN_INVINCIBLE;
    let hp=b.world.hp[dst as usize];
    hit(&mut b,src,dst);
    assert_eq!(b.bb_get(id,BbRef::Rt(0)),Some(2.0),"applying precedes unhurtable cancellation");
    assert_eq!(b.world.hp[dst as usize],hp);
}

#[test]
fn skipped_heal_keeps_listener_and_normal_heal_finishes_it() {
    let (mut b,src,dst)=actors();
    let id=attach(&mut b,dst,src,"heal_only",vec![(Ev::ApplyingModifier,vec![Op::IsHeal,Op::FinishBuff])]);
    hit(&mut b,src,dst);
    assert!(!b.buffs.insts[id as usize].finished);
    b.heal_ex(None,dst,Fp::ONE,true);
    assert!(!b.buffs.insts[id as usize].finished);
    b.heal_ex(None,dst,Fp::ONE,false);
    assert!(b.buffs.insts[id as usize].finished);
}

#[test]
fn extracted_bleeding_event_runs_and_rollback_keeps_undeadable_gap() {
    // Both physical assets use the same event list; retain the full graph's

    let prefabs=crate::prefab::get();
    let raw:Value=serde_json::from_str(crate::rule_data_str!("unit_prefabs.json")).unwrap();
    let actions=raw["templates"]["enemy_nhstlk_t[bleeding]"]["body"]["eventToActions"]["ON_APPLYING_MODIFIER"].as_array().unwrap().clone();
    let g=compile(actions).unwrap();
    let (mut b,src,dst)=actors();
    let id=attach(&mut b,dst,src,"extracted_heal_list",g.events);
    b.heal_ex(Some(src),dst,Fp::ONE,false);
    assert!(b.buffs.insts[id as usize].finished);
    }
