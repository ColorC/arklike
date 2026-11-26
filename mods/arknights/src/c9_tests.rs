//! C9 tests: Nodes.GetActionTarget roles per compile context, the
//! ON_OWNER_KILLED / ON_AFTER_OUTPUT_DAMAGE / ON_OWNER_BLOCKEE_CHANGED buff
//! events, the projectile entity (EmitProjectile + AdvancedApplyDamage) and
//! the SwitchMode node in the new interpreter. The normal-attack flight
//! settle is locked on the basic fixture in tests/battle.rs.

use crate::battle::Battle;
use crate::component::{CBackend, NODES};
use crate::data::{EnemyTemplate, GameData};
use crate::event::{JsonlSink, Side};
use crate::fp::Fp;
use crate::nodes::{Ev, Op, Role};
use crate::snapshot::Snapshot;
use crate::world::Uid;
use serde_json::{json, Value};
use std::sync::OnceLock;

type B = Battle<JsonlSink<Vec<u8>>>;

fn data() -> Option<&'static GameData> {
    static D: OnceLock<Option<GameData>> = OnceLock::new();
    D.get_or_init(|| {
        let root = crate::default_gamedata(&crate::repo_root());
        root.join("excel/character_table.json").is_file().then(|| GameData::load(&root).expect("gamedata"))
    })
    .as_ref()
}

fn topic_table() -> Value {
    let root = crate::default_gamedata(&crate::repo_root());
    serde_json::from_str(&std::fs::read_to_string(root.join("excel/roguelike_topic_table.json")).unwrap()).unwrap()
}

fn snap(topic: &str, stage_id: &str, level_id: &Value) -> Snapshot {
    serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": stage_id, "levelId": level_id, "difficulty": "NORMAL",
        "roguelikeInput": {"shield":0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType":0, "topicId": topic, "seed": 1}},
        "squad": [], "deployScript": [], "maxTicks": 36000
    }))
    .unwrap()
}

/// First level (sweep order) with a template matching `pred` whose carrier
/// the scheduler spawns: (battle, template, owner uid).
fn carrier(pred: impl Fn(&EnemyTemplate) -> bool) -> Option<(B, usize, Uid)> {
    let data = data()?;
    let table = topic_table();
    let mut tried = 0;
    for (topic, d) in table["details"].as_object().unwrap() {
        for (stage_id, st) in d["stages"].as_object().into_iter().flatten() {
            let Ok(mut b) = Battle::new(data, &snap(topic, stage_id, &st["levelId"]), JsonlSink::new(Vec::new()), false) else { continue };
            let Some(t) = b.level.enemies.iter().position(&pred) else { continue };
            for _ in 0..36000 {
                b.tick();
                if let Some(u) = b.live_enemies.iter().copied().find(|&u| b.world.enemy[u as usize].map(|e| e.template as usize) == Some(t)) {
                    return Some((b, t, u));
                }
            }
            tried += 1;
            if tried == 12 {
                return None;
            }
        }
    }
    None
}

