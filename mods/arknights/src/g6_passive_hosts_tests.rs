//! A6 / A5 list group 6 directed tests.
//! - FetchEnemyHpToHost (enemy_2033_syboys `syboys_t[fetch_hp]`,
//!    / token ).
//! - ON_APPLYING_SKIPPED_MODIFIER (trap_124_eradio `trap_eradio_eradio_trait`,
//!   Entity.OnApplyingSkippedModifer ).
use crate::{
    attributes::{Attr, AttrSet, N_ATTR},
    battle::Battle,
    data::DamageType,
    event::{NullSink, Side},
    fp::Fp,
    world::Uid,
};
type B = Battle<NullSink>;

fn level(topic: &str, stage: &str, level: &str) -> B {
    let s = crate::c10e_tests::snap(topic, stage, &serde_json::json!(level));
    let mut b = Battle::new(crate::c10e_tests::data().unwrap(), &s, NullSink, false).unwrap();
    b.sched.done = true;
    b
}

fn spawn(b: &mut B, key: &str, summoner: Option<Uid>) -> Uid {
    let ti = b.level.enemies.iter().position(|t| t.key == key).unwrap();
    let route = b.plans.iter().position(Option::is_some).unwrap();
    let uid = b.world.len() as Uid;
    b.spawn_at(ti, route, (Fp::from_data(2.5), Fp::from_data(2.5)), 0, Fp::ZERO, Fp::ZERO, (usize::MAX, usize::MAX, usize::MAX), summoner);
    assert!(b.world.enemy[uid as usize].is_some(), "{key} spawned");
    uid
}

fn no_fetch_refusal(b: &B) {
    assert!(!b.refused.iter().any(|(_, k)| k.contains("FetchEnemyHpToHost") || k.contains("enemy_syboys_t")), "{:?}", b.refused);
}

#[test]
// TEXT enemy_2033_syboys FetchHP: a summoned syboys is born with its host's
// current HP ratio (PURE, SKIP_MODIFIER_EVENT damage = maxHp x (1 - ratio)).
fn syboys_born_with_host_hp_ratio() {
    let mut b = level("rogue_2", "ro2_b_3", "Obt/Roguelike/RO2/level_rogue2_b-3");
    let host = spawn(&mut b, "enemy_2031_syboy", None);
    let hmax = b.world.stats[host as usize].max_hp;
    // Host at 40 % (exact FP).
    b.world.hp[host as usize] = hmax.mul(Fp::from_data(0.4));
    let ratio = b.world.hp[host as usize].div(hmax);
    let host_hp = b.world.hp[host as usize];
    let child = spawn(&mut b, "enemy_2033_syboys", Some(host));
    // The IMMEDIATELY talent Buff starts on the next Buff tick.
    assert_eq!(b.world.hp[child as usize], b.world.stats[child as usize].max_hp);
    b.tick();
    no_fetch_refusal(&b);
    assert_eq!(b.world.host[child as usize], Some(host));
    let cmax = b.world.stats[child as usize].max_hp;
    let expect = cmax - cmax.mul(Fp::ONE - ratio);
    assert_eq!(b.world.hp[child as usize], expect, "child hp = maxHp - maxHp*(1-host ratio)");
    assert!(b.world.hp[child as usize] < cmax);
    assert!(b.world.alive[child as usize]);
    // The host is untouched; the IMMEDIATELY buff ran once and is gone.
    assert_eq!(b.world.hp[host as usize], host_hp);
    assert!(!b.buffs.by_owner[child as usize].iter().any(|&i| b.buffs.spec_of(i).key == "syboys_t[fetch_hp]" && !b.buffs.insts[i as usize].finished));
}

#[test]
// Host at full HP -> FP 0 operand -> no HP lost; no host (wave spawn,
// hostUid 0) -> the scan finds nothing -> FP 0 too.
fn syboys_full_host_or_no_host_keeps_full_hp() {
    let mut b = level("rogue_2", "ro2_b_3", "Obt/Roguelike/RO2/level_rogue2_b-3");
    let host = spawn(&mut b, "enemy_2031_syboy", None);
    let child = spawn(&mut b, "enemy_2033_syboys", Some(host));
    b.tick();
    assert_eq!(b.world.hp[child as usize], b.world.stats[child as usize].max_hp);
    let lone = spawn(&mut b, "enemy_2033_syboys", None);
    b.tick();
    assert_eq!(b.world.host[lone as usize], None);
    assert_eq!(b.world.hp[lone as usize], b.world.stats[lone as usize].max_hp);
    no_fetch_refusal(&b);
}

