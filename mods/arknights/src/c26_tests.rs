//! C26 tests: the hologc host link (`1`: TriggerAbilityUseSelector,
//! IsSummonerAlive, the EnemyHostSelector lasso) and the reed2 talent burn
//! (`2`: operator ON_OUTPUT_DAMAGE, Dice, CreateBuffById,
//! CreateBuffToCertainSideUnits, FinishBuffsById `_checkBuffSource`,

use crate::battle::{ Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::c13_tests::level_snap;
use crate::event::{NullSink, Side};
use crate::fp::Fp;
use crate::nodes::{Ev, Op};
use crate::world::Uid;

fn key_of(b: &Battle<NullSink>, u: Uid) -> String {
    b.world.enemy[u as usize].map(|e| b.level.enemies[e.template as usize].key.clone()).unwrap_or_default()
}

fn count_buff(b: &Battle<NullSink>, u: Uid, key: &str) -> usize {
    b.buffs.by_owner.get(u as usize).map_or(0, |l| l.iter().filter(|&&x| !b.buffs.insts[x as usize].finished && b.buffs.specs[b.buffs.insts[x as usize].spec as usize].key == key).count())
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

/// The redace of level_rogue3_2-3 hit once: its hologc ghost (C23 chain).
fn ghost(opts: BattleOpts) -> Option<(Battle<NullSink>, Uid, Uid, Uid)> {
    let d = data()?;
    let s = level_snap("Obt/Roguelike/RO3/level_rogue3_2-3", "rogue_3");
    let mut b = Battle::new_with(d, &s, NullSink, false, opts).unwrap();
    let r = first_of(&mut b, "enemy_1136_redace").expect("redace spawns");
    let at = b.world.pos[r as usize];
    let p = probe(&mut b, at);
    b.deal_damage(p, r, Fp::from_int(10), crate::data::DamageType::Physical, Fp::ZERO, Fp::ZERO);
    let before = b.world.side.len();
    b.tick();
    let g = (before..b.world.side.len()).find(|&x| b.world.host[x] == Some(r)).expect("ghost") as Uid;
    Some((b, r, g, p))
}

#[test]
fn hologc_storm_links_the_host_and_holds_the_ghost() {
    let Some((mut b, r, g, p)) = ghost(BattleOpts::default()) else { return };
    let mine: Vec<&String> = b.refused.iter().map(|(_, k)| k).filter(|k| k.contains("hologc")).collect();
    assert!(mine.is_empty(), "{mine:?}");
    assert!(key_of(&b, g).starts_with("enemy_1139_hologc"));
    // IsSummonerAlive at the suicide buff's start: the host lives.
    assert!(b.world.alive[g as usize]);
    // hologc[cannot_move]: UNMOVABLE_PRIVATE (flag 22) on the ghost.
    for _ in 0..3 {
        b.tick();
    }
    assert_eq!(count_buff(&b, g, "hologc[cannot_move]"), 1);
    assert_ne!(b.world.abnormal[g as usize] & crate::buff::ABN_UNMOVABLE_PRIVATE, 0);
    let pos = b.world.pos[g as usize];
    // The lasso: one hologc_effect on the host at the link start, one more
    // per `_keepAlreadyHitTime` (1 s) while linked; no second cast.
    assert_eq!(count_buff(&b, r, "hologc_effect"), 1);
    let n = (crate::battle::TICKS_PER_SECOND as usize) * 2 + 2;
    for _ in 0..n {
        b.tick();
        if !b.world.alive[r as usize] {
            return;
        }
    }
    assert_eq!(count_buff(&b, r, "hologc_effect"), 3);
    assert_eq!(b.world.pos[g as usize], pos, "the ghost does not move");
    // The ghost dies: the link stops and `_detachAllBuffsWhenStopped`
    // removes the buffs it added.
    b.kill(g, Some(p));
    assert_eq!(count_buff(&b, r, "hologc_effect"), 0);
}

#[test]
fn hologc_storm_switch_back_refuses_as_before() {
    let Some((mut b, r, g, _)) = ghost(BattleOpts {  ..Default::default() }) else { return };
    assert!(b.refused.iter().any(|(_, k)| k.contains("hologc") && k.contains("TriggerAbilityUseSelector")), "{:?}", b.refused);
    assert!(b.refused.iter().any(|(_, k)| k.contains("lasso:RangedAttack")), "{:?}", b.refused);
    for _ in 0..40 {
        b.tick();
    }
    assert_eq!(count_buff(&b, g, "hologc[cannot_move]"), 0);
    assert_eq!(count_buff(&b, r, "hologc_effect"), 0);
}

#[test]
fn host_link_nodes_compile_behind_the_bit() {
    let t: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(crate::repo_root().join("references/ArknightsGameData-battle/zh_CN/gamedata/battle/buff_template_data.json")).unwrap()).unwrap();
    let none = |_: &str| -> Option<f64> { None };
    let nos = |_: &str| -> Option<String> { None };
    for (k, ev) in [("hologc[effect_from_host_to_token]", Ev::BuffTrigger), ("token_suicide_without_summoner", Ev::BuffStart)] {
        let on = {

            crate::nodes::with_owner_side(true, || crate::nodes::compile(k, &t[k], &none, &nos)).unwrap()
        };
        let first = &on.ops(ev).unwrap()[0];
        assert!(matches!(first, Op::TriggerUseSelector { name, ret_false: false, .. } if name == "lasso") || matches!(first, Op::IsSummonerAlive { .. }), "{first:?}");

        // Operator-owned: refused (enemy-owned buffs only).
        let op = {

            crate::nodes::with_owner_side(false, || crate::nodes::compile(k, &t[k], &none, &nos))
        };
        assert!(op.is_err());
    }
}

/// The reed2 talent buff (phase 1, potential 0 blackboard) on an ally probe.
fn reed2_talent(prob: f64) -> crate::prefab::PrefabBuff {
    crate::prefab::PrefabBuff { override_on_event_priority: Some(true), on_event_priority: Some(serde_json::json!(0)),
        key: "reed2_t_1".into(),
        template: "reed2_t_1".into(),
        life_type: 2,
        override_type: 3,
        max_stack: 1,
        max_valid_stack: -1,
        bb: vec![("prob".into(), prob, None), ("atk".into(), -0.1, None), ("damage_scale".into(), 1.15, None), ("duration".into(), 6.0, None)],
        ..Default::default()
    }
}

fn attach(b: &mut Battle<NullSink>, owner: Uid, pb: &crate::prefab::PrefabBuff) {
    let cb = crate::component::bind_buff(pb, &|_| None, false, true).unwrap().expect("a graph buff");
    let g = cb.graph.as_ref().expect("graph").clone();
    assert!(g.ops(Ev::OutputDamage).is_some());
    let s = crate::systems::components::spec_of(&cb, crate::buff::SourceKind::Talent, &mut b.programs);
    let id = b.buffs.register(s);
    b.graph_ev_mask |= g.ev_mask();
    b.add_buff(id, owner, Some(owner)).expect("added");
}

#[test]
fn reed2_burn_on_output_damage() {
    let Some(d) = data() else { return };
    let s = level_snap("Obt/Roguelike/RO3/level_rogue3_2-3", "rogue_3");
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let r = first_of(&mut b, "enemy_1136_redace").expect("an enemy");
    let at = b.world.pos[r as usize];
    let p = probe(&mut b, at);
    {

        attach(&mut b, p, &reed2_talent(1.0));
    }
    // First packet: Dice(1) -> no debuff yet -> CreateBuff reed2_talent_1[debuff]
    // (6 s) whose start adds weak[magic][inf] (derived).
    let rolls = b.rng_rolls;
    b.deal_damage(p, r, Fp::from_int(10), crate::data::DamageType::Magical, Fp::ZERO, Fp::ZERO);
    assert_eq!(b.rng_rolls, rolls + 1, "one Dice roll");
    assert_eq!(count_buff(&b, r, "reed2_talent_1[debuff]"), 1);
    assert_eq!(count_buff(&b, r, "weak[magic]"), 1, "the database row of weak[magic][inf]");
    // Second packet: the debuff is there, priority_value = its damage_scale
    // (1.15) is not below ours -> the fail branch extends it; still one.
    b.deal_damage(p, r, Fp::from_int(10), crate::data::DamageType::Magical, Fp::ZERO, Fp::ZERO);
    assert_eq!(count_buff(&b, r, "reed2_talent_1[debuff]"), 1);
    assert_eq!(count_buff(&b, r, "weak[magic]"), 1);
    // The debuff lasts 6 s; the derived weak[magic] ends with it.
    for _ in 0..(crate::battle::TICKS_PER_SECOND as usize * 6 + 5) {
        b.tick();
        if !b.world.alive[r as usize] {
            return;
        }
    }
    assert_eq!(count_buff(&b, r, "reed2_talent_1[debuff]"), 0);
    assert_eq!(count_buff(&b, r, "weak[magic]"), 0);
    // prob 0: no debuff.
    let mut b = Battle::new_with(d, &s, NullSink, false, BattleOpts::default()).unwrap();
    let r = first_of(&mut b, "enemy_1136_redace").unwrap();
    let at = b.world.pos[r as usize];
    let p = probe(&mut b, at);
    {

        attach(&mut b, p, &reed2_talent(0.0));
    }
    b.deal_damage(p, r, Fp::from_int(10), crate::data::DamageType::Magical, Fp::ZERO, Fp::ZERO);
    assert_eq!(count_buff(&b, r, "reed2_talent_1[debuff]"), 0);
}

#[test]
fn reed2_burn_switch_back_refuses() {
    }
