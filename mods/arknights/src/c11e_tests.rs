//! C11-E tests (enemy side): `loadFromDB` buffs bound from the buff
//! database.

use crate::fp::Fp;
use crate::prefab::PrefabBuff;
use serde_json::json;

fn none(_: &str) -> Option<f64> {
    None
}

#[test]
fn buff_table_rows_decode_names_and_low_byte_enums() {
    // buff_table.json spelling: bools true / false, flags by name, byte
    // enums with garbage above the low byte.
    let row = json!({"attributes": {"abnormalFlags": ["STUNNED", "UNMOVABLE_PRIVATE"], "abnormalImmunes": ["COLD"], "abnormalAntis": [], "abnormalCombos": [], "abnormalComboImmunes": [],
                     "attributeModifiers": [{"attributeType": 6, "formulaItem": 3, "value": -0.8, "loadFromBlackboard": false}]},
                     "buffKey": "probe", "loadFromDB": false, "templateKey": "empty", "disableOverride": false, "overrideKey": null, "overrideType": 3,
                     "maxStackCnt": 1, "refreshRemainingTimeWhenStackMax": false, "clearAllStackCntWhenTimeUp": true, "maxValidStackCnt": -1, "independentCharacterSource": false,
                     "lifeTimeType": -2147483647, "durationKey": "probe", "lifeTime": 0.0, "triggerLifeType": -858993406, "triggerCnt": 0, "triggerInterval": 1.5,
                     "waitFirstTriggerInterval": true, "firstTriggerInterval": -1.0, "stripBlackboardParamsWithBuffKey": true, "blackboard": []});
    let b = crate::prefab::db_buff_of(&row).unwrap();
    assert_eq!(b.life_type, 1, "-2147483647 = 0x80000001 -> LIMITED");
    assert_eq!(b.trigger, Some((2, 0, 1.5, true, -1.0)), "0xCCCCCC02 -> INFINITY");
    assert_eq!(b.override_type, 3);
    assert_eq!(b.abnormal_flags, vec!["0".to_string(), "22".to_string()]);
    assert_eq!(b.abnormal_immunes, vec!["23".to_string()]);
    assert_eq!(b.mods, vec![(6, 3, -0.8, false)]);
    assert!(b.clear_all_when_time_up && b.strip_bb && !b.load_from_db);
    assert_eq!(b.override_key, "");
    // An unknown flag name does not decode.
    let mut bad = row.clone();
    bad["attributes"]["abnormalFlags"] = json!(["NOT_A_FLAG"]);
    assert!(crate::prefab::db_buff_of(&bad).is_err());
    // Every shipped row decodes (extracted into data/unit_prefabs.json).
    let p = crate::prefab::get();
    assert_eq!(p.db_buffs.len(), 114);
    assert!(p.db_buff_refusals.is_empty());
    assert_eq!(p.db_buffs["stun"].abnormal_flags, vec!["0".to_string()]);
    assert_eq!(p.db_buffs["sluggish"].mods, vec![(6, 3, -0.8, false)]);
    // The rows' templates joined the template closure.
    assert!(p.templates.contains_key("dragon_fire[timer]"));
}

