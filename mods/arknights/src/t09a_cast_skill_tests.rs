//! T09a block 2: a predefined token's `CastSkill` + target ability
//! (sktok_ore) compiles and casts its `_activeBuffs` on the AdvancedSelector
//! targets.
//!
//! Original methods: CastSkill.DoCast, AbilityStandard.CastToTarget
//!  / CastDirectly (ability vslots 0x350 / 0x360),
//! AbilityStandard.OnCastOnTarget, AdvancedSelector.ValidateTarget
//!  / OnPostFilter, AdvancedSelector ctor
//! (`_abnormalFlag` default 46 E_NUM, no reader in the class).

use crate::battle::{ Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::c13_tests::level_snap;
use crate::event::NullSink;
use crate::fp::Fp;

const ORE_LEVEL: &str = "Obt/Roguelike/RO2/level_rogue2_2-3";

fn ore_battle() -> Option<Battle<NullSink>> {
    let d = data()?;
    Some(Battle::new_with(d, &level_snap(ORE_LEVEL, "rogue_2"), NullSink, false, BattleOpts::default()).unwrap())
}

fn ore_uid(b: &Battle<NullSink>) -> u32 {
    (0..b.world.len() as u32)
        .find(|&u| b.world.unit_meta[u as usize].id == "trap_011_ore")
        .unwrap_or_else(|| panic!("trap_011_ore predefined: {:?}", b.refused))
}

#[test]
fn the_ore_skill_binds_the_target_ability_and_its_selector() {
    let Some(b) = ore_battle() else { return };
    let uid = ore_uid(&b);
    let t = b.world.op[uid as usize].as_ref().unwrap().template as usize;
    let def = b.ops[t].skill.as_ref().expect("ore skill");
    assert!(matches!(def.family, crate::skill::Family::Prefab { switch: false }));
    let plan = def.prefab.as_ref().expect("prefab plan");
    let cast = plan.cast.as_ref().expect("target cast");
    assert_eq!(cast.pre_delay, Fp::from_data(0.6));
    let selector = cast.selector.as_ref().expect("selector");
    assert_eq!(selector.class, "AdvancedSelector");
    assert!(matches!(selector.range, crate::component::CRange::OwnerRange));
    let keys: Vec<&str> = plan.buffs.iter().map(|b| b.key.as_str()).collect();
    assert_eq!(keys, ["ore_s", "ore_buff"]);
    assert!(!b.refused.iter().any(|(m, d)| *m == crate::backend::Mech::PredefinedToken && d.starts_with("trap_011_ore")), "{:?}", b.refused);
}

#[test]
fn the_cast_puts_the_ore_buffs_on_a_unit_in_range() {
    let Some(mut b) = ore_battle() else { return };
    let uid = ore_uid(&b);
    let u = uid as usize;
    let t = b.world.op[u].as_ref().unwrap().template as usize;
    let def = b.ops[t].skill.as_ref().expect("ore skill");
    let sp_cost = def.sp_cost;
    b.world.op[u].as_mut().unwrap().skill.as_mut().unwrap().sp = sp_cost;
    // A target exists only after the scheduler spawned one; advance to it.
    for _ in 0..600 {
        if !b.live_enemies.is_empty() { break; }
        b.tick();
    }
    // Put one enemy on a tile the token's range covers.
    let cell = b.world.op[u].as_ref().unwrap().tile;
    let width = b.level.width as usize;
    let height = b.level.height as usize;
    let words = &b.world.op[u].as_ref().unwrap().range_bits;
    let bit = (0..width * height).find(|i| words[i / 64] & (1u64 << (i % 64)) != 0).expect("ore range bits");
    let target = *b.live_enemies.first().expect("an enemy");
    b.world.pos[target as usize] = crate::route::centre(crate::data::Cell { row: (bit / width) as i32, col: (bit % width) as i32 });
    b.world.unit_meta[target as usize].category = 1;
    b.world.op[u].as_mut().unwrap().skill.as_mut().unwrap().sp = sp_cost;
    let pre = b.world.hp[target as usize];
    assert!(b.cast_skill(uid, "auto"));
    for _ in 0..40 { b.frame += 1; b.tick_predefined_character(uid); }
    assert!(b.world.hp[target as usize] < pre, "ore_s FixedValueDamage 500: {} -> {}", pre.to_f64(), b.world.hp[target as usize].to_f64());
    assert_eq!(b.world.op[u].as_ref().unwrap().tile, cell);
}