#[test]
// A dead host: the scan skips units that are not alive -> FP 0.
fn syboys_dead_host_gives_no_damage() {
    let mut b = level("rogue_2", "ro2_b_3", "Obt/Roguelike/RO2/level_rogue2_b-3");
    let host = spawn(&mut b, "enemy_2031_syboy", None);
    b.world.hp[host as usize] = b.world.stats[host as usize].max_hp.mul(Fp::from_data(0.25));
    b.world.alive[host as usize] = false;
    let child = spawn(&mut b, "enemy_2033_syboys", Some(host));
    assert_eq!(b.world.hp[child as usize], b.world.stats[child as usize].max_hp);
}

fn eradio(b: &B) -> Uid {
    b.live_ops.iter().copied().find(|&u| b.world.unit_meta[u as usize].id == "trap_124_eradio").expect("eradio created")
}

fn unit(b: &mut B, side: Side) -> Uid {
    let mut raw = [Fp::ZERO; N_ATTR];
    raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
    let u = b.world.spawn(side, 1, (Fp::ZERO, Fp::ZERO), AttrSet::new(raw));
    b.buffs.ensure_owner(u);
    u
}

fn packet(src: Uid, dst: Uid, skip: bool, unhurtable: bool) -> crate::systems::damage::NodePacket {
    crate::systems::damage::NodePacket { attack_type: None, src: Some(src), at: dst, dst, atk: Fp::from_int(300),
        dtype: DamageType::True, calc: false, skip, unhurtable, ignore_for_sp: false }
}

#[test]
// TEXT trap_124_eradio trait: the radio takes no damage, including
// SKIP_MODIFIER_EVENT packets (ON_APPLYING_SKIPPED_MODIFIER IsDamage ->
// CancelModifier UNHURTABLE). The level now creates it without refusal.
fn eradio_cancels_skipped_and_ordinary_damage() {
    let mut b = level("rogue_4", "ro4_n_1_2", "Obt/Roguelike/RO4/level_rogue4_1-2");
    assert!(!b.refused.iter().any(|(_, k)| k.contains("eradio") || k.contains("ON_APPLYING_SKIPPED_MODIFIER")), "{:?}", b.refused);
    let r = eradio(&b);
    let src = unit(&mut b, Side::Enemy);
    let hp = b.world.hp[r as usize];
    assert!(!b.node_damage(packet(src, r, true, false)), "skipped damage cancelled");
    assert_eq!(b.world.hp[r as usize], hp);
    assert!(!b.node_damage(packet(src, r, false, true)), "ordinary damage cancelled (ON_TAKE_DAMAGE)");
    assert_eq!(b.world.hp[r as usize], hp);
    // Control: the same skipped packet on a unit without the trait lands.
    let other = unit(&mut b, Side::Ally);
    let before = b.world.hp[other as usize];
    assert!(b.node_damage(packet(src, other, true, false)));
    assert_eq!(b.world.hp[other as usize], before - Fp::from_int(300));
}

#[test]
// A skipped-modifier list without a leading IsDamage would also have to run
// for skipped heal / SP / EP modifiers (no dispatch Host) -> refused.
fn skipped_modifier_list_requires_is_damage_guard() {
    let cancel = serde_json::json!({"$type":"Torappu.Battle.Action.Nodes+CancelModifier, Assembly-CSharp","_reason":"UNHURTABLE"});
    let is_damage = serde_json::json!({"$type":"Torappu.Battle.Action.Nodes+IsDamage, Assembly-CSharp"});
    let bad = serde_json::json!({"eventToActions":{"ON_APPLYING_SKIPPED_MODIFIER":[cancel.clone()]}});
    let e = crate::nodes::compile("g6_bad", &bad, &|_| None, &|_| None).unwrap_err();
    assert!(e.contains("ON_APPLYING_SKIPPED_MODIFIER requires a leading IsDamage"), "{e}");
    let good = serde_json::json!({"eventToActions":{"ON_APPLYING_SKIPPED_MODIFIER":[is_damage, cancel]}});
    let g = crate::nodes::compile("g6_good", &good, &|_| None, &|_| None).unwrap();
    assert_eq!(g.events[0].0, crate::nodes::Ev::ApplyingSkippedModifier);
}

