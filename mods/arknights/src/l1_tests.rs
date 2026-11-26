//! L1 (object-layer long tail): the liberty talent of the mansfield
//! prisoners (rogue_3 1-1) -- mode switch targets followed to a fixed point
//! (`1`) and the DEF_PENETRATE attribute (`2`).

use crate::attributes::Attr;
use crate::battle::{ Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::event::NullSink;
use crate::fp::Fp;

const LEVEL: &str = "Obt/Roguelike/RO3/level_rogue3_1-1";

fn battle(_unused_config: u32) -> Option<Battle<NullSink>> {
    let d = data()?;
    Some(Battle::new_with(d, &crate::c13_tests::level_snap(LEVEL, "rogue_3"), NullSink, false, BattleOpts {  ..Default::default() }).unwrap())
}

fn template(b: &Battle<NullSink>, key: &str) -> usize {
    b.level.enemies.iter().position(|t| t.key == key).unwrap_or_else(|| panic!("{key} not in {LEVEL}"))
}

/// Tick until an enemy of template `t` is live.
fn spawn_of(b: &mut Battle<NullSink>, t: usize) -> u32 {
    for _ in 0..36000 {
        b.tick();
        if let Some(u) = b.live_enemies.iter().copied().find(|&u| b.world.enemy[u as usize].map(|e| e.template as usize) == Some(t)) {
            return u;
        }
    }
    panic!("enemy template {t} never spawned");
}

#[test]
fn the_liberty_mode_compiles_through_the_warning_mode() {
    // enemy_1116_liprr: mode 0 confinement -> mode R (1, template
    // `enemy_liberty[warning]`, whose listener switches to mode L = 2) ->
    // mode L (`Talents/Liberty`, buff liprr_liberty atk x(1 + bb liberty.atk)).
    // The K4 two passes compiled mode 1 only, so `liberty.atk` stayed an
    // EnemyTalent refusal.
    let Some(b) = battle(0) else { return };
    let t = template(&b, "enemy_1116_liprr");
    let tpl = &b.level.enemies[t];
    assert!(tpl.talent_refused.is_empty(), "{:?}", tpl.talent_refused);
    assert!(tpl.comp.refused.is_empty(), "{:?}", tpl.comp.refused);
    assert!(tpl.comp.abilities.iter().any(|a| a.mode == Some(2)), "mode L ability compiled");

    let b = battle(0).unwrap();
    let tpl = &b.level.enemies[template(&b, "enemy_1116_liprr")];
    assert!(tpl.talent_refused.iter().any(|k| k == "liberty.atk"), "{:?}", tpl.talent_refused);
    assert!(!tpl.comp.abilities.iter().any(|a| a.mode == Some(2)));
}

#[test]
fn liberty_raises_the_attack_of_a_switched_prisoner() {
    let Some(mut b) = battle(0) else { return };
    let t = template(&b, "enemy_1116_liprr");
    let u = spawn_of(&mut b, t);
    let before = b.world.attrs[u as usize].get(Attr::Atk);
    b.comp_switch_mode(u, 2, "l1_test");
    let after = b.world.attrs[u as usize].get(Attr::Atk);
    // liberty.atk 0.5: MULTIPLIER 1 + 0.5
    assert!((after.to_f64() - before.to_f64() * 1.5).abs() < 1e-3, "{before:?} -> {after:?}");
}

#[test]
fn the_fist_prisoner_penetrates_defence_in_liberty_mode() {
    // enemy_1118_lidbox: liberty.atk 0.5 and liberty.def_penetrate 0.6
    // (attributeType 17 ADDITION from the blackboard).
    let Some(mut b) = battle(0) else { return };
    let t = template(&b, "enemy_1118_lidbox");
    let tpl = &b.level.enemies[t];
    assert!(tpl.talent_refused.is_empty() && tpl.comp.refused.is_empty(), "{:?} {:?}", tpl.talent_refused, tpl.comp.refused);
    let u = spawn_of(&mut b, t);
    let ratio = |b: &Battle<NullSink>| b.attacker_pen_ratio(u, crate::data::DamageType::Physical);
    assert_eq!(ratio(&b), Fp::ZERO);
    let atk0 = b.world.attrs[u as usize].get(Attr::Atk);
    b.comp_switch_mode(u, 2, "l1_test");
    assert_eq!(b.world.attrs[u as usize].get(Attr::DefPenetrate), Fp::from_data(0.6));
    assert_eq!(ratio(&b), Fp::from_data(0.6));
    assert!((b.world.attrs[u as usize].get(Attr::Atk).to_f64() - atk0.to_f64() * 1.5).abs() < 1e-3);
    // magical packets read MAGIC_RESIST_PENETRATE (not modelled): no ratio
    assert_eq!(b.attacker_pen_ratio(u, crate::data::DamageType::Magical), Fp::ZERO);
}

#[test]
fn def_penetrate_switched_back_refuses_the_object_as_before() {
    let Some(b) = battle(0) else { return };
    let tpl = &b.level.enemies[template(&b, "enemy_1118_lidbox")];
    assert!(tpl.comp.refused.iter().any(|r| r.contains("attributeType 17")), "{:?}", tpl.comp.refused);
    // the mode chain itself is still on: liprr stays clean
    assert!(b.level.enemies[template(&b, "enemy_1116_liprr")].talent_refused.is_empty());
}

#[test]
fn l1_is_implied_by_an_earlier_baseline() {
    let Some(d) = data() else { return };
    let s = crate::c13_tests::level_snap(LEVEL, "rogue_3");
    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();

    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();

    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();

}

const LEVEL_SMWIZ: &str = "Obt/Roguelike/RO3/level_rogue3_2-5";

fn smwiz_battle(_unused_config: u32) -> Option<Battle<NullSink>> {
    let d = data()?;
    Some(Battle::new_with(d, &crate::c13_tests::level_snap(LEVEL_SMWIZ, "rogue_3"), NullSink, false, BattleOpts {  ..Default::default() }).unwrap())
}

fn has_buff(b: &Battle<NullSink>, u: u32, key: &str) -> bool {
    b.buffs.by_owner.get(u as usize).is_some_and(|l| l.iter().any(|&x| !b.buffs.insts[x as usize].finished && b.buffs.specs[b.buffs.insts[x as usize].spec as usize].key == key))
}

#[test]
fn the_smwiz_speed_up_stays_refused_next_to_buff_to_owner() {
    // enemy_2044_smwiz Talents/SpeedUp: template enemy_smwiz_speed_up[trigger]
    // (CheckUnitAlive) -> CreateBuff enemy_smsbr_switch_mode (CheckEntityDisappeared /
    // CheckEnemyUnbalanced / SwitchMode). The nodes compile now, but the reset / arm
    // buffs come from BuffToOwner events 2 / 3 on the normal attack, so without the C18

    // on a timer nothing resets; with them (C18 default) it compiles.
    let Some(d) = data() else { return };
    let snap = crate::c13_tests::level_snap(LEVEL_SMWIZ, "rogue_3");
    let b = Battle::new_with(d, &snap, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    let t = b.level.enemies.iter().position(|t| t.key == "enemy_2044_smwiz").expect("smwiz in 2-5");
    assert!(b.level.enemies[t].comp.refused.iter().any(|r| r.contains("BuffToOwner")), "{:?}", b.level.enemies[t].comp.refused);
    assert!(!b.level.enemies[t].comp.refused.iter().any(|r| r.contains("CheckUnitAlive")), "{:?}", b.level.enemies[t].comp.refused);
    let b = smwiz_battle(0).unwrap();
    assert!(!b.level.enemies[t].comp.refused.iter().any(|r| r.contains("SpeedUp")), "C18: {:?}", b.level.enemies[t].comp.refused);
    // off: the pre-L1 refusal text (the node is missing)
    let b = smwiz_battle(0).unwrap();
    assert!(b.level.enemies[t].comp.refused.iter().any(|r| r.contains("CheckUnitAlive")), "{:?}", b.level.enemies[t].comp.refused);
}

#[test]
fn the_krgrg_unbalanced_bleed_compiles_with_the_state_predicate() {
    // enemy_1191_krgrg Talents/unbalanced_bleed: template enemy_krgrg_bleed runs
    // CheckEnemyUnbalanced (Enemy.get_isUnbalanced: state 9, never entered in M1).
    let Some(d) = data() else { return };
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_4-8", "rogue_1");
    let mk = || Battle::new_with(d, &snap, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    let b = mk();
    let t = b.level.enemies.iter().position(|t| t.key == "enemy_1191_krgrg").expect("krgrg in rogue_1 4-8");
    assert!(!b.level.enemies[t].comp.refused.iter().any(|r| r.contains("unbalanced_bleed")), "{:?}", b.level.enemies[t].comp.refused);

}

#[test]
fn the_state_predicates_read_the_fields_of_the_original_methods() {
    use crate::nodes::{Op, Role};
    use crate::systems::nodes::Ctx;
    let Some(mut b) = smwiz_battle(0) else { return };
    let t = b.level.enemies.iter().position(|t| t.key == "enemy_2044_smwiz").unwrap();
    let u = spawn_of(&mut b, t);
    let at = Op::CheckAlive { at: Role::Target };
    let dis = Op::CheckDisappeared { at: Role::Target };
    let unb = Op::CheckUnbalanced { at: Role::Target };
    let cx = Ctx { target: Some(u), ..Default::default() };
    // CheckUnitAlive: Entity.get_alive; the other two read false on a plain walker
    assert!(b.run_list(&cx, std::slice::from_ref(&at)));
    assert!(!b.run_list(&cx, std::slice::from_ref(&dis)));
    assert!(!b.run_list(&cx, std::slice::from_ref(&unb)));
    // CheckEntityDisappeared: BObject +0x26 (BObject.SetDisappeared)
    b.world.disappeared[u as usize] = true;
    assert!(b.run_list(&cx, std::slice::from_ref(&dis)));
    // CheckEnemyUnbalanced: Enemy.stateMachine.currentState == 9
    b.world.esm[u as usize].state = 9;
    assert!(b.run_list(&cx, std::slice::from_ref(&unb)));
    b.world.alive[u as usize] = false;
    assert!(!b.run_list(&cx, std::slice::from_ref(&at)));
    // no target (GetActionTarget none) -> false for all three
    let none = Ctx::default();
    for op in [&at, &dis, &unb] {
        assert!(!b.run_list(&none, std::slice::from_ref(op)));
    }
}

#[test]
fn the_immune_predicate_compiles_and_the_ymkilr_invisible_stays_refused_next_to_buff_to_owner() {
    // enemy_1287_ducrb Talent/mire[immune]: a passive whose template runs
    // CheckAbnormalImmune. enemy_1299_ymkilr_2 Talents/Invisible (a Toggleable passive)
    // runs it too, but its combat skill's BuffToOwner ends the mark it creates (cast events
    // not modelled), so that object is refused whole as for the L1 #2 state predicates.
    let Some(d) = data() else { return };
    let mk = |level: &str, topic: &str| Battle::new_with(d, &crate::c13_tests::level_snap(level, topic), NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    let on = mk("Obt/Roguelike/RO4/level_rogue4_1-2", "rogue_4");
    let t = on.level.enemies.iter().position(|t| t.key == "enemy_1287_ducrb").expect("ducrb in rogue_4 1-2");
    assert!(!on.level.enemies[t].comp.refused.iter().any(|r| r.contains("mire[immune]")), "{:?}", on.level.enemies[t].comp.refused);



    let on = mk("Obt/Roguelike/RO3/level_rogue3_5-6", "rogue_3");
    let t = on.level.enemies.iter().position(|t| t.key == "enemy_1299_ymkilr_2").expect("ymkilr in rogue_3 5-6");
    assert!(on.level.enemies[t].comp.refused.iter().any(|r| r.contains("Invisible") && r.contains("BuffToOwner")), "{:?}", on.level.enemies[t].comp.refused);


}

#[test]
fn the_buff_state_predicates_read_the_fields_of_the_original_methods() {
    use crate::nodes::{Op, Role};
    use crate::systems::nodes::Ctx;
    let Some(mut b) = smwiz_battle(0) else { return };
    let t = b.level.enemies.iter().position(|t| t.key == "enemy_2044_smwiz").unwrap();
    let u = spawn_of(&mut b, t);
    // CheckAbnormalImmune: `_isUnset` != (immune counter > 0); no immune bit on a plain walker
    let cx = Ctx { target: Some(u), ..Default::default() };
    let unset = Op::CheckImmune { at: Role::Target, bit: crate::buff::ABN_INVISIBLE, unset: true };
    let set = Op::CheckImmune { at: Role::Target, bit: crate::buff::ABN_INVISIBLE, unset: false };
    assert!(b.run_list(&cx, std::slice::from_ref(&unset)));
    assert!(!b.run_list(&cx, std::slice::from_ref(&set)));
    // an enabled buff carrying the immune bit flips both
    let live: Vec<u32> = (0..b.buffs.insts.len() as u32).filter(|&x| !b.buffs.insts[x as usize].finished && b.buffs.insts[x as usize].owner == u).collect();
    let Some(&host) = live.first() else { return };
    let spec = b.buffs.insts[host as usize].spec as usize;
    b.buffs.specs[spec].abnormal_immune |= crate::buff::ABN_INVISIBLE;
    b.buffs.insts[host as usize].enabled = true;
    assert!(!b.run_list(&cx, std::slice::from_ref(&unset)));
    assert!(b.run_list(&cx, std::slice::from_ref(&set)));
    let none = Ctx::default();
    assert!(!b.run_list(&none, std::slice::from_ref(&unset)), "no target -> false");
    // CheckContainsDerviedBuff: the context buff's recorded, unfinished children
    let key = b.buffs.specs[spec].key.clone();
    let any = Op::CheckDerived { key: None };
    let by_key = Op::CheckDerived { key: Some(key) };
    let other = Op::CheckDerived { key: Some("no_such_buff_key".into()) };
    let cb = Ctx { buff: Some(host), ..Default::default() };
    assert!(!b.run_list(&cb, std::slice::from_ref(&any)), "nothing recorded");
    b.derived_buffs.insert(host, vec![host]);
    assert!(b.run_list(&cb, std::slice::from_ref(&any)));
    assert!(b.run_list(&cb, std::slice::from_ref(&by_key)));
    assert!(!b.run_list(&cb, std::slice::from_ref(&other)));
    assert!(!b.run_list(&none, std::slice::from_ref(&any)), "no context buff -> false");
    b.buffs.insts[host as usize].finished = true;
    assert!(!b.run_list(&cb, std::slice::from_ref(&any)), "a finished child does not count");
}

/// T05a A-6501: Nodes.CheckAbnormalImmune.Execute L40-52 reads
/// `Attributes.GetAbnormalImmune(_abnormalFlag)`; FROZEN [16] is an immunity
/// counter even though this interpreter runs no source that applies the
/// FROZEN state.
#[test]
fn check_abnormal_immune_reads_the_frozen_immunity_counter_not_the_state() {
    use crate::nodes::{Op, Role};
    use crate::systems::nodes::Ctx;
    use serde_json::json;

    let body = json!({"eventToActions":{"ON_BUFF_START":[{
        "$type":"Torappu.Battle.Action.Nodes+IfElse, Assembly-CSharp",
        "_conditionNode":{"$type":"Torappu.Battle.Action.Nodes+CheckAbnormalImmune, Assembly-CSharp","_abnormalFlag":"FROZEN","_targetType":"TARGET","_isUnset":false},
        "_succeedNodes":[{"$type":"Torappu.Battle.Action.Nodes+ModifyCost, Assembly-CSharp","_blackboardKey":"yes","_sourceType":"SOURCE"}],
        "_failNodes":[{"$type":"Torappu.Battle.Action.Nodes+ModifyCost, Assembly-CSharp","_blackboardKey":"no","_sourceType":"SOURCE"}]
    }]}});
    let compile = || crate::nodes::with_owner_side(false, || crate::nodes::compile("frozen_immune_probe", &body, &|k| match k { "yes" => Some(3.0), "no" => Some(-2.0), _ => None }, &|_| None));
    assert!(compile().is_ok(), "FROZEN immunity counter is a node flag: {:?}", compile());
    {
        }
    let mut unknown = body.clone();
    unknown["eventToActions"]["ON_BUFF_START"][0]["_conditionNode"]["_abnormalFlag"] = json!("NOT_A_FLAG");
    assert!(crate::nodes::compile("frozen_immune_probe", &unknown, &|k| match k { "yes" => Some(3.0), "no" => Some(-2.0), _ => None }, &|_| None).is_err());

    // abnormalImmunes ["16"] keeps the counter; abnormalFlags ["16"] still refuses.
    let row = json!({"attributes": {"abnormalFlags": [], "abnormalImmunes": ["FROZEN"], "abnormalAntis": [], "abnormalCombos": [], "abnormalComboImmunes": [], "attributeModifiers": []},
                     "buffKey": "frozen_immune_probe", "loadFromDB": false, "templateKey": "empty", "disableOverride": false, "overrideKey": null, "overrideType": 3,
                     "maxStackCnt": 1, "refreshRemainingTimeWhenStackMax": false, "clearAllStackCntWhenTimeUp": true, "maxValidStackCnt": -1, "independentCharacterSource": false,
                     "lifeTimeType": 2, "durationKey": "probe", "lifeTime": 0.0, "triggerLifeType": 0, "triggerCnt": 0, "triggerInterval": 0.0,
                     "waitFirstTriggerInterval": true, "firstTriggerInterval": -1.0, "stripBlackboardParamsWithBuffKey": true, "blackboard": []});
    let mut row = crate::prefab::db_buff_of(&row).unwrap();
    let cb = crate::component::bind_buff(&row, &|_| None, true, false).unwrap().expect("a state-carrying buff");
    assert_ne!(cb.abnormal_immune & crate::buff::ABN_FROZEN, 0, "FROZEN [16] immune bit kept");
    assert_eq!(cb.abnormal, 0, "no FROZEN state executed");
    {
        }
    row.abnormal_flags = vec!["16".to_string()];

    // puts the refusal back.
    assert!(crate::component::bind_buff(&row, &|_| None, true, false).unwrap().is_some(), "FROZEN state binds");
    {
        }

    // The predicate: `_isUnset` != (counter > 0), for a live target.
    let Some(mut b) = smwiz_battle(0) else { return };
    let t = b.level.enemies.iter().position(|t| t.key == "enemy_2044_smwiz").unwrap();
    let u = spawn_of(&mut b, t);
    let cx = Ctx { target: Some(u), ..Default::default() };
    let unset = Op::CheckImmune { at: Role::Target, bit: crate::buff::ABN_FROZEN, unset: true };
    let set = Op::CheckImmune { at: Role::Target, bit: crate::buff::ABN_FROZEN, unset: false };
    assert!(b.run_list(&cx, std::slice::from_ref(&unset)));
    assert!(!b.run_list(&cx, std::slice::from_ref(&set)));
    let live: Vec<u32> = (0..b.buffs.insts.len() as u32).filter(|&x| !b.buffs.insts[x as usize].finished && b.buffs.insts[x as usize].owner == u).collect();
    let Some(&host) = live.first() else { return };
    let spec = b.buffs.insts[host as usize].spec as usize;
    b.buffs.specs[spec].abnormal_immune |= crate::buff::ABN_FROZEN;
    b.buffs.insts[host as usize].enabled = true;
    assert!(!b.run_list(&cx, std::slice::from_ref(&unset)));
    assert!(b.run_list(&cx, std::slice::from_ref(&set)));
    assert!(!b.run_list(&Ctx::default(), std::slice::from_ref(&unset)), "no target -> false");
}

/// T05a A-6501 end to end: rogue_2 2-2 `enemy_1067_snslime` Talents/Boom
/// (`template e2c_cold`) is a CheckAbnormalImmune FROZEN template; the level's
/// only counted gap.
#[test]
fn the_cold_slime_talent_binds_and_its_frozen_gate_refuses_under_the_rollback_bit() {
    let Some(d) = data() else { return };
    let mk = || Battle::new_with(d, &crate::c13_tests::level_snap("Obt/Roguelike/RO2/level_rogue2_2-2", "rogue_2"), NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    let on = mk();
    let t = on.level.enemies.iter().position(|t| t.key == "enemy_1067_snslime").expect("snslime in rogue_2 2-2");
    assert!(!on.level.enemies[t].comp.refused.iter().any(|r| r.contains("CheckAbnormalImmune")), "{:?}", on.level.enemies[t].comp.refused);

}