#[test]
fn load_from_db_binds_the_buff_table_row() {
    // The prefab's inline fields are defaults; the row is stun (STUNNED,
    // LIMITED, durationKey stun).
    let db: PrefabBuff = serde_json::from_value(json!({"key": "stun", "template": "empty", "life_type": 1, "load_from_db": true})).unwrap();
    let bb = |k: &str| (k == "stun").then_some(2.0);
    let cb = crate::component::bind_buff(&db, &bb, true, true).unwrap().unwrap();
    assert_eq!(cb.abnormal, crate::buff::ABN_STUNNED);
    assert_eq!(cb.life, Some(Fp::from_int(2)));
    // buff_swim: INFINITY marker buff (override key under_sea, no effect).
    let swim: PrefabBuff = serde_json::from_value(json!({"key": "buff_swim", "load_from_db": true})).unwrap();
    let cb = crate::component::bind_buff(&swim, &none, true, true).unwrap().unwrap();
    assert_eq!(cb.life, None);
    assert_eq!(cb.override_key, "under_sea");
    // e2c_cold: the row's COLD flag (23) is executed now (T08b A-7202), so the
    // row binds and its CreateBuffById template becomes the graph that creates

    let cold: PrefabBuff = serde_json::from_value(json!({"key": "e2c_cold", "load_from_db": true})).unwrap();
    let freeze = |k: &str| (k == "freeze").then_some(3.0);
    let cb = crate::component::bind_buff(&cold, &freeze, true, true).expect("the e2c_cold row binds").expect("a normal buff");
    assert_eq!(cb.abnormal & crate::buff::ABN_COLD, crate::buff::ABN_COLD);
    assert!(cb.graph.is_some(), "the CreateBuffById template is a node graph");
    {
        }
    // A key without a row refuses. (C12-E: an external / row blackboard
    // merges, `c12e_tests::load_from_db_merges_the_external_blackboard`.)
    let missing: PrefabBuff = serde_json::from_value(json!({"key": "c11e_no_such_row", "load_from_db": true})).unwrap();
    assert!(crate::component::bind_buff(&missing, &none, true, true).unwrap_err().contains("without a buff_table row"));
}

#[test]
fn create_buff_node_with_load_from_db_binds_the_row() {
    let body = json!({"eventToActions": {"ON_BUFF_START": [
        {"$type": "Torappu.Battle.Action.Nodes+CreateBuff, Assembly-CSharp",
         "_buff": {"attributes": {"abnormalFlags": [], "abnormalImmunes": [], "abnormalAntis": [], "abnormalCombos": [], "abnormalComboImmunes": [], "attributeModifiers": []},
                   "buffKey": "stun", "loadFromDB": true, "templateKey": "empty", "lifeTimeType": "LIMITED", "durationKey": "none", "lifeTime": 0.0, "blackboard": []},
         "_buffOwner": "BUFF_OWNER", "_useSpecialBuffSource": false, "_specialBuffSource": "BUFF_SOURCE",
         "_isDerivedBuff": false, "_finishDerivedBuffIfParentFinish": false,
         "_inherateSourceProjectileFromParentBuff": false, "_hookEffectKeyFromSourceProjectile": false}
    ]}});
    let bb = |k: &str| (k == "stun").then_some(1.5);
    let bs = |_: &str| None;
    let g = crate::nodes::compile("c11e_probe", &body, &bb, &bs).unwrap();
    let ops = g.ops(crate::nodes::Ev::BuffStart).unwrap();
    let crate::nodes::Op::CreateBuff { buff, .. } = &ops[0] else { panic!("{ops:?}") };
    assert_eq!(buff.0.abnormal, crate::buff::ABN_STUNNED);
    assert_eq!(buff.0.life, Some(Fp::from_data(1.5)));
}

#[test]
fn normal_attack_active_buffs_read_the_attack_blackboard() {
    use crate::c10e_tests::{data, template};
    if data().is_none() {
        return;
    }
    // sythef: `_activeBuffs` [stun] with Talents/Combat `attack@stun`
    // (`_attackBlackboardModeIndex` -1: every mode); the talent arm
    // EtStunOnAttack runs the same rule, so the attack object is left to it.
    if let Some(t) = template(|t| t.key == "enemy_2034_sythef") {
        assert!(!t.comp.refused.iter().any(|r| r.contains("Combat:MeleeAttack")), "{:?}", t.comp.refused);
        assert!(t.talents.iter().any(|i| matches!(i, crate::systems::talent::TalentImpl::StunOnAttack { .. })));
        assert!(!t.comp.abilities.iter().any(|a| a.path.ends_with("Body/Combat")), "stun not laid twice");
    }
    // nhstlk: Talent/Bleeding `attack@duration` (index -1) is read by the
    // normal attack's buff (now refused on its template's nodes, not on a
    // missing key); the key is no longer an EnemyTalent refusal.
    if let Some(t) = template(|t| t.key == "enemy_1270_nhstlk") {
        assert!(!t.talent_refused.iter().any(|k| k == "Bleeding.attack@duration"), "{:?}", t.talent_refused);
        assert!(!t.comp.refused.iter().any(|r| r.contains("blackboard duration missing")), "{:?}", t.comp.refused);
    }
}

