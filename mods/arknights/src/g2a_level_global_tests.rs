//! Full Battle, ordinary GlobalBuff asset -> Unit registration -> Buff timer.
use crate::battle::{Battle,BattleOpts};
use crate::buff::SourceKind;
use crate::event::NullSink;
use crate::fp::Fp;
use serde_json::{Value,json};

fn row(damage:f64)->Value {
    json!({"prefabKey":"periodic_damage","blackboard":[
        {"key":"damage","value":damage,"valueStr":null},
        {"key":"interval","value":0.5,"valueStr":null}],
        "overrideCameraEffect":null,"passProfessionMaskFlag":false,
        "professionMask":0,"playerSideMask":0,"useExtraData":false,
        "extraRuntimeData":null,"source":null})
}

fn battle(_mask:u32,damage:f64)->Battle<NullSink> {
    let data=crate::c10e_tests::data().expect("gamedata for native global production test");
    let mut b=Battle::new_with(data,&crate::c13_tests::basic(),NullSink,false,
        BattleOpts {..Default::default()}).unwrap();
    assert!(b.level_global_specs.is_empty(),"base fixture carries no level globals");
    b.level.global_buffs=vec![row(damage)];
    // Before any Unit birth, exactly like the normal constructor call.
    b.register_level_globals();
    b
}

fn first_operator(b:&mut Battle<NullSink>)->u32 {
    loop {
        b.tick();
        if let Some(uid)=b.live_ops.first() {return *uid;}
        assert!(b.frame<100,"the original deploy script must execute");
    }
}

#[test]
fn level_global_current_asset_installs_on_real_deploy_with_native_timer_and_source() {
    let mut b=battle(0,7.0);
    assert_eq!(b.level_global_specs.len(),1);
    let uid=first_operator(&mut b);
    let matching:Vec<_>=b.buffs.insts.iter().filter(|i|i.owner==uid &&
        b.buffs.specs[i.spec as usize].source_kind==SourceKind::LevelGlobal).collect();
    assert_eq!(matching.len(),1,"registration must call the real global producer");
    assert_eq!(matching[0].source,None);
    let spec=&b.buffs.specs[matching[0].spec as usize];
    assert_eq!(spec.key,"[g]poison");
    assert_eq!(spec.graph.as_ref().expect("NoSourceDamage actual graph").trigger,
        Some((Fp::from_data(0.5),Fp::from_data(0.5))));
    assert!(spec.life.is_none());
    let before=b.world.hp[uid as usize];
    // The initial route cannot reach the blocker in this short window.
    // This exercises actual periodic dispatch, not an isolated evaluator.
    for _ in 0..60 {b.tick();}
    assert!(b.world.hp[uid as usize]<before,"global NoSourceDamage must really run");
}

#[test]
fn level_global_damage_uses_each_creators_original_blackboard() {
    let mut low=battle(0,5.0);
    let mut high=battle(0,17.0);
    let a=first_operator(&mut low);
    let z=first_operator(&mut high);
    assert_eq!(a,z);
    for _ in 0..60 {low.tick();high.tick();}
    assert!(high.world.hp[z as usize]<low.world.hp[a as usize]);
    assert_eq!(low.level_global_specs[0].target.side_mask,1);
    for &enemy in &low.live_enemies {
        assert!(!low.buffs.insts.iter().any(|i|i.owner==enemy &&
            low.buffs.specs[i.spec as usize].source_kind==SourceKind::LevelGlobal));
    }
}

#[test]
fn level_global_invalid_input_never_installs_effects() {
    let mut b=battle(0,13.0);
    b.level_global_specs.clear();
    b.level.global_buffs[0]["useExtraData"]=json!(true);
    b.register_level_globals();
    assert!(b.level_global_specs.is_empty());
    let uid=first_operator(&mut b);
    for _ in 0..60 {b.tick();}
    assert!(!b.buffs.insts.iter().any(|i|i.owner==uid &&
        b.buffs.specs[i.spec as usize].source_kind==SourceKind::LevelGlobal));

}

#[test]
fn level_global_extra_data_refuses_and_advanced_options_install() {
    let mut b=battle(0,5.0);
    let count=b.level_global_specs.len();
    b.level.global_buffs[0]["source"]=json!({"unsupported":true});
    b.register_level_globals();
    assert_eq!(b.level_global_specs.len(),count,"a source callback cannot be silently dropped");
    b.level.global_buffs[0]=row(5.0);
    b.level.global_buffs[0]["useExtraData"]=json!(true);
    b.register_level_globals();
    assert_eq!(b.level_global_specs.len(),count);
    b.level.global_buffs[0]=row(5.0);
    b.level.global_buffs[0]["prefabKey"]=json!("rogue_4_parasitic_buff");
    b.level.global_buffs[0]["blackboard"].as_array_mut().unwrap().push(json!({"key":"enemy_key","value":0,"valueStr":"enemy_2065_skzjs"}));
    b.register_level_globals();
    assert_eq!(b.level_global_specs.len(),count+1,"actual advanced asset uses shared validation: {:?}",b.refused);
}

#[test]
fn player_side_categories_keep_native_zero_and_special_boundaries() {
    use crate::level_globals::player_side_belongs;
    assert!(player_side_belongs(-1,0));
    assert!(player_side_belongs(0,255));
    assert!(!player_side_belongs(-1,255));
    assert!(!player_side_belongs(3,8));
    assert!(!player_side_belongs(1,255));
    assert!(player_side_belongs(1,2));
    assert!(!player_side_belongs(1,1));
}
