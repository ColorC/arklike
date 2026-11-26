//! A6 g9 (single-level tail): ro6_n_6_1 `enemy_1514_smephi:Heal... Heal
//! heal_scale missing`. Heal.DoSetData f5e700 reads m_healScale with
//! Blackboard.GetFloatOrDefault(key, 1.0): a skill blackboard without the key
//! heals atk x 1 instead of refusing.
use crate::{battle::Battle, event::NullSink};
type B = Battle<NullSink>;

fn battle() -> Option<B> {
    let data = crate::c10e_tests::data()?;
    let s = crate::c10e_tests::snap("rogue_6", "ro6_n_6_1", &serde_json::json!("Obt/Roguelike/RO6/level_rogue6_6-1"));
    Some(Battle::new(data, &s, NullSink, false).unwrap())
}

#[test]
fn smephi_heal_without_heal_scale_defaults_to_one() {
    let Some(mut b) = battle() else { return };
    let ti = b.level.enemies.iter().position(|t| t.key == "enemy_1514_smephi").expect("smephi in ro6_n_6_1");
    let mut seen = false;
    for _ in 0..60_000 {
        b.tick();
        seen |= (0..b.world.len()).any(|u| b.world.enemy[u].is_some_and(|e| e.template as usize == ti));
        if seen || b.outcome.is_some() { break; }
    }
    assert!(seen, "smephi spawned by its wave");
    for _ in 0..30 * 90 {
        if b.outcome.is_some() { break; }
        b.tick();
    }
    let bad: Vec<_> = b.refused.iter().map(|(_, d)| d.clone()).filter(|d| d.contains("heal_scale missing")).collect();
    assert!(bad.is_empty(), "{bad:?}");
}
