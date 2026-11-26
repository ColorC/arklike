//! Event execution for already-bound lists; raw ability/registration stays refused.

use crate::c10o_tests::{data, events, field, top, B};
use crate::component::TargetFilter;
use crate::data::DamageType;
use crate::event::Side;
use crate::fp::Fp;
use crate::nodes::{Op, ProjSpec, Role};
use crate::systems::projectile::{ActionEvent, Payload, Projectile};
use crate::world::Uid;
use serde_json::json;
use std::sync::Arc;

fn damage(src: Role, at: Role, scale: i64) -> Op {
    Op::AdvancedApplyDamage { src, at, dtype: DamageType::True, scale: Fp::from_int(scale) }
}
fn spec(hit: Vec<Op>, reach: Vec<Op>) -> Arc<ProjSpec> {
    Arc::new(ProjSpec { key: "projectile_crossbow".into(), speed: Fp::from_int(10),
        area: None, actions: hit, reached_actions: reach, hits: None })
}
fn projectile(source: Option<Uid>, trace: Uid, hit: Vec<Op>) -> Projectile {
    Projectile { id: 1, spec: spec(hit, vec![]), source, trace,
        pos: (Fp::ZERO, Fp::ZERO), payload: Payload::Actions, flight: None, life: None }
}
fn probe(b: &mut B, side: Side, pos: (Fp, Fp)) -> Uid {
    use crate::attributes::{Attr, AttrSet, N_ATTR};
    let mut a = [Fp::ZERO; N_ATTR];
    a[Attr::MaxHp.idx()] = Fp::from_int(1000);
    a[Attr::Atk.idx()] = Fp::from_int(10);
    let u = b.world.spawn(side, 0, pos, AttrSet::new(a));
    b.world.unit_meta[u as usize].category = 1;
    b.buffs.ensure_owner(u);
    if side == Side::Ally { b.live_ops.push(u); } else { b.live_enemies.push(u); }
    u
}
fn actors() -> (B, Uid, Uid, Uid) {
    let d = data().expect("gamedata");
    let (mut b, _) = field(d, top(d, "char_102_texas", 0), 1);
    let s = probe(&mut b, Side::Ally, (Fp::from_int(100), Fp::from_int(100)));
    let t = probe(&mut b, Side::Enemy, (Fp::from_int(102), Fp::from_int(100)));
    let h = probe(&mut b, Side::Enemy, (Fp::from_data(102.2), Fp::from_int(100)));
    b.sink.out.clear();
    (b, s, t, h)
}

#[test]
fn rewrite_target_and_main_target_are_independent_and_null_is_not_dead() {
    let (mut b, s, t, h) = actors();
    let p = projectile(Some(s), t, vec![]);
    b.world.alive[h as usize] = false;
    let hit = p.action_context(Some(h), true);
    assert_eq!((hit.source, hit.target, hit.main_target), (Some(s), Some(h), Some(t)));
    assert_eq!(hit.projectile, Some((Some(s), Some(t))));
    assert!(hit.buff.is_none() && hit.modifier.is_none());
    let reached = p.action_context(None, true);
    assert_eq!((reached.target, reached.main_target), (Some(t), Some(t)));
    assert_eq!(p.action_context(Some(h), false).main_target, None);
    let other = projectile(None, h, vec![]).action_context(None, true);
    assert_eq!((other.source, other.target, other.main_target), (None, Some(h), Some(h)));
    assert_eq!(hit.main_target, Some(t), "another event cannot overwrite this snapshot");
}

