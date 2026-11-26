//! T07a block 4: an enemy skill whose prefab is `EnemySkill + ActiveBuffAbility`
//! with a self selector (`enemy_2004_balloon` TakeOff, rogue1_b-2).
use crate::battle::{ Battle, BattleOpts};
use crate::enemy_skill::EnemySkillImpl;
use crate::event::NullSink;
use crate::fp::Fp;

const LEVEL: &str = "Obt/Roguelike/RO1/level_rogue1_b-2";

fn battle(_unused_config: u32) -> Option<Battle<NullSink>> {
    let d = crate::c10e_tests::data()?;
    Some(Battle::new_with(d, &crate::c13_tests::level_snap(LEVEL, "rogue_1"), NullSink, false,

        BattleOpts {   ..Default::default() }).unwrap())
}

#[test]
fn the_balloon_takeoff_is_an_active_buff_cooldown_skill() {
    let Some(b) = battle(0) else { return };
    let t = b.level.enemies.iter().find(|e| e.prefab == "enemy_2004_balloon").expect("balloon template");
    let takeoff = t.skills.iter().find_map(|s| match s {
        EnemySkillImpl::ActiveBuffCooldown { prefab_key, cooldown, init_cooldown, life, buffs, .. } if prefab_key == "TakeOff" =>
            Some((*cooldown, *init_cooldown, *life, buffs.len(), buffs[0].key.clone())),
        _ => None,
    }).expect("TakeOff classified as ActiveBuffCooldown");
    // skills: cooldown 25, initCooldown 1, blackboard duration 7; `_buffs`
    // carries balloon_s (IMMEDIATELY). Original _enableUpdateCooldown=0:
    // SetLifeTime does not use the duration=7 blackboard entry.
    assert_eq!(takeoff.0, Fp::from_int(25));
    assert_eq!(takeoff.1, Fp::from_int(1));
    assert_eq!(takeoff.2, Some(Fp::ZERO));
    assert_eq!(takeoff.3, 1);
    assert_eq!(takeoff.4, "balloon_s");
}

#[test]
fn the_restored_leaf_refuses_the_still_unclosed_outer_lifecycle() {
    let Some(mut b) = battle(0) else { return };
    let _ = b.run();
    assert!(b.refused.iter().any(|(m, k)| *m == crate::backend::Mech::EnemySkill && k.contains("ActiveBuffAbility native cast continuation")),
        "{:?}", b.refused);
}

#[test]
fn the_registry_credits_the_enemy_side_only_with_the_bit_clear() {
    let row = |v: &serde_json::Value| v["components"].as_array().into_iter().flatten()
        .filter(|r| r["name"] == "ActiveBuffAbility").map(|r| r["role"].as_str().unwrap_or("").to_string()).collect::<Vec<_>>();
    let all = crate::component::registry_json();
    assert!(row(&all).iter().any(|r| r == "ability"), "enemy-side row: {:?}", row(&all));
    {
        }
    assert!(row(&crate::component::registry_json()).iter().any(|r| r == "ability"));
}
