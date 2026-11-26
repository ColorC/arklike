//! Source-derived field/receiver contracts, not whole-class/native equivalence.
use crate::{attack_timing as timing, fp::Fp};

#[test]
fn mode_field_resolves_custom_group_names_without_a_body_attack_alias() {
    // UnitMode.get_attack reads +40, irrespective of GameObject.name.
    for (unit,mode) in [("char_157_dagda","Default"),("char_459_tachak","Default")] {
        let rec=timing::lookup(unit,mode,"Attack").expect("authored mode field");
        assert!(rec.group.is_some(),"{unit}");
        assert!(std::ptr::eq(rec,timing::record_for_slot(unit,0,false).unwrap().unwrap()));
    }
}

#[test]
fn source_mode_lookup_preserves_null_and_refuses_unknown_indices() {
    assert!(timing::record_for_slot("char_1035_wisdel",0,true).unwrap().is_none());
    assert!(timing::record_for_slot("char_1035_wisdel",usize::MAX,false).is_err());
    assert!(timing::record_for_slot("missing_unit",0,false).is_err());
}

#[test]
fn shared_playback_reference_fix_also_covers_non_group_consumers() {
    let rec=timing::lookup("char_4064_mlynar","S2","Attack").unwrap();
    assert_eq!(rec.class,"MultiMeleeAttack");
    assert!(std::ptr::eq(rec,timing::lookup_path("char_4064_mlynar/Modes/S2/Body/DoubleAttack").unwrap()));
    assert_eq!(timing::lookup("char_4064_mlynar","Default","Attack").unwrap().class,"EmptyAnimatedAbility");
}

#[test]
fn typed_and_untyped_component_references_resolve_the_same_record() {
    let path="char_157_dagda/Modes/Default/Body/AttackGroup";
    let plain=timing::lookup_path(path).unwrap();
    let typed=timing::lookup_path(&format!("{path}#AbilitySelectableGroup")).unwrap();
    assert!(std::ptr::eq(plain,typed));
    assert!(timing::lookup_path(&format!("{path}#MeleeAttack")).is_none());
    assert!(timing::lookup_path("not_a_unit/Modes/Default/Body/Attack").is_none());
}

#[test]
fn group_children_keep_their_actual_facing_receivers_in_asset_order() {
    for unit in ["char_1035_wisdel","char_1045_svash2"] {
        let g=timing::lookup(unit,"Default","Attack").unwrap().group.as_ref().unwrap();
        assert_eq!(g.references.len(),g.children);
        assert_eq!(g.recs.len(),g.children);
        for reference in &g.references {
            let face=timing::facing_for_reference(reference.as_deref().expect("exact child reference")).expect("child animated ability");
            assert!(face.target,"{reference:?}");
        }
        //  calls the child; the parent has no animation-facing setter.
        assert_eq!(timing::facing_for_slot(unit,0,false).unwrap(),timing::FacingOptions::default());
    }
}

#[test]
fn enemy_group_facing_uses_the_already_selected_index_without_selecting_again() {
    for unit in ["enemy_1254_lypa","enemy_1254_lypa_2","enemy_2008_flking"] {
        let rec=timing::record_for_slot(unit,0,true).unwrap().unwrap();
        let group=rec.group.as_ref().unwrap();
        for (i,reference) in group.references.iter().enumerate() {
            let expected=timing::facing_for_reference(reference.as_deref().unwrap()).unwrap();
            assert_eq!(timing::facing_for_group_child(unit,0,true,i).unwrap(),expected);
        }
        assert!(timing::facing_for_group_child(unit,0,true,group.children).is_err());
    }
}

#[test]
fn all_authored_group_mode_references_have_records_with_the_same_class_and_children() {
    let data:serde_json::Value=serde_json::from_str(crate::rule_data_str!("attack_timing.json")).unwrap();
    let mut seen=0;
    for (unit,modes) in data["facing_slots"].as_object().unwrap() {
        for (mode,slots) in modes.as_array().unwrap().iter().enumerate() {
            for (combat,reference) in slots.as_array().unwrap().iter().enumerate() {
                let Some(reference)=reference.as_str() else {continue};
                let Some((_,class))=reference.rsplit_once('#') else {continue};
                if !matches!(class,"AbilityRandomGroup"|"AbilitySelectableGroup") {continue;}
                let record=timing::record_for_slot(unit,mode,combat==1).unwrap().unwrap();
                let group=record.group.as_ref().expect("actual group record");
                assert_eq!(group.class,class,"{reference}");
                assert_eq!(group.references.len(),group.children,"{reference}");
                seen+=1;
            }
        }
    }
    assert!(seen>100,"source census must cover all authored mode consumers, not a few operator fixtures");
}