#[test]
fn actual_queue_runs_reach_once_then_hit_for_each_area_target() {
    let (mut b, s, t, h) = actors();
    let mut sp = (*spec(vec![damage(Role::Source, Role::Target, 2)],
        vec![damage(Role::Source, Role::Target, 1)])).clone();
    sp.area = Some((Fp::ONE, TargetFilter { same_side: false, side_any: false,
        motion: 3, category: 1, tf: false, atf: false , selective: None }));
    let start = b.world.pos[t as usize];
    b.spawn_projectile(Arc::new(sp), Some(s), t, start, Payload::Actions);
    b.projectiles_tick();
    assert!(b.projectiles.is_empty());
    assert_eq!(b.world.hp[t as usize], Fp::from_int(970));
    assert_eq!(b.world.hp[h as usize], Fp::from_int(980));
    let ev = events(&b);
    let dmg: Vec<_> = ev.iter().filter(|e| e["kind"] == "damage_settle").collect();
    assert_eq!(dmg.len(), 3);
    assert_eq!(dmg[0]["dst"]["uid"], json!(t));
    let reach = ev.iter().position(|e| e["kind"] == "projectile_reach").unwrap();
    let first = ev.iter().position(|e| e["kind"] == "damage_settle").unwrap();
    assert!(first < reach, "reach actions precede the existing hit receipt/dispatch");
}

#[test]
fn false_reach_list_does_not_suppress_the_following_hit_event() {
    let (mut b, _, t, _) = actors();
    let sp = spec(vec![damage(Role::Target, Role::Target, 1)],
        vec![damage(Role::Source, Role::Target, 1)]);
    b.spawn_projectile(sp, None, t, b.world.pos[t as usize], Payload::Actions);
    b.projectiles_tick();
    assert_eq!(b.world.hp[t as usize], Fp::from_int(990),
        "null SOURCE fails reach action, but native _RunActions is void");
    assert_eq!(events(&b).iter().filter(|e| e["kind"] == "damage_settle").count(), 1);
}

#[test]
fn lethal_reach_action_is_visible_when_hit_targets_are_checked() {
    let (mut b, s, t, _) = actors();
    b.world.hp[t as usize] = Fp::ONE;
    let sp = spec(vec![damage(Role::Source, Role::Target, 5)],
        vec![damage(Role::Source, Role::Target, 1)]);
    b.spawn_projectile(sp, Some(s), t, b.world.pos[t as usize], Payload::Actions);
    b.projectiles_tick();
    assert!(!b.world.alive[t as usize]);
    assert_eq!(events(&b).iter().filter(|e| e["kind"] == "damage_settle").count(), 1,
        "no second application to the now-dead target");
}

#[test]
fn direct_hit_runner_uses_rewritten_target_without_changing_trace_context() {
    let (mut b, s, t, h) = actors();
    let p = projectile(Some(s), t, vec![damage(Role::Source, Role::Target, 1)]);
    assert!(b.run_projectile_actions(&p, ActionEvent::HitObject, Some(h)));
    assert_eq!(b.world.hp[t as usize], Fp::from_int(1000));
    assert_eq!(b.world.hp[h as usize], Fp::from_int(990));
    assert_eq!(p.action_context(Some(h), true).main_target, Some(t));
}

#[test]
fn raw_emit_and_unsupported_consumers_are_not_admitted_by_the_execution_host() {
    let node = json!({"$type":"Torappu.Battle.Action.Nodes+EmitProjectile, Assembly-CSharp",
        "_ev":"ON_REACHED_TARGET","_overwriteActions":true,"_projectileKey":"projectile_crossbow",
        "_sourceType":"BUFF_OWNER","_targetType":"TARGET","_actions":[{
            "$type":"Torappu.Battle.Action.Nodes+ModifyCost, Assembly-CSharp",
            "_blackboardKey":"cost","_sourceType":"SOURCE"}]});
    let body = json!({"eventToActions":{"ON_BUFF_START":[node]}});
    let err = crate::nodes::compile("raw", &body, &|_| None, &|_| None).unwrap_err();
    assert!(err.contains("Buff.ability") && err.contains("0x06011714"), "{err}");
    for role in ["MAIN_TARGET", "ABILITY_OWNER"] {
        let body = json!({"eventToActions":{"ON_BUFF_START":[{
            "$type":"Torappu.Battle.Action.Nodes+CheckUnitAlive, Assembly-CSharp","_targetType":role}]}});
        assert!(crate::nodes::compile("role", &body, &|_| None, &|_| None).is_err());
    }
}
