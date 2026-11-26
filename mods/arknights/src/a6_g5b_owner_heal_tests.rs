//! A6 g5b: two EnemyStateMachine slot classes of the 453-level full run.
//! * ro2_b_6 `enemy_2039_syskad: mode 0 _attack RangedHeal` -- RangedHeal
//!   (Heal.DoSetData f5e700, RangedHeal.OnCastOnTarget f6bfa0, ApplyHeal.Execute
//!   1156e10, AbilityStandard.CastToTarget 5fbe40 / UpdateTargets 600720).
//! * ro5_n_4_2 `enemy_10037_cnvpcar: mode 0 _combat InstantActionToOwnerAbility`
//!   -- InstantActionToOwnerAbility.OnSpellStart f4d990, EmptyAbility pre/post
//!   delay one coroutine step (611140 / 611060), get_cooldown 60a6c0 = 0.
use crate::{
    attributes::{Attr, AttrSet, N_ATTR},
    battle::Battle,
    enemy_sm::{self, SlotKind},
    event::{NullSink, Side},
    fp::Fp,
    world::Uid,
};
type B = Battle<NullSink>;

const SYSKAD: &str = "enemy_2039_syskad";
const CNVPCAR: &str = "enemy_10037_cnvpcar";
const HEAL_REFUSAL: &str = "enemy_2039_syskad: mode 0 _attack RangedHeal";
const INSTANT_REFUSAL: &str = "_combat InstantActionToOwnerAbility";

fn battle(topic: &str, stage: &str, level: &str) -> Option<B> {
    let data = crate::c10e_tests::data()?;
    let s = crate::c10e_tests::snap(topic, stage, &serde_json::json!(level));
    Some(Battle::new(data, &s, NullSink, false).unwrap())
}

fn heal_level() -> Option<B> { battle("rogue_2", "ro2_b_6", "Obt/Roguelike/RO2/level_rogue2_b-6") }
fn instant_level() -> Option<B> { battle("rogue_5", "ro5_n_4_2", "Obt/Roguelike/RO5/level_rogue5_4-2") }

fn template(b: &B, pred: impl Fn(&str) -> bool) -> Option<usize> {
    b.level.enemies.iter().position(|t| pred(&t.key))
}

fn spawn(b: &mut B, t: usize) -> Uid {
    let route = b.plans.iter().position(Option::is_some).expect("a compiled level route");
    let u = b.world.len() as Uid;
    b.spawn_enemy(t, route, Fp::ZERO, Fp::ZERO, (0, 0, 0));
    assert!(b.world.enemy[u as usize].is_some(), "{:?}", b.refused);
    u
}

fn has_refusal(b: &B, text: &str) -> Vec<String> {
    b.refused.iter().map(|(_, d)| d.clone()).filter(|d| d.contains(text)).collect()
}

#[test]
// Admission per class + serialized fields; the census of both classes in
// UnitMode slots (A6 g5b): InstantActionToOwnerAbility only on the
// cnvpcar / cnvpcar_2 `_combat`; RangedHeal on syskad mode 0 (`_attack` =
// `_combat`), musqrl / musqrl_2 mode 1 behind a NeverTrigger.
fn slots_are_admitted_by_class_and_serialized_fields() {
    let m = &enemy_sm::modes_of(SYSKAD)[0];
    let a = m.attack.as_ref().expect("SelectorTrigger `_attack` reachable");
    assert_eq!(a.kind, SlotKind::RangedHeal);
    let c = m.combat_own.as_ref().unwrap();
    assert_eq!(c.kind, SlotKind::RangedHeal);
    assert_eq!(a.path, c.path, "`_attack` and `_combat` name one RangedHeal object");
    assert!(a.timing.is_some(), "attack_timing Default/Attack (clip 2.6667, OnAttack 1.1667)");
    assert!(crate::enemy_ranged_heal_slot::eligible(&a.path).is_ok());
    for key in [CNVPCAR, "enemy_10037_cnvpcar_2"] {
        let m = &enemy_sm::modes_of(key)[0];
        assert!(m.attack.is_none(), "{key}: no `_attack`");
        let c = m.combat_own.as_ref().unwrap();
        assert_eq!(c.kind, SlotKind::InstantOwnerActions, "{key}");
        let tm = c.timing.expect("EmptyAbility one-step coroutine timing");
        assert!(tm.has_zero_clip(), "{key}: no animation clip, pre/post one coroutine step");
        assert!(crate::enemy_instant_owner_action_slot::eligible(&c.path).is_ok(), "{key}");
    }
}