#[test]
fn timing_alignment_does_not_prove_a_shared_child_gameplay_payload() {
    let uniform=timing::lookup("char_1035_wisdel","Default","Attack").unwrap().group.as_ref().unwrap();
    assert!(uniform.shared_cast_data);
    // The two native child payloads use different additionalTimes/scale keys
    // and active-buff actions. Matching timing must not discard those fields.
    let distinct=timing::lookup("char_1049_catap2","S1","Attack").unwrap().group.as_ref().unwrap();
    assert!(!distinct.shared_cast_data);
}

fn ready_field(unit:&str)->(crate::c10o_tests::B,crate::world::Uid) {
    let data=crate::c10o_tests::data().expect("task gamedata");
    let(mut b,op)=crate::c10o_tests::field(data,crate::c10o_tests::top(data,unit,0),1);
    let target=b.live_enemies[0];let u=op as usize;let p=b.world.pos[u];
    b.world.pos[target as usize]=(p.0+Fp::ONE,p.1);b.world.blocked_by[target as usize]=Some(op);
    b.world.op[u].as_mut().unwrap().range_dir=crate::snapshot::Direction::Right;
    b.world.op_state[u]=crate::systems::combat::OP_ATTACK;
    b.world.op_cast[u]=None;b.world.attack[u].as_mut().unwrap().timer.remaining=Fp::ZERO;
    b.refused.clear();b.sink.out.clear();(b,op)
}

#[test]
fn known_selectable_configs_use_real_stack_predicates_and_child_casts() {
    for count in 0..=4 {
        let(mut b,op)=ready_field("char_1030_noirc2");
        let mut spec=crate::buff::BuffSpec::simple("noirc2_t_2[attackCount]",crate::buff::SourceKind::Talent,None,vec![]);
        spec.override_type=crate::buff::OverrideType::Stack;spec.max_stack=5;
        let spec=b.buffs.register(spec);for _ in 0..count{b.add_buff(spec,op,Some(op));}
        b.operator_update(op);
        assert!(b.world.op_cast[op as usize].is_some(),"{:?}",b.refused);
        assert!(b.attack_group_pick.iter().any(|((o,_),(pick,_))|*o==op&&*pick==Some(4-count)),"actual config for native attackCount={count}");
        assert!(!b.refused.iter().any(|(_,s)|s.contains("selectable")||s.contains("no child cast")),"{:?}",b.refused);
    }
}

#[test]
fn selectable_missing_config_does_not_default_to_the_extractors_chosen_child() {
    let(b,op)=ready_field("char_1030_noirc2");
    let mut group=timing::lookup("char_1030_noirc2","Default","Attack").unwrap().group.as_ref().unwrap().clone();
    group.references[0]=Some("missing_source/Attack/child#MeleeAttack".into());
    assert!(b.operator_selectable_child(op,&group).unwrap_err().contains("config source missing"));
    assert!(b.world.op_cast[op as usize].is_none());
    assert!(!crate::c10o_tests::events(&b).iter().any(|e|e["kind"]=="attack_start"));
    assert!(b.attack_group_pick.is_empty());
}

#[test]
fn production_unknown_mode_is_not_filled_from_default_or_a_path_name() {
    let(mut b,op)=ready_field("char_102_texas");
    b.world.native_facing[op as usize].face_to=(7.0,8.0);
    b.world.comp[op as usize]=None;b.operator_update(op);
    assert!(b.refused.iter().any(|(_,s)|s.contains("native current mode source unknown")),"{:?}",b.refused);
    assert!(!crate::c10o_tests::events(&b).iter().any(|e|e["kind"]=="attack_start"));
    assert_eq!(b.world.native_facing[op as usize].face_to,(7.0,8.0),"unknown mode must not run Default facing first");
}

