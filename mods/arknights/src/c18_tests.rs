//! C18: the native retain branch of the random-group preprocessor
//! (`1`, systems/random_k3.rs `preprocess_retain_c18`).

use crate::rng::LegacyRngExt;
use crate::battle::{Battle, BattleOpts};
use crate::c10e_tests::data;
use crate::event::NullSink;
use crate::rng::LegacyRandom;
use crate::systems::random_k3::{preprocess_retain, preprocess_retain_c18, retain_keys};

fn level(id: &str) -> Option<crate::data::Level> {
    let d = data()?;
    Some(Battle::new_with(d, &crate::c13_tests::level_snap(id, "rogue_3"), NullSink, false, BattleOpts::default()).unwrap().level)
}

#[test]
fn gold_trap_is_the_topic_gold_chest_trap_and_boxes_are_rogue2_gold_traps() {
    // CheckIsGoldTrap: key == details[topic].gameConst.goldChestTrapId.
    let k = retain_keys("rogue_3").expect("rogue_3 keys");
    assert_eq!(k.gold_chest_trap_id.as_deref(), Some("trap_051_vultres"));
    assert_eq!(k.box_trap_ids, ["trap_108_smbox", "trap_109_smrbox", "trap_110_smbbox"]);
    assert!(k.mimic_enemy_ids.iter().any(|m| m == "enemy_2034_sythef"));
    // CheckIsRogue2GoldTrap also takes toolBoxTrapId (+0xa0): rogue_6 only.
    assert_eq!(retain_keys("rogue_6").unwrap().box_trap_ids, ["trap_321_shnbox", "trap_322_shrbox", "trap_323_shsbox", "trap_320_shtlbx"]);
}

#[test]
fn negative_retain_counter_bypasses_the_entire_retain_block() {
    // : if (mimicEnemyCnt >= 0 && goldTrapCnt >= 0).
    // Either negative sentinel must also bypass retained BOX draws, so
    // following groups consume the ordinary stream, even with box data.
    let l = level("Obt/Roguelike/RO3/level_rogue3_1-1").expect("canonical level data");
    let keys = retain_keys("rogue_3").unwrap();
    let boxes = [("trap_108_smbox".to_string(), 1)];
    for seed in [1, 6, 48411741, 1927597208, i32::MIN] {
        let expected = preprocess_retain(&l, &[], seed, true, true, None);
        for (me, gt) in [(-1, 0), (0, -1), (-1, -1)] {
            assert_eq!(preprocess_retain_c18(&l, seed, true, keys, &boxes, me, gt), expected,
                "negative retain sentinel: seed={seed} mimic={me} gold={gt}");
        }
    }
}

#[test]
fn chest_count_zero_removes_the_mimic_members_before_the_draw() {
    // 1-1 w1 f0 g1 = {'' 85, sythef 5, duckmi 5, bearmi 5}: with chestCnt 0
    // the three mimics are deleted (step 4) and the draw over {''} spends the
    // same one value -- every other group draws as in K4.
    let Some(l) = level("Obt/Roguelike/RO3/level_rogue3_1-1") else { return };
    let k = retain_keys("rogue_3").unwrap();
    for seed in [1927597208, 716447669, 12345, 99, 480135138] {
        let (keep, notes) = preprocess_retain_c18(&l, seed, true, k, &[], 0, 0);
        let (kk4, n4) = preprocess_retain(&l, &[], seed, true, true, Some(&[]));
        let g = l.waves[1].fragments[0].actions.iter().enumerate().filter(|(_, a)| a.group.as_deref() == Some("g1")).map(|(i, _)| i).collect::<Vec<_>>();
        assert!(g.iter().all(|&i| !keep[1][0][i]), "no mimic spawns: {notes:?}");
        // the other fragments are drawn from the same stream positions
        for (wi, w) in keep.iter().enumerate() {
            for (fi, f) in w.iter().enumerate() {
                if (wi, fi) != (1, 0) {
                    assert_eq!(*f, kk4[wi][fi], "w{wi} f{fi} {notes:?} {n4:?}");
                }
            }
        }
    }
}

