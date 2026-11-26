//! C23 tests: the shared summon node `SummonEnemiesFollowMyRoute` with
//! EnemyHasValidToken / EnemyKillToken, the buff event ON_TAKE_DAMAGE, the
//! abnormal flags FORCE_DISARMED / DISABLE_COMBAT and the redace ghost chain

use crate::battle::{ Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::c13_tests::level_snap;
use crate::event::{NullSink, Side};
use crate::fp::Fp;
use crate::nodes::{Ev, Graph, Op};
use crate::world::Uid;
use serde_json::Value;
use std::sync::OnceLock;

fn tpl(k: &str) -> Value {
    static T: OnceLock<Value> = OnceLock::new();
    let t = T.get_or_init(|| {
        let root = crate::repo_root().join("references/ArknightsGameData-battle/zh_CN/gamedata/battle/buff_template_data.json");
        serde_json::from_str(&std::fs::read_to_string(root).unwrap()).unwrap()
    });
    t[k].clone()
}

fn compile_tpl(_unused_config: u32, k: &str, bb: &dyn Fn(&str) -> Option<f64>, bs: &dyn Fn(&str) -> Option<String>) -> Result<Graph, String> {

    crate::nodes::with_owner_side(true, || crate::nodes::compile(k, &tpl(k), bb, bs))
}

fn summon_of(g: &Graph, ev: Ev) -> crate::nodes::SummonSpec {
    g.ops(ev).unwrap().iter().find_map(|o| if let Op::Summon(s) = o { Some((**s).clone()) } else { None }).expect("a summon node")
}

fn key_of(b: &Battle<NullSink>, u: Uid) -> String {
    b.world.enemy[u as usize].map(|e| b.level.enemies[e.template as usize].key.clone()).unwrap_or_default()
}

fn has_buff(b: &Battle<NullSink>, u: Uid, key: &str) -> bool {
    b.buffs.by_owner.get(u as usize).is_some_and(|l| l.iter().any(|&x| !b.buffs.insts[x as usize].finished && b.buffs.specs[b.buffs.insts[x as usize].spec as usize].key == key))
}

fn first_of(b: &mut Battle<NullSink>, prefix: &str) -> Option<Uid> {
    while b.outcome.is_none() && b.frame < 40000 {
        if let Some(u) = b.live_enemies.iter().copied().find(|&u| key_of(b, u).starts_with(prefix)) {
            return Some(u);
        }
        b.tick();
    }
    None
}

/// An ally probe (no operator component) next to `pos`, as the c4 tests.
fn probe(b: &mut Battle<NullSink>, pos: (Fp, Fp)) -> Uid {
    use crate::attributes::{Attr, AttrSet, N_ATTR};
    let mut raw = [Fp::ZERO; N_ATTR];
    raw[Attr::MaxHp.idx()] = Fp::from_int(1_000_000);
    raw[Attr::Atk.idx()] = Fp::from_int(100);
    raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
    raw[Attr::BaseAttackTime.idx()] = Fp::ONE;
    let uid = b.world.spawn(Side::Ally, 0, pos, AttrSet::new(raw));
    b.buffs.ensure_owner(uid);
    uid
}

#[test]
fn summon_node_reads_its_fields_and_refuses_the_rest() {
    let none = |_: &str| None::<f64>;
    let nos = |_: &str| None::<String>;
    let key = |k: &str| (k == "enemy_key").then(|| "enemy_x".to_string());
    // enemy_vampires[bloodsucker_summon]: nearest WALK_ONLY tile, bound 0.1,
    // one unit, no delay, managed.
    let g = compile_tpl(0, "enemy_vampires[bloodsucker_summon]", &none, &key).unwrap();
    let s = summon_of(&g, Ev::OwnerKilled);
    assert_eq!((s.key.as_str(), s.count, s.mask, s.map_pos, s.only_one, s.managed, s.dont_block), ("enemy_x", 1, 1, false, false, true, false));
    assert_eq!((s.bound, s.delay, s.random_delay), (Fp::from_data(0.10000000149011612), Fp::ZERO, None));
    // enemy_dead_spawn: bb cnt over `_summonCount` 0, the host map
    // position, Range(0, 0.7) delays, bound 0.5.
    let cnt = |k: &str| (k == "cnt").then_some(3.0);
    let s = summon_of(&compile_tpl(0, "enemy_dead_spawn", &cnt, &key).unwrap(), Ev::OwnerKilled);
    assert_eq!((s.count, s.map_pos, s.random_delay, s.bound), (3, true, Some(Fp::from_data(0.699999988079071)), Fp::from_ratio(1, 2)));
    // redace_release_ghost (the CreateBuff child): only one, host place.
    let s = summon_of(&compile_tpl(0, "redace_release_ghost", &none, &key).unwrap(), Ev::BuffStart);
    assert!(s.only_one && s.count == 1);
    // Refused: no key, a negative bound, a buff to the summon.
    assert!(compile_tpl(0, "enemy_vampires[bloodsucker_summon]", &none, &nos).unwrap_err().contains("enemy key"));
    assert!(compile_tpl(0, "enemy_rllamb_die[tplamb]", &none, &key).unwrap_err().contains("negative offset bound"));
    assert!(compile_tpl(0, "skzdny_t[death]", &none, &key).unwrap_err().contains("_addBuffToEnemy"));
    // An operator-owned buff refuses.

    assert!(crate::nodes::with_owner_side(false, || crate::nodes::compile("x", &tpl("enemy_vampires[bloodsucker_summon]"), &none, &key)).unwrap_err().contains("enemy-owned"));

    let kinds = |k: &str| vec![k.to_string()];
    for k in ["SummonEnemiesFollowMyRoute", "EnemyHasValidToken", "EnemyKillToken"] {

        assert!(crate::nodes::covers(&kinds(k)), "{k}");

        }
}

#[test]
fn on_take_damage_and_the_token_nodes_compile_behind_the_bit() {
    let bb = |k: &str| (k == "taunt_level").then_some(-1.0);
    let key = |k: &str| (k == "enemy_key").then(|| "enemy_1139_hologc".to_string());
    // The child buffs read the talent's string entries (createGhost.enemy_key).
    let _strs = crate::component::AbilityBbStr::set(vec![("enemy_key".into(), "enemy_1139_hologc".into())]);
    let g = compile_tpl(0, "redace_tal_trigger", &bb, &key).unwrap();
    let td = g.ops(Ev::TakeDamage).expect("ON_TAKE_DAMAGE");
    assert!(matches!(td.last(), Some(Op::CreateBuff { .. })));
    assert!(matches!(g.ops(Ev::OwnerFinish), Some([Op::KillToken { .. }])));
    // The taunt child: FORCE_DISARMED | DISABLE_COMBAT, BLOCK_CNT x 0 kept,
    // its own template summons and checks the token.
    let Some(Op::CreateBuff { buff, .. }) = td.iter().find(|o| matches!(o, Op::CreateBuff { buff, .. } if buff.0.key == "redace[taunt]")) else { panic!("taunt child") };
    use crate::buff::{ABN_DISABLE_COMBAT, ABN_FORCE_DISARMED};
    assert_eq!(buff.0.abnormal & (ABN_FORCE_DISARMED | ABN_DISABLE_COMBAT), ABN_FORCE_DISARMED | ABN_DISABLE_COMBAT);
    assert!(buff.0.mods.iter().any(|(a, f, v)| *a == crate::attributes::Attr::BlockCnt && *f == crate::attributes::FormulaItem::FinalScaler && *v == Fp::ZERO));
    let child = buff.0.graph.as_ref().expect("redace_release_ghost graph");
    assert!(child.ops(Ev::BuffStart).is_some_and(|o| matches!(o, [Op::Summon(_)])));
    assert!(child.ops(Ev::BuffTrigger).is_some_and(|o| matches!(o[0], Op::HasToken { .. })));

    assert!(compile_tpl(2, "redace_tal_trigger", &bb, &key).unwrap_err().contains("ON_TAKE_DAMAGE"));
}

#[test]
fn nearest_passable_tile_scans_rows_then_columns() {
    let Some(d) = data() else { return };
    let s = level_snap("Obt/Roguelike/RO3/level_rogue3_2-3", "rogue_3");
    let b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    // A walkable cell: its own centre is the nearest WALK_ONLY tile.
    let w = b.level.tiles.iter().position(|t| t.passable_mask & 1 != 0).unwrap() as i32;
    let c = crate::data::Cell { row: w / b.level.width, col: w % b.level.width };
    let p = (Fp::from_int(c.col as i64) + Fp::from_ratio(1, 5), Fp::from_int(c.row as i64) - Fp::from_ratio(1, 5));
    assert_eq!(b.nearest_passable_tile(p, 1, false), Some(c));
    // Mask NONE: any tile, the one under the point.
    assert_eq!(b.nearest_passable_tile((Fp::ZERO, Fp::ZERO), 0, false), Some(crate::data::Cell { row: 0, col: 0 }));
}

#[test]
fn dead_spawn_object_summons_through_the_node() {
    let Some(d) = data() else { return };
    // Sami-5 2-1: enemy_1195_sfyin carries Talent/DeadSpawn (enemy_dead_spawn).
    let s = level_snap("Obt/Roguelike/RO5/level_rogue5_2-1", "rogue_5");
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let u = first_of(&mut b, "enemy_1195_sfyin").expect("sfyin spawns");
    let t = b.world.enemy[u as usize].unwrap().template as usize;
    assert!(b.level.enemies[t].talents.is_empty(), "the C4 family is left to the object");
    assert!(!b.refused.iter().any(|(_, k)| k.contains("sfyin") && k.contains("DeadSpawn")), "{:?}", b.refused);
    let (live, rolls, n) = (b.sched.wave_live, b.rng_rolls, b.pending_summons.len());
    b.kill(u, None);
    let cnt = b.pending_summons.len() - n;
    assert!(cnt >= 1);
    // Execute draws the delays only (Range(0, 0.7) each).
    assert_eq!(b.rng_rolls, rolls + cnt as u64);
    assert_eq!(b.sched.wave_live, live - 1 + cnt as u32, "managed summons hold the wave");
    let before = b.world.side.len();
    for _ in 0..60 {
        b.tick();
    }
    let kids: Vec<usize> = (before..b.world.side.len()).filter(|&x| b.world.host[x] == Some(u)).collect();
    assert_eq!(kids.len(), cnt);
    // d__129: two offset draws per unit at its spawn (other draws may come
    // from the level in between, so at least).
    assert!(b.rng_rolls >= rolls + 3 * cnt as u64);

    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    let u = first_of(&mut b, "enemy_1195_sfyin").unwrap();
    let rolls = b.rng_rolls;
    let n = b.pending_summons.len();
    b.kill(u, None);
    let cnt = b.pending_summons.len() - n;
    assert_eq!(b.rng_rolls, rolls + 3 * cnt as u64);
}

#[test]
fn redace_first_hit_releases_one_ghost_that_dies_with_it() {
    let Some(d) = data() else { return };
    let s = level_snap("Obt/Roguelike/RO3/level_rogue3_2-3", "rogue_3");
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let r = first_of(&mut b, "enemy_1136_redace").expect("redace spawns");
    let mine: Vec<&String> = b.refused.iter().map(|(_, k)| k).filter(|k| k.contains("createGhost")).collect();
    assert!(mine.is_empty(), "{mine:?}");
    assert!(b.enemy_has_combat(r));
    let at = b.world.pos[r as usize];
    let p = probe(&mut b, at);
    let n = b.pending_summons.len();
    b.deal_damage(p, r, Fp::from_int(10), crate::data::DamageType::Physical, Fp::ZERO, Fp::ZERO);
    assert!(has_buff(&b, r, "redace[taunt]") && has_buff(&b, r, "redace[released]"));
    use crate::buff::{ABN_DISABLE_COMBAT, ABN_FORCE_DISARMED};
    assert_eq!(b.world.abnormal[r as usize] & (ABN_FORCE_DISARMED | ABN_DISABLE_COMBAT), ABN_FORCE_DISARMED | ABN_DISABLE_COMBAT);
    assert!(!b.enemy_has_combat(r), "DISABLE_COMBAT: not blockable");
    assert_eq!(b.pending_summons.len(), n + 1, "one ghost (only one in the same place)");
    // A second hit: redace[released] stops the chain.
    b.deal_damage(p, r, Fp::from_int(10), crate::data::DamageType::Physical, Fp::ZERO, Fp::ZERO);
    assert_eq!(b.pending_summons.len(), n + 1);
    let before = b.world.side.len();
    b.tick();
    let ghosts: Vec<usize> = (before..b.world.side.len()).filter(|&x| b.world.host[x] == Some(r)).collect();
    assert_eq!(ghosts.len(), 1);
    let g = ghosts[0];
    assert!(key_of(&b, g as Uid).starts_with("enemy_1139_hologc"));
    assert_eq!(b.world.pos[g], at, "spawned at the host's place, no offset roll");
    assert_eq!(b.world.mover[g].map(|m| m.plan), b.world.mover[r as usize].map(|m| m.plan), "follows the host route");
    // The ghost holds the taunt; killing redace kills the ghost.
    for _ in 0..5 {
        b.tick();
    }
    assert!(has_buff(&b, r, "redace[taunt]"));
    b.kill(r, None);
    assert!(!b.world.alive[g], "EnemyKillToken on ON_OWNER_FINISH");

    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    let r = first_of(&mut b, "enemy_1136_redace").unwrap();
    assert!(b.refused.iter().any(|(_, k)| k.contains("createGhost")));
    let at = b.world.pos[r as usize];
    let p = probe(&mut b, at);
    let n = b.pending_summons.len();
    b.deal_damage(p, r, Fp::from_int(10), crate::data::DamageType::Physical, Fp::ZERO, Fp::ZERO);
    assert_eq!(b.pending_summons.len(), n);
}

#[test]
fn ghost_finish_ends_the_taunt() {
    let Some(d) = data() else { return };
    let s = level_snap("Obt/Roguelike/RO3/level_rogue3_2-3", "rogue_3");
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let r = first_of(&mut b, "enemy_1136_redace").unwrap();
    let at = b.world.pos[r as usize];
    let p = probe(&mut b, at);
    b.deal_damage(p, r, Fp::from_int(10), crate::data::DamageType::Physical, Fp::ZERO, Fp::ZERO);
    let before = b.world.side.len();
    b.tick();
    let g = (before..b.world.side.len()).find(|&x| b.world.host[x] == Some(r)).expect("ghost") as Uid;
    b.kill(g, Some(p));
    // ON_BUFF_TRIGGER every 0.1 s: EnemyHasValidToken false -> FinishBuff.
    for _ in 0..8 {
        b.tick();
    }
    assert!(!has_buff(&b, r, "redace[taunt]"));
    assert!(has_buff(&b, r, "redace[released]"), "released stays: no second ghost");
    assert_eq!(b.world.abnormal[r as usize] & crate::buff::ABN_FORCE_DISARMED, 0);
}

#[test]
fn on_take_damage_runs_ahead_of_invincible_and_zero_scaler_applies() {
    let Some(d) = data() else { return };
    let s = level_snap("Obt/Roguelike/RO3/level_rogue3_2-3", "rogue_3");
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let r = first_of(&mut b, "enemy_1136_redace").unwrap();
    use crate::attributes::Attr;
    assert!(b.world.attrs[r as usize].get(Attr::BlockCnt) > Fp::ZERO);
    // Entity.OnTakeDamage cancels an unhurtable packet and still runs the
    // buff container: INVINCIBLE at the hit does not stop the release (the
    // manual bit is recomputed away when the taunt lands, so the hp is not
    // checked here).
    b.world.abnormal[r as usize] |= crate::buff::ABN_INVINCIBLE;
    let at = b.world.pos[r as usize];
    let p = probe(&mut b, at);
    b.deal_damage(p, r, Fp::from_int(10), crate::data::DamageType::Physical, Fp::ZERO, Fp::ZERO);
    assert!(has_buff(&b, r, "redace[taunt]"));
    // BLOCK_CNT x FINAL_SCALER 0.
    assert_eq!(b.world.attrs[r as usize].get(Attr::BlockCnt), Fp::ZERO);
}
