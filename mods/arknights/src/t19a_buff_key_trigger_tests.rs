use crate::{buff::{BuffSpec, SourceKind}, fp::Fp, nodes::{Ev, Graph, Op, Role}};

const FIRST: &str = "enemy_pppham[normal_attack_finish]";
const SECOND: &str = "enemy_pppham[power_attack_finish]";

fn field() -> (crate::c10o_tests::B, u32) {
    let data = crate::c10o_tests::data().unwrap();
    let (b, owner) = crate::c10o_tests::field(data, crate::c10o_tests::top(data,"char_102_texas",0),1);
    (b, owner)
}

fn add(b: &mut crate::c10o_tests::B, owner: u32, key: &str, count: i32, actions: Vec<Op>) -> u32 {
    let mut spec = BuffSpec::simple(key, SourceKind::EnemyTalent, None, vec![]);
    spec.override_key.clear();
    spec.trigger_count = Ok(count);
    spec.graph = Some(std::sync::Arc::new(Graph { disable_on_status:Vec::new(),before_fall:Vec::new(),before_exit_unbalanced:Vec::new(),before_dead:Vec::new(), ability_finish:Vec::new(), ability_spell:Vec::new(), bound_strings:Vec::new(), before_disappear:Vec::new(),before_appear:Vec::new(),abnormal_dirty:Vec::new(),literal_anti:0, literal_durable:false,before_target_modifier:Vec::new(),ability_events_hosted:false,events: vec![(Ev::BuffTrigger,actions)],
        trigger: None, trigger_count: None, rt: vec![], rt_keys: vec![]}));
    let id = b.buffs.register(spec);
    b.add_buff(id,owner,Some(owner)).unwrap()
}

fn node(exclude: bool, exclude_all: bool, all: bool) -> Op {
    Op::TriggerBuffsByKeys {at: Role::Target, keys: vec![FIRST.into(),SECOND.into()],
        exclude,exclude_all,all,force:false}
}

#[test]
fn native_count_is_independent_of_timer_and_immediate_ignores_blackboard() {
    assert_eq!(crate::buff_key_trigger::bound_count(None,&|_|panic!("immediate must not read trig_cnt")),Ok(0));
    assert_eq!(crate::buff_key_trigger::bound_count(Some((1,3,0.0,false,0.0)),&|_|Some(2.9)),Ok(2));
    assert_eq!(crate::buff_key_trigger::bound_count(Some((2,3,0.0,false,0.0)),&|_|None),Ok(-1));
    assert_eq!(crate::buff_key_trigger::bound_count(Some((1,3,0.0,false,0.0)),&|_|Some(-2.9)),Ok(-2));
    assert!(crate::buff_key_trigger::bound_count(Some((1,3,0.0,false,0.0)),&|_|Some(f64::NAN)).is_err());
    assert_eq!(crate::buff_key_trigger::table_count(&serde_json::json!({"triggerLifeType":1,"triggerCnt":3,
        "blackboard":[{"key":"trig_cnt","value":-1.5}]})),Ok(-1));
    assert!(crate::buff_key_trigger::table_count(&serde_json::json!({"triggerLifeType":1,"triggerCnt":3})).is_err());
}

#[test]
fn count_zero_force_disabled_and_finished_keep_distinct_native_branches() {
    let (mut b, owner)=field();
    let id=add(&mut b,owner,FIRST,0,vec![]);
    assert_eq!(b.trigger_buff(id,false),Ok(false));
    assert_eq!(b.trigger_buff(id,true),Ok(true));
    assert_eq!(b.buffs.insts[id as usize].trigger_count,Some(0));
    b.buffs.insts[id as usize].enabled=false;
    assert_eq!(b.trigger_buff(id,true),Ok(false));
    b.buffs.insts[id as usize].enabled=true;b.buffs.insts[id as usize].finished=true;
    assert_eq!(b.trigger_buff(id,true),Ok(false));
}

#[test]
fn manual_trigger_does_not_reset_a_valid_or_invalid_periodic_timer() {
    let (mut b,owner)=field();
    let id=add(&mut b,owner,FIRST,3,vec![]);
    b.buff_triggers.insert(id,Fp::from_data(0.8));b.buff_trigger_counts.insert(id,3);
    assert_eq!(b.trigger_buff(id,false),Ok(true));
    assert_eq!(b.buff_triggers[&id],Fp::from_data(0.8));
    assert_eq!(b.buff_trigger_counts[&id],2);
    assert_eq!(b.buffs.insts[id as usize].trigger_count,Some(2));
    assert_eq!(b.trigger_buff(id,false),Ok(true));assert_eq!(b.trigger_buff(id,false),Ok(true));
    assert_eq!(b.buff_triggers[&id],Fp::from_data(0.8));assert_eq!(b.buff_trigger_counts[&id],0);
    b.node_trigger_tick_one(id);assert_eq!(b.buff_triggers[&id],Fp::from_data(0.8));
    assert_eq!(b.trigger_buff(id,false),Ok(false));
}