#[test]
// ro2_b_6: the RangedHeal plan compiles (selector max 3 = `_maxNum`, no
// `attack@max_target`; heal_scale 1 = Heal.DoSetData default; projectile key)
// and the state-machine refusal is gone at load and after the level runs.
fn syskad_stage_compiles_the_ranged_heal_plan_without_the_refusal() {
    let Some(mut b) = heal_level() else { return };
    let ti = template(&b, |k| k == SYSKAD).expect("syskad in ro2_b_6");
    let path = format!("{SYSKAD}/Modes/Default/Body/Attack");
    let plan = b.level.enemies[ti].comp.ranged_heal_plans.get(&path)
        .unwrap_or_else(|| panic!("no RangedHeal plan"))
        .as_ref()
        .unwrap_or_else(|e| panic!("{e}"))
        .clone();
    assert_eq!(plan.heal_scale, Fp::ONE);
    assert_eq!(plan.selector.max, 3);
    assert_eq!(plan.projectile, "projectile_enemy_syskad_1");
    assert!(!b.sm_refusals(ti).iter().any(|r| r.contains("RangedHeal")), "{:?}", b.sm_refusals(ti));
    let mut seen = false;
    for _ in 0..36000 {
        b.tick();
        seen |= (0..b.world.len()).any(|u| b.world.enemy[u].is_some_and(|e| e.template as usize == ti));
        if seen { break; }
    }
    assert!(seen, "syskad spawned by its wave");
    for _ in 0..30 * 30 { b.tick(); }
    assert!(has_refusal(&b, HEAL_REFUSAL).is_empty(), "{:?}", has_refusal(&b, HEAL_REFUSAL));
    assert!(has_refusal(&b, "RangedHeal").is_empty(), "{:?}", has_refusal(&b, "RangedHeal"));
}

#[test]
// One RangedHeal cast: UpdateTargets at CastToTarget picks the injured allies
// lowest HP ratio first (postFilter 3), at most 3 (`_maxNum`); each gets one
// projectile whose hit heals source atk x heal_scale 1 (ApplyHeal ->
// CalculateHeal), capped at max HP. The fourth (healthiest) ally and the
// uninjured caster are not healed by that cast.
fn syskad_heals_the_three_lowest_hp_ratio_allies_by_its_atk() {
    let Some(mut b) = heal_level() else { return };
    let ts = template(&b, |k| k == SYSKAD).expect("syskad in ro2_b_6");
    let to = b.level.enemies.iter().position(|t| t.key != SYSKAD && t.talents.is_empty())
        .or_else(|| template(&b, |k| k != SYSKAD))
        .expect("another enemy template in ro2_b_6");
    let s = spawn(&mut b, ts);
    let allies: Vec<Uid> = (0..4).map(|_| spawn(&mut b, to)).collect();
    for (i, &x) in allies.iter().enumerate() {
        let max = b.world.stats[x as usize].max_hp;
        b.world.hp[x as usize] = max.mul(Fp::from_ratio(i as i64 + 1, 10));
    }
    let pre: Vec<Fp> = allies.iter().map(|&x| b.world.hp[x as usize]).collect();
    let mut atk_prev = b.world.stats[s as usize].atk;
    let mut first: Option<usize> = None;
    let mut healed: Vec<(usize, Fp, Fp, Fp)> = Vec::new(); // (ally, delta, atk before tick, atk after tick)
    for tick in 0..30 * 40 {
        let centre = b.world.pos[s as usize];
        for &x in &allies { b.world.pos[x as usize] = centre; }
        // The level's own waves also spawn syskad; keep every other healer
        // far from the arranged allies so only `s` can select them.
        for w in 0..b.world.len() {
            if w != s as usize && b.world.alive[w] && !allies.contains(&(w as Uid))
                && b.world.enemy[w].is_some() {
                b.world.pos[w] = (Fp::from_int(-50), Fp::from_int(-50));
            }
        }
        let before: Vec<Fp> = allies.iter().map(|&x| b.world.hp[x as usize]).collect();
        b.tick();
        let atk_now = b.world.stats[s as usize].atk;
        for (i, &x) in allies.iter().enumerate() {
            let d = b.world.hp[x as usize] - before[i];
            if d > Fp::ZERO {
                healed.push((i, d, atk_prev, atk_now));
                if first.is_none() { first = Some(tick); }
            }
        }
        atk_prev = atk_now;
        // The cast's projectiles all land within 2 s; the next cast is one
        // attack period (baseAttackTime 6 s) later.
        if first.is_some_and(|f| tick >= f + 60) { break; }
    }
    assert!(first.is_some(), "no heal; refused {:?}", b.refused);
    let mut who: Vec<usize> = healed.iter().map(|h| h.0).collect();
    who.sort();
    who.dedup();
    assert_eq!(who, vec![0, 1, 2], "lowest three HP ratios, one projectile each: {healed:?}");
    assert_eq!(healed.len(), 3, "{healed:?}");
    for &(i, d, a0, a1) in &healed {
        let x = allies[i] as usize;
        let cap = b.world.stats[x].max_hp - pre[i];
        assert!(d == a0.min(cap) || d == a1.min(cap), "ally {i}: healed {d:?}, atk {a0:?}/{a1:?}, missing {cap:?}");
    }
    assert_eq!(b.world.hp[allies[3] as usize], pre[3], "the fourth ally is outside maxNum 3");
    assert!(has_refusal(&b, "RangedHeal").is_empty(), "{:?}", b.refused);
}