#[test]
fn chest_count_one_draws_a_mimic_group_and_keeps_only_its_mimics() {
    // chestCnt 1: one UniformWithWeight over mimicEnemyGroups (the only one,
    // w1 f0 g1, weight 15) spends the first value; that group keeps its
    // mimic members only and draws one of them in step 5.
    let Some(l) = level("Obt/Roguelike/RO3/level_rogue3_1-1") else { return };
    let k = retain_keys("rogue_3").unwrap();
    let (keep, notes) = preprocess_retain_c18(&l, 1927597208, true, k, &[], 1, 0);
    assert!(notes.iter().any(|n| n == "w1 f0 g1 selected (mimic enemy)"), "{notes:?}");
    let f = &l.waves[1].fragments[0];
    let kept: Vec<&str> = f.actions.iter().enumerate().filter(|(i, a)| a.group.as_deref() == Some("g1") && keep[1][0][*i]).map(|(_, a)| a.key.as_str()).collect();
    assert_eq!(kept.len(), 1, "{notes:?}");
    assert!(k.mimic_enemy_ids.iter().any(|m| m == kept[0]), "{kept:?}");
}

#[test]
fn a_retained_box_spends_its_second_value_in_its_own_group_draw() {
    // boxInfo {smbox: 1}: draw over the two box groups (weight 150 each),
    // the chosen one keeps its smbox; its own step-5 draw over that single
    // member is the second value. The box groups are the first groups of
    // 1-1, so the later draws match K4's two-values-per-box reading.
    let Some(l) = level("Obt/Roguelike/RO3/level_rogue3_1-1") else { return };
    let k = retain_keys("rogue_3").unwrap();
    let seed = 1927597208;
    let boxes = [("trap_108_smbox".to_string(), 1)];
    let (keep, notes) = preprocess_retain_c18(&l, seed, true, k, &boxes, 0, 0);
    let mut r = LegacyRandom::new(seed);
    let first = r.pick_weighted_native(&[150, 150]).unwrap();
    let g = ["g1", "g2"][first];
    assert!(notes.iter().any(|n| *n == format!("w0 f0 {g} selected (retain trap_108_smbox)")), "{notes:?}");
    let f = &l.waves[0].fragments[0];
    let kept: Vec<&str> = f.actions.iter().enumerate().filter(|(i, a)| a.group.is_some() && keep[0][0][*i]).map(|(_, a)| a.key.as_str()).collect();
    assert_eq!(kept, [format!("trap_108_smbox#{}", first + 1)], "{notes:?}");
    let (kk4, _) = preprocess_retain(&l, &[], seed, true, true, Some(&boxes));
    assert_eq!(keep[0][1], kk4[0][1]);
}

// ---- C18 #2: multi-spell attack slots (`2`) ----

use crate::attack_timing;

use crate::c10o_tests::{events, field, top};
use crate::c17_tests::{frames, hits, start};
use crate::fp::Fp;

#[test]
fn multi_melee_attack_records_its_later_spells_and_single_spell_takes_the_first_event() {
    // blkkgt Default/Attack: MultiMeleeAttack, `_additionalTimes` 1,
    // `_waitAttackEventForAllAttacks`, OnAttack 0.4 / 0.667 of a 1.3 s clip.
    let r = attack_timing::lookup("char_4116_blkkgt", "Default", "Attack").expect("blkkgt");
    assert_eq!(r.events, 2);
    let t = attack_timing::compile(Some(r), false).expect("compiles");
    assert_eq!(t.n_spells, 1);
    let period = Fp::from_data(1.3);
    let (dur, pre) = t.times(period);
    let st = t.spell_times(period);
    assert_eq!(st.len(), 1);
    assert!(pre < st[0] && st[0] <= dur, "{pre:?} {st:?} {dur:?}");
    // C17 reading: refused

    // enemies: a MultiMeleeAttack with later spells refuses; a RangedAttack
    // with two OnAttack events waits for the first one only
    let p = attack_timing::lookup("enemy_1506_patrt", "Default", "Combat").expect("patrt");
    assert!(attack_timing::compile_enemy(Some(p)).unwrap_err().contains("4 spells"));
    let s = attack_timing::lookup("enemy_1500_skulsr", "Default", "Attack").expect("skulsr");
    let ts = attack_timing::compile_enemy(Some(s)).expect("single spell");
    assert_eq!((ts.n_spells, ts.hit), (0, Some(Fp::from_data(s.event.unwrap()))));
    // the other multi-spell classes stay refused
    assert!(attack_timing::lookup("char_4116_blkkgt", "S1", "Attack").is_some());
}