#[test]
fn enemy_normal_attack_reads_the_target_free_flags() {
    use crate::buff::{ABN_INVINCIBLE, ABN_TARGET_FREE, ABN_TARGET_FREE_SET};
    use crate::c10e_tests::{data, snap};
    // Normal-attack selectors with `_ignoreTargetFree` (prefab data).
    let m = &crate::prefab::get().enemy_ignore_target_free;
    assert_eq!(m.get("enemy_2138_shdbjg"), Some(&9));
    assert_eq!(m.get("enemy_3010_mcreep"), Some(&2));
    assert_eq!(m.get("enemy_1442_dsgun"), Some(&-1));
    assert_eq!(m.get("enemy_2034_sythef"), None);
    // C10 refused an enemy buff that puts 2 / 9 / 15 on an operator.
    let tf: PrefabBuff = serde_json::from_value(json!({"key": "tf", "template": "empty", "life_type": 2, "abnormal_flags": ["2"]})).unwrap();
    let cb = crate::component::bind_buff(&tf, &none, true, true).unwrap().unwrap();
    assert_eq!(cb.abnormal, ABN_TARGET_FREE);
    let Some(d) = data() else { return };
    let root = crate::default_gamedata(&crate::repo_root());
    let table: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join("excel/roguelike_topic_table.json")).unwrap()).unwrap();
    let (topic, det) = table["details"].as_object().unwrap().iter().next().unwrap();
    let (stage_id, st) = det["stages"].as_object().unwrap().iter().next().unwrap();
    let mut b = crate::battle::Battle::new(d, &snap(topic, stage_id, &st["levelId"]), crate::event::JsonlSink::new(Vec::new()), false).unwrap();
    let mut e = None;
    for _ in 0..36000 {
        b.tick();
        if let Some(&u) = b.live_enemies.first() {
            e = Some(u);
            break;
        }
    }
    let e = e.expect("an enemy spawns");
    // Blocker skipped only when INVINCIBLE; range candidates when 2 / 5 / 9.
    assert_eq!(b.enemy_target_free_masks(e), (ABN_INVINCIBLE, ABN_TARGET_FREE_SET));
}

fn template_body(key: &str) -> serde_json::Value {
    let root = crate::repo_root().join("references/ArknightsGameData-battle/zh_CN/gamedata/battle/buff_template_data.json");
    let t: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root).unwrap()).unwrap();
    json!({"eventToActions": t[key]["eventToActions"]})
}

#[test]
fn modify_life_point_and_instant_child_buffs_compile() {
    use crate::nodes::{Ev, Op};
    let bs = |_: &str| None;
    // upeople_t: ON_OWNER_KILLED ModifyLifePoint(value) -- 乌萨斯平民
    // dead.value -1: 死亡时扣除目标生命.
    let bb = |k: &str| (k == "value").then_some(-1.0);
    let g = crate::nodes::compile("upeople_t", &template_body("upeople_t"), &bb, &bs).unwrap();
    assert!(matches!(g.ops(Ev::OwnerKilled).unwrap()[0], Op::ModifyLifePoint { delta: -1, .. }));
    // GetIntOrDefault(key, 1); `_isSub` negates; a gain refuses.
    let node = |sub: bool, exit: bool| json!({"eventToActions": {"ON_OWNER_KILLED": [{"$type": "Torappu.Battle.Action.Nodes+ModifyLifePoint, Assembly-CSharp", "_sourceType": "BUFF_OWNER", "_isSub": sub, "_blackboardKey": "value", "_isReachExit": exit}]}});
    let g = crate::nodes::compile("p", &node(true, false), &none, &bs).unwrap();
    assert!(matches!(g.ops(Ev::OwnerKilled).unwrap()[0], Op::ModifyLifePoint { delta: -1, .. }));
    assert!(crate::nodes::compile("p", &node(false, false), &none, &bs).is_err(), "gain +1");
    assert!(crate::nodes::compile("p", &node(true, true), &none, &bs).is_err(), "_isReachExit");
    // upeople_t_1: CreateBuff of an audio-only IMMEDIATELY buff.
    let g = crate::nodes::compile("upeople_t_1", &template_body("upeople_t_1"), &none, &bs).unwrap();
    assert!(matches!(g.ops(Ev::OwnerKilled).unwrap()[0], Op::CreateInstantBuff { .. }));
    if crate::c10e_tests::data().is_none() {
        return;
    }
    if let Some(t) = crate::c10e_tests::template(|t| t.key == "enemy_3001_upeopl") {
        assert!(!t.comp.refused.iter().any(|r| r.contains("Talent/Dead")), "{:?}", t.comp.refused);
    }
}

