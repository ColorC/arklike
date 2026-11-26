//! C11-O tests: operator talents from the prefab talent objects through the
//! component interpreter (prefabKey object names, blocked toggles with the
//! operator's block load, AdvancedCharacterValidator, `_selfOption`, the
//! removed C3 / C10-O talent families).

use crate::attributes::Attr;
use crate::battle::Battle;
use crate::component::{CKind, CRange};
use crate::data::GameData;
use crate::event::JsonlSink;
use crate::snapshot::{Snapshot, SquadChar};
use crate::world::Uid;
use serde_json::json;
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

fn top(data: &GameData, char_id: &str, skill_index: usize) -> SquadChar {
    crate::opcombo::entry(data, char_id, skill_index).expect("census entry")
}

/// RO1 1-1 with `squad` deployed by `auto_deploy`, ticked until all are on
/// the field and at least `n` enemies are alive.
pub(crate) fn field_squad(data: &'static GameData, squad: Vec<SquadChar>, n: usize) -> (B, Vec<Uid>) {
    let mut s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "ro1_n_1_1", "levelId": "Obt/Roguelike/RO1/level_rogue1_1-1", "difficulty": "NORMAL",
        "roguelikeInput": {"shield":0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType":0, "topicId": "rogue_1", "seed": 1}},
        "squad": [], "deployScript": [], "maxTicks": 36000
    }))
    .unwrap();
    let k = squad.len();
    s.squad = squad;
    let b0 = Battle::new(data, &s, JsonlSink::new(Vec::new()), false).expect("battle");
    s.deploy_script = crate::sweep::auto_deploy(&b0.level, &b0.ops);
    let mut b = Battle::new(data, &s, JsonlSink::new(Vec::new()), false).expect("battle");
    for _ in 0..36000 {
        b.tick();
        if b.live_ops.len() == k && b.live_enemies.len() >= n {
            break;
        }
    }
    assert_eq!(b.live_ops.len(), k, "squad deployed");
    let ops = s.squad.iter().map(|sc| *b.live_ops.iter().find(|&&u| b.ops[b.world.op[u as usize].as_ref().unwrap().template as usize].char_id == sc.char_id).unwrap()).collect();
    (b, ops)
}

#[test]
fn talent_candidates_name_their_prefab_object_by_prefab_key() {
    let Some(data) = data() else { return };
    // char_4102_threye: talents[0] has prefabKey "2" (the rogue_sami map
    // tag toggle), talents[1] prefabKey "1" (攻击力+N%，攻击速度+N)
    let c = &data.character_table["char_4102_threye"]["talents"];
    let t0 = crate::optalent::active_candidate(&c[0], 2, 90, 0).unwrap();
    let t1 = crate::optalent::active_candidate(&c[1], 2, 90, 0).unwrap();
    assert_eq!((t0["prefabKey"].as_str(), t1["prefabKey"].as_str()), (Some("2"), Some("1")));
    let e0 = crate::opcomp::compile_talent(t0, "char_4102_threye", 0, None).unwrap().unwrap_err();
    assert!(e0.contains("MapTagToggleChecker"), "{e0}");
    let p1 = crate::opcomp::compile_talent(t1, "char_4102_threye", 1, None).unwrap().expect("Talents/1 compiles");
    let mods: Vec<Attr> = p1.abilities.iter().flat_map(|a| a.kind.buffs().iter().flat_map(|b| b.mods.iter().map(|m| m.0))).collect();
    assert!(mods.contains(&Attr::Atk) && mods.contains(&Attr::AttackSpeed), "{mods:?}");
    assert!(p1.text_diff.is_empty(), "{:?}", p1.text_diff);
}

#[test]
fn blocked_toggle_talent_reads_the_operators_block_load() {
    let Some(data) = data() else { return };
    // char_356_broca: ToggleablePassiveBuffAbility + BlockedToggleChecker
    // `_blockMinCnt` 2, text 阻挡两个以上的敌人时，攻击力和防御力+N%
    let t = data.operator(&top(data, "char_356_broca", 0)).unwrap();
    assert!(t.comp_talents.iter().any(|a| matches!(a.kind, CKind::Toggle { .. })));
    let (mut b, ops) = field_squad(data, vec![top(data, "char_356_broca", 0)], 0);
    let op = ops[0];
    let got = |b: &B, a: Attr| b.world.attrs[op as usize].get(a);
    let (a0, d0) = (got(&b, Attr::Atk), got(&b, Attr::Def));
    let cap = b.world.blocker[op as usize].unwrap().capacity;
    assert!(cap >= 2);
    b.world.blocker[op as usize].as_mut().unwrap().used = 1;
    b.comp_update(op);
    assert_eq!((got(&b, Attr::Atk), got(&b, Attr::Def)), (a0, d0), "one blocked: off");
    b.world.blocker[op as usize].as_mut().unwrap().used = 2;
    b.comp_update(op);
    assert!(got(&b, Attr::Atk) > a0 && got(&b, Attr::Def) > d0, "two blocked: on");
    b.world.blocker[op as usize].as_mut().unwrap().used = 0;
    b.comp_update(op);
    assert_eq!((got(&b, Attr::Atk), got(&b, Attr::Def)), (a0, d0), "released: off");
}