#[test]
fn an_operator_multi_melee_cast_spells_on_each_attack_event() {
    let Some(d) = data() else { return };
    let (mut b, op) = field(d, top(d, "char_4116_blkkgt", 0), 1);
    let e = b.live_enemies[0];
    let o = op as usize;
    let ev = start(&mut b, op, e);
    assert_eq!(hits(&ev, op), 0);
    let c = b.world.op_cast[o].as_ref().expect("a cast");
    assert_eq!(c.more.len(), 1, "one later spell");
    let pre = c.hit_left;
    let gap = c.more[0];
    let kd = frames(c.cast_left);
    let k1 = frames(pre);
    let mut at = Vec::new();
    // the cast's own frames (a ready cooldown chains the next cast at its end)
    for i in 1..=kd {
        b.sink.out.clear();
        b.operator_update(op);
        if hits(&events(&b), op) > 0 {
            at.push(i);
        }
    }
    assert_eq!(at.len(), 2, "two spells per cast: {at:?}");
    assert_eq!(at[0], k1);
    assert_eq!(at[1], frames(pre + gap), "the second on the second OnAttack event ({at:?})");
    // legacy: refused, one hit at the cast start

    b.world.op_cast[o] = None;
    let hp = b.world.hp[e as usize];
    let ev = start(&mut b, op, e);

    assert_eq!(b.world.hp[e as usize], hp);
    assert!(b.refused.iter().any(|(m,_)| *m == crate::backend::Mech::OperatorHitTiming));

    let ev = start(&mut b, op, e);
    assert_eq!(hits(&ev, op), 1);
    assert!(b.world.op_cast[o].is_none());
}

// ---- C18 #3: cast events and BuffToOwner (`4`) ----