fn events(b: &B) -> Vec<Value> {
    String::from_utf8(b.sink.out.clone()).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn probe(b: &mut B, pos: (Fp, Fp)) -> Uid {
    use crate::attributes::{Attr, AttrSet, N_ATTR};
    let mut raw = [Fp::ZERO; N_ATTR];
    raw[Attr::MaxHp.idx()] = Fp::from_int(1_000_000);
    raw[Attr::Atk.idx()] = Fp::from_int(100);
    raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
    raw[Attr::BaseAttackTime.idx()] = Fp::ONE;
    let uid = b.world.spawn(Side::Ally, 0, pos, AttrSet::new(raw));
    b.buffs.ensure_owner(uid);
    b.live_ops.push(uid);
    uid
}

fn no_bb(_: &str) -> Option<f64> {
    None
}

fn no_bs(_: &str) -> Option<String> {
    None
}

/// Register a graph buff spec built from `body` (compiled with `bb`).
fn graph_spec(b: &mut B, key: &str, body: &Value, bb: &dyn Fn(&str) -> Option<f64>) -> u32 {
    let g = crate::nodes::compile(key, body, bb, &no_bs).unwrap_or_else(|e| panic!("{key}: {e}"));
    let mut spec = crate::buff::BuffSpec::simple(key, crate::buff::SourceKind::EnemyTalent, None, Vec::new());
    spec.graph = Some(std::sync::Arc::new(g));
    let sid = b.buffs.register(spec);
    // Battle::new folds the registered graphs' events into the hook mask;
    // a spec registered by the test adds its own.
    b.graph_ev_mask |= b.buffs.specs[sid as usize].graph.as_ref().unwrap().ev_mask();
    sid
}

fn switch_mode(target: &str, mode: i64, from_bb: bool) -> Value {
    json!({"$type": "Torappu.Battle.Action.Nodes+SwitchMode, Assembly-CSharp", "_loadModeFromBlackboard": from_bb, "_modeIndex": mode, "_restartFSM": false, "_restoreDefault": false, "_targetType": target})
}

fn advanced_damage(src: &str, at: &str) -> Value {
    json!({"$type": "Torappu.Battle.Action.Nodes+AdvancedApplyDamage, Assembly-CSharp", "_applyWay": "NONE", "_assignFinalDamageToBB": false, "_assignRealDamageToBB": false,
           "_atkScaleVar": "atk_scale", "_attackType": "NORMAL", "_baseOnHostAtk": false, "_cachedAtkKey": "atk", "_damageType": "PURE", "_defaultAtkScale": 1.0,
           "_emitSourceOnCalculateDamage": false, "_forceUseProjectileCachedAtk": false, "_getCachedAtkFromBlackboard": false, "_ignoreCancelReasonMask": "NONE",
           "_ignoreForSp": false, "_ignoreMissFlag": "NONE", "_modifierKey": "", "_noSource": false, "_onlyUseSourceOnCalculateDamage": false, "_setSharedFlag": false,
           "_sharedFlagIndex": "IS_CONTINUOUS", "_skipModifierEvent": false, "_sourceType": src, "_targetType": at, "_useSourceWhenUseCachedAtk": false})
}

/// EmitProjectile in the shipped field shape (enemy_vtzepl_die) with
/// `_overwriteActions` and the given hit actions.
fn emit(key: &str, src: &str, at: &str, actions: Vec<Value>) -> Value {
    json!({"$type": "Torappu.Battle.Action.Nodes+EmitProjectile, Assembly-CSharp", "_abilityName": "", "_abilityOwner": "SOURCE", "_actions": actions, "_buffDataList": [],
           "_cacheAtkToActions": false, "_emitOnRootTile": false, "_ev": "ON_HIT_OBJECT", "_extraBlackboard": false, "_mountPoint": "MUZZLE", "_overwriteActions": true,
           "_overwriteBlackboard": false, "_overwriteBuffs": false, "_projectileKey": key, "_sourceType": src, "_targetPosFromBB": false, "_targetType": at,
           "_useAbilityFromOther": false, "_useAbilityTileSelector": false, "_useProjectileAsTarget": false, "_useSnapshotAbilityWhenFromBuff": false,
           "_useSourceAsProjectileSource": false, "_useSourceProjectileAsStartPoint": false, "_useTargetAsStartPoint": false, "_useTargetRootTile": false, "_useTileAsTarget": false})
}

fn body(ev: &str, list: Vec<Value>) -> Value {
    json!({"eventToActions": {ev: list}})
}

#[test]
fn action_target_roles_compile_only_where_the_runner_fills_them() {
    if data().is_none() {
        return;
    }
    for n in ["EmitProjectile", "AdvancedApplyDamage", "SwitchMode"] {
        assert_eq!(NODES.iter().find(|x| x.name == n).map(|x| x.backend), Some(CBackend::Stub), "{n}");
    }
    // Buff lists: TARGET (= owner via setMeAsTarget) and SOURCE compile.
    let g = crate::nodes::compile("c9_probe", &body("ON_BUFF_START", vec![switch_mode("TARGET", 1, false), switch_mode("SOURCE", 1, false)]), &no_bb, &no_bs).unwrap();
    assert_eq!(g.ops(Ev::BuffStart).unwrap(), &[Op::SwitchMode { at: Role::Target, mode: 1, restart: false }, Op::SwitchMode { at: Role::Source, mode: 1, restart: false }]);
    // MODIFIER_* only in ON_AFTER_OUTPUT_DAMAGE (ChangeGuard.set_modifier).
    assert!(crate::nodes::compile("c9_probe", &body("ON_BUFF_START", vec![switch_mode("MODIFIER_TARGET", 1, false)]), &no_bb, &no_bs).is_err());
    let g = crate::nodes::compile("c9_probe", &body("ON_AFTER_OUTPUT_DAMAGE", vec![switch_mode("MODIFIER_TARGET", 1, false)]), &no_bb, &no_bs).unwrap();
    assert_eq!(g.ops(Ev::AfterOutputDamage).unwrap(), &[Op::SwitchMode { at: Role::ModifierTarget, mode: 1, restart: false }]);
    // Incomplete MAIN_TARGET / ABILITY_OWNER consumer chain: still refused.
    for r in ["MAIN_TARGET", "ABILITY_OWNER", "MAINBUFF_SOURCE"] {
        assert!(crate::nodes::compile("c9_probe", &body("ON_AFTER_OUTPUT_DAMAGE", vec![switch_mode(r, 1, false)]), &no_bb, &no_bs).is_err(), "{r}");
    }
    // PROJECTILE_* only in projectile hit actions; BUFF_OWNER not there.
    assert!(crate::nodes::compile("c9_probe", &body("ON_BUFF_START", vec![switch_mode("PROJECTILE_SOURCE", 1, false)]), &no_bb, &no_bs).is_err());
    let bb = |k: &str| (k == "atk_scale").then_some(2.0);
    let g = crate::nodes::compile("c9_probe", &body("ON_OWNER_KILLED", vec![emit("projectile_crossbow", "BUFF_OWNER", "BUFF_SOURCE", vec![advanced_damage("PROJECTILE_SOURCE", "TARGET")])]), &bb, &no_bs).unwrap();
    let [Op::EmitProjectile { src: Role::BuffOwner, at: Role::BuffSource, proj, .. }] = g.ops(Ev::OwnerKilled).unwrap() else { panic!("{g:?}") };
    assert_eq!((proj.key.as_str(), proj.speed, proj.area.is_none()), ("projectile_crossbow", Fp::from_int(10), true));
    assert_eq!(proj.actions, vec![Op::AdvancedApplyDamage { src: Role::ProjectileSource, at: Role::Target, dtype: crate::data::DamageType::True, scale: Fp::from_int(2) }]);
    assert!(crate::nodes::compile("c9_probe", &body("ON_OWNER_KILLED", vec![emit("projectile_crossbow", "BUFF_OWNER", "BUFF_SOURCE", vec![advanced_damage("BUFF_OWNER", "TARGET")])]), &bb, &no_bs).is_err(), "no buff in a projectile list");
    // Shipped templates: SwitchMode bb "mode" (literal ), the
    // blockee event, and the EmitProjectile shapes this round refuses.
    let tpl = |k: &str| crate::prefab::get().templates.get(k).and_then(|t| t.body.clone()).unwrap_or_else(|| panic!("{k}"));
    let mode = |k: &str| (k == "mode").then_some(2.0);
    let g = crate::nodes::compile("bldkgt_switch_mode", &tpl("bldkgt_switch_mode"), &mode, &no_bs).unwrap();
    assert_eq!(g.ops(Ev::BuffStart).unwrap(), &[Op::SwitchMode { at: Role::Target, mode: 2, restart: false }]);
    let g = crate::nodes::compile("bldkgt_switch_mode", &tpl("bldkgt_switch_mode"), &no_bb, &no_bs).unwrap();
    assert_eq!(g.ops(Ev::BuffStart).unwrap(), &[Op::SwitchMode { at: Role::Target, mode: 0, restart: false }], "no bb key: `_modeIndex`");
    let g = crate::nodes::compile("dselec_tr_1", &tpl("dselec_tr_1"), &no_bb, &no_bs).unwrap();
    assert!(g.ops(Ev::OwnerBlockeeChanged).is_some());
    assert!(crate::nodes::compile("enemy_dybgzd_projectile_on_killed", &tpl("enemy_dybgzd_projectile_on_killed"), &no_bb, &no_bs).is_err());
    // Its EmitProjectile alone: the hit actions come from the ability.
    let node = tpl("enemy_dybgzd_projectile_on_killed")["eventToActions"]["ON_OWNER_KILLED"][1]["_failNodes"][0].clone();
    let e = crate::nodes::compile("c9_probe", &body("ON_OWNER_KILLED", vec![node]), &no_bb, &no_bs).unwrap_err();
    assert!(e.contains("GetProjectileActions"), "{e}");
    let g = crate::nodes::compile("enemy_vtzepl_die", &tpl("enemy_vtzepl_die"), &no_bb, &no_bs).unwrap();
    assert!(matches!(g.ops(Ev::OwnerKilled).unwrap(), [Op::EnemyProjectilePayload{plan,actions,..}]
        if plan.key=="projectile_enemy_vtzepl_die" && plan.life==Some(Fp::from_data(0.5)) && !actions.is_empty()));
    let e=crate::nodes::compile("c9_probe", &body("ON_OWNER_KILLED",vec![emit("projectile_missing_source_asset","BUFF_OWNER","BUFF_SOURCE",vec![advanced_damage("PROJECTILE_SOURCE","TARGET")])]),&no_bb,&no_bs).unwrap_err();
    assert!(e.contains("unknown"),"{e}");
}

#[test]
fn owner_killed_emits_a_projectile_that_flies_then_applies_its_damage_at_the_reach() {
    if data().is_none() {
        return;
    }
    let Some((mut b, _t, u)) = carrier(|t| t.talents.is_empty()) else { panic!("a spawned enemy") };
    let pu = b.world.pos[u as usize];
    let p = probe(&mut b, (pu.0 + Fp::from_int(2), pu.1));
    let bb = |k: &str| (k == "atk_scale").then_some(2.0);
    let sid = graph_spec(&mut b, "c9_probe_killed", &body("ON_OWNER_KILLED", vec![emit("projectile_crossbow", "BUFF_OWNER", "BUFF_SOURCE", vec![advanced_damage("PROJECTILE_SOURCE", "TARGET")])]), &bb);
    b.add_buff(sid, u, Some(p)).expect("added");
    let atk = b.world.stats[u as usize].atk;
    let h0 = b.world.hp[p as usize];
    b.sink.out.clear();
    b.kill(u, None);
    assert!(!b.world.alive[u as usize]);
    assert_eq!(b.projectiles.len(), 1, "ON_OWNER_KILLED ran before the owner's buffs were cleared");
    let ev = events(&b);
    let em: Vec<&Value> = ev.iter().filter(|e| e["kind"] == "projectile_emit").collect();
    assert_eq!(em.len(), 1);
    assert_eq!((em[0]["src"]["uid"].clone(), em[0]["dst"]["uid"].clone(), em[0]["logic"]["key"].clone()), (json!(u), json!(p), json!("projectile_crossbow")));
    // 2 tiles at 10 tiles/s: 0.2 s of flight, no packet before the reach.
    let per_s = (Fp::ONE.to_f64() / b.dt.to_f64()).round() as usize;
    let mut reach = None;
    for i in 1..=per_s {
        b.projectiles_tick();
        if b.projectiles.is_empty() {
            reach = Some(i);
            break;
        }
        assert_eq!(b.world.hp[p as usize], h0, "in flight at update {i}");
    }
    let n = reach.expect("reached");
    let expect = (2.0 / (10.0 * b.dt.to_f64())).ceil() as usize;
    assert!(n == expect || n == expect + 1, "flight updates {n} vs {expect}");
    assert_eq!(h0 - b.world.hp[p as usize], atk.mul(Fp::from_int(2)), "PURE, scale bb[atk_scale] x the projectile source's atk");
    let ev = events(&b);
    let r: Vec<&Value> = ev.iter().filter(|e| e["kind"] == "projectile_reach").collect();
    assert_eq!((r.len(), r[0]["logic"]["hits"].clone(), r[0]["logic"]["reason"].clone()), (1, json!(1), json!("reached")));
    let d: Vec<&Value> = ev.iter().filter(|e| e["kind"] == "damage_settle" && e["dst"]["uid"] == json!(p)).collect();
    assert_eq!(d.len(), 1);
    assert_eq!(d[0]["src"]["uid"], json!(u));
    // A trace target dead before the reach: dropped without a packet.
    let q = probe(&mut b, (pu.0 + Fp::from_int(3), pu.1));
    let spec = std::sync::Arc::new(crate::nodes::ProjSpec { key: "projectile_crossbow".into(), speed: Fp::from_int(10), area: None, actions: Vec::new(), reached_actions: Vec::new(), hits: None });
    b.spawn_projectile(spec, Some(p), q, pu, crate::systems::projectile::Payload::Actions);
    b.projectiles_tick();
    b.kill(q, None);
    b.projectiles_tick();
    assert!(b.projectiles.is_empty());
    let ev = events(&b);
    assert_eq!(ev.iter().filter(|e| e["kind"] == "projectile_reach").last().unwrap()["logic"]["reason"], json!("target_lost"));
}

#[test]
fn after_output_damage_runs_on_the_source_buffs_with_the_packet_as_modifier() {
    if data().is_none() {
        return;
    }
    let child = json!({"$type": "Torappu.Battle.Action.Nodes+CreateBuff, Assembly-CSharp",
        "_buff": {"attributes": {"abnormalFlags": [], "abnormalImmunes": [], "abnormalAntis": [], "abnormalCombos": [], "abnormalComboImmunes": [],
                                 "attributeModifiers": [{"attributeType": "ATK", "formulaItem": "ADDITION", "value": 0.0, "loadFromBlackboard": true}]},
                  "overrideOnEventPriority": true, "onEventPriority": 0, "buffKey": "c9_probe_mark", "loadFromDB": false, "templateKey": "empty", "disableOverride": false, "overrideKey": null, "overrideType": "STACK",
                  "maxStackCnt": 99, "refreshRemainingTimeWhenStackMax": false, "clearAllStackCntWhenTimeUp": false, "maxValidStackCnt": -1, "independentCharacterSource": false,
                  "lifeTimeType": "INFINITY", "durationKey": "none", "lifeTime": 0.0, "triggerLifeType": "IMMEDIATELY", "triggerCnt": 0, "triggerInterval": -1.0,
                  "waitFirstTriggerInterval": true, "firstTriggerInterval": -1.0, "priority": -1, "blackboard": []},
        "_buffOwner": "MODIFIER_TARGET", "_useSpecialBuffSource": false, "_specialBuffSource": "BUFF_SOURCE",
        "_isDerivedBuff": false, "_finishDerivedBuffIfParentFinish": false,
        "_inherateSourceProjectileFromParentBuff": false, "_hookEffectKeyFromSourceProjectile": false});
    let Some((mut b, _t, u)) = carrier(|t| t.talents.is_empty()) else { panic!("a spawned enemy") };
    let pu = b.world.pos[u as usize];
    let p = probe(&mut b, pu);
    b.world.hp[u as usize] = Fp::from_int(1_000_000);
    let bb = |k: &str| (k == "atk").then_some(5.0);
    let sid = graph_spec(&mut b, "c9_probe_aod", &body("ON_AFTER_OUTPUT_DAMAGE", vec![child]), &bb);
    b.add_buff(sid, u, Some(u)).expect("added");
    let marks = |b: &B, o: Uid| b.buffs.insts.iter().filter(|i| i.owner == o && !i.finished && b.buffs.specs[i.spec as usize].key == "c9_probe_mark").map(|i| i.stack as i64).sum::<i64>();
    let atk0 = b.world.stats[p as usize].atk;
    b.deal_damage(p, u, Fp::from_int(10), crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
    assert_eq!(marks(&b, p) + marks(&b, u), 0, "the owner took the packet: its ON_AFTER_OUTPUT_DAMAGE does not run");
    b.deal_damage(u, p, Fp::from_int(10), crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
    assert_eq!(marks(&b, p), 1, "MODIFIER_TARGET = the packet's target");
    b.deal_damage(u, p, Fp::from_int(10), crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
    assert_eq!(marks(&b, p), 2);
    assert_eq!(b.world.stats[p as usize].atk, atk0 + Fp::from_int(10), "two stacks of +bb[atk]");
    assert_eq!(marks(&b, u), 0);
}

#[test]
fn owner_blockee_changed_runs_on_block_gain_and_loss() {
    if data().is_none() {
        return;
    }
    let Some((mut b, _t, u)) = carrier(|t| t.talents.is_empty()) else { panic!("a spawned enemy") };
    let pu = b.world.pos[u as usize];
    let p = probe(&mut b, pu);
    let tpl = crate::prefab::get().templates.get("dselec_tr_1").and_then(|t| t.body.clone()).unwrap();
    let sid = graph_spec(&mut b, "dselec_tr_1", &tpl, &no_bb);
    b.add_buff(sid, u, Some(u)).expect("added");
    let derived = |b: &B| b.buffs.insts.iter().filter(|i| i.owner == u && !i.finished && b.buffs.specs[i.spec as usize].key == "dselec_tr_1[derived]").count();
    assert_eq!(derived(&b), 0);
    b.world.blocked_by[u as usize] = Some(p);
    b.blockee_changed(p, u);
    assert_eq!(derived(&b), 1, "blocked: IfElse(CheckBlocked) -> CreateBuff");
    b.world.blocked_by[u as usize] = None;
    b.blockee_changed(p, u);
    assert_eq!(derived(&b), 0, "released: FinishBuffsById");
}

#[test]
fn switch_mode_node_swaps_the_mode_objects_of_its_target() {
    if data().is_none() {
        return;
    }
    let moded = |x: &EnemyTemplate| x.comp.abilities.iter().any(|a| a.mode.is_some_and(|m| m > 0) && !a.kind.buffs().is_empty());
    let Some((mut b, t, u)) = carrier(moded) else { panic!("a level with a moded enemy") };
    let m = b.level.enemies[t].comp.abilities.iter().find_map(|a| a.mode.filter(|&m| m > 0)).unwrap();
    assert_eq!(b.world.comp[u as usize].as_ref().map(|s| s.mode), Some(0));
    let sid = graph_spec(&mut b, "c9_probe_switch", &body("ON_BUFF_START", vec![switch_mode("TARGET", 0, true)]), &|k: &str| (k == "mode").then_some(m as f64));
    b.sink.out.clear();
    b.add_buff(sid, u, Some(u)).expect("added");
    assert_eq!(b.world.comp[u as usize].as_ref().map(|s| s.mode), Some(m), "bb[mode] = {m}");
    let ev = events(&b);
    let mc: Vec<&Value> = ev.iter().filter(|e| e["kind"] == "mode_change").collect();
    assert_eq!(mc.len(), 1);
    assert_eq!(mc[0]["logic"]["to"], json!(m));
    // An operator target is not a moded enemy: no switch.
    let pu = b.world.pos[u as usize];
    let p = probe(&mut b, pu);
    let s2 = graph_spec(&mut b, "c9_probe_switch2", &body("ON_BUFF_START", vec![switch_mode("TARGET", 1, false)]), &no_bb);
    b.add_buff(s2, p, Some(u));
    assert_eq!(events(&b).iter().filter(|e| e["kind"] == "mode_change").count(), 1);
}
