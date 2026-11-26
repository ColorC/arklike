//! C19: the modifier pipeline (ON_BEFORE_APPLYING_MODIFIER /
//! ON_APPLIED_MODIFIER, IsDamage / IsHeal, HealViaMaxHpRatio), the finish
//! lifecycle (finishReason, ON_OWNER_FINISH, InstantKill,
//! FilterDeathReason) and the owner events (ON_OWNER_BORN /
//! ON_OWNER_REACH_EXIT / ON_OWNER_ROOT_TILE_CHANGED). Each rule group has

use crate::battle::{ Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::event::NullSink;
use crate::fp::Fp;
use crate::nodes::{Ev, Op, Role};
use crate::systems::nodes::{Ctx, ModInfo};
use crate::world::finish;
use serde_json::json;

const SAMI_2_1: &str = "Obt/Roguelike/RO3/level_rogue3_2-1";

fn node(class: &str, fields: serde_json::Value) -> serde_json::Value {
    let mut v = fields;
    v["$type"] = json!(format!("Torappu.Battle.Action.Nodes+{class}, Assembly-CSharp"));
    v
}

fn compile_with(_unused_config: u32, ev: &str, acts: Vec<serde_json::Value>) -> Result<crate::nodes::Graph, String> {

    let body = json!({ "eventToActions": { ev: acts } });
    crate::nodes::compile("c19_test", &body, &|k| (k == "hp_ratio").then_some(0.25), &|_| None)
}

fn battle(_unused_config: u32) -> Option<Battle<NullSink>> {
    let d = data()?;
    Some(Battle::new_with(d, &crate::c13_tests::level_snap(SAMI_2_1, "rogue_3"), NullSink, false, BattleOpts {  ..Default::default() }).unwrap())
}

/// Tick until an enemy is live.
fn first_enemy(b: &mut Battle<NullSink>) -> u32 {
    for _ in 0..36000 {
        b.tick();
        if let Some(&u) = b.live_enemies.first() {
            return u;
        }
    }
    panic!("no enemy spawned");
}

#[test]
fn modifier_events_and_predicates_compile_behind_their_bit() {
    let is_damage = || vec![node("IsDamage", json!({})), node("FinishBuff", json!({"_decCntIfStack": false}))];
    let g = compile_with(0, "ON_APPLIED_MODIFIER", is_damage()).unwrap();
    assert_eq!(g.events[0].0, Ev::AppliedModifier);
    assert_eq!(g.events[0].1[0], Op::IsDamage);
    let g = compile_with(0, "ON_BEFORE_APPLYING_MODIFIER", vec![node("IsHeal", json!({}))]).unwrap();
    assert_eq!((g.events[0].0, &g.events[0].1[0]), (Ev::BeforeApplyingModifier, &Op::IsHeal));
    // Snapshot+0x20 is empty outside a modifier event.
    assert!(compile_with(0, "ON_BUFF_START", is_damage()).unwrap_err().contains("outside a modifier context"));
    // 1 off: the events and kinds are gone.
    assert!(compile_with(1, "ON_APPLIED_MODIFIER", is_damage()).is_err());
    assert!(compile_with(1, "ON_AFTER_OUTPUT_DAMAGE", vec![node("IsDamage", json!({}))]).is_err());
}

#[test]
fn heal_via_max_hp_ratio_binds_hp_ratio_and_its_flags() {
    let h = |extra: serde_json::Value| {
        let mut f = json!({"_healTarget": "BUFF_OWNER", "_getMaxHpFromTarget": false, "_ignoreHealFree": true, "_skipModifierEvent": true});
        for (k, v) in extra.as_object().unwrap() {
            f[k] = v.clone();
        }
        node("HealViaMaxHpRatio", f)
    };
    let g = compile_with(0, "ON_BUFF_START", vec![h(json!({}))]).unwrap();
    assert_eq!(g.events[0].1[0], Op::HealViaMaxHpRatio { at: Role::BuffOwner, ratio: Fp::from_data(0.25), force: true, skip_events: true });
    assert!(compile_with(0, "ON_BUFF_START", vec![h(json!({"_getMaxHpFromTarget": true}))]).unwrap_err().contains("_getMaxHpFromTarget"));
    assert!(compile_with(1, "ON_BUFF_START", vec![h(json!({}))]).is_err());
}

#[test]
fn finish_nodes_and_owner_events_compile_behind_their_bits() {
    let kill = |extra: serde_json::Value| {
        let mut f = json!({"_targetType": "BUFF_OWNER", "_killSource": false, "_noSource": true, "_withdrawIfRallyPoint": false, "_resultIfInRallyPointMode": false, "_skipReborn": true, "_noReason": false, "_markReachExit": false, "_switchState": false});
        for (k, v) in extra.as_object().unwrap() {
            f[k] = v.clone();
        }
        node("InstantKill", f)
    };
    let filt = node("FilterDeathReason", json!({"_source": "BUFF_OWNER", "_finishReason": "FALLDOWN"}));
    let g = compile_with(0, "ON_OWNER_FINISH", vec![filt.clone(), kill(json!({}))]).unwrap();
    assert_eq!(g.events[0].0, Ev::OwnerFinish);
    assert_eq!(g.events[0].1, vec![Op::FilterDeathReason { at: Role::BuffOwner, reason: finish::FALLDOWN }, Op::InstantKill { at: Role::BuffOwner, no_source: true, skip_reborn: true }]);
    // _killSource: the snapshot SOURCE (+0x14 read before the target type).
    let g = compile_with(0, "ON_BUFF_START", vec![kill(json!({"_killSource": true}))]).unwrap();
    assert_eq!(g.events[0].1[0], Op::InstantKill { at: Role::Source, no_source: true, skip_reborn: true });
    for k in ["_noReason", "_markReachExit", "_withdrawIfRallyPoint"] {
        assert!(compile_with(0, "ON_BUFF_START", vec![kill(json!({ k: true }))]).unwrap_err().contains(k));
    }
    assert!(compile_with(2, "ON_OWNER_FINISH", vec![filt.clone()]).is_err());
    assert!(compile_with(2, "ON_BUFF_START", vec![kill(json!({}))]).is_err());
    // The owner events.
    let fin = || vec![node("FinishBuff", json!({"_decCntIfStack": false}))];
    for (name, ev) in [("ON_OWNER_BORN", Ev::OwnerBorn), ("ON_OWNER_REACH_EXIT", Ev::OwnerReachExit), ("ON_OWNER_ROOT_TILE_CHANGED", Ev::OwnerRootTileChanged)] {
        assert_eq!(compile_with(0, name, fin()).unwrap().events[0].0, ev);
        assert!(compile_with(4, name, fin()).is_err(), "{name}");
    }
}

#[test]
fn every_finish_point_writes_its_reason() {
    let Some(mut b) = battle(0) else { return };
    let u = first_enemy(&mut b);
    assert_eq!(b.world.finish_reason[u as usize], finish::NONE);
    // A sourceless HP-zero (Entity.OnHpZero(noSource)).
    b.kill(u, None);
    assert_eq!(b.world.finish_reason[u as usize], finish::HP_ZERO_WITH_NO_SOURCE);
    let u = first_enemy(&mut b);
    b.enemy_escape(u);
    assert_eq!(b.world.finish_reason[u as usize], finish::REACH_EXIT);
    let u = first_enemy(&mut b);
    b.suicide(u, false, true);
    assert!(!b.world.alive[u as usize]);
    assert_eq!(b.world.finish_reason[u as usize], finish::HP_ZERO);
    assert!(finish::is_death(finish::FALLDOWN) && !finish::is_death(finish::WITHDRAW) && !finish::is_death(finish::REACH_EXIT));
}

#[test]
fn the_finish_and_heal_nodes_run() {
    let Some(mut b) = battle(0) else { return };
    let u = first_enemy(&mut b);
    let max = b.world.stats[u as usize].max_hp;
    b.world.hp[u as usize] = max.mul(Fp::from_data(0.5));
    let cx = Ctx { target: Some(u), ..Default::default() };
    // 0.25 x max hp, capped at max hp; HealViaMaxHpRatio returns true.
    assert!(b.run_list(&cx, &[Op::HealViaMaxHpRatio { at: Role::Target, ratio: Fp::from_data(0.25), force: false, skip_events: false }]));
    assert_eq!(b.world.hp[u as usize], max.mul(Fp::from_data(0.75)));
    // No target -> false.
    assert!(!b.run_list(&Ctx::default(), &[Op::HealViaMaxHpRatio { at: Role::Target, ratio: Fp::from_data(0.25), force: false, skip_events: false }]));
    // IsDamage / IsHeal read the context modifier.
    let m = |damage: bool| Ctx { target: Some(u), modk: Some(ModInfo { attack_type: None, damage, heal: !damage, dtype: crate::data::DamageType::Physical, value: Fp::ONE, cancelled: false, shared: 0, ignore_for_sp: false }), ..Default::default() };
    assert!(b.run_list(&m(true), &[Op::IsDamage]) && !b.run_list(&m(false), &[Op::IsDamage]));
    assert!(b.run_list(&m(false), &[Op::IsHeal]) && !b.run_list(&cx, &[Op::IsHeal]));
    // InstantKill returns the target's alive afterwards (false: the list
    // stops), FilterDeathReason then reads HP_ZERO_WITH_NO_SOURCE.
    assert!(!b.run_list(&cx, &[Op::InstantKill { at: Role::Target, no_source: true, skip_reborn: true }]));
    assert!(!b.world.alive[u as usize]);
    assert!(b.run_list(&cx, &[Op::FilterDeathReason { at: Role::Target, reason: finish::HP_ZERO_WITH_NO_SOURCE }]));
    assert!(!b.run_list(&cx, &[Op::FilterDeathReason { at: Role::Target, reason: finish::HP_ZERO }]));
}

fn relic_snap(seed: u64) -> crate::snapshot::Snapshot {
    serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "c19", "levelId": SAMI_2_1, "difficulty": "NORMAL",
        "roguelikeInput": {"shield":0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType":0, "topicId": "rogue_3", "seed": seed},
            "relicBuffs": [{"relicData": {"id": "rogue_3_relic_fight_4", "buffs": [{"key": "global_buff_normal", "blackboard": [
                {"key": "key", "value": 0.0, "valueStr": "rogue_3_atk_speed_boost[when_take_dmg]"},
                {"key": "attack_speed", "value": 40.0, "valueStr": null},
                {"key": "duration", "value": 5.0, "valueStr": null},
                {"key": "selector.buildable", "value": 0.0, "valueStr": "melee"},
                {"key": "selector.profession", "value": 0.0, "valueStr": "warrior|sniper|tank|medic|support|caster|special|pioneer"}]}]}, "layer": 0}]},
        "squad": [{"charId": "char_123_fang", "evolvePhase": 1, "level": 55, "mainSkillLvl": 7, "skillIndex": 0, "potentialRank": 5, "favorPoint": 25570}],
        "deployScript": [{"tick": 0, "charId": "char_123_fang", "row": 2, "col": 3, "direction": "UP"}],
        "maxTicks": 36000
    }))
    .unwrap()
}

