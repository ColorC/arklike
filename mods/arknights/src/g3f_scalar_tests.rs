//! Blackboard.TryGetInt through the live BlackboardAdd node.

use crate::buff::{BuffSpec, SourceKind};
use crate::nodes::{BbRef, Op};
use crate::systems::nodes::Ctx;

#[test]
fn g3f_blackboard_int_floor_in_live_add_and_rollback() {
    let (mut b, e) = crate::c21_tests::battle_with_enemy().expect("references required");
    let mut spec = BuffSpec::simple("g3f_bb", SourceKind::EnemyTalent, None, vec![]);
    spec.graph=Some(std::sync::Arc::new(crate::nodes::Graph { rt_keys:vec!["out".into()], rt:vec![crate::nodes::RtInit { init:None,own:true }], ..Default::default() }));
    let spec = b.buffs.register(spec);
    let buff = b.add_buff(spec, e, Some(e)).unwrap();
    let cx = Ctx { buff:Some(buff), target:Some(e), ..Default::default() };
    let add = |value| Op::BbAdd { key:BbRef::Lit(Some(value)), add:None, addition:0, max:None, out:0, float:false };
    for (value, expected) in [(-1.1,-2.0),(-1.5,-2.0),(1.9,1.0),(2.5,2.0),(f32::NAN,0.0),(f32::INFINITY,i32::MIN as f32),(f32::NEG_INFINITY,i32::MIN as f32),(f32::MAX,i32::MAX as f32)] {
        assert!(b.run_list(&cx, &[add(value)]));
        assert_eq!(b.bb_get(buff,BbRef::Rt(0)),Some(expected),"input {value}");
    }
    // Every operand uses the same native conversion, before wrapping addition
    // and the max comparison; a negative noninteger cap floors independently.
    assert!(b.run_list(&cx, &[Op::BbAdd { key:BbRef::Lit(Some(2.9)), add:Some(BbRef::Lit(Some(1.9))), addition:99, max:Some(BbRef::Lit(Some(2.8))), out:0, float:false }]));
    assert_eq!(b.bb_get(buff,BbRef::Rt(0)),Some(2.0));

    assert!(b.run_list(&cx, &[add(1.9)]));
    assert_eq!(b.bb_get(buff,BbRef::Rt(0)),Some(2.0));

    assert!(b.run_list(&cx, &[Op::BbAdd { key:BbRef::Lit(Some(1.9)), add:None, addition:0,max:None,out:0,float:true }]));
    assert_eq!(b.bb_get(buff,BbRef::Rt(0)),Some(1.9));
}

#[test]
fn g3f_fp_round_preserves_q32_ties_sign_and_native_i32_wrap() {
    use crate::fp::Fp;
    for (v,want) in [(0.5,0),(1.5,2),(2.5,2),(-0.5,0),(-1.5,-2),(-2.5,-2)] {
        assert_eq!(crate::g3f::round_fp_to_i32(Fp::from_f32(v)),want);
    }
    assert_eq!(crate::g3f::round_fp_to_i32(Fp::from_raw(i64::MAX)),i32::MIN as i64);
    assert_eq!(crate::g3f::round_fp_to_i32(Fp::from_raw(i64::MIN)),i32::MIN as i64);
}