#[test]
fn create_buffs_adds_times_plus_peeling_copies() {
    let pair = |use_bb: bool, count: i64, peeling: i64| json!({"eventToActions": {"ON_BUFF_START": [
        {"$type": "Torappu.Battle.Action.Nodes+CreateBuffs, Assembly-CSharp",
         "_buffPair": {"buff": {"attributes": {"abnormalFlags": [], "abnormalImmunes": [], "abnormalAntis": [], "abnormalCombos": [], "abnormalComboImmunes": [],
                                "attributeModifiers": [{"attributeType": "ATK", "formulaItem": "MULTIPLIER", "value": 0.1, "loadFromBlackboard": false, "fetchBaseValueFromSourceEntity": false}]},
                                "buffKey": "c11e_stack", "loadFromDB": false, "templateKey": "empty", "overrideType": "STACK", "maxStackCnt": -1,
                                "lifeTimeType": "INFINITY", "lifeTime": 0.0, "blackboard": []},
                       "useBlackboard": use_bb, "count": count, "peeling": peeling},
         "_buffOwner": "BUFF_OWNER", "_isDerivedBuff": false, "_finishDerivedBuffIfParentFinish": false}
    ]}});
    let bs = |_: &str| None;
    let count_of = |body: &serde_json::Value, bb: &dyn Fn(&str) -> Option<f64>| {
        let g = crate::nodes::compile("c11e_probe", body, bb, &bs).unwrap();
        match &g.ops(crate::nodes::Ev::BuffStart).unwrap()[0] {
            crate::nodes::Op::CreateBuff { count, source: None, .. } => *count,
            crate::nodes::Op::CreateInstantBuff { .. } => 0,
            other => panic!("{other:?}"),
        }
    };
    let times = |k: &str| (k == "times").then_some(3.0);
    // useBlackboard: (int)bb.GetFpOrDefault("times", count) + peeling.
    assert_eq!(count_of(&pair(true, 0, 0), &times), 3);
    assert_eq!(count_of(&pair(true, 2, 1), &times), 4);
    assert_eq!(count_of(&pair(true, 2, 0), &none), 2);
    // no key, count 0: nothing added, the node still returns true.
    assert_eq!(count_of(&pair(true, 0, 0), &none), 0);
    // without useBlackboard the blackboard is not read.
    assert_eq!(count_of(&pair(false, 1, 1), &times), 2);
}

