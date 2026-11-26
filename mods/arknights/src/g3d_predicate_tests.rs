//! predicates run through real buff graphs in a loaded battle.
use crate::battle::{ Battle, BattleOpts};
use crate::buff::{BuffSpec, SourceKind};
use crate::event::NullSink;
use serde_json::{json, Value};
use std::sync::Arc;

fn node(class: &str, mut fields: Value) -> Value {
    fields["$type"] = json!(format!("Torappu.Battle.Action.Nodes+{class}, Assembly-CSharp"));
    fields
}

fn battle() -> (Battle<NullSink>, u32, u32) {
    let data = crate::c10e_tests::data().expect("gamedata installed");
    let snap = serde_json::from_str(include_str!("../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json")).unwrap();
    let mut b = Battle::new_with(data, &snap, NullSink, false, BattleOpts::default()).unwrap();
    loop {
        b.tick();
        if let (Some(&enemy), Some(&op)) = (b.live_enemies.first(), b.live_ops.first()) { return (b, enemy, op); }
        assert!(b.frame < 3000 && b.outcome.is_none());
    }
}

/// A true predicate reaches FinishBuff; false leaves the real instance alive.
fn probe(b: &mut Battle<NullSink>, owner: u32, predicate: Value) -> bool {
    let body = json!({"eventToActions":{"ON_BUFF_START":[predicate,
        node("FinishBuff", json!({"_decCntIfStack":false}))]}});
    let graph = Arc::new(crate::nodes::compile("g3d_predicate_probe", &body, &|_|None, &|_|None).unwrap());
    let key = format!("g3d_predicate_{}", b.buffs.specs.len());
    let mut spec = BuffSpec::simple(key, SourceKind::EnemyTalent, None, Vec::new());
    spec.graph = Some(graph);
    let spec = b.buffs.register(spec);
    let index = b.buffs.insts.len();
    b.add_buff(spec, owner, Some(owner));
    assert!(b.buffs.insts.len() > index);
    b.buffs.insts[index].finished
}

#[test]
fn moving_by_self_reads_fsm_and_hanging_instead_of_displacement() {
    let (mut b, enemy, op) = battle();
    let u = enemy as usize;
    b.world.esm[u].state = crate::enemy_sm::MOVE;
    b.world.motion[u].is_hanging = false;
    let before = b.world.pos[u];
    assert!(probe(&mut b, enemy, node("IfEnemyIsMovingBySelf", json!({"_targetType":"BUFF_OWNER"}))));
    assert_eq!(b.world.pos[u], before, "querying movement state does not need a position change");
    b.world.motion[u].is_hanging = true;
    assert!(!probe(&mut b, enemy, node("IfEnemyIsMovingBySelf", json!({"_targetType":"BUFF_OWNER"}))));
    b.world.motion[u].is_hanging = false;
    b.world.esm[u].state = crate::enemy_sm::COMBAT;
    assert!(!probe(&mut b, enemy, node("IfEnemyIsMovingBySelf", json!({"_targetType":"BUFF_OWNER"}))));
    b.world.esm[u].state = crate::enemy_sm::MOVE;
    b.world.disappeared[u] = true;
    assert!(!probe(&mut b, enemy, node("IfEnemyIsMovingBySelf", json!({"_targetType":"BUFF_OWNER"}))));
    assert!(!probe(&mut b, op, node("IfEnemyIsMovingBySelf", json!({"_targetType":"BUFF_OWNER"}))));
    b.world.disappeared[u] = false;

    assert!(b.g3d_enemy_moves_by_self(Some(enemy)).unwrap_err().contains("host"));
    assert_eq!(b.g3d_enemy_moves_by_self(None).unwrap(), false);
}

#[test]
fn character_root_height_uses_raw_height_and_keeps_null_cast_branch_false() {
    let (mut b, enemy, op) = battle();
    let tile = b.world.op[op as usize].as_ref().unwrap().tile;
    let index = (tile.row * b.level.width + tile.col) as usize;
    b.level.tiles[index].height_type = 1;
    let high = node("CheckHeightTypeOfCharacterRootTile", json!({"_targetType":"BUFF_OWNER", "_heightType":"HIGHLAND", "_isUnset":false}));
    assert!(probe(&mut b, op, high.clone()));
    assert!(!probe(&mut b, op, node("CheckHeightTypeOfCharacterRootTile", json!({"_targetType":"BUFF_OWNER", "_heightType":"HIGHLAND", "_isUnset":true}))));
    assert!(!probe(&mut b, enemy, node("CheckHeightTypeOfCharacterRootTile", json!({"_targetType":"BUFF_OWNER", "_heightType":"LOWLAND", "_isUnset":true}))));
    assert_eq!(b.g3d_character_root_height(None, 1, true).unwrap(), false);
    b.level.tiles[index].height_type = 0;
    assert!(!probe(&mut b, op, high));
    b.world.op[op as usize].as_mut().unwrap().tile.row = i32::MAX;
    assert!(b.g3d_character_root_height(Some(op), 0, false).is_err());
}

#[test]
fn enemy_id_matches_data_key_not_prefab_and_empty_arrays_only_invert_for_enemies() {
    let (mut b, enemy, op) = battle();
    let t = b.world.enemy[enemy as usize].unwrap().template as usize;
    let key = b.level.enemies[t].key.clone();
    b.level.enemies[t].prefab = "shared_prefab_probe".into();
    let predicate = |ids: Value, unset| node("CheckEnemyId", json!({"_targetType":"BUFF_OWNER", "_filterIds":ids, "_isUnset":unset, "_loadIdFromBb":false}));
    assert!(probe(&mut b, enemy, predicate(json!([key]), false)));
    assert!(!probe(&mut b, enemy, predicate(json!(["shared_prefab_probe"]), false)));
    assert!(!probe(&mut b, enemy, predicate(json!([]), false)));
    assert!(probe(&mut b, enemy, predicate(json!([]), true)));
    assert!(!probe(&mut b, op, predicate(json!([]), true)));
    assert_eq!(b.g3d_enemy_id(None, &[], true).unwrap(), false);
}

#[test]
fn restored_predicates_compile_behind_the_talent_bit_and_reject_unknown_options() {
    let body = |a| json!({"eventToActions":{"ON_BUFF_START":[a]}});
    for a in [
        node("IfEnemyIsMovingBySelf", json!({"_targetType":"BUFF_OWNER"})),
        node("CheckHeightTypeOfCharacterRootTile", json!({"_targetType":"BUFF_OWNER", "_heightType":"LOWLAND", "_isUnset":false})),
        node("CheckEnemyId", json!({"_targetType":"BUFF_OWNER", "_filterIds":[], "_isUnset":false, "_loadIdFromBb":false})),
    ] {

        assert!(crate::nodes::compile("predicate", &body(a.clone()), &|_|None, &|_|None).is_ok());
        }

    assert!(crate::nodes::compile("predicate", &body(node("CheckEnemyId", json!({"_targetType":"BUFF_OWNER", "_filterIds":[], "_isUnset":false, "_loadIdFromBb":true}))), &|_|None, &|_|None).is_err());
    assert!(crate::nodes::compile("predicate", &body(node("CheckHeightTypeOfCharacterRootTile", json!({"_targetType":"BUFF_OWNER", "_heightType":"UNKNOWN", "_isUnset":false}))), &|_|None, &|_|None).is_err());
    assert!(crate::nodes::compile("predicate", &body(node("CheckEnemyId", json!({"_targetType":"BUFF_OWNER", "_filterIds":[12], "_isUnset":false, "_loadIdFromBb":false}))), &|_|None, &|_|None).is_err());
}
