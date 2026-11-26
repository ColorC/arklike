//! Original RO6 input through Battle, native deployment and Buff lifecycle.
use crate::{
    battle::{Battle, FIXED_DELTA_TIME},
    data::Cell,
    event::NullSink,
    fp::Fp,
    snapshot::{DeployOrder, Direction},
};

const ENV: &str = "env_037_act46side";
const BORN_BUFF: &str = "env_act46side[char_born]";

fn assert_admitted(battle: &Battle<NullSink>) {
    assert!(
        battle.refused.is_empty(),
        "frame {} refused: {:?}",
        battle.frame,
        battle.refused
    );
    assert!(battle.strict_error.is_none(), "{:?}", battle.strict_error);
}

#[test]
fn original_ro6_4_6_character_born_buff_adds_three_sp_to_its_real_area_trap() {
    // The level, predefines, rune and enemy inputs remain unmodified. The
    // replay adds one original basic-squad Fang and a legal deployment order.
    let mut snapshot =
        crate::c13_tests::level_snap("Obt/Roguelike/RO6/level_rogue6_4-6", "rogue_6");
    snapshot.squad = vec![crate::c13_tests::basic()
        .squad
        .into_iter()
        .find(|c| c.char_id == "char_123_fang")
        .expect("original Fang fixture")];
    snapshot.deploy_script = vec![DeployOrder {
        tick: 1,
        char_id: "char_123_fang".into(),
        row: 2,
        col: 3,
        direction: Direction::Left,
    }];
    let mut battle = Battle::new(
        crate::c10e_tests::data().expect("original game data"),
        &snapshot,
        NullSink,
        true,
    )
    .unwrap();
    assert_admitted(&battle);
    assert_eq!(battle.frame, 0);
    assert_eq!(battle.dt, FIXED_DELTA_TIME);

    // Original 4-6 has two trap_265_xdice1 predefines at (2,1)/(2,10).
    // Their original sktok_xdice1 rows both carry initSp=0,
    // cost=15, increment=0.
    let state = &battle.environments.act46.managers[ENV].state;
    assert!(state.map_initialized && state.game_started);
    assert_eq!(state.char_sp, 3);
    assert_eq!(state.areas.len(), 2);
    let left = state.areas[&1].trap;
    let right = state.areas[&2].trap;
    for (uid, position, initial_sp) in [
        (left, Cell { row: 2, col: 1 }, 0),
        (right, Cell { row: 2, col: 10 }, 0),
    ] {
        let unit = battle.world.op[uid as usize].as_ref().unwrap();
        assert_eq!(
            battle.ops[unit.template as usize].char_id,
            "trap_265_xdice1"
        );
        assert_eq!(
            crate::world::World::cell_of(battle.world.pos[uid as usize]),
            position
        );
        assert!(battle.unit_is_valid(uid).unwrap());
        assert_eq!(battle.skill_state(uid).unwrap().sp, Fp::from_int(initial_sp));
    }
    let cell = Cell { row: 2, col: 3 };
    let grid = state.grid_data(cell).unwrap();
    assert_eq!((grid.index, grid.state), (1, 2));
    assert_eq!(battle.level.tile(cell).unwrap().key, "tile_road");

    battle.tick();
    assert_admitted(&battle);
    assert_eq!(battle.frame, 1);
    let fang = battle.cards[0]
        .on_field
        .expect("real PlayerInput deployment");
    assert!(battle.unit_is_valid(fang).unwrap());
    assert!(battle.environments.act46.managers[ENV].state.areas[&1]
        .characters
        .values()
        .contains(&fang));
    // Native Character born -> EnvActionToUnit -> CreateNoSourceBuff. This
    // is the real original 1-second Buff, not a manually attached test graph.
    let born = *battle.buffs.by_owner[fang as usize]
        .iter()
        .find(|&&uid| battle.buffs.spec_of(uid).key == BORN_BUFF)
        .expect("original character_born executor attached its real Buff");
    assert_eq!(battle.buffs.insts[born as usize].remaining, Some(Fp::ONE));
    assert!(!battle.buffs.insts[born as usize].finished);
    let spec = battle.buffs.spec_of(born);
    assert_eq!(spec.life, Some(Fp::ONE));
    assert!(spec.graph.as_ref().unwrap().literal_durable);

    // Frame 1 PlayerInput occurs after Units. Thirty native deltas after
    // that leave 4096 raw FP units: no finish/SP bonus through frame 31.
    for expected_frame in 2..=31 {
        battle.tick();
        assert_admitted(&battle);
        assert_eq!(battle.frame, expected_frame);
        assert!(!battle.buffs.insts[born as usize].finished);
    }
    let remaining = Fp::ONE - FIXED_DELTA_TIME.mul(Fp::from_int(30));
    assert_eq!(remaining.raw(), 4096);
    assert_eq!(battle.buffs.insts[born as usize].remaining, Some(remaining));

    battle.tick();
    assert_admitted(&battle);
    assert_eq!(battle.frame, 32);
    // Finish invokes the unchanged Act46SideAddAreaSP(_value=-1): the rune's
    // char_sp=3 reaches Modifier.NewSp on the real area-1 trap.
    assert!(battle.buffs.insts[born as usize].finished);
    assert!(!battle.buffs.pending_finishes.contains_key(&born));
    assert!(!battle.buffs.by_owner[fang as usize].contains(&born));
    assert_eq!(battle.skill_state(left).unwrap().sp, Fp::from_int(3));

    // This input's authored route 13 does not enter area 1; enemy-entry SP is
    // therefore absent from this controlled character-born probe.
    assert!(battle.environments.act46.managers[ENV]
        .state
        .areas[&1]
        .enemies
        .values()
        .is_empty());
    assert_eq!(battle.skill_state(left).unwrap().sp, Fp::from_int(3));
    let grid = battle.environments.act46.managers[ENV]
        .state
        .grid_data(cell)
        .unwrap();
    assert_eq!((grid.index, grid.state), (1, 2));
}