#[test]
fn first_success_continues_after_matching_but_untriggerable_instance() {
    let (mut b,owner)=field();
    let a=add(&mut b,owner,FIRST,0,vec![]);let c=add(&mut b,owner,SECOND,2,vec![]);
    let d=add(&mut b,owner,SECOND,4,vec![]);
    assert_eq!(b.trigger_buffs_by_keys(owner,&[FIRST.into(),SECOND.into()],None,false,false),Ok(true));
    assert_eq!(b.buffs.insts[a as usize].trigger_count,Some(0));
    assert_eq!(b.buffs.insts[c as usize].trigger_count,Some(1));
    assert_eq!(b.buffs.insts[d as usize].trigger_count,Some(4));
}

#[test]
fn all_attempts_every_instance_once_even_with_duplicate_keys() {
    let (mut b,owner)=field();
    let a=add(&mut b,owner,FIRST,2,vec![]);let c=add(&mut b,owner,SECOND,3,vec![]);
    assert_eq!(b.trigger_buffs_by_keys(owner,&[SECOND.into(),FIRST.into(),FIRST.into()],None,false,true),Ok(true));
    assert_eq!(b.buffs.insts[a as usize].trigger_count,Some(1));
    assert_eq!(b.buffs.insts[c as usize].trigger_count,Some(2));
}

#[test]
fn all_exclusion_flag_combinations_follow_execute_not_boolean_collapse() {
    for exclude in [false,true] {for exclude_all in [false,true] {for all in [false,true] {
        let (mut b,owner)=field();let a=add(&mut b,owner,FIRST,4,vec![]);let c=add(&mut b,owner,SECOND,4,vec![]);
        let cx=crate::systems::nodes::Ctx{target:Some(owner),buff:Some(a),..Default::default()};
        assert!(b.run_list(&cx,&[node(exclude,exclude_all,all)]));
        let omit=exclude || all && exclude_all;
        assert_eq!(b.buffs.insts[a as usize].trigger_count,Some(if omit {4}else{3}));
        assert_eq!(b.buffs.insts[c as usize].trigger_count,Some(if omit || all {3}else{4}));
    }}}
}

#[test]
fn runtime_action_failure_is_not_false_then_next_buff_fallback() {
    let (mut b,owner)=field();
    // MAIN_TARGET has no live projectile snapshot in this real buff context.
    let a=add(&mut b,owner,FIRST,2,vec![Op::CheckContainsBuff {at:Role::MainTarget,keys:vec![FIRST.into()],all:false,source:None}]);
    let c=add(&mut b,owner,SECOND,3,vec![]);
    assert!(b.trigger_buffs_by_keys(owner,&[FIRST.into(),SECOND.into()],None,false,true).is_err());
    assert_eq!(b.buffs.insts[a as usize].trigger_count,Some(2));
    assert_eq!(b.buffs.insts[c as usize].trigger_count,Some(3));
}

#[test]
fn nested_trigger_observes_pre_decrement_and_rereads_count_after_callback() {
    let (mut b,owner)=field();
    // The first buff triggers only other matching instances. Its own count
    // changes after the inner graph has consumed the second buff's count.
    let a=add(&mut b,owner,FIRST,2,vec![node(true,false,true)]);
    let c=add(&mut b,owner,SECOND,2,vec![]);
    assert_eq!(b.trigger_buff(a,false),Ok(true));
    assert_eq!(b.buffs.insts[a as usize].trigger_count,Some(1));
    assert_eq!(b.buffs.insts[c as usize].trigger_count,Some(1));
    assert!(b.buffs.insts[a as usize].triggerable);
}

#[test]
fn missing_audio_source_stops_before_any_graph_or_later_instance() {
    let (mut b,owner)=field();
    let a=add(&mut b,owner,"unknown source audio",2,vec![Op::FinishBuffsById {at:Role::BuffOwner,key:SECOND.into(),dec:None}]);
    let c=add(&mut b,owner,SECOND,2,vec![]);
    assert!(b.trigger_buffs_by_keys(owner,&["unknown source audio".into(),SECOND.into()],None,false,true).unwrap_err().contains("audio source"));
    assert!(!b.buffs.insts[c as usize].finished);
    assert_eq!(b.buffs.insts[a as usize].trigger_count,Some(2));
    assert_eq!(b.buffs.insts[c as usize].trigger_count,Some(2));
}

