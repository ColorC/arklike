//! Current81 GetActionTarget case6; other context producers remain refused.

use crate::component::TargetFilter;
use crate::event::Side;
use crate::fp::Fp;
use crate::nodes::{Op,Role};
use crate::systems::nodes::Ctx;
use crate::systems::projectile::{Projectile,Payload,ActionEvent};
use crate::c10o_tests::{B,data,field,top};
use serde_json::{json,Value};
use std::sync::Arc;

fn raw_damage(target:&str)->Value {
    json!({"$type":"Torappu.Battle.Action.Nodes+AdvancedApplyDamage, Assembly-CSharp",
        "_sourceType":"SOURCE","_targetType":target,"_damageType":"PURE","_attackType":"NORMAL",
        "_defaultAtkScale":1.0,"_atkScaleVar":"","_applyWay":"NONE","_ignoreCancelReasonMask":"NONE"})
}
fn compile_projectile(target:&str)->Result<Arc<crate::nodes::ProjSpec>,String> {
    let node=json!({"$type":"Torappu.Battle.Action.Nodes+EmitProjectile, Assembly-CSharp",
        "_ev":"ON_HIT_OBJECT","_overwriteActions":true,"_projectileKey":"projectile_crossbow",
        "_sourceType":"BUFF_OWNER","_targetType":"TARGET","_actions":[raw_damage(target)]});
    let g=crate::nodes::compile("target_contract",&json!({"eventToActions":{"ON_BUFF_START":[node]}}),&|_|None,&|_|None)?;
    match &g.events[0].1[0] { Op::EmitProjectile{proj,..}=>Ok(proj.clone()),x=>panic!("{x:?}") }
}
fn probe(b:&mut B,side:Side,x:i64)->u32 {
    use crate::attributes::{Attr,AttrSet,N_ATTR};
    let mut a=[Fp::ZERO;N_ATTR];a[Attr::MaxHp.idx()]=Fp::from_int(1000);a[Attr::Atk.idx()]=Fp::from_int(10);
    let uid=b.world.spawn(side,0,(Fp::from_int(x),Fp::from_int(100)),AttrSet::new(a));
    b.world.unit_meta[uid as usize].category=1;b.buffs.ensure_owner(uid);
    if side==Side::Ally {b.live_ops.push(uid);}else{b.live_enemies.push(uid);}
    uid
}
fn actors()->(B,u32,u32,u32) {
    let d=data().expect("gamedata");let(mut b,_)=field(d,top(d,"char_102_texas",0),1);
    let s=probe(&mut b,Side::Ally,100);let t=probe(&mut b,Side::Enemy,102);let h=probe(&mut b,Side::Enemy,102);
    (b,s,t,h)
}

#[test]
fn native_enum_jump_table_and_full_method_boundary_agree() {
    let v:Value=serde_json::from_str(crate::rule_data_str!("action_target_contract.json")).unwrap();
    assert_eq!(v["method"]["size"],512);
    assert_eq!(v["method"]["end_va"],"0x2f66ad8");
    assert_eq!(v["method"]["boundary_method"],"0x06017397");
    assert_eq!(v["enum"]["members"].as_object().unwrap().len(),11);
    assert_eq!(v["enum"]["members"]["MAIN_TARGET"]["value"],6);
    assert_eq!(v["switch"]["bytes_hex"],"002d1e21022f39273b0c4d");
    assert_eq!(v["switch"]["targets"]["MAIN_TARGET"],"0x2f66a2c");
    let a=v["asm"].as_array().unwrap();assert_eq!(a.len(),128);
    let load=a.iter().find(|i|i["pc"]=="0x2f66a2c").unwrap();
    assert_eq!(load["mnemonic"],"ldr");assert_eq!(load["operands"],"x0, [x19, #0xb8]");
    assert_eq!(a.iter().find(|i|i["pc"]=="0x2f66a30").unwrap()["operands"],"#0x2f66ac8");
    assert_eq!(a.iter().find(|i|i["pc"]=="0x2f66ad0").unwrap()["mnemonic"],"ret");
}

