//! production Battle regressions for already-correct Aura/GoldTrap branches.

use crate::attributes::Attr;
use crate::battle::{ Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::component::{CKind, CompPlan};
use crate::event::NullSink;
use crate::fp::Fp;
use serde_json::json;

fn aura_plan(class: &str, self_option: i64, side: i64) -> CompPlan {
    let comp = |class: &str, kind: &str, opts: serde_json::Value| crate::prefab::Comp {
        path: "u/Talents/1".into(), kind: kind.into(), class: class.into(),
        opts: serde_json::from_value(opts).unwrap(), ..Default::default()
    };
    let mut aura = comp(class, "ability", json!({"_selfOption":self_option,
        "_targetValidator":{"$ref":"u/Talents/1#TargetValidator"},
        "_removeBuffWhenAbilityDetached":1}));
    if class == "AuraAbility" {
        aura.opts.insert("_removeBuffWhenTargetLeave".into(), json!(1));
    }
    aura.buffs.insert("_buffs".into(), vec![serde_json::from_value(json!({
        "key":"g3f_existing_aura", "life_type":2, "override_on_event_priority":false, "on_event_priority":"DEFAULT",
        "mods":[[1,0,10.0,false]], "template":"empty"
    })).unwrap()]);
    let talent = comp("Talent", "talent", json!({"_attackBlackboardModeIndex":-1,"_defaultModeIndex":-1}));
    let validator = comp("TargetValidator", "validator", json!({
        "_targetOptions":{"targetSide":side,"targetMotion":3,"targetCategory":1}
    }));
    let mut parts = vec![talent, aura, validator];
    if class == "AuraAbility" {
        parts.push(comp("GlobalRange", "range", json!({})));
    }
    let prefab = crate::prefab::EnemyPrefab { comps:parts, ..Default::default() };
    let mut plan = CompPlan::default();
    crate::component::compile_prefab(None, &[], &prefab, &|_| false, &mut plan, true);
    assert!(plan.refused.is_empty(), "{:?}", plan.refused);
    assert_eq!(plan.abilities.len(), 1);
    assert!(matches!(plan.abilities[0].kind, CKind::Aura { .. }));
    plan
}

fn aura_plan_side(side: i64, ignore_side: i64) -> CompPlan {
    let comp = |class: &str, kind: &str, opts: serde_json::Value| crate::prefab::Comp {
        path: "u/Talents/1".into(), kind: kind.into(), class: class.into(),
        opts: serde_json::from_value(opts).unwrap(), ..Default::default()
    };
    let mut aura = comp("GlobalAuraAbility", "ability", json!({"_selfOption":0,
        "_targetValidator":{"$ref":"u/Talents/1#TargetValidator"},
        "_removeBuffWhenAbilityDetached":1}));
    aura.buffs.insert("_buffs".into(), vec![serde_json::from_value(json!({
        "key":"g3f_side_aura", "life_type":2, "override_on_event_priority":false, "on_event_priority":"DEFAULT",
        "mods":[[1,0,10.0,false]], "template":"empty"
    })).unwrap()]);
    let talent = comp("Talent", "talent", json!({"_attackBlackboardModeIndex":-1,"_defaultModeIndex":-1}));
    let validator = comp("TargetValidator", "validator", json!({
        "_targetOptions":{"targetSide":side,"targetMotion":3,"targetCategory":1,
            "enableAdvancedOptions": if ignore_side != 0 {1} else {0}, "ignoreTargetSide":ignore_side}
    }));
    let range = comp("GlobalRange", "range", json!({}));
    let prefab = crate::prefab::EnemyPrefab { comps:vec![talent, aura, validator, range], ..Default::default() };
    let mut plan = CompPlan::default();
    crate::component::compile_prefab(None, &[], &prefab, &|_| false, &mut plan, true);
    plan
}

#[test]
fn target_validator_side_mask_follows_convert_side_type_and_ignore_flag() {
    // TargetOptions.Init: `ignoreTargetSide` (+0x21) -> ALL; else
    // BattleUtil.ConvertSideType maps 1 -> same, 2 -> opposite,
    // 3 -> same|opposite (both), anything else -> ALL.
    for (side, ignore, same, any) in [(1, 0, true, false), (2, 0, false, false), (3, 0, false, true),
                                      (7, 0, false, true), (0, 0, false, true), (2, 1, false, true)] {
        let plan = aura_plan_side(side, ignore);
        assert!(plan.refused.is_empty(), "targetSide {side} ignore {ignore}: {:?}", plan.refused);
        let CKind::Aura { filter, .. } = plan.abilities[0].kind else { panic!("aura") };
        assert_eq!((filter.same_side, filter.side_any), (same, any), "targetSide {side} ignore {ignore}");
    }
    // `side_any` skips the side test through VerifyTargetWithoutCheckingTargetSide.
    let (mut b, e) = crate::c21_tests::battle_with_enemy().expect("gamedata+enemy required");
    let f = crate::component::TargetFilter { same_side: false, side_any: true, motion: 3, category: 1, tf: false, atf: false , selective: None };
    assert!(b.passes(e, e, f), "side_any skips the side mask");
    assert!(!b.passes(e, e, crate::component::TargetFilter { side_any: false, ..f }), "the side test still applies");

    }

#[test]
fn a0097_normal_battle_executes_both_aura_self_options_and_validator() {
    let d = data().expect("references gamedata required");
    for class in ["AuraAbility", "GlobalAuraAbility"] {
        for self_option in [0, 1, 2] {
            for side in [1, 2] {
                let mut snap = crate::c13_tests::basic();
                snap.deploy_script.truncate(1);
                let mut b = Battle::new_with(d, &snap, NullSink, false, BattleOpts::default()).unwrap();
                // Controlled prefab input, then the ordinary spec-registration,
                // deployment and per-owner Battle tick paths perform the effect.
                b.ops[0].comp_talents = aura_plan(class, self_option, side).abilities;
                b.register_comp_specs();
                for _ in 0..10 { b.tick(); }
                let owner = b.cards[0].on_field.expect("normal player deployment");
                let attrs = &b.world.attrs[owner as usize];
                let include = self_option != 2 && side == 1;
                let expected = attrs.raw[Attr::Atk.idx()] + if include { Fp::from_int(10) } else { Fp::ZERO };
                assert_eq!(attrs.get(Attr::Atk), expected, "{class} self={self_option} targetSide={side}");
                let got_self = b.world.comp[owner as usize].as_ref().unwrap().aura.iter().any(|x| x.1 == owner);
                assert_eq!(got_self, include, "self inclusion still requires the target validator");
            }
        }
    }
}

fn gold_battle(seed: i32, count: i64, _unused_config: u32) -> Battle<NullSink> {
    let d = data().expect("gamedata");
    let mut s = crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_1-1", "rogue_1");
    s.roguelike_input.meta.seed = seed;
    s.roguelike_input.meta.box_info = Some(crate::snapshot::OrderedBoxInfo(vec![]));
    s.roguelike_input.meta.rest.insert("chestCnt".into(), json!(0));
    s.roguelike_input.meta.rest.insert("goldTrapCnt".into(), json!(count));
    Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap()
}

fn kept_gold(b: &Battle<NullSink>) -> usize {
    b.level.waves.iter().enumerate().map(|(wi,w)| w.fragments.iter().enumerate().map(|(fi,f)|
        f.actions.iter().enumerate().filter(|(ai,a)| a.ty == 6 &&
            a.key.split('#').next() == Some("trap_051_vultres") && b.sched.valid[wi][fi][*ai]).count()
    ).sum::<usize>()).sum()
}

#[test]
fn a0265_battle_scheduler_takes_the_topic_gold_chest_key_not_box_constants() {
    data().expect("references gamedata required");
    let mut legacy_can_keep_gold = false;
    for seed in 1..=4 {
        let b = gold_battle(seed, 0, 0);
        assert_eq!(b.level.waves[0].fragments[0].actions.iter().filter(|a|
            a.ty == 6 && a.key.starts_with("trap_051_vultres#")).count(), 2,
            "the real level contains two gold-chest candidate groups");
        assert_eq!(kept_gold(&b), 0, "goldTrapCnt=0 filters the topic gold key before drawing");
        assert_eq!(kept_gold(&gold_battle(seed, 1, 0)), 1,
            "native retain collection recognizes the topic gold chest");
        legacy_can_keep_gold |= kept_gold(&gold_battle(seed, 0, 0)) != 0;
    }

    // A RO3 box uses the separate dictionary even while goldTrapCnt is zero.
    let d = data().unwrap();
    let mut s = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_1-1", "rogue_3");
    s.roguelike_input.meta.box_info = Some(crate::snapshot::OrderedBoxInfo(vec![("trap_108_smbox".into(), json!(1))]));
    s.roguelike_input.meta.rest.insert("chestCnt".into(), json!(0));
    s.roguelike_input.meta.rest.insert("goldTrapCnt".into(), json!(0));
    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let boxes: Vec<_> = b.level.waves[0].fragments[0].actions.iter().enumerate()
        .filter(|(ai,a)| a.ty == 6 && a.key.starts_with("trap_108_smbox#") && b.sched.valid[0][0][*ai]).collect();
    assert_eq!(boxes.len(), 1, "gold filtering does not conflate retained Rogue2 boxes");
}
