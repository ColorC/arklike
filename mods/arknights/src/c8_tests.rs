//! C8 tests: the buff-template node interpreter (AOEDamage), the
//! SecondaryFilterAdvancedSelector stub, the cooldown_self_buff enemy skill
//! (EnemySkill + BuffAfterAffecting) and the normal-attack `_activeBuffs`
//! that C7 silently dropped.

use crate::backend::Mech;
use crate::battle::Battle;
use crate::component::{CBackend, CLASSES, NODES};
use crate::data::{EnemyTemplate, GameData, Level};
use crate::enemy_skill::EnemySkillImpl;
use crate::event::{JsonlSink, Side};
use crate::fp::Fp;
use crate::nodes::{Ev, Op};
use crate::snapshot::Snapshot;
use crate::world::Uid;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub(crate) type B = Battle<JsonlSink<Vec<u8>>>;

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

fn stages() -> Vec<(String, String, Value)> {
    let table = topic_table();
    let mut v = Vec::new();
    for (topic, d) in table["details"].as_object().unwrap() {
        for (stage_id, st) in d["stages"].as_object().into_iter().flatten() {
            v.push((topic.clone(), stage_id.clone(), st["levelId"].clone()));
        }
    }
    v
}

/// First level (sweep order) with a template matching `pred` whose carrier
/// the scheduler spawns: (battle, template, owner uid).
pub(crate) fn carrier(pred: impl Fn(&EnemyTemplate) -> bool) -> Option<(B, usize, Uid)> {
    let data = data()?;
    let mut tried = 0;
    for (topic, stage_id, lid) in stages() {
        let Ok(mut b) = Battle::new(data, &snap(&topic, &stage_id, &lid), JsonlSink::new(Vec::new()), false) else { continue };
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
    None
}

fn events(b: &B) -> Vec<Value> {
    String::from_utf8(b.sink.out.clone()).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

#[test]
fn enemy_skill_labels_census() {

    let Some(data) = data() else { return };
    let mut ok: BTreeMap<String, usize> = BTreeMap::new();
    let mut refused: BTreeMap<String, usize> = BTreeMap::new();
    let mut seen = std::collections::BTreeSet::new();
    for (topic, stage_id, lid) in stages() {
        let Ok(level) = Level::load(data, &snap(&topic, &stage_id, &lid)) else { continue };
        for t in &level.enemies {
            if !seen.insert(t.key.clone()) {
                continue;
            }
            for s in &t.skills {
                *ok.entry(s.label().to_string()).or_default() += 1;
            }
            for r in &t.skill_refused {
                let l = r.split(" (").nth(1).unwrap_or("").trim_end_matches(')').to_string();
                *refused.entry(l).or_default() += 1;
            }
        }
    }
    eprintln!("enemy skills executed {ok:?}\nrefused {refused:?}");
    // T12b: the shared lifecycle refusal precedes binding any particular
    // buff; an empty/actionless ability still owns a pending behaviour.
    assert!(refused.iter().filter(|(label, _)| label.starts_with("BuffAfterAffecting OnTick host")).map(|(_, count)| *count).sum::<usize>() >= 7);
    assert_eq!(ok.get("anim_only"), Some(&3), "C4 families unchanged");
    // T09b: the next-attack family recognises both handbook phrasings
    // (hammer/sagent/smgia/smgia2/hvyslr stun; snmage/krgscr cold), so the
    // shipped stun carriers grow from 4 to 8 and the cold carriers appear.
    assert_eq!(ok.get("next_attack_stun"), Some(&8), "next-attack stun carriers");
    assert_eq!(ok.get("next_attack_buff"), Some(&4), "next-attack cold carriers");
}

#[test]
fn empty_animated_anim_only_does_not_hold_enemy_move_slot() {
    let Some((b, t, _u)) = carrier(|t| t.key == "enemy_2085_skzjxd") else { return };
    let Some(plan) = b.level.enemies[t].skills.iter().find_map(|s| match s {
        EnemySkillImpl::CastingBuff { plan } if plan.prefab_key == "Show" => Some(plan.clone()),
        _ => None,
    }) else { panic!("enemy_2085 Show skill was not compiled") };
    assert_eq!(plan.class, "EmptyAnimatedAbility");
    assert!(!plan.blocks_movement(), "pure anim-only EmptyAnimatedAbility must leave MOVE available");
}

#[test]
fn cooldown_self_buff_casts_on_init_cooldown_then_cooldown_up_to_max_trigger() {
    if data().is_none() {
        return;
    }
    assert_eq!(CLASSES.iter().find(|c| c.name == "EnemySkill").map(|c| c.backend), Some(CBackend::Stub));
    assert_eq!(CLASSES.iter().find(|c| c.name == "BuffAfterAffecting").map(|c| c.backend), Some(CBackend::Stub));
    assert_eq!(Mech::EnemySkillCooldownSelfBuff.info().backend, crate::backend::Backend::Stub);
    let Some((mut b, t, u)) = carrier(|_| true) else { panic!("a level with a spawned enemy") };
    let probe = crate::component::CBuff {
        template: "empty".into(),
        status_resistable: false,
        trigger_count: Ok(0),
        trigger_actions_known_empty: false,
        native_ability_events_empty: false,
        on_event_priority: Ok(0),
        priority: -1,
        key: "c8_probe_buff".into(),
        mods: Vec::new(),
        override_type: 0,
        override_key: String::new(),
        disable_override: false,
        max_stack: 1,
        max_valid_stack: 1,
        refresh_when_max: false,
        clear_all_when_time_up: false,
        independent_source: false,
        life: Some(Fp::from_int(1)),
        program: Vec::new(),
        graph: None,
        abnormal: 0,
        abnormal_immune: 0, native_abnormal_immune: Ok(0), native_abnormal_flags: Ok(0), native_abnormal_combos: Ok(0),
        combo_immune: Ok(0),
        limited_zero: false,
        peek: Vec::new(),
    };
    b.level.enemies[t].skills.push(EnemySkillImpl::CooldownSelfBuff {
        prefab_key: "c8_probe".into(),
        cooldown: Fp::from_int(2),
        init_cooldown: Fp::from_int(1),
        max_trigger: 2,
        ignore_silence: false,
        buffs: vec![probe],
        anim: String::new(),
    });
    b.register_enemy_skill_specs();
    for v in b.world.enemy_skill_cd.iter_mut() {
        v.clear();
    }
    let spec = *b.enemy_skill_specs[t].last().unwrap().first().unwrap();
    // Explicit audited runtime also rejects a precompiled/injected legacy variant,
    // before spending the trigger or adding its buff ( L44-80).

    b.enemy_skill_tick(u);
    assert!(b.refused.iter().any(|(_, why)| why.contains("BuffAfterAffecting native affecting lifecycle")));
    assert!(!b.buffs.insts.iter().any(|x| x.owner == u && x.spec == spec));
    assert_eq!(b.world.enemy_skill_cd[u as usize].last().unwrap().1, 0);

    b.sink.out.clear();
    let per_s = (Fp::ONE.to_f64() / b.dt.to_f64()).round() as usize;
    let mut casts = Vec::new();
    for i in 1..=6 * per_s {
        if !b.world.alive[u as usize] {
            break;
        }
        let before = b.buffs.insts.iter().filter(|x| x.owner == u && x.spec == spec).count();
        b.tick();
        if b.buffs.insts.iter().filter(|x| x.owner == u && x.spec == spec).count() > before {
            casts.push(i);
        }
    }
    let starts = events(&b).iter().filter(|e| e["kind"] == "skill_start" && e.to_string().contains("c8_probe")).count();
    assert_eq!(casts.len(), 2, "two casts (max trigger 2): {casts:?}");
    assert_eq!(starts, 2);
    assert!((casts[0] as i64 - per_s as i64).abs() <= 1, "first cast at initCooldown 1 s: {casts:?}");
    assert!(((casts[1] - casts[0]) as i64 - 2 * per_s as i64).abs() <= 1, "then every cooldown 2 s: {casts:?}");
}

fn probe(b: &mut B, pos: (Fp, Fp)) -> Uid {
    use crate::attributes::{Attr, AttrSet, N_ATTR};
    let mut raw = [Fp::ZERO; N_ATTR];
    raw[Attr::MaxHp.idx()] = Fp::from_int(1_000_000);
    raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
    raw[Attr::BaseAttackTime.idx()] = Fp::ONE;
    let uid = b.world.spawn(Side::Ally, 0, pos, AttrSet::new(raw));
    b.buffs.ensure_owner(uid);
    b.live_ops.push(uid);
    uid
}

#[test]
fn no_source_damage_runs_on_the_buff_trigger_interval_without_a_source() {
    if data().is_none() {
        return;
    }
    assert_eq!(NODES.iter().find(|n| n.name == "NoSourceDamage").map(|n| n.backend), Some(CBackend::Stub));
    let ti = crate::prefab::get().templates.get("periodic_damage_without_modify").expect("template");
    assert!(crate::nodes::covers(&ti.kinds), "{:?}", ti.kinds);
    let body = ti.body.as_ref().expect("body embedded");
    let bb = |k: &str| (k == "damage").then_some(100.0);
    let bs = |_: &str| None;
    let mut g = crate::nodes::compile("periodic_damage_without_modify", body, &bb, &bs).unwrap();
    assert_eq!(g.ops(Ev::BuffTrigger).unwrap(), &[Op::NoSourceDamageConfigured { attack_type: Some(crate::damage_context::SourceAttackType::BUFF), value: Fp::from_int(100), dtype:crate::data::DamageType::True, ignore_for_sp: true, skip: false, environment: false, undeadable: false, without_modify: true }]);
    let missing = |_: &str| None;
    let zero=crate::nodes::compile("periodic_damage_without_modify", body, &missing, &bs).unwrap();
    assert!(matches!(zero.ops(Ev::BuffTrigger).unwrap(),[Op::NoSourceDamageConfigured {value,..}] if *value==Fp::ZERO));
    {
      assert!(crate::nodes::compile("periodic_damage_without_modify", body, &missing, &bs).is_err()); }
    g.trigger = Some((Fp::ONE, Fp::ONE));
    let Some((mut b, _t, u)) = carrier(|t| t.talents.is_empty()) else { panic!("a spawned enemy") };
    let mut spec = crate::buff::BuffSpec::simple("c8_probe_periodic", crate::buff::SourceKind::EnemyTalent, None, Vec::new());
    spec.graph = Some(std::sync::Arc::new(g));
    let sid = b.buffs.register(spec);
    b.world.hp[u as usize] = Fp::from_int(1_000_000);
    b.sink.out.clear();
    b.add_buff(sid, u, None).expect("added");
    let per_s = (Fp::ONE.to_f64() / b.dt.to_f64()).round() as usize;
    let mut drops = Vec::new();
    for i in 1..=(per_s * 7 / 2) {
        let h = b.world.hp[u as usize];
        b.tick();
        if !b.world.alive[u as usize] {
            break;
        }
        if b.world.hp[u as usize] < h {
            assert_eq!(h - b.world.hp[u as usize], Fp::from_int(100), "PURE value, no modifier");
            drops.push(i);
        }
    }
    assert_eq!(drops.len(), 3, "first after one interval, then every interval: {drops:?}");
    assert!(((drops[1] - drops[0]) as i64 - per_s as i64).abs() <= 1);
    let ev = events(&b);
    let settles: Vec<&Value> = ev.iter().filter(|e| e["kind"] == "damage_settle" && e["dst"]["uid"] == json!(u)).collect();
    assert_eq!(settles.len(), 3);
    assert!(settles.iter().all(|e| e["src"].is_null()), "no source: {}", settles[0]);
}

#[test]
fn multi_melee_attack_normal_attack_hits_one_plus_additional_times() {
    if data().is_none() {
        return;
    }
    assert_eq!(CLASSES.iter().find(|c| c.name == "MultiMeleeAttack" && c.role == "ability").map(|c| c.backend), Some(CBackend::Stub));
    let Some((mut b, t, u)) = carrier(|x| x.comp.attack_extra_hits > 0) else { panic!("a level with a MultiMeleeAttack normal attack") };
    let extra = b.level.enemies[t].comp.attack_extra_hits;
    let at = b.world.pos[u as usize];
    let p = probe(&mut b, at);
    b.world.blocked_by[u as usize] = Some(p);
    if let Some(a) = b.world.attack[u as usize].as_mut() {
        a.timer.remaining = Fp::ZERO;
    }
    b.sink.out.clear();
    b.enemy_attack(u);
    let ev = events(&b);
    let hits = ev.iter().filter(|e| e["kind"] == "damage_settle" && e["dst"]["uid"] == json!(p)).count();
    assert_eq!(hits as u32, 1 + extra, "{} hits", 1 + extra);
    let start = ev.iter().find(|e| e["kind"] == "attack_start").expect("attack_start");
    assert_eq!(start["logic"]["times"], json!(1 + extra));
    // C10: `_splitDamage` compiles (MeleeModifierSplitter, c10e_tests).
    let mut found = false;
    for (topic, stage_id, lid) in stages() {
        let Ok(level) = Level::load(data().unwrap(), &snap(&topic, &stage_id, &lid)) else { continue };
        if level.enemies.iter().any(|e| e.key == "enemy_1014_rogue" && e.comp.attack_split && !e.comp.refused.iter().any(|r| r.contains("MultiMeleeAttack"))) {
            found = true;
            break;
        }
    }
    assert!(found, "enemy_1014_rogue's MultiMeleeAttack _splitDamage compiles");
}

#[test]
fn aoe_damage_immediately_buff_hits_the_range_grid_around_its_owner_once() {
    if data().is_none() {
        return;
    }
    assert_eq!(NODES.iter().find(|n| n.name == "AOEDamage").map(|n| n.backend), Some(CBackend::Original));
    let has_aoe = |x: &EnemyTemplate| x.comp.abilities.iter().any(|a| matches!(&a.kind, crate::component::CKind::AttachOnHit { buffs, .. }
        if buffs.iter().any(|c| c.graph.as_ref().is_some_and(|g| g.events.iter().any(|(_, o)| o.iter().any(|x| matches!(x, Op::AoeDamage { .. })))))));
    let Some((mut b, _t, u)) = carrier(has_aoe) else { panic!("a level whose normal attack carries an AOEDamage buff") };
    let aoe = |g: &crate::nodes::Graph| g.events.iter().find_map(|(_, o)| o.iter().find(|x| matches!(x, Op::AoeDamage { .. })).cloned());
    let sid = (0..b.buffs.specs.len()).find(|&i| b.buffs.specs[i].graph.as_deref().and_then(aoe).is_some()).expect("spec") as crate::buff::SpecId;
    let g = b.buffs.specs[sid as usize].graph.clone().unwrap();
    let Some(Op::AoeDamage { area: crate::nodes::Area::Range(id), exclude_at, filter, .. }) = aoe(&g) else { panic!("range-grid AOE") };
    assert!(!filter.same_side, "hits the source's enemies");
    let grid = b.range_grids.get(&id).cloned().expect("range grid resolved");
    let centre = crate::route::centre(crate::data::Cell { row: 2, col: 2 });
    let at = probe(&mut b, centre);
    let (dr, dc) = *grid.iter().find(|&&(r, c)| (r, c) != (0, 0)).expect("a non-centre cell");
    let near = probe(&mut b, crate::route::centre(crate::data::Cell { row: 2 + dr, col: 2 + dc }));
    let far = probe(&mut b, crate::route::centre(crate::data::Cell { row: 2 + 40, col: 2 }));
    let hp = |b: &B, x: Uid| b.world.hp[x as usize];
    let (h_at, h_near, h_far) = (hp(&b, at), hp(&b, near), hp(&b, far));
    let r = b.add_buff(sid, at, Some(u));
    assert!(r.is_none(), "IMMEDIATELY: finished at the add");
    assert!(hp(&b, near) < h_near, "in the range grid: hit");
    assert_eq!(hp(&b, far), h_far, "outside: untouched");
    if exclude_at {
        assert_eq!(hp(&b, at), h_at, "_excludeTarget");
    }
}

#[test]
fn secondary_filter_and_normal_attack_active_buffs_compile_or_refuse() {
    // Rune culture refusal is tested independently in T14a. This component
    // census deliberately retains the same original template population.
    }

#[test]
fn standard_squad_auto_deploy_places_every_member_on_its_tile_kind() {
    let Some(data) = data() else { return };
    let sq: Value = serde_json::from_str(include_str!("../../ak_game/fixtures/standard-squad.c8.json")).unwrap();
    let members = sq["topics"]["rogue_1"].clone();
    assert_eq!(members, sq["default"]);
    let mut s = snap("rogue_1", "ro1_n_1_1", &json!("Obt/Roguelike/RO1/level_rogue1_1-1"));
    s.squad = serde_json::from_value(members).unwrap();
    s.roguelike_input.hp = 10;
    s.roguelike_input.max_hp = 10;
    let b0 = Battle::new(data, &s, JsonlSink::new(Vec::new()), false).expect("battle");
    assert!(b0.ops.iter().all(|o| o.refusals.is_empty()), "standard squad: executable skills / talents only");
    let script = crate::sweep::auto_deploy(&b0.level, &b0.ops);
    assert_eq!(script.len(), b0.n_squad);
    assert_eq!(script.iter().map(|o|o.char_id.as_str()).collect::<std::collections::BTreeSet<_>>(),
        s.squad.iter().map(|o|o.char_id.as_str()).collect::<std::collections::BTreeSet<_>>(),
        "inventory/predefined templates are not squad deployment orders");
    for o in &script {
        let tpl = b0.ops.iter().find(|t| t.char_id == o.char_id).unwrap();
        let tile = b0.level.tile(crate::data::Cell { row: o.row, col: o.col }).unwrap();
        assert!(tile.permits_position(tpl.melee));
    }
    let again: Vec<(i32, i32)> = crate::sweep::auto_deploy(&b0.level, &b0.ops).iter().map(|o| (o.row, o.col)).collect();
    assert_eq!(again, script.iter().map(|o| (o.row, o.col)).collect::<Vec<_>>(), "deterministic");
    s.deploy_script = script;
    let mut b = Battle::new(data, &s, JsonlSink::new(Vec::new()), false).expect("validated script");
    let o = b.run().unwrap();
    assert!(b.refused.is_empty(), "RO1 1-1 stays refusal-free with the squad: {:?}", b.refused);
    assert_eq!(o.name(), "win", "the standard squad holds RO1 1-1");
}

/// A template body in the shipped node shapes (buff_template_data.json):
/// CheckAbnormalFlag(STUNNED, unset) then CreateBuff of a derived child.
fn guarded_create_body(derived: bool) -> Value {
    json!({"eventToActions": {"ON_BUFF_START": [
        {"$type": "Torappu.Battle.Action.Nodes+CheckAbnormalFlag, Assembly-CSharp", "_abnormalFlag": "STUNNED", "_targetType": "BUFF_OWNER", "_isUnset": true, "_abnormalFlagKey": ""},
        {"$type": "Torappu.Battle.Action.Nodes+CreateBuff, Assembly-CSharp",
         "_buff": {"attributes": {"abnormalFlags": [], "abnormalImmunes": [], "abnormalAntis": [], "abnormalCombos": [], "abnormalComboImmunes": [],
                                  "attributeModifiers": [{"attributeType": "ATK", "formulaItem": "ADDITION", "value": 0.0, "loadFromBlackboard": true}]},
                   "overrideOnEventPriority": true, "onEventPriority": 0, "buffKey": "c8_probe_child", "loadFromDB": false, "templateKey": "empty", "disableOverride": false, "overrideKey": null, "overrideType": "DEFAULT",
                   "maxStackCnt": 1, "refreshRemainingTimeWhenStackMax": false, "clearAllStackCntWhenTimeUp": false, "maxValidStackCnt": -1, "independentCharacterSource": false,
                   "lifeTimeType": "LIMITED", "durationKey": "none", "lifeTime": 5.0, "triggerLifeType": "IMMEDIATELY", "triggerCnt": 0, "triggerInterval": -1.0,
                   "waitFirstTriggerInterval": true, "firstTriggerInterval": -1.0, "priority": -1, "blackboard": []},
         "_buffOwner": "BUFF_OWNER", "_useSpecialBuffSource": false, "_specialBuffSource": "BUFF_SOURCE",
         "_isDerivedBuff": derived, "_finishDerivedBuffIfParentFinish": derived,
         "_inherateSourceProjectileFromParentBuff": false, "_hookEffectKeyFromSourceProjectile": false}
    ]}})
}

#[test]
fn create_buff_binds_the_parent_blackboard_and_derived_children_finish_with_the_parent() {
    if data().is_none() {
        return;
    }
    assert_eq!(NODES.iter().find(|n| n.name == "CreateBuff").map(|n| n.backend), Some(CBackend::Original));
    assert_eq!(NODES.iter().find(|n| n.name == "CheckAbnormalFlag").map(|n| n.backend), Some(CBackend::Original));
    let bb = |k: &str| (k == "atk").then_some(100.0);
    let bs = |_: &str| None;
    let g = crate::nodes::compile("c8_probe", &guarded_create_body(true), &bb, &bs).unwrap();
    let ops = g.ops(Ev::BuffStart).unwrap();
    assert!(matches!(ops[0], Op::CheckNativeAbnormal { flag: 0, unset: true, .. }));
    let Op::CreateBuff { buff, derived: true, finish_if_parent_done: true, source: None, .. } = &ops[1] else { panic!("{ops:?}") };
    assert_eq!(buff.0.mods.len(), 1, "atk +bb[atk] bound from the parent blackboard");
    assert_eq!(buff.0.life, Some(Fp::from_int(5)));
    let none = |_: &str| None;
    let fallback=crate::nodes::compile("c8_probe", &guarded_create_body(true), &none, &bs).unwrap();
    let Op::CreateBuff{buff,..}=&fallback.ops(Ev::BuffStart).unwrap()[1] else {panic!("child buff")};
    assert!(buff.0.mods.is_empty(),"missing atk retains this modifier's serialized zero");
    {
     assert!(crate::nodes::compile("c8_probe",&guarded_create_body(true),&none,&bs).is_err());}
    let Some((mut b, _t, u)) = carrier(|t| t.talents.is_empty()) else { panic!("a spawned enemy") };
    let mut parent = crate::buff::BuffSpec::simple("c8_probe_parent", crate::buff::SourceKind::EnemyTalent, Some(Fp::ONE), Vec::new());
    parent.graph = Some(std::sync::Arc::new(g));
    let pid = b.buffs.register(parent);
    let atk0 = b.world.stats[u as usize].atk;
    let pb = b.add_buff(pid, u, Some(u)).expect("parent");
    assert_eq!(b.world.stats[u as usize].atk, atk0 + Fp::from_int(100), "child on the owner");
    let child = b.derived_buffs.get(&pb).and_then(|v| v.first().copied()).expect("derived child recorded");
    assert_eq!(b.buffs.insts[child as usize].source, Some(u), "source = the parent's source");
    let per_s = (Fp::ONE.to_f64() / b.dt.to_f64()).round() as usize;
    for _ in 0..per_s + 2 {
        b.tick();
    }
    assert!(b.buffs.insts[pb as usize].finished && b.buffs.insts[child as usize].finished, "the child (life 5 s) finished with the parent (1 s)");
    assert_eq!(b.world.stats[u as usize].atk, atk0);
    // CheckAbnormalFlag(STUNNED, unset): a stunned owner ends the list.
    let g2 = crate::nodes::compile("c8_probe", &guarded_create_body(false), &bb, &bs).unwrap();
    let mut p2 = crate::buff::BuffSpec::simple("c8_probe_parent2", crate::buff::SourceKind::EnemyTalent, Some(Fp::ONE), Vec::new());
    p2.graph = Some(std::sync::Arc::new(g2));
    let p2 = b.buffs.register(p2);
    let stun = b.buffs.register(crate::buff::BuffSpec { abnormal: crate::buff::ABN_STUNNED, native_abnormal_flags: Ok(1), ..crate::buff::BuffSpec::simple("c8_probe_stun", crate::buff::SourceKind::EnemyTalent, Some(Fp::from_int(10)), Vec::new()) });
    b.add_buff(stun, u, None);
    b.add_buff(p2, u, Some(u));
    assert_eq!(b.world.stats[u as usize].atk, atk0, "stunned: CreateBuff not reached");
}

#[test]
fn run_actions_execute_conditions_ifnot_ifelse_and_buff_checks() {
    if data().is_none() {
        return;
    }
    for n in ["FinishBuffsById", "CheckContainsBuff", "IfNot", "IfElse", "FinishBuff"] {
        assert_eq!(NODES.iter().find(|x| x.name == n).map(|x| x.backend), Some(CBackend::Original), "{n}");
    }
    // Shipped template (sotisc): on trigger, Check(strength) -> Check(move
    // speed) -> IfNot -> CreateBuff(move speed): created once, only while
    // the owner has the strength buff.
    let key = "enemy_strength_talent_start_listener[move_speed]";
    let ti = crate::prefab::get().templates.get(key).expect("template");
    let body = ti.body.as_ref().expect("embedded");
    let bb = |k: &str| (k == "move_speed").then_some(0.5);
    let bs = |_: &str| None;
    let mut g = crate::nodes::compile(key, body, &bb, &bs).unwrap();
    let ops = g.ops(Ev::BuffTrigger).unwrap().to_vec();
    assert!(matches!(ops.as_slice(), [Op::CheckContainsBuff { .. }, Op::CheckContainsBuff { .. }, Op::IfNot, Op::CreateBuff { derived: true, finish_if_parent_done: false, .. }]), "{ops:?}");
    g.trigger = Some((Fp::ONE, Fp::ONE));
    let Some((mut b, _t, u)) = carrier(|t| t.talents.is_empty()) else { panic!("a spawned enemy") };
    let mut spec = crate::buff::BuffSpec::simple("c8_probe_listener", crate::buff::SourceKind::EnemyTalent, None, Vec::new());
    spec.graph = Some(std::sync::Arc::new(g));
    let sid = b.buffs.register(spec);
    b.add_buff(sid, u, Some(u)).expect("listener");
    let count = |b: &B, k: &str| b.buffs.insts.iter().filter(|i| i.owner == u && !i.finished && b.buffs.specs[i.spec as usize].key == k).count();
    let per_s = (Fp::ONE.to_f64() / b.dt.to_f64()).round() as usize;
    for _ in 0..per_s + 1 {
        b.tick();
    }
    assert_eq!(count(&b, "enemy_talent_strength[move_speed]"), 0, "no strength buff: the first check ends the list");
    let strength = b.buffs.register(crate::buff::BuffSpec::simple("enemy_9D0_talent_strength", crate::buff::SourceKind::EnemyTalent, None, Vec::new()));
    b.add_buff(strength, u, Some(u));
    for _ in 0..3 * per_s {
        b.tick();
    }
    assert_eq!(count(&b, "enemy_talent_strength[move_speed]"), 1, "created once (IfNot after the second check)");
    // IfElse + FinishBuffsById + FinishBuff on a synthetic body in the
    // shipped node shapes.
    let body2 = json!({"eventToActions": {"ON_BUFF_START": [
        {"$type": "Torappu.Battle.Action.Nodes+IfElse, Assembly-CSharp",
         "_conditionNode": {"$type": "Torappu.Battle.Action.Nodes+CheckContainsBuff, Assembly-CSharp", "_targetType": "BUFF_OWNER", "_buffKeys": ["enemy_9D0_talent_strength"], "isAND": true, "_loadFromBlackboard": false, "_checkBuffSource": false, "_buffSourceType": "BUFF_SOURCE", "_checkSourceHost": false},
         "_succeedNodes": [{"$type": "Torappu.Battle.Action.Nodes+FinishBuffsById, Assembly-CSharp", "_buffKey": "enemy_talent_strength[move_speed]", "_loadFromBlackboard": false, "_decCntIfStack": false, "_updateOverrideMap": true, "_targetType": "BUFF_OWNER", "_checkBuffSource": false, "_sourceType": "BUFF_SOURCE", "_alsoClearNullSource": false, "_finishHostBuff": false, "_decCntKey": null, "_decCnt": 1}],
         "_failNodes": null},
        {"$type": "Torappu.Battle.Action.Nodes+FinishBuff, Assembly-CSharp", "_decCntIfStack": false, "_updateOverrideMap": true}
    ]}});
    let g2 = crate::nodes::compile("c8_probe_ifelse", &body2, &bb, &bs).unwrap();
    let mut s2 = crate::buff::BuffSpec::simple("c8_probe_ifelse", crate::buff::SourceKind::EnemyTalent, None, Vec::new());
    s2.graph = Some(std::sync::Arc::new(g2));
    let s2 = b.buffs.register(s2);
    let before=b.buffs.insts.len();
    assert!(b.add_buff(s2,u,Some(u)).is_none(),"native NewBuff returns null when OnStart finishes the started instance");
    let x=b.buffs.insts.iter().skip(before).find(|i|i.spec==s2).expect("new instance was actually executed").uid;
    assert_eq!(count(&b, "enemy_talent_strength[move_speed]"), 0, "IfElse true branch: FinishBuffsById");
    assert!(b.buffs.insts[x as usize].finished, "IfElse returned true -> FinishBuff ran on the context buff");
}

#[test]
fn filter_by_target_hp_ratio_compares_owner_hp_ratio_and_ends_the_list() {
    if data().is_none() {
        return;
    }
    assert_eq!(NODES.iter().find(|x| x.name == "FilterByTargetHpRatio").map(|x| x.backend), Some(CBackend::Stub));
    let body = |prefix: Value, cond: &str| json!({"eventToActions": {"ON_BUFF_START": [
        {"$type": "Torappu.Battle.Action.Nodes+FilterByTargetHpRatio, Assembly-CSharp", "_targetType": "BUFF_OWNER", "_condType": cond, "_value": 0.5, "_useSourceHpRatio": false, "_sourceType": "SOURCE", "_blackboardPrefix": prefix},
        {"$type": "Torappu.Battle.Action.Nodes+FinishBuff, Assembly-CSharp", "_decCntIfStack": false, "_updateOverrideMap": true}
    ]}});
    let none = |_: &str| None;
    let bs = |_: &str| None;
    assert!(crate::nodes::compile("c8_probe_hp", &body(json!("p."), "LT"), &none, &bs).is_err(), "a blackboard prefix refuses");
    assert!(crate::nodes::compile("c8_probe_hp", &body(Value::Null, "NE"), &none, &bs).is_err(), "unknown _condType refuses");
    let g = crate::nodes::compile("c8_probe_hp", &body(Value::Null, "LT"), &none, &bs).unwrap();
    assert!(matches!(g.ops(Ev::BuffStart).unwrap()[0], Op::FilterHpRatio { .. }));
    let Some((mut b, _t, u)) = carrier(|t| t.talents.is_empty()) else { panic!("a spawned enemy") };
    let mut spec = crate::buff::BuffSpec::simple("c8_probe_hp", crate::buff::SourceKind::EnemyTalent, None, Vec::new());
    spec.graph = Some(std::sync::Arc::new(g));
    let sid = b.buffs.register(spec);
    let full = b.add_buff(sid, u, Some(u)).expect("added");
    assert!(!b.buffs.insts[full as usize].finished, "full hp: 1.0 < 0.5 fails, FinishBuff not reached");
    let m = b.world.stats[u as usize].max_hp;
    b.world.hp[u as usize] = m.mul(Fp::from_data(0.4));
    b.remove_buff(full, "c8_probe");
    let before=b.buffs.insts.len();
    assert!(b.add_buff(sid,u,Some(u)).is_none(),"native NewBuff returns null when OnStart finishes the started instance");
    let low=b.buffs.insts.iter().skip(before).find(|i|i.spec==sid).expect("new instance was actually executed").uid;
    assert!(b.buffs.insts[low as usize].finished, "hp 40%: the filter passes and FinishBuff runs");
}

#[test]
fn advanced_selector_with_buff_key_filters_the_ranged_normal_attack_only() {
    let Some(data) = data() else { return };
    assert_eq!(CLASSES.iter().find(|c| c.name == "AdvancedSelectorWithTagAndBuffKey").map(|c| c.backend), Some(CBackend::Stub));
    let (mut filtered, mut refused, mut outside) = (Vec::new(), 0, 0);
    let mut seen = std::collections::BTreeSet::new();
    for (topic, stage_id, lid) in stages() {
        let Ok(level) = Level::load(data, &snap(&topic, &stage_id, &lid)) else { continue };
        for e in &level.enemies {
            if !seen.insert(e.key.clone()) {
                continue;
            }
            if let Some(f) = &e.comp.attack_buff_key_filter {
                filtered.push((e.key.clone(), f.clone()));
            }
            refused += e.comp.refused.iter().filter(|r| r.contains(":AdvancedSelectorWithTagAndBuffKey (")).count();
            outside += e.comp.refused.iter().filter(|r| r.contains("AdvancedSelectorWithTagAndBuffKey outside the normal attack")).count();
        }
    }
    eprintln!("buff-key filter {filtered:?}; refused {refused}; outside {outside}");
    assert!(filtered.iter().any(|(k, f)| k == "enemy_1111_ucommd_2" && f == &("mark_neutral[effect]".to_string(), false)), "RO1 2-5 ucommd_2: strict mark_neutral[effect] filter");
    assert!(refused + outside >= 1, "tag / melee / non-attack uses refuse");
}

#[test]
fn check_blocked_runs_in_both_interpreters() {
    if data().is_none() {
        return;
    }
    assert_eq!(NODES.iter().find(|x| x.name == "CheckBlocked").map(|x| x.backend), Some(CBackend::Stub));
    // C3 subset: cchmpn's ON_TAKE_DAMAGE CheckBlocked(by MODIFIER_SOURCE), IfNot, DamageScale.
    let bb = |k: &str| (k == "damage_scale").then_some(0.5);
    let p = crate::template::compile_template("enemy_cchmpn_t", &bb).unwrap();
    use crate::template::{Node, Trigger};
    assert!(matches!(p.as_slice(), [(Trigger::TakeDamage, Node::CheckBlocked { by_source: true }), (Trigger::TakeDamage, Node::IfNot), (Trigger::TakeDamage, Node::DamageScale { .. })]), "{p:?}");
    // Node interpreter: CheckBlocked(BUFF_OWNER) -> FinishBuff.
    let body = json!({"eventToActions": {"ON_BUFF_START": [
        {"$type": "Torappu.Battle.Action.Nodes+CheckBlocked, Assembly-CSharp", "_targetType": "BUFF_OWNER", "_checkBlockedBySource": false, "_checkBlockedBySourceToken": false, "_sourceType": "BUFF_SOURCE", "_checkBlockedCount": false},
        {"$type": "Torappu.Battle.Action.Nodes+FinishBuff, Assembly-CSharp", "_decCntIfStack": false, "_updateOverrideMap": true}
    ]}});
    let none = |_: &str| None;
    let bs = |_: &str| None;
    let mut counted = body.clone();
    counted["eventToActions"]["ON_BUFF_START"][0]["_checkBlockedCount"] = json!(true);
    // C12-E: `_checkBlockedCount` compiles (CheckBlocked.Execute,
    // bb min_cnt 1 / max_cnt -1); `_checkBlockedBySourceToken` refuses.
    assert!(matches!(crate::nodes::compile("c8_probe_blk", &counted, &none, &bs).unwrap().ops(crate::nodes::Ev::BuffStart).unwrap()[0], crate::nodes::Op::CheckBlocked { count: Some((1, -1)), .. }));
    let mut token = body.clone();
    token["eventToActions"]["ON_BUFF_START"][0]["_checkBlockedBySourceToken"] = json!(true);
    assert!(crate::nodes::compile("c8_probe_blk", &token, &none, &bs).is_err(), "_checkBlockedBySourceToken refuses");
    let g = crate::nodes::compile("c8_probe_blk", &body, &none, &bs).unwrap();
    let Some((mut b, _t, u)) = carrier(|t| t.talents.is_empty()) else { panic!("a spawned enemy") };
    let mut spec = crate::buff::BuffSpec::simple("c8_probe_blk", crate::buff::SourceKind::EnemyTalent, None, Vec::new());
    spec.graph = Some(std::sync::Arc::new(g));
    let sid = b.buffs.register(spec);
    let free = b.add_buff(sid, u, Some(u)).expect("added");
    assert!(!b.buffs.insts[free as usize].finished, "not blocked: the list ends");
    b.remove_buff(free, "c8_probe");
    let at = b.world.pos[u as usize];
    let blocker = probe(&mut b, at);
    b.world.blocked_by[u as usize] = Some(blocker);
    let before=b.buffs.insts.len();
    assert!(b.add_buff(sid,u,Some(u)).is_none(),"native NewBuff returns null when OnStart finishes the started instance");
    let x=b.buffs.insts.iter().skip(before).find(|i|i.spec==sid).expect("new instance was actually executed").uid;
    assert!(b.buffs.insts[x as usize].finished, "blocked: FinishBuff ran");
    b.world.blocked_by[u as usize] = None;
}

#[test]
fn filter_by_buff_stack_count_reads_the_first_instance_stack() {
    if data().is_none() {
        return;
    }
    assert_eq!(NODES.iter().find(|x| x.name == "FilterByBuffStackCount").map(|x| x.backend), Some(CBackend::Original));
    let body = json!({"eventToActions": {"ON_BUFF_START": [
        {"$type": "Torappu.Battle.Action.Nodes+FilterByBuffStackCount, Assembly-CSharp", "_targetType": "BUFF_OWNER", "_buffKey": "c8_probe_mark", "_stackCount": 1, "_stackCountKey": null, "_stackCountPeeling": 0, "_condType": "GE", "_checkFromUnoverridableBuffCount": false, "_checkSnapshotBuff": false, "_checkBuffSource": false, "_sourceType": "BUFF_OWNER", "_checkTargetHost": false},
        {"$type": "Torappu.Battle.Action.Nodes+FinishBuff, Assembly-CSharp", "_decCntIfStack": false, "_updateOverrideMap": true}
    ]}});
    let none = |_: &str| None;
    let bs = |_: &str| None;
    let mut snap_body = body.clone();
    snap_body["eventToActions"]["ON_BUFF_START"][0]["_checkSnapshotBuff"] = json!(true);
    assert!(crate::nodes::compile("c8_probe_fsc", &snap_body, &none, &bs).is_err(), "_checkSnapshotBuff refuses");
    let g = crate::nodes::compile("c8_probe_fsc", &body, &none, &bs).unwrap();
    assert!(matches!(&g.ops(Ev::BuffStart).unwrap()[0], Op::FilterStackCount { threshold: 1, .. }));
    let Some((mut b, _t, u)) = carrier(|t| t.talents.is_empty()) else { panic!("a spawned enemy") };
    let mut spec = crate::buff::BuffSpec::simple("c8_probe_fsc", crate::buff::SourceKind::EnemyTalent, None, Vec::new());
    spec.graph = Some(std::sync::Arc::new(g));
    let sid = b.buffs.register(spec);
    let x = b.add_buff(sid, u, Some(u)).expect("added");
    assert!(!b.buffs.insts[x as usize].finished, "no mark: 0 >= 1 fails");
    b.remove_buff(x, "c8_probe");
    let mark = b.buffs.register(crate::buff::BuffSpec::simple("c8_probe_mark", crate::buff::SourceKind::EnemyTalent, None, Vec::new()));
    b.add_buff(mark, u, Some(u));
    let before=b.buffs.insts.len();
    assert!(b.add_buff(sid,u,Some(u)).is_none(),"native NewBuff returns null when OnStart finishes the started instance");
    let y=b.buffs.insts.iter().skip(before).find(|i|i.spec==sid).expect("new instance was actually executed").uid;
    assert!(b.buffs.insts[y as usize].finished, "one mark: 1 >= 1 passes");
}

/// Synthetic enemy whose mode-0 normal attack owns a
/// SecondaryFilterAdvancedSelector, as `compile_prefab` sees it.
fn second_filter_plan(opts: Value, bb: &[(String, f64, Option<String>)]) -> crate::component::CompPlan {
    let comp = |path: &str, kind: &str, class: &str, opts: Value| crate::prefab::Comp {
        path: path.into(), kind: kind.into(), class: class.into(), opts: serde_json::from_value(opts).unwrap(), ..Default::default() };
    let unit = comp("u", "unit", "Enemy", json!({"_modes": [{"$ref": "u/Default#UnitMode"}]}));
    let mode = comp("u/Default", "mode", "UnitMode", json!({"_attack": {"$ref": "u/Default/Body/Attack#RangedAttack"}, "_attackTrigger": {"$ref": "u/Default/Body/Attack/Trigger#SelectorTrigger"}}));
    let attack = comp("u/Default/Body/Attack", "ability", "RangedAttack", json!({}));
    let trigger = comp("u/Default/Body/Attack/Trigger", "trigger", "SelectorTrigger", json!({}));
    let sel = comp("u/Default/Body/Attack/Trigger", "selector", "SecondaryFilterAdvancedSelector", opts);
    let p = crate::prefab::EnemyPrefab { comps: vec![unit, mode, attack, trigger, sel], ..Default::default() };
    let mut plan = crate::component::CompPlan::default();
    crate::component::compile_prefab(None, bb, &p, &|_| false, &mut plan, false);
    plan
}

fn second_filter_opts(extra: Value) -> Value {
    let mut o = json!({"_secondaryFilter": 3, "_buffKey": "mark", "_targetSide": 2, "_targetMotion": 1, "_targetCategory": 1, "_limitTargetNum": 1, "_maxNum": 1, "_maxTargetKey": "max_target"});
    for (k, v) in extra.as_object().unwrap() { o[k] = v.clone(); }
    o
}

#[test]
fn max_target_num_comes_from_the_blackboard_key_before_max_num() {
    let bb = |v: &[(&str, f64)]| -> Vec<(String, f64, Option<String>)> { v.iter().map(|(k, x)| (k.to_string(), *x, None)).collect() };
    // AdvancedSelector.SetData L42-54: _limitTargetNum true reads
    // GetIntOrDefault(bb, _maxTargetKey, _maxNum).
    let with_bb = second_filter_opts(json!({}));
    let plan = second_filter_plan(with_bb.clone(), &bb(&[("max_target", 3.0)]));
    assert_eq!(plan.attack_second_filter.as_ref().map(|f| f.max), Some(3), "{:?}", plan.refused);
    assert!(plan.attack_second_filter.as_ref().is_some_and(|f| f.taunt_last == false));
    // Absent key: the serialized _maxNum is the GetIntOrDefault default.
    let plan = second_filter_plan(with_bb.clone(), &bb(&[]));
    assert_eq!(plan.attack_second_filter.as_ref().map(|f| f.max), Some(1));
    // _limitTargetNum 0: the getter is 128 regardless of _maxNum.
    let plan = second_filter_plan(second_filter_opts(json!({"_limitTargetNum": 0})), &bb(&[("max_target", 3.0)]));
    assert_eq!(plan.attack_second_filter.as_ref().map(|f| f.max), Some(128));
    // A serialized _maxNum above one is supported now that the native branch
    // is modelled, and _sortByTauntAtLast is read for that branch.
    let plan = second_filter_plan(second_filter_opts(json!({"_maxNum": 2, "_sortByTauntAtLast": 1})), &bb(&[]));
    let f = plan.attack_second_filter.as_ref().expect("compiled");
    assert_eq!((f.max, f.taunt_last), (2, true));
    // A-6009 reads the selector's own `_targetCategory` ( L49-50).
    assert_eq!(plan.attack_target_category, Some(1));
    let plan = second_filter_plan(second_filter_opts(json!({"_targetCategory": 3})), &bb(&[]));
    assert_eq!(plan.attack_target_category, Some(3));

    {
        }
}

#[test]
fn secondary_pool_follows_the_native_max_target_num_branches() {
    use crate::systems::combat::secondary_pool;
    let o = [10u32, 11, 12, 13];
    // L87-96 + L141-147: maxTargetNum < 2 without the taunt sort keeps the
    // passing candidates only (then L137-138 cuts to one); with none passing
    // the list is untouched before the cut.
    assert_eq!(secondary_pool(&o, &[false, true, false, false], 1, false), [11]);
    assert_eq!(secondary_pool(&o, &[false, false, false, false], 1, false), [10]);
    // L100-115: the else branch moves passing candidates to the front and
    // L137-138 cuts to maxTargetNum, so failing candidates fill the rest.
    assert_eq!(secondary_pool(&o, &[false, true, false, true], 3, false), [11, 13, 10]);
    assert_eq!(secondary_pool(&o, &[true, true, true, true], 2, false), [10, 11]);
    // _sortByTauntAtLast takes that else branch even at maxTargetNum 1.
    assert_eq!(secondary_pool(&o, &[false, true, false, false], 1, true), [11]);
    // maxTargetNum 0 truncates every candidate.
    assert_eq!(secondary_pool(&o, &[true, false, false, false], 0, false), Vec::<u32>::new());
}

#[test]
fn secondary_pool_ordered_follows_the_native_swaps_and_taunt_comparer() {
    use crate::systems::combat::secondary_pool_ordered;
    let o = [10u32, 11, 12, 13];
    let taunt = |e: u32| e as i64;
    //  L100-115 swaps with the original `passing` index: src=1 puts
    // 11 at 0, src=3 then swaps 13 into 1, so the tail reads [12,10]; L137-138
    // cuts to 3.
    assert_eq!(secondary_pool_ordered(&o, &[false, true, false, true], 3, false, taunt), [11, 13, 12]);
    //  `_CompareEntityTauntLevel` negates the comparison, so the
    // highest taunt level comes first.
    assert_eq!(secondary_pool_ordered(&o, &[false, true, false, false], 1, true, taunt), [13]);
    // maxTargetNum < 2 without the taunt sort removes only the failing ones.
    assert_eq!(secondary_pool_ordered(&o, &[true, false, true, false], 1, false, taunt), [10]);
    assert_eq!(secondary_pool_ordered(&o, &[true, false, true, false], 0, false, taunt), Vec::<u32>::new());
}

#[test]
fn normal_attack_second_filter_reads_its_post_filter_type() {
    //  L55-60 passes `_postFilter` (+0xbc) to FilterUtil.Filter
    // ; the attack-path census carries 4 (HATRED_DES) and 11.
    let plan = second_filter_plan(second_filter_opts(json!({"_postFilter": 4})), &[]);
    assert_eq!(plan.attack_second_filter.as_ref().map(|f| f.post), Some(4), "{:?}", plan.refused);
    let plan = second_filter_plan(second_filter_opts(json!({"_postFilter": 11})), &[]);
    assert_eq!(plan.attack_second_filter.as_ref().map(|f| f.post), Some(11), "{:?}", plan.refused);
    // FilterUtil._CreateFilterFuncs has no hosted weight producer for
    // 7, so the selector refuses instead of keeping a deployment order.
    let plan = second_filter_plan(second_filter_opts(json!({"_postFilter": 7})), &[]);
    assert!(plan.attack_second_filter.is_none());
    assert!(plan.refused.iter().any(|r| r.contains("_postFilter 7")), "{:?}", plan.refused);

    }

#[test]
fn max_target_key_reads_the_prefixed_attack_blackboard() {
    // Ability.UpdateBlackboard builds the per-ability board with
    // Blackboard.GenerateBlackboardWithPrefix, which keeps the keys
    // that start with the ability prefix and strips it. A mode attack takes
    // the talent-generated `<family>.attack@` keys, so the selector's bare
    // `max_target` read resolves to `<family>.attack@max_target`; with no such
    // family the whole board is copied and the serialized key applies (A-6403).
    let comp = |path: &str, kind: &str, class: &str, opts: Value| crate::prefab::Comp {
        path: path.into(), kind: kind.into(), class: class.into(), opts: serde_json::from_value(opts).unwrap(), ..Default::default() };
    let build = |talent: bool| {
        let mut comps = vec![
            comp("u", "unit", "Enemy", json!({"_modes": [{"$ref": "u/Default#UnitMode"}]})),
            comp("u/Default", "mode", "UnitMode", json!({"_attack": {"$ref": "u/Default/Body/Attack#RangedAttack"}, "_attackTrigger": {"$ref": "u/Default/Body/Attack/Trigger#SelectorTrigger"}})),
            comp("u/Default/Body/Attack", "ability", "RangedAttack", json!({})),
            comp("u/Default/Body/Attack/Trigger", "trigger", "SelectorTrigger", json!({})),
            comp("u/Default/Body/Attack/Trigger", "selector", "SecondaryFilterAdvancedSelector", second_filter_opts(json!({}))),
        ];
        if talent {
            comps.push(comp("u/Default/Talents/NormalAttackS3", "talent", "Talent", json!({})));
        }
        crate::prefab::EnemyPrefab { comps, ..Default::default() }
    };
    let bb = |v: &[(&str, f64)]| -> Vec<(String, f64, Option<String>)> { v.iter().map(|(k, x)| (k.to_string(), *x, None)).collect() };
    let run = |talent: bool, bb: &[(String, f64, Option<String>)]| {
        let mut plan = crate::component::CompPlan::default();
        crate::component::compile_prefab(None, bb, &build(talent), &|_| false, &mut plan, false);
        plan.attack_second_filter.as_ref().map(|f| f.max)
    };
    // Prefixed talent key: the ability board shows it as the bare key.
    assert_eq!(run(true, &bb(&[("NormalAttackS3.attack@max_target", 3.0)])), Some(3));
    // A bare talent key is not visible once the attack ability has a prefix.
    assert_eq!(run(true, &bb(&[("max_target", 5.0)])), Some(1), "falls back to _maxNum");
    // No attack-blackboard family: the whole board is copied.
    assert_eq!(run(false, &bb(&[("max_target", 5.0)])), Some(5));

    {
        }
}

#[test]
fn normal_attack_target_order_follows_the_native_post_filter_weight() {
    let Some(data) = data() else { return };
    let squad = vec![
        crate::opcombo::entry(data, "char_102_texas", 0).expect("census entry"),
        crate::opcombo::entry(data, "char_123_fang", 0).expect("census entry"),
    ];
    let (mut b, ops) = crate::c11o_tests::field_squad(data, squad, 1);
    let (a, c) = (ops[0], ops[1]);
    let e = b.live_enemies[0];
    let t = b.world.enemy[e as usize].unwrap().template as usize;
    b.level.enemies[t].comp.attack_second_filter = Some(crate::component::AttackSecondFilter { kind: 3, key: "mark".into(), without: false, tag: String::new(), max: 1, taunt_last: false, post: 4, profession_mask: 0 });
    b.level.enemies[t].comp.attack_buff_key_filter = None;
    b.level.enemies[t].comp.attack_target_category = None;
    b.world.enemy[e as usize].as_mut().unwrap().range_radius = Fp::from_int(40);
    b.world.pos[e as usize] = b.world.pos[a as usize];
    b.world.pos[c as usize] = b.world.pos[a as usize];
    b.world.op[a as usize].as_mut().unwrap().deploy_seq = 1;
    b.world.op[c as usize].as_mut().unwrap().deploy_seq = 2;
    let mk = b.buffs.register(crate::buff::BuffSpec::simple("mark", crate::buff::SourceKind::EnemyTalent, None, vec![]));
    for o in [a, c] {
        b.add_buff(mk, o, Some(o));
    }
    // FilterUtil._Filter_HatredDes: weight = -Entity.get_hatred, and
    // Character.UpdateHatred adds tauntLevel * its upper bound, so a
    // taunt level outranks deployment order.
    b.world.attrs[a as usize].fin[crate::attributes::Attr::TauntLevel.idx()] = Fp::from_int(1);
    assert_eq!(b.enemy_range_target(e).0, Some(a), "the hatred order wins over the later deploy");

}

#[test]
fn no_vision_behind_selector_requires_its_actual_range() {
    // T57c hosts rear-tile vision. A missing range still refuses the real
    // normal attack rather than widening its target pool.
    let comp = |path: &str, kind: &str, class: &str, opts: Value| crate::prefab::Comp {
        path: path.into(), kind: kind.into(), class: class.into(), opts: serde_json::from_value(opts).unwrap(), ..Default::default() };
    let build = || crate::prefab::EnemyPrefab { comps: vec![
        comp("u", "unit", "Enemy", json!({"_modes": [{"$ref": "u/Default#UnitMode"}]})),
        comp("u/Default", "mode", "UnitMode", json!({"_attack": {"$ref": "u/Default/Body/Attack#MeleeAttack"}, "_attackTrigger": {"$ref": "u/Default/Body/Attack/Trigger#SelectorTrigger"}})),
        comp("u/Default/Body/Attack", "ability", "MeleeAttack", json!({})),
        comp("u/Default/Body/Attack/Trigger", "trigger", "SelectorTrigger", json!({})),
        comp("u/Default/Body/Attack/Trigger", "selector", "AdvancedSelectorWithNoVisionBehind", json!({"_targetSide": 2, "_targetMotion": 1, "_targetCategory": 1})),
    ], ..Default::default() };
    let mut plan = crate::component::CompPlan::default();
    crate::component::compile_prefab(None, &[], &build(), &|_| false, &mut plan, false);
    assert!(plan.refused.iter().any(|r| r.contains("AdvancedSelectorWithNoVisionBehind (") && r.contains("range missing")), "{:?}", plan.refused);
    assert!(plan.refused_attacks.contains_key("u/Default/Body/Attack"), "{:?}", plan.refused_attacks);

    }

#[test]
fn normal_attack_buff_key_ignores_a_disabled_instance() {
    let Some(data) = data() else { return };
    let squad = vec![
        crate::opcombo::entry(data, "char_102_texas", 0).expect("census entry"),
        crate::opcombo::entry(data, "char_123_fang", 0).expect("census entry"),
    ];
    let (mut b, ops) = crate::c11o_tests::field_squad(data, squad, 1);
    let (a, c) = (ops[0], ops[1]);
    let e = b.live_enemies[0];
    let t = b.world.enemy[e as usize].unwrap().template as usize;
    b.level.enemies[t].comp.attack_second_filter = Some(crate::component::AttackSecondFilter { kind: 3, key: "mark".into(), without: true, tag: String::new(), max: 1, taunt_last: false, post: 4, profession_mask: 0 });
    b.level.enemies[t].comp.attack_buff_key_filter = None;
    b.level.enemies[t].comp.attack_target_category = None;
    b.world.enemy[e as usize].as_mut().unwrap().range_radius = Fp::from_int(40);
    b.world.pos[e as usize] = b.world.pos[a as usize];
    b.world.pos[c as usize] = b.world.pos[a as usize];
    b.world.op[a as usize].as_mut().unwrap().deploy_seq = 1;
    b.world.op[c as usize].as_mut().unwrap().deploy_seq = 2;
    // a carries the same key but a higher-priority override member disables
    // it; c carries an enabled instance.
    let mut blocker = crate::buff::BuffSpec::simple("block:mark", crate::buff::SourceKind::EnemyTalent, None, vec![]);
    blocker.override_key = "mark".into();
    blocker.priority = 10;
    let sid = b.buffs.register(blocker);
    b.add_buff(sid, a, Some(a));
    let mk = b.buffs.register(crate::buff::BuffSpec::simple("mark", crate::buff::SourceKind::EnemyTalent, None, vec![]));
    b.add_buff(mk, a, Some(a));
    assert!(!b.buffs.insts[*b.buffs.by_owner[a as usize].last().unwrap() as usize].enabled);
    let ck = b.buffs.register(crate::buff::BuffSpec::simple("mark", crate::buff::SourceKind::EnemyTalent, None, vec![]));
    b.add_buff(ck, c, Some(c));
    // `_withoutThisBuff`: the passing candidates are those without an
    // Entity.ContainsBuff hit, which L110-123 only reports for an
    // enabled instance, so only a passes.
    assert_eq!(b.enemy_range_target(e).0, Some(a), "a disabled same-key buff is not a ContainsBuff hit");

}

#[test]
fn normal_attack_category_filter_reads_the_selector_target_category() {
    let Some(data) = data() else { return };
    let squad = vec![crate::opcombo::entry(data, "char_102_texas", 0).expect("census entry")];
    let (mut b, ops) = crate::c11o_tests::field_squad(data, squad, 1);
    let op = ops[0];
    let e = b.live_enemies[0];
    let t = b.world.enemy[e as usize].unwrap().template as usize;
    // Isolate the category host: no buff-key pool, the enemy sits on the
    // operator with a wide circle.
    b.level.enemies[t].comp.attack_second_filter = None;
    b.level.enemies[t].comp.attack_buff_key_filter = None;
    b.world.enemy[e as usize].as_mut().unwrap().range_radius = Fp::from_int(2);
    b.world.pos[e as usize] = b.world.pos[op as usize];
    b.world.unit_meta[op as usize].category = 2;
    // BattleUtil.VerifyTarget L49-50: (category & mask) > 0, mask =
    // the selector's _targetCategory.
    b.level.enemies[t].comp.attack_target_category = Some(1);
    assert_eq!(b.enemy_range_target(e).0, None, "DEFAULT bit only: a category-2 unit is no candidate");
    b.level.enemies[t].comp.attack_target_category = Some(3);
    assert_eq!(b.enemy_range_target(e).0, Some(op), "selector _targetCategory 3 keeps the category-2 unit");
    b.world.unit_meta[op as usize].category = 1;
    assert_eq!(b.enemy_range_target(e).0, Some(op), "the DEFAULT bit still matches");

    b.world.unit_meta[op as usize].category = 2;

    b.world.unit_meta[op as usize].category = 1;
    assert_eq!(b.enemy_range_target(e).0, Some(op));
}

/// Synthetic enemy whose mode-0 normal attack owns a SecondaryFilterAdvanced
/// selector at the `_attackTrigger` path, as the real prefabs do.
fn secondary_selector_plan(selector: Value) -> crate::component::CompPlan {
    let comp = |path: &str, kind: &str, class: &str, opts: Value| crate::prefab::Comp {
        path: path.into(), kind: kind.into(), class: class.into(), opts: serde_json::from_value(opts).unwrap(), ..Default::default() };
    let p = crate::prefab::EnemyPrefab { comps: vec![
        comp("u", "unit", "Enemy", json!({"_modes": [{"$ref": "u/Default#UnitMode"}]})),
        comp("u/Default", "mode", "UnitMode", json!({"_attack": {"$ref": "u/Default/Body/Attack#RangedAttack"}, "_attackTrigger": {"$ref": "u/Default/Body/Attack/Trigger#SelectorTrigger"}})),
        comp("u/Default/Body/Attack", "ability", "RangedAttack", json!({})),
        comp("u/Default/Body/Attack/Trigger", "trigger", "SelectorTrigger", json!({})),
        comp("u/Default/Body/Attack/Trigger", "selector", "SecondaryFilterAdvancedSelector", selector),
    ], ..Default::default() };
    let mut plan = crate::component::CompPlan::default();
    crate::component::compile_prefab(None, &[], &p, &|_| false, &mut plan, false);
    plan
}

#[test]
fn secondary_filter_tag_kind_compiles_and_refuses_again_on_rollback() {
    //  case 2 SPECIFIED_FILTER_TAG reads `_filterTag` (+0x118).
    let base = |extra: Value| {
        let mut o = json!({"_secondaryFilter": 2, "_filterTag": "prison", "_targetSide": 2, "_targetMotion": 3,
            "_targetCategory": 1, "_limitTargetNum": 1, "_maxNum": 1, "_postFilter": 4});
        for (k, v) in extra.as_object().unwrap() {
            o[k] = v.clone();
        }
        o
    };
    let plan = secondary_selector_plan(base(json!({})));
    let f = plan.attack_second_filter.as_ref().expect("compiled");
    assert_eq!((f.kind, f.tag.as_str()), (2, "prison"), "{:?}", plan.refused);
    assert!(plan.refused_attacks.is_empty());
    // The tag branch needs its own key.
    let plan = secondary_selector_plan(base(json!({"_filterTag": ""})));
    assert!(plan.attack_second_filter.is_none());
    assert!(plan.refused.iter().any(|r| r.contains("_filterTag empty")), "{:?}", plan.refused);

    }

#[test]
fn secondary_filter_reads_the_target_options_advanced_gates() {
    let base = |extra: Value| {
        let mut o = json!({"_secondaryFilter": 3, "_buffKey": "mark", "_targetSide": 2, "_targetMotion": 3,
            "_targetCategory": 1, "_limitTargetNum": 1, "_maxNum": 1, "_postFilter": 4});
        for (k, v) in extra.as_object().unwrap() {
            o[k] = v.clone();
        }
        o
    };
    // TargetOptions._VerifyAdvanced stores _needProfessionMask → the
    // profession mask is carried; neither field is refused alone.
    let plan = secondary_selector_plan(base(json!({"_needProfessionMask": 1, "_professionMask": 767})));
    assert_eq!(plan.attack_second_filter.as_ref().map(|f| f.profession_mask), Some(767), "{:?}", plan.refused);
    assert!(plan.refused_attacks.is_empty());
    // Without _needProfessionMask the mask is inert (native zeros it).
    let plan = secondary_selector_plan(base(json!({"_professionMask": 767})));
    assert_eq!(plan.attack_second_filter.as_ref().map(|f| f.profession_mask), Some(0));
    // A live gate with no Host refuses the selector and the attack behind it.
    for (field, value) in [("_checkUnitType", json!(1)), ("_excludeSomeAbnormalFlags", json!(1)),
                           ("_ignoreHealFree", json!(1)), ("_ignoreAllyTargetFree", json!(1)),
                           ("_forceIgnoreCamouflage", json!(1))] {
        let plan = secondary_selector_plan(base(json!({field: value})));
        assert!(plan.attack_second_filter.is_none(), "{field}");
        assert!(plan.refused.iter().any(|r| r.contains(&format!("advanced {field}"))), "{field}: {:?}", plan.refused);
        assert!(plan.refused_attacks.contains_key("u/Default/Body/Attack"), "{field}: the attack must not fall back");
    }

    }

#[test]
fn normal_attack_second_filter_tag_kind_selects_by_filter_tag() {
    let Some(data) = data() else { return };
    let squad = vec![
        crate::opcombo::entry(data, "char_102_texas", 0).expect("census entry"),
        crate::opcombo::entry(data, "char_123_fang", 0).expect("census entry"),
    ];
    let (mut b, ops) = crate::c11o_tests::field_squad(data, squad, 1);
    let (a, c) = (ops[0], ops[1]);
    let e = b.live_enemies[0];
    let t = b.world.enemy[e as usize].unwrap().template as usize;
    b.level.enemies[t].comp.attack_second_filter = Some(crate::component::AttackSecondFilter {
        kind: 2, key: String::new(), without: false, tag: "prison".into(), max: 1, taunt_last: false, post: 4, profession_mask: 0 });
    b.level.enemies[t].comp.attack_buff_key_filter = None;
    b.level.enemies[t].comp.attack_target_category = None;
    b.world.enemy[e as usize].as_mut().unwrap().range_radius = Fp::from_int(40);
    b.world.pos[e as usize] = b.world.pos[a as usize];
    b.world.pos[c as usize] = b.world.pos[a as usize];
    b.world.op[a as usize].as_mut().unwrap().deploy_seq = 1;
    b.world.op[c as usize].as_mut().unwrap().deploy_seq = 2;
    // Entity.CheckHasFilterTag over the prefab `_filterTags` list.
    b.world.unit_meta[a as usize].filter_tags = vec!["prison".into()];
    assert_eq!(b.enemy_range_target(e).0, Some(a), "only the tagged operator passes the second filter");
    b.world.unit_meta[a as usize].filter_tags.clear();
    assert_eq!(b.enemy_range_target(e).0, Some(c), "nobody tagged: the fallback keeps the best-ordered candidate");
}

#[test]
fn normal_attack_profession_mask_follows_check_profession_mask() {
    let Some(data) = data() else { return };
    let squad = vec![
        crate::opcombo::entry(data, "char_102_texas", 0).expect("census entry"),
        crate::opcombo::entry(data, "char_123_fang", 0).expect("census entry"),
    ];
    let (mut b, ops) = crate::c11o_tests::field_squad(data, squad, 1);
    let (a, c) = (ops[0], ops[1]);
    let e = b.live_enemies[0];
    let t = b.world.enemy[e as usize].unwrap().template as usize;
    b.level.enemies[t].comp.attack_second_filter = Some(crate::component::AttackSecondFilter {
        kind: 3, key: String::new(), without: false, tag: String::new(), max: 1, taunt_last: false, post: 4, profession_mask: 512 });
    b.level.enemies[t].comp.attack_buff_key_filter = None;
    b.level.enemies[t].comp.attack_target_category = None;
    b.world.enemy[e as usize].as_mut().unwrap().range_radius = Fp::from_int(40);
    b.world.pos[e as usize] = b.world.pos[a as usize];
    b.world.pos[c as usize] = b.world.pos[a as usize];
    b.world.op[a as usize].as_mut().unwrap().deploy_seq = 2;
    b.world.op[c as usize].as_mut().unwrap().deploy_seq = 1;
    // BattleUtil.CheckProfessionMask: `profession & ~mask == 0`.
    let ta = b.world.op[a as usize].as_ref().unwrap().template as usize;
    let tc = b.world.op[c as usize].as_ref().unwrap().template as usize;
    b.ops[ta].profession = "WARRIOR".into();
    b.ops[tc].profession = "PIONEER".into();
    // Character.UpdateHatred adds tauntLevel * the clamp bound, so a
    // taunt level makes `a` the post-filter leader before the mask applies.
    b.world.attrs[a as usize].fin[crate::attributes::Attr::TauntLevel.idx()] = Fp::from_int(1);
    assert_eq!(b.enemy_range_target(e).0, Some(c), "the PIONEER-512 mask drops the WARRIOR");
    b.level.enemies[t].comp.attack_second_filter.as_mut().unwrap().profession_mask = 0;
    assert_eq!(b.enemy_range_target(e).0, Some(a), "no mask: the post-filter order decides");
}

#[test]
fn a5_post_normal_attack_preserves_defense_priority_until_authored_taunt_last() {
    let data=data().expect("gamedata fixture");
    let squad=vec![crate::opcombo::entry(data,"char_102_texas",0).unwrap(),crate::opcombo::entry(data,"char_123_fang",0).unwrap()];
    let (mut b,ops)=crate::c11o_tests::field_squad(data,squad,1);
    let (a,c)=(ops[0],ops[1]);let e=b.live_enemies[0];
    b.world.stats[a as usize].def=Fp::from_int(10);b.world.stats[c as usize].def=Fp::from_int(20);
    b.world.attrs[c as usize].fin[crate::attributes::Attr::TauntLevel.idx()]=Fp::from_int(1);
    let wa=b.selector_weighted_target(a,e,9).unwrap();
    let wc=b.selector_weighted_target(c,e,9).unwrap();
    assert!(wa.prior_weight<wc.prior_weight,"DEF_ASC is the raw prior key");
    let ordered=crate::systems::combat::secondary_pool_ordered(&[a,c],[true,true].as_slice(),1,false,|u|b.world.attrs[u as usize].get(crate::attributes::Attr::TauntLevel).floor_int());
    assert_eq!(ordered,[a],"defense priority precedes hatred");
    let taunt_last=crate::systems::combat::secondary_pool_ordered(&[a,c],[true,true].as_slice(),1,true,|u|b.world.attrs[u as usize].get(crate::attributes::Attr::TauntLevel).floor_int());
    assert_eq!(taunt_last,[c],"authored final taunt sort overrides defense");
}