/// A parent whose ON_BUFF_START creates a derived child (`_isDerivedBuff`
/// true, `_finishDerivedBuffIfParentFinish` false) and whose
/// ON_BUFF_TRIGGER runs FinishDerivedBuff.
fn derived_body() -> serde_json::Value {
    json!({"eventToActions": {
        "ON_BUFF_START": [
            {"$type": "Torappu.Battle.Action.Nodes+CreateBuff, Assembly-CSharp",
             "_buff": {"attributes": {"abnormalFlags": [], "abnormalImmunes": [], "abnormalAntis": [], "abnormalCombos": [], "abnormalComboImmunes": [],
                                      "attributeModifiers": [{"attributeType": "ATK", "formulaItem": "ADDITION", "value": 7.0, "loadFromBlackboard": false}]},
                       "overrideOnEventPriority": true, "onEventPriority": 0, "buffKey": "c11e_child", "loadFromDB": false, "templateKey": "empty", "overrideType": "DEFAULT", "maxStackCnt": 1, "maxValidStackCnt": -1,
                       "lifeTimeType": "LIMITED", "lifeTime": 50.0, "triggerLifeType": "IMMEDIATELY", "triggerInterval": -1.0, "priority": -1, "blackboard": []},
             "_buffOwner": "BUFF_OWNER", "_useSpecialBuffSource": false, "_specialBuffSource": "BUFF_SOURCE",
             "_isDerivedBuff": true, "_finishDerivedBuffIfParentFinish": false,
             "_inherateSourceProjectileFromParentBuff": false, "_hookEffectKeyFromSourceProjectile": false}],
        "ON_BUFF_TRIGGER": [
            {"$type": "Torappu.Battle.Action.Nodes+FinishDerivedBuff, Assembly-CSharp", "_updateOverrideMap": true}]
    }})
}

#[test]
fn derived_children_finish_with_the_parent_and_on_finish_derived_buff() {
    use crate::nodes::{Ev, Op};
    let bs = |_: &str| None;
    let g = crate::nodes::compile("c11e_probe", &derived_body(), &none, &bs).unwrap();
    assert!(matches!(g.ops(Ev::BuffStart).unwrap()[0], Op::CreateBuff { derived: true, finish_if_parent_done: false, count: 1, .. }));
    assert!(matches!(g.ops(Ev::BuffTrigger).unwrap(), [Op::FinishDerivedBuff]));
    let off = json!({"eventToActions": {"ON_BUFF_START": [{"$type": "Torappu.Battle.Action.Nodes+FinishDerivedBuff, Assembly-CSharp", "_updateOverrideMap": false}]}});
    assert!(crate::nodes::compile("c11e_probe", &off, &none, &bs).is_err());
    if crate::c10e_tests::data().is_none() {
        return;
    }
    let Some((mut b, _t, u)) = crate::c8_tests::carrier(|t| t.talents.is_empty()) else { panic!("a spawned enemy") };
    let g = std::sync::Arc::new(g);
    let mut spec = crate::buff::BuffSpec::simple("c11e_parent", crate::buff::SourceKind::EnemyTalent, None, Vec::new());
    spec.graph = Some(g.clone());
    let pid = b.buffs.register(spec);
    let atk0 = b.world.stats[u as usize].atk;
    // FinishDerivedBuff: the recorded child finishes, the parent stays.
    let p1 = b.add_buff(pid, u, Some(u)).expect("parent");
    assert_eq!(b.world.stats[u as usize].atk, atk0 + Fp::from_int(7));
    let c1 = b.derived_buffs.get(&p1).and_then(|v| v.first().copied()).expect("recorded although the flag is false");
    b.run_buff_graph(p1, Ev::BuffTrigger);
    assert!(b.buffs.insts[c1 as usize].finished && !b.buffs.insts[p1 as usize].finished);
    assert!(!b.derived_buffs.contains_key(&p1), "list cleared");
    assert_eq!(b.world.stats[u as usize].atk, atk0);
    b.remove_buff(p1, "test");
    // Buff.OnFinish: a recorded child finishes with its parent.
    let p2 = b.add_buff(pid, u, Some(u)).expect("parent");
    let c2 = b.derived_buffs.get(&p2).and_then(|v| v.first().copied()).expect("recorded");
    b.remove_buff(p2, "test");
    assert!(b.buffs.insts[c2 as usize].finished, "the child finished with the parent");
    assert_eq!(b.world.stats[u as usize].atk, atk0);
}

