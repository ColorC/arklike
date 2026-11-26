//! A6 g9b (A5 group 9 / group 5): AnimatedActionToOwnerAbility `_attack` /
//! `_combat` slot with a non-empty `_actions` list behind an AlwaysTrigger
//! (enemy_2143_shwksc in ro6_b_3, enemy_2144_shwks2 in ro6_b_3_b).
//! Native: AnimatedActionToOwnerAbility.OnSpellStart f40070 L31-93,
//! AlwaysTrigger.Search a82240 / get_target a823c0,
//! Enemy.AttackWrapper.SearchTarget ad3d50 (rule-spec).
use crate::{
    battle::Battle,
    enemy_sm::{self, SlotKind},
    event::NullSink,
    fp::Fp,
    world::Uid,
};
type B = Battle<NullSink>;

const SHWKSC: &str = "enemy_2143_shwksc";
const SHWKS2: &str = "enemy_2144_shwks2";
const SHDFB: &str = "enemy_2154_shdfb";
const STAGES: [(&str, &str, &str); 2] = [
    ("ro6_b_3", "Obt/Roguelike/RO6/level_rogue6_b-3", SHWKSC),
    ("ro6_b_3_b", "Obt/Roguelike/RO6/level_rogue6_b-3-b", SHWKS2),
];

fn battle(stage: &str, level: &str) -> Option<B> {
    let data = crate::c10e_tests::data()?;
    let s = crate::c10e_tests::snap("rogue_6", stage, &serde_json::json!(level));
    Some(Battle::new(data, &s, NullSink, false).unwrap())
}

fn alive_of(b: &B, key: &str) -> Vec<Uid> {
    (0..b.world.len())
        .filter(|&u| b.world.alive[u] && b.world.enemy[u].is_some_and(|e| b.level.enemies[e.template as usize].key == key))
        .map(|u| u as Uid)
        .collect()
}

#[test]
// The hosted profile is admitted per class + serialized fields; the other
// AlwaysTrigger modes and same-class slots keep their previous status.
fn always_trigger_owner_action_slots_are_admitted_only_for_the_hosted_profile() {
    for key in [SHWKSC, SHWKS2] {
        let m = &enemy_sm::modes_of(key)[0];
        let a = m.attack.as_ref().expect("AlwaysTrigger `_attack` reachable (Search a82240 true)");
        assert_eq!(a.kind, SlotKind::OwnerActionList, "{key}");
        assert!(m.attack_always, "{key}");
        let c = m.combat_own.as_ref().unwrap();
        assert_eq!(c.kind, SlotKind::OwnerActionList, "{key}");
        assert_eq!(a.path, c.path, "{key}: `_attack` and `_combat` name one Ability object");
        assert!(a.timing.is_some(), "{key}: attack_timing Default/Attack (clip 2.0, OnAttack 0.7667)");
        assert!(crate::enemy_owner_action_slot::eligible(&a.path).is_ok());
    }
    // AlwaysTrigger `_attack` of every other class stays unreached (A6 g9b
    // census: 35 of 37 AlwaysTrigger modes).
    for (key, mode) in [("enemy_10057_cjstel", 1), ("enemy_10144_xdelk", 1), ("enemy_10134_pycspy", 2),
        ("enemy_2056_smedzi", 1), ("enemy_5001_lazdfd", 0), ("enemy_10136_pycblk", 2), ("enemy_10186_ppparc", 2)] {
        let m = &enemy_sm::modes_of(key)[mode];
        assert!(m.attack.is_none() && !m.attack_always, "{key} mode {mode}");
    }
    // Same class outside the profile (`_activeBuffs`, sibling behaviours or
    // no complete serialized fields): the class refusal text is unchanged.
    for (key, mode) in [("enemy_10104_mjcbln", 0), ("enemy_10104_mjcbln_2", 0), ("enemy_8016_misery", 1), ("enemy_8016_misery", 3)] {
        let m = &enemy_sm::modes_of(key)[mode];
        assert!(matches!(m.combat_own.as_ref().unwrap().kind, SlotKind::Refused("AnimatedActionToOwnerAbility")), "{key} mode {mode}");
        assert!(crate::enemy_owner_action_slot::eligible(&m.combat_own.as_ref().unwrap().path).is_err(), "{key} mode {mode}");
    }
}

