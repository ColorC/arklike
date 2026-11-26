//! Review round 3: normal-attack projectile hit behaviours
//! (`projectile_hits.rs`, `systems/projectile.rs` plan path).

use crate::battle::{Battle, BattleOpts};
use crate::event::Side;
use crate::fp::Fp;
use crate::nodes::ProjSpec;
use crate::projectile_hits::{compile, operator, OperatorInput};
use crate::systems::projectile::{PacketAtk, Payload};
use crate::world::Uid;
use std::sync::Arc;

type B = Battle<crate::event::NullSink>;

fn input<'a>(c: &'a serde_json::Value, id: &'a str, phase: i64, text: &'a str, magical: bool) -> OperatorInput<'a> {
    OperatorInput {
        char_id: id,
        fired: crate::prefab::get().op_projectile.get(id).map(String::as_str),
        trait_cand: crate::optalent::active_candidate(&c["trait"], phase, 1, 0),
        trait_text: text,
        magical,
        talents: c["talents"].as_array().into_iter().flatten()
            .filter_map(|t| crate::optalent::active_candidate(t, phase, 1, 0))
            .map(|cand| (cand["name"].as_str().unwrap_or("").to_string(), cand)).collect(),
        skill: None,
    }
}

#[test]
fn greyy2_trait_is_its_projectile_reach_and_aftershock() {
    let Some(d) = crate::c10e_tests::data() else { return };
    let c = &d.character_table["char_1027_greyy2"];
    let text = crate::optalent::trait_text(c);
    let h = operator(&input(c, "char_1027_greyy2", 0, &text, false));
    let plan = h.plan.expect("plan").expect("greyy2 projectile has hits");
    assert_eq!(plan.key, "projectile_chr_greyy2");
    // The trait's attack@append_atk_scale 0.5 reaches the stop stage.
    assert_eq!(plan.stop[0].scale(false), Fp::from_data(0.5));
    assert!(!plan.stop[1].valid, "enable_third_attack absent -> invalid");
    assert!(matches!(h.trait_covered, Ok(true)), "{:?}", h.trait_covered);
}

#[test]
fn wisdel_talent_attack_key_reaches_the_trace_scale() {
    let Some(d) = crate::c10e_tests::data() else { return };
    let c = &d.character_table["char_1035_wisdel"];
    let text = crate::optalent::trait_text(c);
    // Elite 2: talent 1 (Talents/1, Talent `_attackBlackboardModeIndex` -1)
    // writes attack@main_atk_scale 1.15 ("攻击时对主目标的攻击力提升至
    // 115%"), which the reach stage's trace scale reads.
    let h = operator(&input(c, "char_1035_wisdel", 2, &text, false));
    let plan = h.plan.expect("plan").expect("hits");
    assert_eq!(plan.reach[0].scale(true), Fp::from_data(1.15));
    assert!(matches!(h.trait_covered, Ok(true)), "{:?}", h.trait_covered);
    // The talent's probability bomb rides on `_extraBuffsInTheEnd`, refused
    // at the reach.
    assert_eq!(plan.extra_buffs.len(), 1);
    // Elite 1: main_atk_scale 1.0.
    let h = operator(&input(c, "char_1035_wisdel", 1, &text, false));
    assert_eq!(h.plan.expect("plan").expect("hits").reach[0].scale(true), Fp::ONE);
    // Elite 0 (no talent): the key reads absent.
    let h = operator(&input(c, "char_1035_wisdel", 0, &text, false));
    assert!(h.plan.expect("plan").is_some());
    assert!(matches!(h.trait_covered, Ok(true)), "{:?}", h.trait_covered);
}