#[test]
fn absent_graph_requires_original_empty_event_proof_instead_of_successful_noop() {
    let (mut b,owner)=field();
    let id=add(&mut b,owner,FIRST,2,vec![]);
    let spec=b.buffs.insts[id as usize].spec as usize;
    b.buffs.specs[spec].graph=None;
    assert!(b.trigger_buff(id,false).unwrap_err().contains("empty-action source proof"));
    assert_eq!(b.buffs.insts[id as usize].trigger_count,Some(2));
    // Explicit source-defined empty event (fixture input), not an absent Host.
    b.buffs.specs[spec].trigger_actions_known_empty=true;
    assert_eq!(b.trigger_buff(id,false),Ok(true));
    assert_eq!(b.buffs.insts[id as usize].trigger_count,Some(1));
    assert!(!crate::buff_key_trigger::trigger_actions_empty("missing source template"));
    assert!(crate::buff_key_trigger::trigger_actions_empty(FIRST));
}

#[test]
fn node_parser_rejects_lost_flags_and_malformed_keys_without_dropping_them() {
    let make=|node:serde_json::Value|serde_json::json!({"eventToActions":{"ON_BUFF_START":[node]}});
    let node=serde_json::json!({"$type":"Torappu.Battle.Action.Nodes+TriggerBuffsByKeys, Assembly-CSharp",
        "_targetType":"TARGET","_buffKeys":[FIRST],"_excludeThisBuff":false,"_excludeInTriggerAll":false,"_forceTrigger":false,"_triggerAllBuffs":true});
    assert!(crate::nodes::compile("probe",&make(node.clone()),&|_|None,&|_|None).is_ok());
    let mut bad=node.clone();bad["_buffKeys"]=serde_json::json!([FIRST,12]);
    assert!(crate::nodes::compile("probe",&make(bad),&|_|None,&|_|None).is_err());
    let mut bad=node;bad.as_object_mut().unwrap().remove("_excludeThisBuff");
    assert!(crate::nodes::compile("probe",&make(bad),&|_|None,&|_|None).is_err());
}

#[test]
fn actual_selected_child_refusal_cannot_continue_damage_or_later_finish_buffs() {
    for event in [2,4,5] {
        let (mut b,target,owner)=crate::t18a_selectable_group_tests::field("enemy_10190_pppham");
        let u=owner as usize;
        let template=b.world.enemy[u].unwrap().template as usize;
        let ability=b.level.enemies[template].comp.abilities.iter().position(|a|
            a.path.ends_with("/NormalAttack") && matches!(a.kind,crate::component::CKind::CastBuff {..})).unwrap();
        let crate::component::CKind::CastBuff {event:slot_event,..}=&mut b.level.enemies[template].comp.abilities[ability].kind else {unreachable!()};
        // Controlled event parameter: exercise the same real authored finish
        // graph at cast start, before hit, and after hit. No asset is changed.
        *slot_event=event;
        let mut unresolved=BuffSpec::simple("enemy_pppham[power_attack_trigger]",SourceKind::EnemyTalent,None,vec![]);
        unresolved.trigger_count=Err("fixture: native count Host unavailable".into());
        let spec=b.buffs.register(unresolved);b.add_buff(spec,owner,Some(owner)).unwrap();
        let later=b.buffs.register(BuffSpec::simple("later_finish_must_not_run",SourceKind::EnemyTalent,None,vec![]));
        b.comp_specs[template][ability].main.push(later);
        b.sink.out.clear();let hp=b.world.hp[target as usize];let escape=b.world.esm[u].escape_end;
        b.enemy_fsm_update(owner); b.phase_native_coroutines();
        for _ in 0..200 {if b.world.esm[u].casting==0 {break;} b.enemy_fsm_update(owner); b.phase_native_coroutines();}
        let events=crate::c10o_tests::events(&b);let text=serde_json::to_string(&events).unwrap();
        assert!(text.contains("native count Host unavailable"),"event{event}: {text}");
        assert!(!text.contains("later_finish_must_not_run"),"a refused action cannot be a skipped buff");
        if event!=5 {assert_eq!(b.world.hp[target as usize],hp,"event{event}: no damage after rejection");}
        else {assert!(b.world.hp[target as usize]<hp,"source OnEvent5 follows its already executed spell");}
        assert_eq!(b.world.esm[u].casting,0);
        assert!(b.world.esm[u].pending.is_none());
        assert!(b.world.esm[u].groups[1].current.is_none());
        assert_eq!(b.world.esm[u].escape_end,escape,"a failed Host must not publish a native finish deadline");
    }
}
