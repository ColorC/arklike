//! Real native common-ability asset in an actual Battle; callback probes are
//! test instrumentation, not a proposed production substitute for BuffContainer.
use crate::battle::{Battle, BattleOpts};
use crate::common_ability::{self, Behaviour, Phase, NativeCoroutineTarget};
use crate::component::CKind;
use crate::event::NullSink;
use crate::fp::Fp;
use crate::world::Uid;

const STAGE: &str = "Obt/Roguelike/RO3/level_rogue3_2-4";
const PATH: &str = "enemy_1315_wdyjd/CommonAbilities/SwitchMode";
const DURING: &str = "enemy_mainline12[switchModeAbnormals]";

#[test]
fn matching_mode_talent_with_no_attack_keys_keeps_its_own_passive() {
    let data=crate::c10e_tests::data().unwrap();let snap=crate::c13_tests::level_snap(STAGE,"rogue_3");
    let b=Battle::new_with(data,&snap,NullSink,false,BattleOpts::default()).unwrap();
    let t=b.level.enemies.iter().find(|t|t.prefab=="enemy_1315_wdyjd").unwrap();
    let wanted="enemy_1315_wdyjd/Modes/EnemyMode/Body/Talents/moveSpeed";
    assert!(t.comp.abilities.iter().any(|a|a.path==wanted&&matches!(a.kind,CKind::Passive{..})),"{:?}",t.comp.refused);
    let original=crate::prefab::get().enemy(&t.prefab).unwrap();
    let mut changed=t.clone();changed.talent_bb.push(("movespeed.attack@attack_speed".into(),1.0,None));
    let mut denied=crate::component::CompPlan::default();
    crate::component::compile_prefab(Some(&changed),&changed.talent_bb,original,&|_|false,&mut denied,false);
    assert!(denied.refused.iter().any(|r|r.starts_with(wanted)&&r.contains("_attackBlackboardModeIndex 1")),"nonempty attack projection stays refused");
    let mut transformed=original.clone();
    transformed.comps.iter_mut().find(|c|c.path==wanted&&c.class=="Talent").unwrap().opts.insert("_applyBlackboardBySkill".into(),serde_json::json!(1));
    let mut transformed_plan=crate::component::CompPlan::default();
    crate::component::compile_prefab(Some(t),&t.talent_bb,&transformed,&|_|false,&mut transformed_plan,false);
    assert!(transformed_plan.refused.iter().any(|r|r.starts_with(wanted)&&r.contains("_attackBlackboardModeIndex 1")),"unknown board producer is not an empty projection proof");
    }

#[test]
fn civilian_recursive_templates_compile_in_the_default_battle() {
    let data = crate::c10e_tests::data().unwrap();
    let snap = crate::c13_tests::level_snap(STAGE,"rogue_3");
    let b = Battle::new_with(data,&snap,NullSink,false,BattleOpts {
         ..Default::default()
    }).unwrap();
    let t = b.level.enemies.iter().find(|t|t.prefab == "enemy_1313_wdfmr").unwrap();

    assert!(!t.comp.refused.iter().any(|r|r.contains("civilian contract validation disabled")),"{:?}",t.comp.refused);
    assert!(t.comp.abilities.iter().any(|a|a.path.ends_with("/Talents/civilianTalent")
        && matches!(a.kind,CKind::Passive {..})),"{:?}",t.comp.refused);
}