#[test]
fn skill_ability_operands_do_not_shadow_the_default_projectile_blackboard() {
    let Some(d) = crate::c10e_tests::data() else { return };
    let c = &d.character_table["char_1035_wisdel"];
    let text = crate::optalent::trait_text(c);
    let sid = c["skills"][0]["skillId"].as_str().unwrap();
    let mut i = input(c, "char_1035_wisdel", 2, &text, false);
    i.skill = Some((sid.into(), &d.skill_table[sid]["levels"][0]["blackboard"]));
    let p = operator(&i).plan.unwrap().unwrap();
    assert_eq!(p.reach[0].scale(true), Fp::from_data(1.15));
    assert_eq!(p.stop[0].scale(false), Fp::from_data(0.5));
    assert_eq!(p.stop[0].scale(true), Fp::from_data(1.15).mul(Fp::from_data(0.5)));
    // An actual explicit attack@ writer remains refused until its runtime
    // merge is hosted; a skill-local key is not such a writer.
    let explicit = serde_json::json!([{"key":"attack@append_atk_scale","value":0.6}]);
    i.skill = Some((sid.into(), &explicit));
    assert!(operator(&i).plan.is_err());
}

#[test]
fn artillery_trait_is_one_area_stage() {
    let Some(d) = crate::c10e_tests::data() else { return };
    let c = &d.character_table["char_219_meteo"];
    let text = crate::optalent::trait_text(c);
    assert_eq!(text, "攻击造成群体物理伤害");
    let h = operator(&input(c, "char_219_meteo", 2, &text, false));
    assert!(h.plan.expect("plan").is_some());
    assert!(matches!(h.trait_covered, Ok(true)), "{:?}", h.trait_covered);
    // The same text with a MAGICAL attack does not match.
    let h = operator(&input(c, "char_219_meteo", 2, &text, true));
    assert!(h.trait_covered.is_err());
}

#[test]
fn splash_caster_without_projectile_hits_keeps_the_refusal() {
    let Some(d) = crate::c10e_tests::data() else { return };
    // lava: a MeleeAttack whose `_selector` PhysicsRange (`_selectTargetSource`
    // 3 INPUT_POINT) picks the area; no projectile, so no plan.
    let c = &d.character_table["char_121_lava"];
    let text = crate::optalent::trait_text(c);
    let h = operator(&input(c, "char_121_lava", 1, &text, true));
    assert!(matches!(h.plan, Ok(None)));
    assert!(h.trait_covered.is_err());
}

/// rockman on `level_rogue1_b-1` and three durable ally probes ten tiles
/// away: A (the trace target), B 0.5 tiles from A, C 2 tiles from A.
fn setup() -> Option<(B, Uid, [Uid; 3])> {
    let d = crate::c10e_tests::data()?;
    let s = crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_b-1", "rogue_1");
    let mut b = Battle::new_with(d, &s, crate::event::NullSink, false, BattleOpts::default()).ok()?;
    let t = b.level.enemies.iter().position(|t| t.key == "enemy_2003_rockman")?;
    let mut spawn = None;
    for _ in 0..4000 {
        b.tick();
        if let Some(&u) = b.live_enemies.iter().find(|&&u| b.world.enemy[u as usize].is_some_and(|e| e.template as usize == t)) {
            spawn = Some(u);
            break;
        }
        if b.outcome.is_some() {
            return None;
        }
    }
    let u = spawn?;
    let pos = b.world.pos[u as usize];
    use crate::attributes::{Attr, AttrSet, N_ATTR};
    let mut probes = [0; 3];
    for (i, dx) in [(0, Fp::ZERO), (1, Fp::from_data(0.5)), (2, Fp::from_int(2))] {
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1_000_000);
        let at = (pos.0 + Fp::from_int(10) + dx, pos.1);
        let p = b.world.spawn(Side::Ally, 0, at, AttrSet::new(raw));
        b.buffs.ensure_owner(p);
        b.live_ops.push(p);
        probes[i] = p;
    }
    Some((b, u, probes))
}