fn distinct_down_bundle(face_to_target:bool)->timing::Rec {
    let mut rec=timing::lookup("char_1041_angel2","Default","Attack").unwrap().clone();
    let three=rec.three.as_mut().unwrap();
    three.down_face_to_target=face_to_target;
    let mut down=three.front;down.one=Some(9.0);three.down=Some(down);
    rec
}

#[test]
fn down_bundle_face_branch_reads_face_direction_instead_of_body_direction() {
    // _CheckDownAttack L40-49 -> Entity.faceDirection.
    let rec=distinct_down_bundle(true);
    let yes=timing::compile_directions(Some(&rec),false,Some(true),Some(false)).unwrap();
    let no=timing::compile_directions(Some(&rec),false,Some(false),Some(true)).unwrap();
    assert_eq!(yes.three.unwrap().one,Fp::from_int(9));
    assert_ne!(no.three.unwrap().one,Fp::from_int(9));
}

#[test]
fn down_bundle_body_branch_reads_direction_even_if_face_points_down() {
    // _CheckDownAttack L51-54 -> Entity.direction.
    let rec=distinct_down_bundle(false);
    let yes=timing::compile_directions(Some(&rec),false,Some(false),Some(true)).unwrap();
    let no=timing::compile_directions(Some(&rec),false,Some(true),Some(false)).unwrap();
    assert_eq!(yes.three.unwrap().one,Fp::from_int(9));
    assert_ne!(no.three.unwrap().one,Fp::from_int(9));
    assert!(timing::compile_dir(Some(&rec),false,Some(true)).is_err(),"face-only API cannot invent direction");
}

#[test]
fn missing_direction_sources_are_lazy_and_never_become_down_false() {
    let mut rec=distinct_down_bundle(true);
    assert!(timing::compile_directions(Some(&rec),false,None,Some(false)).is_err());
    rec.three.as_mut().unwrap().down_face_to_target=false;
    assert!(timing::compile_directions(Some(&rec),false,Some(false),None).is_err());
    // No differing down bundle means the native branch never reads either getter.
    rec.three.as_mut().unwrap().down=None;
    assert!(timing::compile_directions(Some(&rec),false,None,None).is_ok());
}

#[test]
fn default_operator_group_cast_applies_the_selected_child_facing() {
    let data=crate::c10o_tests::data().expect("task gamedata");
    let(mut b,op)=crate::c10o_tests::field(data,crate::c10o_tests::top(data,"char_1035_wisdel",0),1);
    assert!(b.live_ops.iter().any(|&u|b.world.unit_meta[u as usize].id=="token_10035_wisdel_wward"&&b.world.unit_meta[u as usize].token_host==Some(op)),"the additional live ally is the authored deploy-time soul token, not a duplicate squad card");
    let enemy=b.live_enemies[0];let u=op as usize;
    let pos=b.world.pos[u];b.world.pos[enemy as usize]=(pos.0+Fp::ONE,pos.1);
    b.world.blocked_by[enemy as usize]=Some(op);
    b.world.op[u].as_mut().unwrap().range_dir=crate::snapshot::Direction::Right;
    b.world.native_facing[u].fixed_rotation=false;
    b.world.native_facing[u].face_to=(-1.0,0.0);
    b.world.op_state[u]=crate::systems::combat::OP_ATTACK;
    b.world.op_cast[u]=None;b.world.attack[u].as_mut().unwrap().timer.remaining=Fp::ZERO;
    b.sink.out.clear();b.operator_update(op);
    assert!(b.attack_group_pick.keys().any(|(owner,_)|*owner==op),"default cast must reach group selection");
    let events=crate::c10o_tests::events(&b);
    let cast=events.iter().find(|e|e["kind"]=="attack_start" && e["src"]["uid"].as_u64()==Some(op as u64)).expect("default attack cast");
    let target=cast["dst"]["uid"].as_u64().unwrap() as usize;
    let target_pos=b.world.pos[target];
    assert_eq!(b.world.native_facing[u].face_to,((target_pos.0-pos.0).as_f32(),(target_pos.1-pos.1).as_f32()));
}
