use crate::active_buff_lifetime::{self as native, Input, INFINITY_TIME};
use crate::battle::{ Battle, BattleOpts};
use crate::enemy_skill::EnemySkillImpl;
use crate::event::NullSink;
use crate::fp::Fp;
use serde_json::{json, Value};

fn buff(kind: u8, duration: f64) -> Value {
    json!({"buffKey":"probe","lifeTimeType":kind,"lifeTime":duration,
        "durationKey":"", "stripBlackboardParamsWithBuffKey":0,"blackboard":[],"loadFromDB":0})
}
fn input(buffs: Value) -> Input {
    let mut input = native::find("enemies", "enemy_2004_balloon", "enemy_2004_balloon/Skill/TakeOff").unwrap().clone();
    input.buffs = buffs;
    input.flags.enable_update = false;
    input.flags.ignore_infinite = false;
    input
}
fn b(pairs: Value) -> Vec<native::Pair> { native::board(&pairs).unwrap() }
fn duration(data: &Value, pairs: Value) -> Result<Fp, String> { native::fetch_duration(data, &b(pairs), None) }

#[test]
fn raw_catalog_preserves_all_original_flags_and_arrays() {
    let c = native::catalog(); assert_eq!(c.records.len(), 1142);
    for (source, n) in [("enemies",307),("operators",34),("skills",774),("tokens",9),("traps",18)] {
        assert_eq!(c.records.iter().filter(|r| r.source==source).count(),n);
    }

    assert_eq!(c.records.iter().filter(|r|r.flags.ignore_infinite).count(),16);
    assert_eq!(c.records.iter().filter(|r|r.flags.update_on_spell).count(),7);
    assert!(c.records.iter().all(|r|r.flags.enabled && r.buffs.is_array()));

    let original = native::find("enemies","enemy_2004_balloon","enemy_2004_balloon/Skill/TakeOff").unwrap();

    assert_eq!(original.buffs[0]["lifeTimeType"],0);
    assert!(native::find("enemies","enemy_2004_balloon","TakeOff").is_err());
    let mut raw = serde_json::to_value(&original.buffs).unwrap();
    raw[0].as_object_mut().unwrap().remove("lifeTimeType");
    assert!(native::set_lifetime(&input(raw),Some(&json!([]))).is_err());
}

#[test]
fn native_lifetime_uses_both_flags_and_all_original_duration_entries() {
    let board=json!([{"key":"duration","value":7.0}]);
    let mut i=input(json!([buff(0,99.0),buff(1,3.0)]));
    // Both buff duration and base duration use the key, but an immediate buff
    // alone never makes a disabled base flag read duration as the ability life.
    assert_eq!(native::set_lifetime(&i,Some(&board)).unwrap(),Fp::from_int(7));
    i.buffs=json!([buff(0,99.0)]);
    assert_eq!(native::set_lifetime(&i,Some(&board)).unwrap(),Fp::ZERO);
    i.flags.enable_update=true;
    assert_eq!(native::set_lifetime(&i,Some(&board)).unwrap(),Fp::from_int(7));
    let mut longest=buff(1,12.0);longest["durationKey"]=json!("custom");
    i.buffs=json!([buff(0,99.0),longest]);
    assert_eq!(native::set_lifetime(&i,Some(&board)).unwrap(),Fp::from_int(12));
    // A native null array throws, whereas an empty array retains the base.
    i.buffs=Value::Null;assert!(native::set_lifetime(&i,Some(&board)).is_err());
    i.buffs=json!([]);assert_eq!(native::set_lifetime(&i,Some(&board)).unwrap(),Fp::from_int(7));
    i.flags.enable_update=false;assert_eq!(native::set_lifetime(&i,None).unwrap(),Fp::ZERO);
}

#[test]
fn infinity_uses_native_finite_constant_epsilon_and_early_return() {
    let empty=json!([]);
    let mut i=input(json!([buff(2,0.0),null]));
    assert_eq!(native::set_lifetime(&i,Some(&empty)).unwrap(),INFINITY_TIME);
    assert_eq!(INFINITY_TIME,Fp::from_int(180_000));
    i.flags.ignore_infinite=true;
    assert!(native::set_lifetime(&i,Some(&empty)).is_err(),"ignored infinity continues to the malformed next element");
    i.buffs=json!([buff(2,0.0),buff(1,5.0)]);
    assert_eq!(native::set_lifetime(&i,Some(&empty)).unwrap(),Fp::from_int(5));
    i.flags.ignore_infinite=false;i.buffs=json!([buff(1,-1.000005)]);
    assert_eq!(native::set_lifetime(&i,Some(&empty)).unwrap(),INFINITY_TIME);
    i.buffs=json!([buff(1,-1.0001)]);
    assert_eq!(native::set_lifetime(&i,Some(&empty)).unwrap(),Fp::ZERO);
}

#[test]
fn negative_base_is_not_clamped_and_unknown_board_is_not_zero() {
    let mut i=input(json!([]));i.flags.enable_update=true;
    assert_eq!(native::set_lifetime(&i,Some(&json!([{"key":"duration","value":-3.0}]))).unwrap(),Fp::from_int(-3));
    assert!(native::set_lifetime(&i,None).is_err());
    i.flags.enable_update=false;i.buffs=json!([buff(0,0.0)]);
    assert!(native::set_lifetime(&i,None).is_err(),"FetchDuration still calls the blackboard dependency before selecting immediate0");
}