#[test]
fn a_planned_projectile_hits_the_area_then_the_aftershock_after_the_delay() {
    let Some((mut b, u, [a, bb, c])) = setup() else { return };
    let plan = compile("projectile_chr_greyy2", &|k| (k == "append_atk_scale").then_some(0.5)).unwrap().unwrap();
    let delay = plan.stop_delay;
    let spec = Arc::new(ProjSpec { key: plan.key.clone(), speed: Fp::from_int(10), area: None, actions: Vec::new(), reached_actions: Vec::new(), hits: Some(Arc::new(plan)) });
    let atk = Fp::from_int(100);
    let payload = Payload::Packet { element: None, atk: PacketAtk::Cached(atk), dtype: crate::data::DamageType::Physical, penetrate_ratio: Fp::ZERO, penetrate_fixed: Fp::ZERO, heal: false, enemy_callbacks: false, own_buffs: None, attachment: false };
    let pos = b.world.pos[u as usize];
    b.spawn_projectile(spec, Some(u), a, pos, payload);
    let hp = |b: &B, x: Uid| b.world.hp[x as usize];
    let full = hp(&b, a);
    let mut reach_time = None;
    for _ in 0..120 {
        b.tick();
        if hp(&b, a) < full {
            reach_time = Some(b.play_time);
            break;
        }
    }
    let t0 = reach_time.expect("reached");
    // Reach stage: every probe within 0.9 of the reach point, scale 1.
    assert_eq!(full - hp(&b, a), atk);
    assert_eq!(full - hp(&b, bb), atk);
    assert_eq!(hp(&b, c), full, "C is outside the radius");
    assert_eq!(b.projectile_stops.len(), 1, "the stop is deferred");
    let mut stop_time = None;
    for _ in 0..30 {
        b.tick();
        if full - hp(&b, a) > atk {
            stop_time = Some(b.play_time);
            break;
        }
    }
    let t1 = stop_time.expect("stopped");
    assert!(t1 - t0 >= delay, "the aftershock waits `_delayAfterReached`");
    assert!(t1 - t0 < delay + b.dt, "and fires on the first tick past it");
    // Stop stage: append_atk_scale 0.5 for both; the third stage is invalid.
    assert_eq!(full - hp(&b, a), atk + atk.mul(Fp::from_data(0.5)));
    assert_eq!(full - hp(&b, bb), atk + atk.mul(Fp::from_data(0.5)));
    assert_eq!(hp(&b, c), full);
    assert!(b.projectile_stops.is_empty());
}

#[test]
fn a_kept_entry_stops_the_trace_target_from_being_hit_twice() {
    // meteo: one reach stage + `_alwaysHitTraceTargetInTheEnd`, keep -1: the
    // trace target hit by the area is not hit again by the trace hit.
    let Some((mut b, u, [a, bb, c])) = setup() else { return };
    let plan = compile("projectile_meteo", &|_| None).unwrap().unwrap();
    assert!(plan.trace_at_reach && plan.keep < Fp::ZERO);
    let spec = Arc::new(ProjSpec { key: plan.key.clone(), speed: Fp::from_int(10), area: None, actions: Vec::new(), reached_actions: Vec::new(), hits: Some(Arc::new(plan)) });
    let atk = Fp::from_int(100);
    let payload = Payload::Packet { element: None, atk: PacketAtk::Cached(atk), dtype: crate::data::DamageType::Physical, penetrate_ratio: Fp::ZERO, penetrate_fixed: Fp::ZERO, heal: false, enemy_callbacks: false, own_buffs: None, attachment: false };
    let pos = b.world.pos[u as usize];
    b.spawn_projectile(spec, Some(u), a, pos, payload);
    let full = b.world.hp[a as usize];
    for _ in 0..120 {
        b.tick();
        if b.world.hp[a as usize] < full {
            break;
        }
    }
    for _ in 0..10 {
        b.tick();
    }
    assert_eq!(full - b.world.hp[a as usize], atk, "one hit on the trace target");
    assert_eq!(full - b.world.hp[bb as usize], atk);
    assert_eq!(b.world.hp[c as usize], full);
}
