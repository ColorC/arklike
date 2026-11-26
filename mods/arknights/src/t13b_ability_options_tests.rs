use crate::{ability_options::{self as native,Board,Host,Options,State},active_buff_lifetime as lifetime,fp::Fp};
use serde_json::{json,Value};
use std::sync::Arc;
fn object()->crate::enemy_skill_objects::SkillObject{
    crate::enemy_skill_objects::catalog().enemies["enemy_2004_balloon"][0].clone()
}
fn row(bb:Value)->Value{json!({"prefabKey":"dataKeyIsNotGameObjectName","blackboard":bb})}
fn fields(prefix:Value,alias:Value)->Value{json!({"_metadata":{"blackboardPrefix":prefix,"namedAsAlias":alias}})}
fn options()->Options{native::enemy_options(&object(),&row(json!([])),"enemy_data#2",Some(0.8)).unwrap()}
#[derive(Default)]
struct H{prefix:bool,selector:bool,selector_unknown:bool,fail_selector:bool,log:Vec<&'static str>,received:Option<Board>}
impl Host for H{
    fn owner_pointer(&mut self,owner:Option<u32>)->Result<crate::ability_context::Pointer,String>{
        self.log.push("owner_pointer");
        // Controlled native-field value, independent of the logical World UID.
        Ok(crate::ability_context::Pointer{object:owner.map(|owner|crate::ability_context::Reference::Entity{owner}),instance:if owner.is_some(){0x12345678}else{0}})
    }
    fn generate_prefix(&mut self,source:&Board,_:&str)->Result<Board,String>{self.log.push("prefix");
        if self.prefix{Ok(Arc::new(source.as_ref().clone()))}else{Err("prefix Host".into())}}
    fn selector_is_null(&mut self)->Result<bool,String>{self.log.push("selector_null");if self.selector_unknown{Err("unknown selector".into())}else{Ok(!self.selector)}}
    fn selector_set_data(&mut self,bb:Board)->Result<(),String>{self.log.push("selector_data");self.received=Some(bb);if self.fail_selector{Err("selector Host".into())}else{Ok(())}}
}

#[test]
fn native_options_preserve_original_name_id_flag_family_and_all_five_fields(){
    let mut obj=object();obj.skill_key="AuthoredNode".into();obj.settings.family_mask=127;
    let o=native::enemy_options(&obj,&row(json!([])),"enemy_variant#2",Some(0.8)).unwrap();
    assert_eq!(o.signal_id.as_deref(),Some("AuthoredNode"));assert_eq!(o.range_id,None);
    assert_eq!(o.family_group,2);assert_eq!(o.range_radius.to_bits(),0.8f32.to_bits());
    let tiny=1.0e-12f32;let exact=native::enemy_options(&obj,&row(Value::Null),"e",Some(tiny)).unwrap();
    assert_eq!(exact.range_radius.to_bits(),tiny.to_bits());
    assert_ne!(Fp::from_f32(tiny).as_f32(),tiny,"small native Singles cannot be reconstructed from FP");
    obj.settings.add_enemy_id_to_signal=1;obj.settings.cast_like_attack=1;
    let o=native::enemy_options(&obj,&row(Value::Null),"enemy_variant#2",Some(0.8)).unwrap();
    assert_eq!(o.signal_id.as_deref(),Some("enemy_variant#2.AuthoredNode"));assert_eq!(o.family_group,0);assert!(o.blackboard.is_none());
}

#[test]
fn range_reads_raw_default_first_and_preserves_native_float_query_order(){
    let bb=json!([{"key":"range_radius","value":99.0,"valueStr":"text"},
        {"key":"range_radius","value":2.3,"valueStr":""},{"key":"range_radius","value":7.0}]);
    let o=native::enemy_options(&object(),&row(bb.clone()),"e",Some(0.8)).unwrap();
    assert_eq!(o.range_radius.to_bits(),2.3f32.to_bits());
    assert!(native::enemy_options(&object(),&row(bb),"e",None).unwrap_err().contains("Single input missing"));
    let o=native::enemy_options(&object(),&row(Value::Null),"e",Some(0.0)).unwrap();assert_eq!(o.range_radius,0.0);
    assert!(native::enemy_options(&object(),&json!({}),"e",Some(1.0)).is_err());
    assert!(native::enemy_options(&object(),&row(json!([{"key":"RANGE_RADIUS","value":2.0}])),"e",Some(1.0)).is_err(),"I/i culture gap stays explicit");
}

#[test]
fn shared_single_query_keeps_duplicate_string_and_culture_semantics(){
    let pairs=lifetime::board(&json!([{"key":"k","value":4.0,"valueStr":"x"},{"key":"k","value":0.8}])).unwrap();
    assert_eq!(lifetime::try_float(&pairs,"k").unwrap().unwrap().to_bits(),0.8f32.to_bits());
    assert_eq!(lifetime::try_float(&pairs,"absent").unwrap(),None);
    let mut obj=object();obj.settings.cast_like_attack=3;
    assert!(native::enemy_options(&obj,&row(json!([])),"e",Some(1.0)).is_err());
}

#[test]
fn do_set_data_copies_board_but_options_and_selector_share_the_owned_copy(){
    let mut o=options();let original=o.blackboard.as_ref().unwrap().clone();
    o.range_id=Some("provided_range".into());let mut s=State::default();let mut h=H{selector:true,..Default::default()};
    s.do_set_data(Some(7),o,&fields(json!(""),json!("alias")),&mut h).unwrap();
    assert_eq!(s.owner,Some(Some(7)));let stored=s.options.as_ref().unwrap();
    assert_eq!(stored.signal_id.as_deref(),Some("TakeOff.alias"));assert_eq!(stored.range_id.as_deref(),Some("provided_range"));
    assert!(!Arc::ptr_eq(&original,s.blackboard.as_ref().unwrap()));
    assert!(Arc::ptr_eq(stored.blackboard.as_ref().unwrap(),s.blackboard.as_ref().unwrap()));
    assert!(Arc::ptr_eq(h.received.as_ref().unwrap(),s.blackboard.as_ref().unwrap()));
    assert_eq!(h.log,["owner_pointer","selector_null","selector_data"]);
}

#[test]
fn known_null_empty_signal_and_empty_blackboard_have_native_distinct_meanings(){
    for incoming in [None,Some(String::new())]{
        let mut o=options();o.signal_id=incoming;o.blackboard=None;
        let mut s=State::default();let mut h=H::default();
        let mut f=fields(json!(""),json!("alias"));f["_metadata"].as_object_mut().unwrap().remove("blackboardPrefix");
        s.do_set_data(None,o,&f,&mut h).unwrap(); // null board does not read prefix
        assert_eq!(s.owner,Some(None));assert_eq!(s.signal_id().unwrap().as_deref(),Some("alias"));assert!(s.blackboard.as_ref().unwrap().is_empty());
    }
    let mut o=options();o.signal_id=None;let mut s=State::default();
    s.do_set_data(Some(1),o,&fields(Value::Null,Value::Null),&mut H::default()).unwrap();
    assert_eq!(s.signal_id().unwrap(),None);assert!(State::default().signal_id().is_err());
}

#[test]
fn dependency_failures_keep_owner_board_and_options_in_original_write_order(){
    let old=Arc::new(vec![]);let mut s=State{blackboard:Some(old.clone()),..Default::default()};
    assert!(s.do_set_data(Some(5),options(),&fields(json!("p."),json!("")),&mut H::default()).is_err());
    assert_eq!(s.owner,Some(Some(5)));assert!(Arc::ptr_eq(s.blackboard.as_ref().unwrap(),&old));assert!(s.options.is_none());
    let mut s=State::default();let f=json!({"_metadata":{"blackboardPrefix":""}});
    assert!(s.do_set_data(Some(5),options(),&f,&mut H::default()).is_err());assert!(s.blackboard.is_some());assert!(s.options.is_none());
    let mut s=State::default();let mut h=H{selector:true,fail_selector:true,..Default::default()};
    assert!(s.do_set_data(Some(5),options(),&fields(json!(""),json!("")),&mut h).is_err());
    assert!(s.options.is_some());assert_eq!(s.signal_id().unwrap().as_deref(),Some("TakeOff"));
    let mut s=State::default();let mut h=H{selector_unknown:true,..Default::default()};
    assert!(s.do_set_data(Some(5),options(),&fields(json!(""),json!("")),&mut h).is_err());assert!(s.options.is_some());
}

#[test]
fn nonempty_prefix_is_a_real_dependency_before_signal_rewrite(){
    let mut s=State::default();let mut h=H{prefix:true,..Default::default()};
    s.do_set_data(Some(5),options(),&fields(json!("prefix."),json!("suffix")),&mut h).unwrap();
    assert_eq!(h.log,["owner_pointer","prefix","selector_null"]);assert_eq!(s.signal_id().unwrap().as_deref(),Some("TakeOff.suffix"));
}

fn battle(mask:u32)->crate::battle::Battle<crate::event::NullSink>{
    crate::battle::Battle::new_with(crate::c10e_tests::data().unwrap(),
        &crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_b-2","rogue_1"),crate::event::NullSink,false,
        crate::battle::BattleOpts{..Default::default()}).unwrap()
}
fn first_owner(b:&mut crate::battle::Battle<crate::event::NullSink>)->(u32,usize,usize){
    for _ in 0..2500{b.tick();for &u in &b.live_enemies{
        let t=b.world.enemy[u as usize].unwrap().template as usize;
        if let Some(i)=b.level.enemies[t].skills.iter().position(|s|matches!(s,crate::enemy_skill::EnemySkillImpl::ActiveBuffCooldown{native_spell:Some(_),..})){
            assert!(b.active_buff_options.is_empty());return(u,t,i);
        }
    }}panic!("authored owner must spawn");
}

#[test]
fn actual_options_produce_signal_and_audio_stops_at_the_next_world_position_dependency(){
    let mut b=battle(0);for _ in 0..36000{b.tick();if !b.active_buff_options.is_empty(){break;}}
    let (&(u,i),s)=b.active_buff_options.first_key_value().unwrap();assert!(s.completed);assert!(s.failure.is_none());
    assert_eq!(s.owner,Some(Some(u)));assert_eq!(s.signal_id().unwrap().as_deref(),Some("TakeOff"));
    let o=s.options.as_ref().unwrap();assert_eq!(o.family_group,2);assert_eq!(o.range_id,None);
    assert!(Arc::ptr_eq(s.blackboard.as_ref().unwrap(),o.blackboard.as_ref().unwrap()));
    let start=&b.active_buff_starts[&(u,i)];assert_eq!(start.audio_signal,Some(Some("TakeOff".into())));
    assert!(start.failure.as_ref().unwrap().contains("worldPosition"));assert_eq!(start.is_casting,Some(true));
    assert!(b.active_buff_waits.is_empty());assert!(b.active_buff_spell_states.is_empty());assert!(b.active_buff_casts.is_empty());
}

#[test]
fn missing_range_input_propagates_before_start_without_fabricating_zero(){
    let mut b=battle(0);let(u,t,i)=first_owner(&mut b);b.level.enemies[t].native_ability_range_radius=None;
    assert!(b.active_buff_start_waits(u,t,i).unwrap_err().contains("Single input missing"));
    let s=&b.active_buff_options[&(u,i)];assert!(!s.completed);assert!(s.options.is_none());
    assert!(b.active_buff_starts.is_empty());assert!(b.active_buff_waits.is_empty());
}

#[test]
fn selector_failure_retains_written_options_but_does_not_start_the_ability(){
    let mut b=battle(0);let(u,t,i)=first_owner(&mut b);
    let crate::enemy_skill::EnemySkillImpl::ActiveBuffCooldown{native_spell:Some(plan),..}=&mut b.level.enemies[t].skills[i] else{unreachable!()};
    let mut input=plan.input.clone();input.other_fields["_selector"]=json!({"$ref":"controlled-selector"});plan.input=Box::leak(Box::new(input));
    assert!(b.active_buff_start_waits(u,t,i).unwrap_err().contains("selector.SetData"));
    let s=&b.active_buff_options[&(u,i)];assert!(!s.completed);assert!(s.options.is_some());
    assert_eq!(b.active_buff_signal_id(u,i).unwrap().as_deref(),Some("TakeOff"));assert!(b.active_buff_starts.is_empty());
}

#[test]
fn options_rollback_preserves_prior_start_candidate_and_default_isolation(){
    let mut b=battle(32);for _ in 0..36000{b.tick();if !b.active_buff_starts.is_empty(){break;}}
    assert!(b.active_buff_options.is_empty());let start=b.active_buff_starts.first_key_value().unwrap().1;
    assert_eq!(start.audio_signal,None);assert!(start.failure.as_ref().unwrap().contains("Options.signalId"));
    let mut b=battle(49152|2);for _ in 0..2500{b.tick();}
    assert!(b.active_buff_options.is_empty());assert!(b.active_buff_starts.is_empty());
}