#[test]
// Both stages compile the one SummonEnemiesFollowMyRoute node, load the
// summoned key, and lose the `mode 0 _combat AnimatedActionToOwnerAbility`
// refusal (and do not trade it for the AlwaysTrigger mode-selector one).
fn shwksc_stages_compile_the_summon_program_without_refusals() {
    for (stage, level, key) in STAGES {
        let Some(b) = battle(stage, level) else { return };
        let ti = b.level.enemies.iter().position(|t| t.key == key).unwrap_or_else(|| panic!("{key} in {stage}"));
        let t = &b.level.enemies[ti];
        let path = format!("{key}/Modes/Default/Body/Attack");
        let ops = t.comp.owner_action_programs.get(&path)
            .unwrap_or_else(|| panic!("{stage}: no owner-action program"))
            .as_ref()
            .unwrap_or_else(|e| panic!("{stage}: {e}"));
        assert_eq!(ops.len(), 1, "{stage}: {ops:?}");
        assert!(matches!(ops[0], crate::nodes::Op::CastingCleanup(_) | crate::nodes::Op::Summon(_)), "{stage}: {:?}", ops[0]);
        assert!(t.summon_keys.iter().any(|k| k == SHDFB), "{stage}: {:?}", t.summon_keys);
        assert!(b.level.summon_index.iter().any(|(k, _)| k == SHDFB), "{stage}");
        assert!(!t.comp.refused_attacks.contains_key(&path), "{stage}: {:?}", t.comp.refused_attacks);
        assert!(!t.comp.attack_tag_selectors.contains_key(&0), "{stage}: AlwaysTrigger has no spatial selector");
        assert!(b.sm_refusals(ti).is_empty(), "{stage}: {:?}", b.sm_refusals(ti));
        assert!(!b.level.load_refusals.iter().any(|(_, d)| d.contains(key)), "{stage}: {:?}", b.level.load_refusals);
    }
}

#[test]
// ro6_b_3 as authored (wave spawn): MOVE -> ATTACK as soon as the slot is
// ready (no range search), one shdfb per cast at the OnAttack point
// (0.7667 s of the 2.0 s clip; scale min(5 / 2, _maxAnimScale 1) = 1), the
// next cast one attack period (baseAttackTime 5 s) later; the summoner
// never moves and no refusal is recorded.
fn shwksc_summons_shdfb_from_its_always_trigger_attack_slot() {
    let (stage, level, key) = STAGES[0];
    let Some(mut b) = battle(stage, level) else { return };
    let mut host: Option<Uid> = None;
    let mut host_pos = (Fp::ZERO, Fp::ZERO);
    let mut first_attack: Option<Fp> = None;
    let mut summons: Vec<Fp> = Vec::new();
    let mut seen = 0usize;
    for _ in 0..30 * 120 {
        b.tick();
        if host.is_none() {
            host = alive_of(&b, key).first().copied();
            if let Some(h) = host { host_pos = b.world.pos[h as usize]; }
        }
        let Some(h) = host else { continue };
        let u = h as usize;
        if first_attack.is_none() && b.world.esm[u].state == enemy_sm::ATTACK {
            first_attack = Some(b.play_time);
            assert_eq!(b.world.esm[u].casting, enemy_sm::ATTACK);
            assert!(b.world.esm[u].pending.is_some_and(|p| p.owner_actions), "spell pending, no damage packet");
        }
        // Count every shdfb ever spawned (they walk away and may die).
        let now = (0..b.world.len()).filter(|&x| b.world.enemy[x].is_some_and(|e| b.level.enemies[e.template as usize].key == SHDFB)).count();
        if now > seen {
            for _ in seen..now { summons.push(b.play_time); }
            seen = now;
        }
        if summons.len() >= 2 { break; }
    }
    let h = host.expect("shwksc spawned by its wave");
    let first = first_attack.expect("AlwaysTrigger slot entered ATTACK");
    assert!(summons.len() >= 2, "summons {summons:?}, refused {:?}", b.refused);
    let hit = summons[0] - first;
    assert!(hit >= Fp::from_data(0.70) && hit <= Fp::from_data(0.95), "OnAttack offset {hit:?}");
    let period = summons[1] - summons[0];
    assert!(period >= Fp::from_data(4.9) && period <= Fp::from_data(5.15), "attack period {period:?}");
    assert_eq!(b.world.pos[h as usize], host_pos, "UNMOVABLE summoner stays put");
    for s in alive_of(&b, SHDFB) {
        assert!(b.world.mover[s as usize].is_some(), "the summon follows the host route");
    }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
}