/// The first frame fang carries `key`, with its attack speed then.
fn first_boost(b: &mut Battle<NullSink>) -> Option<(u32, Fp)> {
    for _ in 0..36000 {
        if b.outcome.is_some() {
            return None;
        }
        b.tick();
        for &u in &b.live_ops {
            let has = b.buffs.by_owner.get(u as usize).is_some_and(|l| l.iter().any(|&x| !b.buffs.insts[x as usize].finished && b.buffs.specs[b.buffs.insts[x as usize].spec as usize].key == "rogue_3_atk_speed_boost"));
            if has {
                return Some((b.frame, b.world.attrs[u as usize].get(crate::attributes::Attr::AttackSpeed)));
            }
        }
    }
    None
}

#[test]
fn the_take_damage_relic_boosts_a_hit_melee_operator() {
    // rogue_3_relic_fight_4: global_buff_normal rogue_3_atk_speed_boost
    // [when_take_dmg] (melee) -- ON_APPLIED_MODIFIER: IsDamage -> CreateBuff
    // rogue_3_atk_speed_boost (ATTACK_SPEED + bb attack_speed, 5 s, EXTEND).
    let Some(d) = data() else { return };
    let mut b = Battle::new_with(d, &relic_snap(1), NullSink, false, BattleOpts::default()).unwrap();
    let (frame, aspd) = first_boost(&mut b).expect("the relic buff never fired");
    assert!(frame > 0);
    assert_eq!(aspd, Fp::from_int(140));
    // 1 off: the relic row refuses (ON_APPLIED_MODIFIER is not an event).
    let mut b = Battle::new_with(d, &relic_snap(1), NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    assert_eq!(first_boost(&mut b), None);
}

#[test]
fn check_unit_current_mode_compiles_and_reads_the_mode() {
    let n = |idx: i64, key: &str| node("CheckUnitCurrentMode", json!({"_targetType": "BUFF_OWNER", "_checkCurModeIndex": idx, "_loadCurModeBbKey": key}));
    let g = compile_with(0, "ON_BUFF_START", vec![n(1, "")]).unwrap();
    assert_eq!(g.events[0].1[0], Op::CheckCurMode { at: Role::BuffOwner, mode: 1 });
    // `_loadCurModeBbKey`: GetIntOrDefault(key, index); the probe blackboard has hp_ratio 0.25.
    assert_eq!(compile_with(0, "ON_BUFF_START", vec![n(3, "hp_ratio")]).unwrap().events[0].1[0], Op::CheckCurMode { at: Role::BuffOwner, mode: 0 });
    assert_eq!(compile_with(0, "ON_BUFF_START", vec![n(3, "absent")]).unwrap().events[0].1[0], Op::CheckCurMode { at: Role::BuffOwner, mode: 3 });
    assert!(compile_with(16, "ON_BUFF_START", vec![n(1, "")]).is_err());
    // Run: a unit without component state reads mode 0.
    let Some(mut b) = battle(0) else { return };
    let u = first_enemy(&mut b);
    let cx = Ctx { target: Some(u), ..Default::default() };
    let cur = b.world.comp[u as usize].as_ref().map(|s| i64::from(s.mode)).unwrap_or(0);
    assert!(b.run_list(&cx, &[Op::CheckCurMode { at: Role::Target, mode: cur }]));
    assert!(!b.run_list(&cx, &[Op::CheckCurMode { at: Role::Target, mode: cur + 1 }]));
    assert!(!b.run_list(&Ctx::default(), &[Op::CheckCurMode { at: Role::Target, mode: cur }]));
}

#[test]
fn the_sami_vg_check_compiles_with_the_mode_check() {
    // rogue_3 1-3 sgbow Talent/VGCheck: enemy_common_check_vg = IfElse(
    // CheckContainsBuff vgctrl_s[aura]) -> CheckUnitCurrentMode + SwitchMode.
    let Some(d) = data() else { return };
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_1-3", "rogue_3");
    let refused = |_unused_config: u32| -> Vec<String> {
        let b = Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
        b.level.enemies.iter().filter(|t| t.key.contains("sgbow")).flat_map(|t| t.comp.refused.clone()).collect()
    };
    // The node layer passes; the object now stops at the mode-1 attack
    // profile (SwitchMode 1: mode 1 attack differs from the prefab attack).
    assert!(!refused(0).iter().any(|r| r.contains("VGCheck") && (r.contains("CheckUnitCurrentMode") || r.contains("body not embedded"))), "{:?}", refused(0));
    assert!(refused(16).iter().any(|r| r.contains("VGCheck") && r.contains("CheckUnitCurrentMode")), "{:?}", refused(16));
}

#[test]
fn c19_is_implied_by_an_earlier_baseline() {
    let Some(d) = data() else { return };
    let s = crate::c13_tests::level_snap(SAMI_2_1, "rogue_3");
    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();

    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();

}