fn smwiz(_unused_config: u32) -> Option<(Battle<NullSink>, usize)> {
    let d = data()?;
    let snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-5", "rogue_3");
    let b = Battle::new_with(d, &snap, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
    let t = b.level.enemies.iter().position(|t| t.key == "enemy_2044_smwiz")?;
    Some((b, t))
}

fn holds(b: &Battle<NullSink>, u: u32, key: &str) -> bool {
    b.buffs.by_owner.get(u as usize).is_some_and(|l| l.iter().any(|&x| !b.buffs.insts[x as usize].finished && b.buffs.specs[b.buffs.insts[x as usize].spec as usize].key == key))
}

fn first_spawn(b: &mut Battle<NullSink>, t: usize) -> u32 {
    for _ in 0..36000 {
        b.tick();
        if let Some(u) = b.live_enemies.iter().copied().find(|&u| b.world.enemy[u as usize].map(|e| e.template as usize) == Some(t)) {
            return u;
        }
    }
    panic!("template {t} never spawned");
}

#[test]
fn smwiz_buff_to_owner_compiles_on_its_attack_and_combat_slots() {
    use crate::component::CKind;
    let Some((b, t)) = smwiz(0) else { return };
    let abs = &b.level.enemies[t].comp.abilities;
    let cb: Vec<(u8, u8, String)> = abs.iter().filter_map(|a| if let CKind::CastBuff { slots, event, buffs, .. } = &a.kind { Some((a.mode.unwrap(), *slots * 10 + *event, buffs[0].key.clone())) } else { None }).collect();
    // two modes x (Attack, Combat) x (event 2 [reset], event 3 [trigger])
    assert_eq!(cb.len(), 8, "{cb:?}");
    assert!(cb.contains(&(0, 12, "enemy_smwiz_speed_up[reset]".into())) && cb.contains(&(1, 23, "enemy_smwiz_speed_up[trigger]".into())), "{cb:?}");
    // the SpeedUp passive compiles next to them (L1 guard lifted)
    assert!(!b.level.enemies[t].comp.refused.iter().any(|r| r.contains("BuffToOwner") || r.contains("SpeedUp")), "{:?}", b.level.enemies[t].comp.refused);
    // legacy: not compiled, the L1 guard refuses the passive
    let (b, t) = smwiz(0).unwrap();
    assert!(!b.level.enemies[t].comp.abilities.iter().any(|a| matches!(a.kind, CKind::CastBuff { .. })));
    assert!(b.level.enemies[t].comp.refused.iter().any(|r| r.contains("BuffToOwner")));
}

#[test]
fn the_cast_start_and_end_events_add_the_buff_to_owner_buffs() {
    let Some((mut b, t)) = smwiz(0) else { return };
    let u = first_spawn(&mut b, t);
    // the SpeedUp talent arms [trigger] at spawn
    assert!(holds(&b, u, "enemy_smwiz_speed_up[trigger]"));
    assert!(!holds(&b, u, "enemy_smwiz_speed_up[reset]"));
    // ON_CAST_START 2 of `_attack` -> [reset]; the combat slot's event is another object
    b.comp_cast_event(u, 1, 2);
    assert!(holds(&b, u, "enemy_smwiz_speed_up[reset]"));
    // [reset] -> [reset-logic] (0.1 s) finishes the armed [trigger]
    for _ in 0..6 {
        b.tick();
    }
    assert!(!holds(&b, u, "enemy_smwiz_speed_up[trigger]"), "disarmed by [reset]");
    // the cast ends in the ability loop -> ON_CAST_END 3 -> [trigger] again
    let uu = u as usize;
    b.world.esm[uu].state = crate::enemy_sm::ATTACK;
    b.world.esm[uu].casting = crate::enemy_sm::ATTACK;
    b.world.esm[uu].cast_left = Fp::from_ratio(1, 60);
    b.world.esm[uu].first_frame = false;
    b.enemy_fsm_update(u);
    assert_eq!(b.world.esm[uu].casting, 0);
    assert!(holds(&b, u, "enemy_smwiz_speed_up[trigger]"), "ON_CAST_END re-arms [trigger]");
    // legacy: the events add nothing
    let (mut b, t) = smwiz(0).unwrap();
    let u = first_spawn(&mut b, t);
    let n0 = b.buffs.by_owner[u as usize].len();
    b.comp_cast_event(u, 1, 2);
    assert_eq!(b.buffs.by_owner[u as usize].len(), n0);
}

#[test]
fn the_swordmaster_double_hit_trait_is_the_multi_melee_attack() {
    use crate::optalent::{classify_trait_for, TraitFamily};
    let Some(d) = data() else { return };
    let ch = &d.character_table["char_4116_blkkgt"];
    assert!(matches!(classify_trait_for(ch, Some("char_4116_blkkgt")), TraitFamily::Covered { .. }));
    // off (compile-time switch): refused as before

    let off = classify_trait_for(ch, Some("char_4116_blkkgt"));

    assert!(matches!(off, TraitFamily::Unsupported(_)));

    let mut s = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_1-1", "rogue_3");
    s.squad = vec![crate::c10o_tests::top(d, "char_4116_blkkgt", 0)];
    let trait_refused = |_unused_config: u32| {
        let b = Battle::new_with(d, &s, NullSink, false, BattleOpts {  ..Default::default() }).unwrap();
        // the template's refusals (recorded on deploy, systems/deploy.rs)
        b.ops[0].refusals.iter().any(|(_, r)| r.contains("char_4116_blkkgt: 普通攻击连续造成两次伤害"))
    };
    assert!(!trait_refused(0));
    assert!(trait_refused(2));
    assert!(trait_refused(7));
}
