//! C22 tests: the enemy skill cast path (TriggerEnemySkill -> EnemySkill +
//! EmptyAnimatedAbility, the skill object's BuffToOwner on cast events 2-5)

use crate::battle::{ Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::c13_tests::level_snap;
use crate::component::CKind;
use crate::event::NullSink;
use crate::fp::Fp;
use crate::world::Uid;

fn key_of(b: &Battle<NullSink>, u: Uid) -> String {
    b.world.enemy[u as usize].map(|e| b.level.enemies[e.template as usize].key.clone()).unwrap_or_default()
}

fn mode_of(b: &Battle<NullSink>, u: Uid) -> Option<u8> {
    b.world.comp[u as usize].as_ref().map(|s| s.mode)
}

fn has_buff(b: &Battle<NullSink>, u: Uid, key: &str) -> bool {
    b.buffs.by_owner.get(u as usize).is_some_and(|l| l.iter().any(|&x| !b.buffs.insts[x as usize].finished && b.buffs.specs[b.buffs.insts[x as usize].spec as usize].key == key))
}

fn first_dslntc(b: &mut Battle<NullSink>) -> Option<Uid> {
    while b.outcome.is_none() && b.frame < 40000 {
        if let Some(u) = b.live_enemies.iter().copied().find(|&u| key_of(b, u).starts_with("enemy_1151_dslntc")) {
            return Some(u);
        }
        b.tick();
    }
    None
}

#[test]
fn dslntc_hit_below_the_listener_ratio_casts_awake_and_switches_to_normal() {
    let Some(d) = data() else { return };
    // Sami-5 t-7: enemy_1151_dslntc sleeps (Sleep mode: DISARMED listener,
    // UNMOVABLE 30 s); the empty squad never hits it.
    let s = level_snap("Obt/Roguelike/RO5/level_rogue5_t-7", "rogue_5");
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let u = first_dslntc(&mut b).expect("dslntc spawns");
    let mine: Vec<&String> = b.refused.iter().map(|(_, k)| k).filter(|k| k.contains("dslntc") && (k.contains("Awake") || k.contains("Sleepwalking") || k.contains("CastEventPath"))).collect();
    assert!(mine.is_empty(), "{mine:?}");
    let t = b.world.enemy[u as usize].unwrap().template as usize;
    let comp = &b.level.enemies[t].comp;
    let sc = comp.abilities.iter().find(|a| matches!(&a.kind, CKind::SkillCast { alias, .. } if alias == "Awake")).expect("Awake SkillCast");
    let CKind::SkillCast { family, cooldown, timing, .. } = &sc.kind else { unreachable!() };
    assert_eq!(family, &3);
    // `_timeMode` 1, `_cooldown` 0: clip 1.0 s x max(0 / 1, 0.1) = 0.1 s.
    assert_eq!(cooldown, &Some(Fp::ZERO));
    assert_eq!(timing.times(Fp::ZERO), (Fp::from_ratio(1, 10), Fp::from_ratio(1, 10)));
    assert_eq!(comp.abilities.iter().filter(|a| a.path == sc.path && matches!(a.kind, CKind::CastBuff { slots: 4, .. })).count(), 2, "Awake BuffToOwner x2");
    assert_eq!(mode_of(&b, u), Some(0), "spawns asleep");
    for _ in 0..30 {
        b.tick();
    }
    assert_eq!(mode_of(&b, u), Some(0), "unhurt -> keeps sleeping");
    let m = b.world.stats[u as usize].max_hp;
    b.world.hp[u as usize] = m.mul(Fp::from_data(0.5));
    // Listener (0.01 s) -> TriggerEnemySkill Awake: ON_CAST_START 2 adds
    // dslntc_awake[mark]; the cast end (0.1 s) ON_CAST_END 3 adds
    // dslntc_switch -> SwitchMode 1.
    let mut marked = None;
    let mut woke = None;
    for f in 0..60 {
        b.tick();
        if marked.is_none() && has_buff(&b, u, "dslntc_awake[mark]") {
            marked = Some(f);
        }
        if woke.is_none() && mode_of(&b, u) == Some(1) {
            woke = Some(f);
        }
    }
    let (Some(mk), Some(wk)) = (marked, woke) else { panic!("mark {marked:?} woke {woke:?}") };
    assert!(mk <= 3, "mark at frame {mk}");
    assert!(wk > mk && wk <= mk + 4, "mark {mk} -> Normal {wk} (0.1 s cast)");
    // Switched back: the C20 refusal.
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    first_dslntc(&mut b).expect("dslntc spawns");
    assert!(b.refused.iter().any(|(_, k)| k.contains("dslntc_hp_listener: nodes TriggerEnemySkill")), "{:?}", b.refused);
}

#[test]
fn trigger_enemy_skill_compiles_only_the_node_path_options() {
    use serde_json::json;
    let node = |extra: &str| {
        let mut n = json!({"$type": "Torappu.Battle.Action.Nodes+TriggerEnemySkill, Assembly-CSharp", "_ownerType": "BUFF_OWNER", "_targetType": "BUFF_OWNER", "_skillName": "Awake", "_interruptCurAbility": true, "_interruptCurAbilityUnlessItIsExpectedAbility": false, "_tryCastDirectlyWhenNoTarget": false, "_checkSkillActive": false, "_checkSkillReady": false, "_assignCombatAbility": false, "_forceFindTargetBySkillSelector": false, "_clearPalsyingBuffBeforeTrigger": true});
        if !extra.is_empty() {
            n[extra] = json!(true);
        }
        json!({"eventToActions": {"ON_BUFF_TRIGGER": [n]}})
    };
    let none = |_: &str| None;
    let bs = |_: &str| None;
    let g = crate::nodes::with_owner_side(true, || crate::nodes::compile("t", &node(""), &none, &bs)).expect("node path compiles");
    let mut names = Vec::new();
    g.enemy_skill_names(&mut names);
    assert_eq!(names, vec!["Awake".to_string()]);
    for k in ["_checkSkillActive", "_checkSkillReady", "_assignCombatAbility", "_forceFindTargetBySkillSelector"] {
        assert!(crate::nodes::with_owner_side(true, || crate::nodes::compile("t", &node(k), &none, &bs)).is_err(), "{k}");
    }
    assert!(crate::nodes::with_owner_side(false, || crate::nodes::compile("t", &node(""), &none, &bs)).is_err(), "operator-owned");
}

#[test]
fn a_state_switch_during_the_skill_cast_ends_it_with_cast_end() {
    let Some(d) = data() else { return };
    let s = level_snap("Obt/Roguelike/RO5/level_rogue5_t-7", "rogue_5");
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let u = first_dslntc(&mut b).expect("dslntc spawns");
    let t = b.world.enemy[u as usize].unwrap().template as usize;
    let i = b.level.enemies[t].comp.abilities.iter().position(|a| matches!(&a.kind, CKind::SkillCast { alias, .. } if alias == "Awake")).expect("Awake");
    // Cast by hand, then stun in the cast: StunState entry interrupts
    // (FinishIfNot INTERRUPTED -> ON_CAST_END 3 -> dslntc_switch).
    assert!(b.trigger_enemy_skill(u, i, 1));
    assert_eq!(b.world.esm[u as usize].skill, Some(i as u16));
    assert!(has_buff(&b, u, "dslntc_awake[mark]"), "ON_CAST_START 2");
    b.world.abnormal[u as usize] |= crate::buff::ABN_STUNNED;
    b.enemy_fsm_update(u);
    assert_eq!(b.world.esm[u as usize].skill, None, "interrupted");
    assert_eq!(b.world.esm[u as usize].casting, 0);
    b.tick();
    assert_eq!(mode_of(&b, u), Some(1), "ON_CAST_END 3 on the interrupt -> Normal");
}