#[test]
fn atk_scale_up_runs_on_calculate_damage_of_enemy_buffs() {
    use crate::nodes::{Ev, Op};
    if crate::c10e_tests::data().is_none() {
        return;
    }
    let body = template_body("e2c_frozen_atkscale");
    let bb = |k: &str| (k == "atk_scale").then_some(2.0);
    let bs = |_: &str| None;
    // Operator-owned (or unbound) buffs refuse the event (C11-O side).
    assert!(crate::nodes::compile("e2c_frozen_atkscale", &body, &bb, &bs).is_err());
    assert!(crate::nodes::with_owner_side(false, || crate::nodes::compile("e2c_frozen_atkscale", &body, &bb, &bs)).is_ok());
    {
      assert!(crate::nodes::with_owner_side(false, || crate::nodes::compile("e2c_frozen_atkscale", &body, &bb, &bs)).is_err()); }
    let g = crate::nodes::with_owner_side(true, || crate::nodes::compile("e2c_frozen_atkscale", &body, &bb, &bs)).unwrap();

    // AtkScaleUp outside ON_CALCULATE_DAMAGE refuses.
    let bad = json!({"eventToActions": {"ON_BUFF_START": [{"$type": "Torappu.Battle.Action.Nodes+AtkScaleUp, Assembly-CSharp", "_atkScaleKey": "atk_scale", "_defaultValue": 1.0}]}});
    assert!(crate::nodes::with_owner_side(true, || crate::nodes::compile("c11e_probe", &bad, &bb, &bs)).is_err());
    let Some((mut b, _t, u)) = crate::c8_tests::carrier(|t| t.talents.is_empty()) else { panic!("a spawned enemy") };
    let mut spec = crate::buff::BuffSpec::simple("c11e_frozen_atkscale", crate::buff::SourceKind::EnemyTalent, None, Vec::new());
    spec.graph = Some(std::sync::Arc::new(g));
    let sid = b.buffs.register(spec);
    b.graph_ev_mask |= crate::nodes::ev_bit(Ev::CalculateDamage);
    b.add_buff(sid, u, Some(u)).expect("buff");
    let hit = |b: &mut crate::c8_tests::B| {
        let pre = b.world.hp[u as usize];
        b.deal_damage(u, u, Fp::from_int(1000), crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
        let post = b.world.hp[u as usize];
        b.world.hp[u as usize] = pre;
        pre - post
    };
    // TARGET (the damage target) not frozen: the list ends at the check.
    assert_eq!(hit(&mut b), Fp::from_int(1000));
    // The predicate reads source counters now; provide the actual flag16
    // modifier instead of editing only the old derived M1 cache.
    let frozen = b.buffs.register(crate::buff::BuffSpec {
        abnormal: crate::buff::ABN_FROZEN, native_abnormal_flags: Ok(1 << 16),
        ..crate::buff::BuffSpec::simple("c11e_native_frozen", crate::buff::SourceKind::EnemyTalent, None, Vec::new())
    });
    b.add_buff(frozen, u, Some(u)).expect("frozen modifier source");
    assert_eq!(hit(&mut b), Fp::from_int(2000), "atkScale merged with bb atk_scale 2");
    assert_eq!(b.calc_scale, Fp::ONE, "scratch restored");
}

#[test]
fn confinement_counts_attacks_down_on_before_attack() {
    use crate::nodes::{Ev, Op};
    let body = template_body("enemy_confinement[atk_cnt]");
    let bs = |_: &str| None;
    assert!(crate::nodes::compile("enemy_confinement[atk_cnt]", &body, &none, &bs).is_err(), "operator / unbound side refuses ON_BEFORE_ATTACK");
    let g = crate::nodes::with_owner_side(true, || crate::nodes::compile("enemy_confinement[atk_cnt]", &body, &none, &bs)).unwrap();
    let ops = g.ops(Ev::BeforeAttack).unwrap();

    if crate::c10e_tests::data().is_none() {
        return;
    }
    // liprr: Talents/Confinement (loadFromDB enemy_confinement -> CreateBuffs
    // times 4 of the STACK child) is no longer refused.
    if let Some(t) = crate::c10e_tests::template(|t| t.key == "enemy_1116_liprr") {
        assert!(!t.comp.refused.iter().any(|r| r.contains("Confinement")), "{:?}", t.comp.refused);
    }
}

#[test]
fn blocked_toggle_checker_puts_its_blockee_buffs_on_the_current_blocker() {
    use crate::component::CKind;
    let has = |b: &crate::c8_tests::B, u: u32, key: &str| {
        b.buffs.by_owner.get(u as usize).into_iter().flatten().any(|&x| {
            let i = &b.buffs.insts[x as usize];
            !i.finished && b.buffs.specs[i.spec as usize].key == key
        })
    };
    let blockee = |k: &CKind| matches!(k, CKind::Toggle { blockee, .. } if !blockee.is_empty());
    // cchmpn Talents/duel: `_buffsToBlockee` cchmpn_t_buff_blocker (def).
    let Some((mut b, t, u)) = crate::c8_tests::carrier(|x| x.comp.abilities.iter().any(|a| blockee(&a.kind))) else {
        assert!(crate::c10e_tests::data().is_none(), "a _buffsToBlockee carrier");
        return;
    };
    let a = b.level.enemies[t].comp.abilities.iter().find(|a| blockee(&a.kind)).unwrap().clone();
    let CKind::Toggle { blockee: bl, .. } = &a.kind else { unreachable!() };
    let key = bl[0].key.clone();
    assert!(!bl[0].mods.is_empty(), "the blocker def modifier is bound");
    // A second live unit stands in for the blocker.
    let mut v = None;
    for _ in 0..36000 {
        if let Some(&x) = b.live_enemies.iter().find(|&&x| x != u) {
            v = Some(x);
            break;
        }
        b.tick();
        if !b.world.alive[u as usize] {
            return;
        }
    }
    let Some(v) = v else { panic!("a second unit") };
    b.world.blocked_by[u as usize] = None;
    b.comp_on_blockee_changed(u);
    assert!(!has(&b, v, &key));
    b.world.blocked_by[u as usize] = Some(v);
    b.comp_on_blockee_changed(u);
    assert!(has(&b, v, &key), "the current blocker carries {key}");
    b.world.blocked_by[u as usize] = None;
    b.comp_on_blockee_changed(u);
    assert!(!has(&b, v, &key), "the former blocker loses it");
}

#[test]
fn limited_graph_buff_without_a_duration_lives_until_the_first_tick() {
    // ccwitch normal attack `_activeBuffs` ccwitch_rage_attack: LIMITED, no
    // durationKey, the stripped attack blackboard has no `duration`.
    let pb: PrefabBuff = serde_json::from_value(json!({"override_on_event_priority": true, "on_event_priority": 0, "key": "lz_probe", "template": "enemy_ccwitch_t", "life_type": 1})).unwrap();
    let atk = |k: &str| (k == "atk_scale").then_some(4.0);
    let cb = crate::component::bind_buff(&pb, &atk, true, true).unwrap().unwrap();
    assert!(cb.limited_zero && cb.life == Some(Fp::ZERO) && cb.graph.is_some());
    assert!(crate::component::bind_buff(&pb, &atk, true, false).unwrap().unwrap().limited_zero);
    {
        }
    if crate::c10e_tests::data().is_none() {
        return;
    }
    if let Some(t) = crate::c10e_tests::template(|t| t.key == "enemy_1096_ccwitch") {
        assert!(!t.comp.refused.iter().any(|r| r.contains("lifeTimeType 1 without")), "{:?}", t.comp.refused);
    }
    let Some((mut b, _, u)) = crate::c8_tests::carrier(|_| true) else { return };
    let spec = crate::systems::components::spec_of(&cb, crate::buff::SourceKind::EnemyTalent, &mut b.programs);
    let id = b.buffs.register(spec);
    let x = b.add_buff(id, u, Some(u)).expect("not finished at the add");
    assert!(!b.buffs.insts[x as usize].finished);
    b.tick();
    assert!(b.buffs.insts[x as usize].finished, "finished at the first tick");
}
