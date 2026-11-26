//! Review round 4: CastSkillWithSuspendable.UseSkill discard.
//! A skill order while the suspendable skill affects adds
//! `_buffsWhenDiscard` to the owner and stops the ability (the skill ends).
//! Device case: 153606-rogue_3-1793086372-014, char_1046_sbell2 S2
//! (infinite mode switch) discarded by the order at tick 4381.

use crate::battle::{Battle, BattleOpts};
use crate::event::NullSink;
use crate::world::Uid;

const SNAP: &str = "fixtures/153606-rogue_3-1793086372-014/snapshot.json";

fn sbell2(b: &Battle<NullSink>) -> Option<Uid> {
    b.live_ops.iter().copied().find(|&u| b.ops[b.world.op[u as usize].as_ref().unwrap().template as usize].char_id == "char_1046_sbell2")
}

fn battle() -> Option<Battle<NullSink>> {
    let data = crate::c10e_tests::data()?;
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAP);
    let text = std::fs::read_to_string(&path).ok()?;
    let snap = crate::snapshot::Snapshot::from_json(&text).expect("snapshot");
    Battle::new_with(data, &snap, NullSink, false, BattleOpts::default()).ok()
}

/// M1's S2 auto-starts at frame ~4890, after the device order (tick 4381)
/// came due: that order is refused, not run as a discard.
#[test]
fn a_stale_order_is_not_run_as_a_discard() {
    let Some(mut b) = battle() else { return };
    while b.frame < 4900 && b.outcome.is_none() {
        b.tick();
    }
    let u = sbell2(&b).expect("sbell2 deployed");
    assert!(b.skill_state(u).is_some_and(|s| s.active.is_some()), "S2 still affecting");
    assert!(b.refused.iter().any(|(_, d)| d.contains("discard order (tick 4381) came due before this cast started")), "{:?}", b.refused);
}

#[test]
fn an_order_while_affecting_discards_the_suspendable_skill() {
    let Some(mut b) = battle() else { return };
    b.skill_orders.retain(|o| o.char_id != "char_1046_sbell2");
    let u = loop {
        b.tick();
        assert!(b.frame < 9000 && b.outcome.is_none(), "S2 starts");
        if let Some(u) = sbell2(&b) {
            if b.skill_state(u).is_some_and(|s| s.active.is_some()) {
                break u;
            }
        }
    };
    for _ in 0..10 {
        b.tick();
    }
    let active = b.skill_state(u).unwrap().active.unwrap();
    let tick = b.frame;
    b.skill_orders.push(crate::snapshot::SkillOrder { tick, char_id: "char_1046_sbell2".into() });
    b.tick();
    assert!(!b.refused.iter().any(|(_, d)| d.contains("0x06011d2a") || d.contains("0x06011d29") || d.contains("discard order")), "{:?}", b.refused);
    assert!(b.buffs.insts[active as usize].finished, "the active buff ended (StopAffect)");
    // The finish receipt runs at the owner's buff flush (lifecycle).
    for _ in 0..3 {
        b.tick();
    }
    let s = b.skill_state(u).unwrap();
    assert!(s.active != Some(active), "the skill ended");
    let live = |k: &str| b.buffs.by_owner[u as usize].iter().any(|&x| !b.buffs.insts[x as usize].finished && b.buffs.specs[b.buffs.insts[x as usize].spec as usize].key == k);
    assert!(!live("sbell2_s2[switch_mode]"));
    assert!(!live("sbell2_trait_override"), "the BuffDuringSkill buffs end with the skill");
}