thread_local! {
    static FINISHES: std::cell::RefCell<Vec<(u8,usize)>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn observer(b: &mut Battle<NullSink>, owner: Uid, _ability: usize, reason: u8) -> Result<(), String> {
    assert!(!b.buffs.pending_finishes.keys().any(|&id| b.buffs.insts[id as usize].owner == owner),
        "native zero-subscriber owner callback must perform _CheckFinishedBuffs before this observer");
    let live = b.buffs.by_owner[owner as usize].iter().filter(|&&id| {
        let i = &b.buffs.insts[id as usize];
        !i.finished && b.buffs.specs[i.spec as usize].key == DURING
    }).count();
    FINISHES.with(|f| f.borrow_mut().push((reason,live)));
    Ok(())
}

// Exercise the ordinary lifecycle, including its current Context dependency refusal.
fn fixture() -> (Battle<NullSink>, Uid, usize) {
    let d = crate::c10e_tests::data().expect("source gamedata");
    let snap = crate::c13_tests::level_snap(STAGE,"rogue_3");
    let mut b = Battle::new_with(d,&snap,NullSink,false,BattleOpts {
        // Controlled engine input for source clock branches; not an observed global default.

        // This older Common regression predates the native Emitter dispatch Host.

          ..Default::default()
    }).unwrap();
    let mut uid = None;
    for _ in 0..36000 {
        b.tick();
        uid = b.live_enemies.iter().copied().find(|&e| b.world.enemy[e as usize]
            .is_some_and(|c| b.level.enemies[c.template as usize].prefab == "enemy_1315_wdyjd"));
        if uid.is_some() { break; }
    }
    let uid = uid.expect("authored stage spawns wdyjd");
    let t = b.world.enemy[uid as usize].unwrap().template as usize;
    let i = b.level.enemies[t].comp.abilities.iter().position(|a| a.path == PATH
        && matches!(a.kind,CKind::CommonAnimated { .. }))
        .unwrap_or_else(|| panic!("real CommonAbilities plan compiled: {:?}", b.level.enemies[t].comp.refused));
    b.common_finish_observer = Some(observer);
    FINISHES.with(|f| f.borrow_mut().clear());
    (b,uid,i)
}

#[test]
fn native_wait_uses_ties_even_counts_and_never_zero_yields() {
    assert_eq!(common_ability::wait_frames(Fp::ZERO,0.25).unwrap(),1);
    assert_eq!(common_ability::wait_frames(Fp::from_data(0.625),0.25).unwrap(),2);
    assert_eq!(common_ability::wait_frames(Fp::from_data(0.875),0.25).unwrap(),4);
    assert_eq!(common_ability::wait_frames(Fp::from_int(-1),0.25).unwrap(),1);
    assert!(common_ability::wait_frames(Fp::ONE,0.0).is_err());
}

#[test]
fn original_common_asset_restores_during_buffs_and_single_precision_clip() {
    let p = common_ability::compile(PATH,&|_|None).expect("full native common asset");
    assert!(p.behaviours.iter().any(|b|matches!(b,Behaviour::During{..})));
    assert!(p.buffs.iter().any(|b| b.key == DURING));
    let (dur,pre) = p.times(Fp::ZERO,Fp::ONE,Fp::ONE).unwrap();
    assert_eq!(dur,Fp::from_data(0.1f32 as f64));
    assert_ne!(dur,Fp::from_ratio(1,10),"native scale is Single, not Q32 ratio");
    assert_eq!(pre,Fp::ZERO);
}

#[test]
fn unknown_buff_contract_refuses_before_mutating() {
    let (mut b,e,i) = fixture();
    let before = b.native_coroutines.len();
    let unknown = b.buffs.register(crate::buff::BuffSpec::simple("unknown_native_template_fixture",
        crate::buff::SourceKind::EnemyTalent,None,vec![]));
    b.add_buff(unknown,e,Some(e)).unwrap();
    assert!(b.common_cast_direct(e,i).unwrap_err().contains("unknown/subscribed"));
    assert!(b.common_casts.is_empty());
    assert_eq!(b.native_coroutines.len(),before);
}

#[test]
fn clear_uses_held_uid_not_every_instance_of_the_same_key() {
    let (mut b,e,i) = fixture();
    let why=b.common_cast_direct(e,i).unwrap_err();
    assert!(why.contains("Context shared writer-scope Host missing"),"{why}");
    let c = b.common_casts.last().unwrap();
    let held = *c.held.iter().flatten().next().unwrap();
    let mut foreign = b.buffs.specs[b.buffs.insts[held as usize].spec as usize].clone();
    foreign.override_key.clear(); // authored disableOverride equivalent: distinct instance.
    let spec = b.buffs.register(foreign);
    let other = b.add_buff(spec,e,Some(e)).unwrap();
    assert_ne!(other,held);
    assert!(!b.common_finish_cast(e,i,1),"the ordinary event dispatcher still propagates the missing Context Host");
    assert!(b.buffs.insts[held as usize].finished);
    assert!(!b.buffs.insts[other as usize].finished,"same-key non-held instance survives");
    assert_eq!(FINISHES.with(|f|f.borrow()[0]),(1,1));
}

#[test]
fn every_native_finish_reason_clears_the_during_buff() {
    for reason in 0..=4 {
        let (mut b,e,i) = fixture();
        let why=b.common_cast_direct(e,i).unwrap_err();
    assert!(why.contains("Context shared writer-scope Host missing"),"{why}");
        b.common_finish_cast(e,i,reason);
        assert!(b.common_casts.last().unwrap().held.iter().all(Vec::is_empty));
        assert_eq!(FINISHES.with(|f|f.borrow()[0]),(reason,0));
    }
}

#[test]
fn original_empty_leaf_ignores_palsy_even_when_serialized_flag_is_false() {
    let (mut b,e,i) = fixture();
    let why=b.common_cast_direct(e,i).unwrap_err();
    assert!(why.contains("Context shared writer-scope Host missing"),"{why}");
    b.common_owner_palsy(e);
    let c = b.common_casts.last().unwrap();
    assert!(c.live,"EmptyAnimatedAbility current81 override returns true");
    assert!(!c.held.iter().flatten().collect::<Vec<_>>().is_empty());
    assert!(FINISHES.with(|f|f.borrow().is_empty()));
}

#[test]
fn empty_subscription_proof_comes_from_full_original_event_lists() {
    use serde_json::json;
    assert!(common_ability::original_has_no_ability_events(&json!({"eventToActions":{}})));
    assert!(common_ability::original_has_no_ability_events(&json!({"eventToActions":{"ON_ABILITY_FINISH":[]}})));
    assert!(!common_ability::original_has_no_ability_events(&json!({"eventToActions":{"ON_ABILITY_FINISH":[{"$type":"SomeAction"}]}})));
    assert!(!common_ability::original_has_no_ability_events(&json!({"eventToActions":{"UNKNOWN_NATIVE_EVENT":[{"$type":"PlayAudio"}]}})));
    assert!(!common_ability::original_has_no_ability_events(&json!({"kinds":[]})),"missing full body is not proof");
}

#[test]
fn a_new_unknown_subscription_during_cast_prevents_default_success() {
    let (mut b,e,i) = fixture();
    let why=b.common_cast_direct(e,i).unwrap_err();
    assert!(why.contains("Context shared writer-scope Host missing"),"{why}");
    let unknown = b.buffs.register(crate::buff::BuffSpec::simple("late_unknown_native_template_fixture",
        crate::buff::SourceKind::EnemyTalent,None,vec![]));
    b.add_buff(unknown,e,Some(e)).unwrap();
    assert!(!b.common_finish_cast(e,i,0));
    assert!(FINISHES.with(|f|f.borrow().is_empty()));
    assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode,0,"unknown owner event stops before end-event SwitchMode");
}