#[test]
fn fetch_duration_preserves_own_pair_override_strings_and_duplicate_order() {
    let mut data=buff(1,8.0);
    data["blackboard"]=json!([{"key":"duration","value":3.0,"valueStr":"string"}]);
    assert_eq!(duration(&data,json!([{"key":"duration","value":7.0}])).unwrap(),Fp::from_int(8),"whole string pair shadows numeric creator value");
    data["blackboard"]=json!([{"key":"duration","value":3.0},{"key":"duration","value":4.0}]);
    assert_eq!(duration(&data,json!([])).unwrap(),Fp::from_int(3),"empty destination AddRange preserves both; lookup returns first");
    assert_eq!(duration(&data,json!([{"key":"other","value":2.0}])).unwrap(),Fp::from_int(4),"nonempty destination assigns in source order");
    data["blackboard"]=json!([{"key":"duration","value":3.0,"valueStr":"s"},{"key":"duration","value":4.0}]);
    assert_eq!(duration(&data,json!([])).unwrap(),Fp::from_int(4),"string entry is skipped during lookup");
}

#[test]
fn prefix_filter_has_native_unprefixed_fallback_and_nullable_second_board() {
    let mut data=buff(1,9.0);data["stripBlackboardParamsWithBuffKey"]=json!(1);
    let first=b(json!([{"key":"duration","value":7.0}]));
    assert_eq!(native::fetch_duration(&data,&first,None).unwrap(),Fp::from_int(7));
    assert_eq!(native::fetch_duration(&data,&first,Some(&[])).unwrap(),Fp::ZERO,
        "nonnull empty second board TryGetFP overwrites out=0 although first succeeded");
    let second=b(json!([{"key":"duration","value":6.0}]));
    assert_eq!(native::fetch_duration(&data,&first,Some(&second)).unwrap(),Fp::from_int(6));
    let prefixed=b(json!([{"key":"probe.duration","value":4.0,"valueStr":"s"},{"key":"duration","value":7.0}]));
    assert_eq!(native::fetch_duration(&data,&prefixed,None).unwrap(),Fp::from_int(4),"AssignByPrefix copies the float member");
    data["blackboard"]=json!([{"key":"duration","value":1.0,"valueStr":"s"}]);
    assert_eq!(native::fetch_duration(&data,&first,None).unwrap(),Fp::from_int(9),"ContainsKey string suppresses unprefixed fallback");
}

#[test]
fn fetch_duration_does_not_resolve_database_or_use_bound_buff_lifetime() {
    let mut data=buff(0,123.0);data["loadFromDB"]=json!(1);data["buffKey"]=json!("absent_database_row");
    assert_eq!(duration(&data,json!([])).unwrap(),Fp::ZERO);
    data["lifeTimeType"]=json!(2);assert_eq!(duration(&data,json!([])).unwrap(),-Fp::ONE);
    data["lifeTimeType"]=json!(3);assert_eq!(duration(&data,json!([])).unwrap(),Fp::from_int(123),"selector's native other-byte branch");
    data["lifeTimeType"]=json!(256);assert!(duration(&data,json!([])).is_err());
    data["lifeTimeType"]=json!(0);data.as_object_mut().unwrap().remove("lifeTime");
    assert!(duration(&data,json!([])).is_err(),"duration fetch precedes selecting immediate0");
}

#[test]
fn current_culture_gaps_and_bad_original_fields_are_explicit() {
    let mut data=buff(1,9.0);data["durationKey"]=json!("id");
    assert!(duration(&data,json!([{"key":"ID","value":5.0}])).is_err());
    assert!(duration(&data,json!([{"key":"é","value":5.0}])).is_err());
    assert!(native::board(&json!([{"key":"duration"}])).is_err());
    data["durationKey"]=json!(null);data["buffKey"]=json!(null);
    assert_eq!(duration(&data,json!([])).unwrap(),Fp::from_int(9));
}

fn battle(_unused_config: u32) -> Battle<NullSink> {
    Battle::new_with(crate::c10e_tests::data().unwrap(),
        &crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_b-2","rogue_1"),NullSink,false,

        BattleOpts {   ..Default::default() }).unwrap()
}

#[test]
fn real_enemy_skill_binding_and_runtime_use_the_native_lifetime() {
    let mut b=battle(0);
    let t=b.level.enemies.iter().position(|e|e.prefab=="enemy_2004_balloon").unwrap();
    assert!(b.level.enemies[t].skills.iter().any(|s| matches!(s,EnemySkillImpl::ActiveBuffCooldown{life:Some(v),..} if *v==Fp::ZERO)));
    // The restored leaf writes the actual ability timer and preserves the
    // outer-cast refusal; it no longer schedules an invented Stop deadline.
    let mut saw=false;
    for _ in 0..36000 {
        b.tick();
        if let Some((_,state))=b.active_buff_spell_states.iter().find(|((u,_),_)|
            b.world.enemy[*u as usize].is_some_and(|e|e.template as usize==t)) {
            assert_eq!(state.lifetime,Fp::ZERO);
            assert_eq!(state.timer.unwrap().period,Fp::ZERO);saw=true;break;
        }
    }
    assert!(saw,"authored TakeOff reached the real active-buff producer");
    assert!(b.active_buff_casts.is_empty());
    assert!(b.refused.iter().any(|(_,s)|s.contains("native cast continuation")));
    let old=battle(0);
    assert!(old.level.enemies.iter().find(|e|e.prefab=="enemy_2004_balloon").unwrap().skills.iter()
        .any(|s|matches!(s,EnemySkillImpl::ActiveBuffCooldown{life:Some(v),..} if *v==Fp::from_int(7))));
}