#[test]
fn main_target_is_the_snapshot_field_even_when_dead_or_different_from_trace() {
    let(mut b,s,t,h)=actors();
    let mut cx=Ctx{source:Some(s),target:Some(h),main_target:Some(t),projectile:Some((Some(s),Some(h))),..Default::default()};
    b.world.alive[t as usize]=false;
    assert_eq!(b.node_role(&cx,Role::MainTarget),Some(t));
    assert_eq!(b.node_role(&cx,Role::Target),Some(h));
    assert_eq!(b.node_role(&cx,Role::ProjectileTraceTarget),Some(h));
    let epoch=b.node_refusal_epoch;cx.main_target=None;
    assert_eq!(b.node_role(&cx,Role::MainTarget),None);
    assert_eq!(b.node_refusal_epoch,epoch,"known null is a native return, not missing Host");
}

#[test]
fn missing_producer_refuses_without_inversion() {
    for _ in [0] {
        let(mut b,s,t,h)=actors();
        let mut cx=Ctx{source:Some(s),target:Some(h),main_target:Some(t),projectile:Some((Some(s),Some(t))),..Default::default()};
        cx.projectile=None;
        assert!(!b.run_list(&cx,&[Op::CheckAlive{at:Role::MainTarget},Op::IfNot,Op::AlwaysNext]));
        assert!(b.refused.iter().any(|(_,s)|s.contains("MAIN_TARGET")));
    }
}

#[test]
fn binder_requires_native_projectile_producer_and_leaves_other_roles_refused() {
    assert!(matches!(compile_projectile("MAIN_TARGET").unwrap().actions[0],Op::AdvancedApplyDamage{at:Role::MainTarget,..}));
    for missing in ["ABILITY_OWNER","MAINBUFF_SOURCE","UNRECORDED"] {assert!(compile_projectile(missing).is_err());}
    let body=json!({"eventToActions":{"ON_BUFF_START":[raw_damage("MAIN_TARGET")]}});
    assert!(crate::nodes::compile("plain_buff",&body,&|_|None,&|_|None).is_err());
    {}
    {}
    {}
}

#[test]
fn actual_projectile_queue_keeps_main_target_across_area_hit_rewrites() {
    let(mut b,s,t,h)=actors();let mut spec=(*compile_projectile("MAIN_TARGET").unwrap()).clone();
    spec.area=Some((Fp::ONE,TargetFilter{same_side:false,side_any:false,motion:3,category:1,tf:false,atf:false, selective: None }));
    b.spawn_projectile(Arc::new(spec),Some(s),t,b.world.pos[t as usize],Payload::Actions);
    b.projectiles_tick();
    assert!(b.projectiles.is_empty());
    assert_eq!(b.world.hp[t as usize],Fp::from_int(980),"each area hit reads the same native mainTarget");
    assert_eq!(b.world.hp[h as usize],Fp::from_int(1000),"rewrite TARGET must not replace MAIN_TARGET");
}

#[test]
fn successive_reach_and_hit_snapshots_do_not_leak_main_target() {
    let(mut b,s,t,h)=actors();let mut spec=(*compile_projectile("MAIN_TARGET").unwrap()).clone();
    spec.reached_actions=spec.actions.clone();
    let p=Projectile{id:7,spec:Arc::new(spec),source:Some(s),trace:t,pos:b.world.pos[t as usize],payload:Payload::Actions,flight:None,life:None};
    assert!(b.run_projectile_actions(&p,ActionEvent::ReachedTarget,None));
    assert!(b.run_projectile_actions(&p,ActionEvent::HitObject,Some(h)));
    let mut second=p.clone();second.trace=h;
    assert!(b.run_projectile_actions(&second,ActionEvent::HitObject,Some(t)));
    assert!(b.run_projectile_actions(&p,ActionEvent::HitObject,Some(h)));
    assert_eq!(b.world.hp[t as usize],Fp::from_int(970));
    assert_eq!(b.world.hp[h as usize],Fp::from_int(990));
}