#[test]
fn advanced_character_validator_reads_the_rarity_mask_and_skips_enemies() {
    let Some(data) = data() else { return };
    // char_130_doberm: GlobalAuraAbility + AdvancedCharacterValidator
    // `_rarityMask` 4 (所有三星干员), `_buildableType` 3,
    // `_deployPositionFromData` 3 without `_checkDeployPosition`
    let t = data.operator(&top(data, "char_130_doberm", 0)).unwrap();
    let a = t.comp_talents.iter().find(|a| matches!(a.kind, CKind::Aura { .. })).expect("doberm aura");
    let CKind::Aura { range, rarity_mask, prof_mask, filter, .. } = &a.kind else { unreachable!() };
    assert_eq!((*range, *rarity_mask, *prof_mask, filter.same_side), (CRange::Global, 4, 0, true));
    // doberm (4*) + texas (5*) + melan (3*): only melan carries the aura
    // (picked up at the owner's next update after melan's deploy)
    let squad = vec![top(data, "char_130_doberm", 0), top(data, "char_102_texas", 0), top(data, "char_208_melan", 0)];
    let (mut b, ops) = field_squad(data, squad, 0);
    for _ in 0..30 {
        b.tick();
    }
    let targets: Vec<Uid> = b.world.comp[ops[0] as usize].as_ref().map(|c| c.aura.iter().map(|x| x.1).collect()).unwrap_or_default();
    assert_eq!(targets, vec![ops[2]]);
}

#[test]
fn self_option_zero_and_one_include_the_owner_two_excludes_it() {
    let comp = |path: &str, class: &str, kind: &str, opts: serde_json::Value| crate::prefab::Comp { path: path.into(), kind: kind.into(), class: class.into(), opts: serde_json::from_value(opts).unwrap(), buffs: Default::default(), nodes: Vec::new(), ..Default::default() };
    // shared by both sides (compile_prefab op = false / true)
    let aura_of = |so: i64, op: bool| {
        let mut aura = comp(
            "u/Talents/1",
            "GlobalAuraAbility",
            "ability",
            json!({"_selfOption": so, "_targetValidator": {"$ref": "u/Talents/1#TargetValidator"}, "_removeBuffWhenAbilityDetached": 1}),
        );
        aura.buffs.insert("_buffs".into(), vec![serde_json::from_value(json!({"key": "k", "life_type": 2, "mods": [[1, 1, 0.1, false]], "template": "empty"})).unwrap()]);
        let tv = comp("u/Talents/1", "TargetValidator", "validator", json!({"_targetOptions": {"targetSide": 1, "targetMotion": 3, "targetCategory": 1}}));
        let tc = comp("u/Talents/1", "Talent", "talent", json!({"_attackBlackboardModeIndex": -1, "_defaultModeIndex": -1}));
        let p = crate::prefab::EnemyPrefab { comps: vec![tc, aura, tv], ..Default::default() };
        let mut plan = crate::component::CompPlan::default();
        crate::component::compile_prefab(None, &[], &p, &|_| false, &mut plan, op);
        assert!(plan.refused.is_empty(), "{:?}", plan.refused);
        plan.abilities.iter().find_map(|a| match &a.kind {
            CKind::Aura { exclude_self, .. } => Some(*exclude_self),
            _ => None,
        })
    };
    for op in [false, true] {
        assert_eq!((aura_of(0, op), aura_of(1, op), aura_of(2, op)), (Some(false), Some(false), Some(true)), "op {op}");
    }
}

#[test]
fn respawn_time_modifiers_bind_without_an_m1_effect() {
    let Some(data) = data() else { return };
    // char_502_nblade: PassiveBuffAbility, one buff of AttributeType 21
    // (RESPAWN_TIME) from the blackboard, text 再部署时间-30秒
    let cand = crate::optalent::active_candidate(&data.character_table["char_502_nblade"]["talents"][0], 2, 90, 0).unwrap();
    let p = crate::opcomp::compile_talent(cand, "char_502_nblade", 0, None).unwrap().expect("compiles");
    assert!(p.abilities.iter().all(|a| a.kind.buffs().iter().all(|b| b.mods.is_empty())));
    let t = data.operator(&top(data, "char_502_nblade", 0)).unwrap();
    assert!(t.refusals.is_empty(), "{:?}", t.refusals);
}

#[test]
fn removed_talent_families_leave_one_representation() {
    let Some(data) = data() else { return };
    // C3 self attribute / C10-O field aura / self evade talents now run only
    // as prefab objects; a refused prefab object refuses the talent (no
    // fallback to the text family).
    for (c, si) in [("char_208_melan", 0), ("char_108_silent", 0), ("char_501_durin", 0)] {
        let t = data.operator(&top(data, c, si)).unwrap();
        assert!(!t.comp_talents.is_empty(), "{c}");
        assert!(t.cond_parts.is_empty(), "{c}");
    }
    // chimes: PassiveBuffAbility with loadFromDB LIMITED buffs the
    // interpreter refuses; C3 used to run its attribute part alone
    let cand = crate::optalent::active_candidate(&data.character_table["char_4083_chimes"]["talents"][0], 2, 90, 0).unwrap();
    assert!(matches!(crate::optalent::classify(cand).0, crate::optalent::TalentFamily::SelfAttribute(_)));
    match crate::opcomp::route(cand, "char_4083_chimes", 0, None) {
        crate::opcomp::Route::Prefab(_) => {}
        crate::opcomp::Route::Refused(l) => assert!(l.starts_with("comp:"), "{l}"),
        r => panic!("{r:?}"),
    }
}