#[test]
// ro5_n_4_2: the `_actions` list compiles to one InstantKill on SOURCE and
// the `_combat InstantActionToOwnerAbility` refusal is gone at load and
// after the level runs.
fn cnvpcar_stage_compiles_the_instant_kill_without_the_refusal() {
    let Some(mut b) = instant_level() else { return };
    let tis: Vec<usize> = (0..b.level.enemies.len()).filter(|&i| b.level.enemies[i].key.starts_with(CNVPCAR)).collect();
    assert!(!tis.is_empty(), "cnvpcar in ro5_n_4_2");
    for &ti in &tis {
        let t = &b.level.enemies[ti];
        let path = format!("{}/Modes/Default/Body/Combat", t.prefab);
        let ops = t.comp.instant_owner_action_programs.get(&path)
            .unwrap_or_else(|| panic!("{}: no program", t.key))
            .as_ref()
            .unwrap_or_else(|e| panic!("{}: {e}", t.key));
        assert_eq!(ops.len(), 1, "{ops:?}");
        assert!(matches!(ops[0], crate::nodes::Op::InstantKill { at: crate::nodes::Role::Source, no_source: false, skip_reborn: false }), "{:?}", ops[0]);
        assert!(!b.sm_refusals(ti).iter().any(|r| r.contains("InstantActionToOwnerAbility")), "{:?}", b.sm_refusals(ti));
    }
    let mut seen = false;
    for _ in 0..36000 {
        b.tick();
        seen |= (0..b.world.len()).any(|u| b.world.enemy[u].is_some_and(|e| tis.contains(&(e.template as usize))));
        if seen { break; }
    }
    assert!(seen, "cnvpcar spawned by its wave");
    for _ in 0..30 * 30 { b.tick(); }
    assert!(has_refusal(&b, INSTANT_REFUSAL).is_empty(), "{:?}", has_refusal(&b, INSTANT_REFUSAL));
}

#[test]
// Unblocked: no `_attack`, nothing casts. Blocked: CombatState casts the
// `_combat` InstantActionToOwnerAbility; after the EmptyAbility pre-delay
// coroutine step its OnSpellStart runs InstantKill on the owner itself. The
// blocker (atk 0, no attack of its own) never damages it.
fn cnvpcar_kills_itself_one_coroutine_step_after_it_is_blocked() {
    let Some(mut b) = instant_level() else { return };
    let ti = template(&b, |k| k.starts_with(CNVPCAR)).expect("cnvpcar in ro5_n_4_2");
    let e = spawn(&mut b, ti);
    let u = e as usize;
    for _ in 0..30 * 2 { b.tick(); }
    assert!(b.world.alive[u], "no `_attack`: an unblocked cnvpcar never casts");
    let hp = b.world.hp[u];
    let mut raw = [Fp::ZERO; N_ATTR];
    raw[Attr::MaxHp.idx()] = Fp::from_int(1_000_000);
    let p = b.world.spawn(Side::Ally, 0, b.world.pos[u], AttrSet::new(raw));
    b.buffs.ensure_owner(p);
    b.live_ops.push(p);
    b.world.blocked_by[u] = Some(p);
    let mut cast_at: Option<usize> = None;
    let mut died_at: Option<usize> = None;
    for tick in 0..30 * 5 {
        b.tick();
        if cast_at.is_none() && (b.world.esm[u].casting == enemy_sm::COMBAT || !b.world.alive[u]) {
            cast_at = Some(tick);
        }
        if !b.world.alive[u] {
            died_at = Some(tick);
            break;
        }
        assert_eq!(b.world.hp[u], hp, "nothing damages it before its own spell");
    }
    let (cast, died) = (cast_at.expect("COMBAT cast on the blocker"), died_at.unwrap_or_else(|| panic!("InstantKill did not run; refused {:?}", b.refused)));
    assert!(died - cast <= 2, "one pre-delay coroutine step: cast tick {cast}, death tick {died}");
    assert!(has_refusal(&b, "InstantActionToOwnerAbility").is_empty(), "{:?}", b.refused);
}
